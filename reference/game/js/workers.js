// Пул воркеров для генерации и сборки чанков. Если воркер не создался или упал — пул отключается
// (failed), невыполненные задачи отклоняются, и мир переходит на синхронный путь: игра не ломается.

const READY_TIMEOUT = 5000; // мс: столько ждём, что воркер загрузился

export class ChunkWorkers {
  constructor(count = defaultCount()) {
    this.workers = [];
    this.jobs = new Map(); // id → { resolve, reject, worker }
    this.nextId = 1;
    this.failed = typeof Worker === 'undefined';
    this.ready = false;
    if (this.failed) return;
    try {
      for (let i = 0; i < count; i++) {
        const w = new Worker(new URL('./chunk-worker.js', import.meta.url), { type: 'module', name: `chunks-${i + 1}` });
        w.busy = 0;
        w.onmessage = (e) => this.#onMessage(w, e.data);
        w.onerror = (e) => this.#fail(`ошибка воркера: ${e.message ?? 'не загрузился'}`);
        w.onmessageerror = () => this.#fail('воркер прислал негодное сообщение');
        this.workers.push(w);
      }
    } catch (err) {
      this.#fail(`воркер не создался: ${err?.message ?? err}`);
      return;
    }
    this.readyTimer = setTimeout(() => { if (!this.ready) this.#fail('воркер не ответил'); }, READY_TIMEOUT);
  }

  // Можно ли отдавать задачи (пока воркеры грузятся — тоже можно: задачи подождут в их очереди)
  get available() {
    return !this.failed && this.workers.length > 0;
  }

  get size() {
    return this.available ? this.workers.length : 0;
  }

  get busy() {
    return this.jobs.size;
  }

  // Задача самому свободному воркеру. Promise с ответом; при отказе пула — reject.
  run(msg, transfer = []) {
    if (!this.available) return Promise.reject(new Error('воркеры недоступны'));
    let w = this.workers[0];
    for (const x of this.workers) if (x.busy < w.busy) w = x;
    const id = this.nextId++;
    return new Promise((resolve, reject) => {
      this.jobs.set(id, { resolve, reject, worker: w });
      w.busy++;
      try {
        w.postMessage({ ...msg, id }, transfer);
      } catch (err) {
        this.jobs.delete(id);
        w.busy--;
        reject(err);
      }
    });
  }

  #onMessage(w, m) {
    if (m?.ready) {
      this.ready = true;
      clearTimeout(this.readyTimer);
      return;
    }
    const job = this.jobs.get(m?.id);
    if (!job) return;
    this.jobs.delete(m.id);
    w.busy--;
    if (m.error) job.reject(new Error(m.error));
    else job.resolve(m);
  }

  #fail(reason) {
    if (this.failed) return;
    this.failed = true;
    this.reason = reason;
    clearTimeout(this.readyTimer);
    console.warn(`Чанки собираются без воркеров: ${reason}`);
    for (const w of this.workers) w.terminate();
    for (const job of this.jobs.values()) job.reject(new Error(reason));
    this.jobs.clear();
  }

  dispose() {
    clearTimeout(this.readyTimer);
    for (const w of this.workers) w.terminate();
    this.workers = [];
    this.jobs.clear();
    this.failed = true;
  }
}

// 1–2 воркера: основной поток тоже нужен (отрисовка), на 2-ядерном телефоне — один
function defaultCount() {
  const cores = (typeof navigator !== 'undefined' && navigator.hardwareConcurrency) || 2;
  return Math.max(1, Math.min(2, cores - 1));
}
