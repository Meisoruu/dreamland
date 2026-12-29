// Надёжная работа с файлом сохранения:
//  - запись: очередь (одно сохранение за раз), уникальный временный файл → fsync → rename,
//    повтор rename, если файл держит другая программа (OneDrive, антивирус);
//  - резервные копии .bak1….bakN, сдвигаются не чаще раза в rotateEvery;
//  - чтение с повторами и восстановление из копий, если файл испорчен.
// Файл на диске в любой момент — либо старая, либо новая целая версия, но не обрывок.

import fs from 'node:fs';
import path from 'node:path';
import crypto from 'node:crypto';

// Файл занят или нет прав — часто временно (OneDrive синхронизирует, антивирус проверяет)
const BUSY = new Set(['EPERM', 'EBUSY', 'EACCES', 'EAGAIN']);
export const isBusyError = (err) => BUSY.has(err?.code);

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
// Пауза без event loop — только для синхронного пути (выход, сбой), где ждать некогда
const sleepSync = (ms) => Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, ms);

// Метка времени для имён файлов: 2026-11-24_22-30-15
export function stamp(date = new Date()) {
  const p = (n) => String(n).padStart(2, '0');
  return `${date.getFullYear()}-${p(date.getMonth() + 1)}-${p(date.getDate())}_${p(date.getHours())}-${p(date.getMinutes())}-${p(date.getSeconds())}`;
}

// Чтение с повторами. null — файла нет; другая ошибка после всех попыток — исключение (с err.code)
// encoding: 'utf8' — строка, null — Buffer (двоичные файлы)
export function readFileRetrySync(file, { attempts = 5, delay = 300, encoding = 'utf8' } = {}) {
  for (let i = 1; ; i++) {
    try {
      return fs.readFileSync(file, encoding);
    } catch (err) {
      if (err.code === 'ENOENT') return null;
      if (i >= attempts) throw err;
      sleepSync(delay);
    }
  }
}

// Синхронная атомарная запись: временный файл → fsync → rename (с повторами)
function writeAtomicSync(file, data, tmp, delays) {
  fs.mkdirSync(path.dirname(file), { recursive: true });
  try {
    const fd = fs.openSync(tmp, 'w');
    try {
      fs.writeFileSync(fd, data);
      fs.fsyncSync(fd);
    } finally {
      fs.closeSync(fd);
    }
    for (let i = 0; ; i++) {
      try {
        fs.renameSync(tmp, file);
        return;
      } catch (err) {
        if (!isBusyError(err) || i >= delays.length) throw err;
        sleepSync(delays[i]);
      }
    }
  } finally {
    fs.rmSync(tmp, { force: true });
  }
}

const DEFAULT_DELAYS = [50, 100, 200, 400, 800, 1600]; // мс между повторами rename (≈3 с всего)

export class SafeFile {
  constructor(file, { backups = 3, rotateEvery = 10 * 60_000, renameDelays = DEFAULT_DELAYS, log = () => {} } = {}) {
    this.file = file;
    this.backups = backups;
    this.rotateEvery = rotateEvery;
    this.delays = renameDelays;
    this.log = log;
    this.seq = 0;          // номер последней начатой записи
    this.committed = 0;    // номер последней записи, которая попала в файл
    this.queue = Promise.resolve();
    this.inflight = new Set(); // временные файлы, которые сейчас пишутся
    this.lastRotate = 0;   // 0 — копий в этой сессии ещё не делали: первая запись их сдвинет
    this.tmpCounter = 0;
  }

  backupPath(n) {
    return `${this.file}.bak${n}`;
  }

  // Асинхронная запись в очереди. Resolve: true — записано, false — пропущено (уже записано более новое).
  write(data) {
    const seq = ++this.seq;
    const job = this.queue.then(() => this.#writeAsync(data, seq));
    this.queue = job.catch(() => {});
    return job;
  }

  // Дождаться, пока очередь опустеет
  idle() {
    return this.queue;
  }

  // Синхронная запись (выход, сбой, выключение компьютера). Новее любой идущей асинхронной:
  // та, дописав свой временный файл, увидит это и не станет перезаписывать.
  writeSync(data) {
    const seq = ++this.seq;
    const tmp = this.#tmpName();
    this.inflight.add(tmp);
    try {
      fs.mkdirSync(path.dirname(this.file), { recursive: true });
      const fd = fs.openSync(tmp, 'w');
      try {
        fs.writeFileSync(fd, data);
        fs.fsyncSync(fd);
      } finally {
        fs.closeSync(fd);
      }
      for (let i = 0; ; i++) {
        try {
          this.#commit(tmp, seq);
          return true;
        } catch (err) {
          if (!isBusyError(err) || i >= this.delays.length) throw err;
          sleepSync(this.delays[i]);
        }
      }
    } finally {
      this.inflight.delete(tmp);
      fs.rmSync(tmp, { force: true });
    }
  }

  // Сдвинуть копии сейчас (при загрузке мира): .bak2 → .bak3, .bak1 → .bak2, файл → .bak1
  rotateNow() {
    try {
      this.#rotate();
    } catch (err) {
      this.log(`Не удалось обновить резервные копии: ${err.message}`);
    }
  }

  async #writeAsync(data, seq) {
    if (this.committed > seq) return false;
    const tmp = this.#tmpName();
    this.inflight.add(tmp);
    try {
      await fs.promises.mkdir(path.dirname(this.file), { recursive: true });
      const fh = await fs.promises.open(tmp, 'w');
      try {
        await fh.writeFile(data);
        await fh.sync();
      } finally {
        await fh.close();
      }
      for (let i = 0; ; i++) {
        // Пока писали, могла пройти синхронная запись с более новыми данными — тогда наша не нужна
        if (this.committed > seq) return false;
        try {
          this.#commit(tmp, seq); // синхронно: между проверкой и rename никто не вклинится
          return true;
        } catch (err) {
          if (!isBusyError(err) || i >= this.delays.length) throw err;
          await sleep(this.delays[i]);
        }
      }
    } finally {
      this.inflight.delete(tmp);
      await fs.promises.rm(tmp, { force: true }).catch(() => {});
    }
  }

  #commit(tmp, seq) {
    if (this.backups > 0 && (this.lastRotate === 0 || Date.now() - this.lastRotate >= this.rotateEvery)) this.rotateNow();
    fs.renameSync(tmp, this.file);
    this.committed = Math.max(this.committed, seq);
    this.#removeStaleTmp();
  }

  #rotate() {
    if (!fs.existsSync(this.file)) return; // нечего копировать (новый мир)
    // Сначала копия во временный файл: не удалась (файл занят) — копии не сдвигаем, попробуем позже
    const fresh = this.#tmpName();
    try {
      fs.copyFileSync(this.file, fresh);
    } catch (err) {
      fs.rmSync(fresh, { force: true });
      throw err;
    }
    // Сдвиг делаем один раз за окно, даже если он оборвался посередине: иначе повтор сдвинул бы копии дважды
    this.lastRotate = Date.now();
    try {
      fs.rmSync(this.backupPath(this.backups), { force: true });
      for (let n = this.backups - 1; n >= 1; n--) {
        if (fs.existsSync(this.backupPath(n))) fs.renameSync(this.backupPath(n), this.backupPath(n + 1));
      }
      fs.renameSync(fresh, this.backupPath(1));
    } finally {
      fs.rmSync(fresh, { force: true });
    }
  }

  #tmpName() {
    return `${this.file}.${process.pid}-${++this.tmpCounter}-${crypto.randomBytes(3).toString('hex')}.tmp`;
  }

  // Временные файлы, оставшиеся от прерванных записей (в том числе старого формата world.json.tmp)
  #removeStaleTmp() {
    for (const f of tmpFilesOf(this.file)) {
      if (this.inflight.has(f)) continue;
      try { fs.rmSync(f, { force: true }); } catch { /* попробуем в следующий раз */ }
    }
  }
}

function tmpFilesOf(file) {
  const dir = path.dirname(file), base = path.basename(file);
  let names;
  try {
    names = fs.readdirSync(dir);
  } catch {
    return [];
  }
  return names.filter((n) => n.startsWith(`${base}.`) && n.endsWith('.tmp')).map((n) => path.join(dir, n));
}

// Загрузка с восстановлением (encoding: 'utf8' или null — Buffer). parse(text) возвращает данные или бросает исключение, если они негодны.
// Результат:
//   { status: 'missing' }                          — файла нет (новый мир);
//   { status: 'ok', data }                         — файл цел;
//   { status: 'recovered', data, from, fromTime, broken, error } — файл испорчен, взята копия `from`;
//   { status: 'broken', broken, error }            — испорчен и он, и все копии; файл отложен как `broken`.
// Если файл не читается (занят, нет прав) — исключение: такой файл нельзя ни перезаписывать, ни откладывать.
export function loadWithRecovery(file, parse, { backups = 3, attempts = 5, delay = 300, renameDelays = DEFAULT_DELAYS, encoding = 'utf8' } = {}) {
  const raw = readFileRetrySync(file, { attempts, delay, encoding });
  if (raw === null) return { status: 'missing' };
  let mainError;
  try {
    return { status: 'ok', data: parse(raw) };
  } catch (err) {
    mainError = err;
  }

  const brokenPath = `${file}.broken-${stamp()}`;
  const tmps = tmpFilesOf(file)
    .map((f) => ({ f, t: fs.statSync(f, { throwIfNoEntry: false })?.mtimeMs ?? 0 }))
    .sort((a, b) => b.t - a.t)
    .map((x) => x.f);
  const candidates = [...Array.from({ length: backups }, (_, i) => `${file}.bak${i + 1}`), ...tmps];

  for (const c of candidates) {
    let text, data;
    try {
      text = fs.readFileSync(c, encoding);
      data = parse(text);
    } catch {
      continue;
    }
    // Испорченный файл сохраняем рядом, а на его место — целую копию
    fs.copyFileSync(file, brokenPath);
    writeAtomicSync(file, text, `${file}.restore-${process.pid}.tmp`, renameDelays);
    const fromTime = fs.statSync(c, { throwIfNoEntry: false })?.mtime ?? null;
    return { status: 'recovered', data, from: path.basename(c), fromTime, broken: path.basename(brokenPath), error: mainError.message };
  }

  fs.renameSync(file, brokenPath);
  return { status: 'broken', broken: path.basename(brokenPath), error: mainError.message };
}
