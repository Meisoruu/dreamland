// Скачать файл с проверкой размера и SHA-256. Пишем в .part и переименовываем только проверенное:
// оборванная загрузка никогда не выглядит готовой.
//
// Скорость у GitHub зависит от соединения: одно даёт 10 МБ/с, соседнее в ту же секунду — 0,1. Поэтому файл идёт
// частями по нескольким независимым соединениям; отстающее закрывается, и новое продолжает с того же байта.

const fs = require('node:fs');
const path = require('node:path');
const crypto = require('node:crypto');
const { pipeline } = require('node:stream/promises');
const { setTimeout: sleep } = require('node:timers/promises');

const SPLIT = 256 * 1024;       // байт: меньшие куски между соединениями не делим
const SLOW = 256 * 1024;        // байт/с: медленнее — пробуем другое соединение, даже если медленные все
const WINDOW = 4;               // скорость считаем за столько последних замеров
const LIMITS = { connect: 12, slow: 16, swaps: 20, tries: 5 }; // замеры до ответа, замеры на SLOW, замены, неудачи подряд

const fail = (code, cause) => Object.assign(new Error(code, { cause }), { code });

// connect() → { fetch, reset } — отдельное соединение и способ его сменить. tick — мс между замерами скорости.
async function download({ connect, url, file, size, sha256, signal, onProgress = () => {}, lines: count = 6, tick = 500 }) {
  const part = `${file}.part`;
  const disk = (promise) => promise.catch((err) => { throw fail('disk', err); });
  if (signal?.aborted) throw fail('cancelled');
  await disk(fs.promises.mkdir(path.dirname(file), { recursive: true }));
  const out = await disk(fs.promises.open(part, 'w'));

  const stop = new AbortController(); // отмена или неустранимая ошибка — останавливает все соединения
  const cancel = () => stop.abort();
  signal?.addEventListener('abort', cancel);

  const n = Math.max(1, Math.min(count, Math.ceil(size / SPLIT)));
  const edge = (i) => Math.floor(size * i / n);
  const waiting = Array.from({ length: n }, (_, i) => ({ pos: edge(i), end: edge(i + 1) }));
  const lines = waiting.map(() => ({ net: connect(), task: null, abort: null, started: false, ticks: 0, bytes: 0, window: [], rate: 0, swaps: 0 }));
  let done = 0;

  // Следующий кусок: свой или половина самого большого из чужих остатков
  function nextTask() {
    if (waiting.length) return waiting.shift();
    const left = (l) => (l.task ? l.task.end - l.task.pos : 0);
    const victim = lines.reduce((a, b) => (left(b) > left(a) ? b : a)).task;
    if (!victim || victim.end - victim.pos < SPLIT * 2) return null;
    const middle = victim.pos + Math.ceil((victim.end - victim.pos) / 2);
    const task = { pos: middle, end: victim.end };
    victim.end = middle;
    return task;
  }

  async function stream(line, task) {
    Object.assign(line, { abort: new AbortController(), started: false, ticks: 0, bytes: 0, window: [] });
    const res = await line.net.fetch(url, { signal: AbortSignal.any([line.abort.signal, stop.signal]), headers: { range: `bytes=${task.pos}-${task.end - 1}` } });
    if (res.status !== 206 || !res.body) {
      const err = new Error(`HTTP ${res.status}`);
      await res.body?.cancel().catch(() => {});
      throw res.status >= 500 || res.status === 429 || res.status === 408 ? err : fail('network', err);
    }
    const reader = res.body.getReader();
    while (task.pos < task.end) {
      const chunk = await reader.read();
      if (chunk.done) throw new Error('соединение оборвалось');
      if (!line.started) Object.assign(line, { started: true, ticks: 0 });
      const at = task.pos, bytes = chunk.value.subarray(0, task.end - at); // конец куска могли отдать другому
      task.pos += bytes.length; // до записи: иначе этот же участок успеют поделить
      await disk(out.write(bytes, 0, bytes.length, at));
      line.bytes += bytes.length;
      done += bytes.length;
      onProgress(done, size);
    }
    reader.cancel().catch(() => {});
  }

  async function work(line) {
    let failed = 0;
    while ((line.task = nextTask())) {
      const { task } = line;
      while (task.pos < task.end) {
        const from = task.pos;
        try {
          await stream(line, task);
        } catch (err) {
          if (stop.signal.aborted || err.code === 'disk' || err.code === 'network') throw err;
          failed = task.pos > from ? 0 : failed + 1;
          if (failed > LIMITS.tries) throw fail('network', err);
          await line.net.reset();
          if (failed) await sleep(failed * tick, undefined, { signal: stop.signal });
        } finally {
          line.abort = null;
        }
      }
    }
  }

  // Замер скорости: отстающим вчетверо и просто очень медленным соединениям — замена
  const timer = setInterval(() => {
    for (const line of lines) {
      if (!line.abort) continue;
      line.ticks++;
      line.window.push(line.bytes);
      line.bytes = 0;
      if (line.window.length > WINDOW) line.window.shift();
      if (line.started && line.ticks >= WINDOW) line.rate = line.window.reduce((a, b) => a + b, 0) / (WINDOW * tick / 1000);
    }
    const best = Math.max(...lines.map((l) => l.rate));
    for (const line of lines) {
      if (!line.abort || line.swaps >= LIMITS.swaps) continue;
      const slow = line.started
        ? line.ticks >= WINDOW && (line.rate < best / 4 || (line.ticks >= LIMITS.slow && line.rate < SLOW))
          && (line.task.end - line.task.pos) > line.rate * 1.5 // вот-вот закончит — не трогаем
        : line.ticks >= LIMITS.connect;
      if (!slow) continue;
      line.swaps++;
      line.abort.abort();
    }
  }, tick);

  try {
    const results = await Promise.allSettled(lines.map((line) => work(line).catch((err) => { stop.abort(); throw err; })));
    if (signal?.aborted) throw fail('cancelled');
    const errors = results.filter((r) => r.status === 'rejected').map((r) => r.reason);
    if (errors.length) throw errors.find((err) => err.code === 'disk' || err.code === 'network') ?? fail('network', errors[0]);
    await disk(out.close());
    if (sha256) {
      const hash = crypto.createHash('sha256');
      await disk(pipeline(fs.createReadStream(part), hash));
      if (hash.digest('hex') !== sha256) throw fail('checksum');
    }
    await disk(fs.promises.rename(part, file));
  } catch (err) {
    await out.close().catch(() => {});
    await fs.promises.rm(part, { force: true }).catch(() => {});
    throw err;
  } finally {
    clearInterval(timer);
    signal?.removeEventListener('abort', cancel);
  }
}

module.exports = { download };
