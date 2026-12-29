// Главный процесс Electron ↔ процесс сервера (server/host.mjs через utilityProcess.fork).
// Запуск, остановка с ожиданием финального сохранения, срочное сохранение, обнаружение падения.
// На каждый запуск сервера — свой процесс: остановили сервер — процесс завершился.

const { EventEmitter } = require('node:events');

const TIMEOUTS = {
  start: 60_000,   // мс: загрузка мира (и перевод старого формата) — может быть долгой на большом мире
  stop: 10_000,    // мс: финальное сохранение; дольше — процесс убиваем
  saveNow: 5_000,
};

// Пауза без event loop (для выключения Windows: ждать по-другому некогда, а сервер в это время сохраняет мир)
const sleepSync = (ms) => Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, ms);

class ServerSupervisor extends EventEmitter {
  // fork(entry, args, options) — utilityProcess.fork; entry — путь к server/host.mjs
  // События: 'event' (ev от сервера), 'log' (строка), 'crash' ({ message, savedAt, code })
  constructor({ fork, entry, log = () => {} }) {
    super();
    this.fork = fork;
    this.entry = entry;
    this.log = log;
    this.child = null;
    this.pending = new Map(); // id → { resolve, reject, timer, type }
    this.nextId = 1;
    this.info = null;         // { port, ... } запущенного сервера
    this.lastSavedAt = null;
    this.crashInfo = null;    // { message, savedAt } — от сервера перед падением
    this.stopping = false;
  }

  get running() {
    return !!this.child && !!this.info;
  }

  #spawn() {
    const child = this.fork(this.entry, [], { serviceName: 'Kubomir server', stdio: 'pipe' });
    this.child = child;
    this.crashInfo = null;
    this.stopping = false;
    const pipe = (stream, name) => stream?.on('data', (d) => {
      for (const line of String(d).split(/\r?\n/)) if (line.trim()) this.log(`[сервер ${name}] ${line}`);
    });
    pipe(child.stdout, 'stdout');
    pipe(child.stderr, 'stderr');
    child.on('message', (m) => this.#onMessage(child, m));
    child.on('exit', (code) => this.#onExit(child, code));
    return child;
  }

  #onMessage(child, m) {
    if (child !== this.child || !m || typeof m.type !== 'string') return;
    if (m.type === 'log') return this.log(`[сервер] ${m.line}`);
    if (m.type === 'event') {
      if (m.ev?.type === 'saved') this.lastSavedAt = m.ev.at;
      return this.emit('event', m.ev);
    }
    if (m.type === 'crash') {
      this.crashInfo = { message: m.message, savedAt: m.savedAt ?? this.lastSavedAt };
      return undefined;
    }
    const p = this.pending.get(m.id);
    if (!p) return undefined;
    this.pending.delete(m.id);
    clearTimeout(p.timer);
    if (m.type === 'error') p.reject(Object.assign(new Error(m.message), { code: m.code }));
    else p.resolve(m);
    return undefined;
  }

  #onExit(child, code) {
    if (child !== this.child) return;
    const expected = this.stopping;
    this.child = null;
    this.info = null;
    for (const p of this.pending.values()) {
      clearTimeout(p.timer);
      p.reject(new Error('Сервер завершился, не ответив.'));
    }
    this.pending.clear();
    if (expected && code === 0) return;
    const info = {
      code,
      message: this.crashInfo?.message ?? `процесс сервера завершился (код ${code})`,
      savedAt: this.crashInfo?.savedAt ?? this.lastSavedAt,
    };
    this.log(`Сервер остановился из-за ошибки: ${info.message} (код ${code})`);
    if (!expected) this.emit('crash', info);
  }

  #request(type, payload, timeout) {
    const child = this.child;
    if (!child) return Promise.reject(new Error('Сервер не запущен.'));
    const id = this.nextId++;
    return new Promise((resolve, reject) => {
      const timer = setTimeout(() => {
        this.pending.delete(id);
        reject(Object.assign(new Error(`Сервер не ответил за ${Math.round(timeout / 1000)} с.`), { code: 'ETIMEOUT' }));
      }, timeout);
      this.pending.set(id, { resolve, reject, timer, type });
      child.postMessage({ type, id, ...payload });
    });
  }

  // Запустить сервер; opts — настройки GameServer (порт, адрес, папка мира, пути, токен хоста)
  async start(opts) {
    await this.stop();
    this.lastSavedAt = null;
    this.#spawn();
    try {
      const r = await this.#request('start', { opts }, TIMEOUTS.start);
      this.info = { ...(Number.isInteger(r.port) ? { port: r.port } : {}), worldDir: r.worldDir, warnings: r.warnings ?? [] };
      return this.info;
    } catch (err) {
      this.#kill('не запустился');
      throw err;
    }
  }

  // Передать один конец локального канала дочернему utility process.
  openLan() {
    return this.#request('open-lan', {}, TIMEOUTS.start);
  }

  connectLocal(port) {
    if (!this.child || !this.info) throw new Error('Локальный мир ещё не запущен.');
    this.child.postMessage({ type: 'local-port' }, [port]);
  }

  // Остановить: дождаться финального сохранения (до 10 с), иначе убить процесс. true — мир сохранён.
  async stop() {
    const child = this.child;
    if (!child) return true;
    this.stopping = true;
    try {
      const r = await this.#request('stop', {}, TIMEOUTS.stop);
      await new Promise((resolve) => {
        if (this.child !== child) return resolve();
        const t = setTimeout(() => { this.#kill('не завершился после остановки'); resolve(); }, 2000);
        child.once('exit', () => { clearTimeout(t); resolve(); });
      });
      return r.saved !== false;
    } catch (err) {
      this.log(`Сервер не остановился как надо (${err.message}) — процесс завершён принудительно`);
      this.#kill('не ответил на остановку');
      return false;
    } finally {
      this.info = null;
    }
  }

  // Срочное сохранение. block — подождать прямо здесь (выключение Windows: event loop больше не крутится)
  saveNow({ block = false } = {}) {
    if (!this.child) return Promise.resolve(true);
    const p = this.#request('save-now', {}, TIMEOUTS.saveNow).then((r) => r.ok !== false, () => false);
    if (block) sleepSync(1500); // сервер сохраняет в своём процессе — даём ему время
    return p;
  }

  #kill(reason) {
    const child = this.child;
    if (!child) return;
    this.stopping = true;
    this.log(`Процесс сервера завершён принудительно: ${reason}`);
    try { child.kill(); } catch { /* уже завершён */ }
  }
}

module.exports = { ServerSupervisor, TIMEOUTS };
