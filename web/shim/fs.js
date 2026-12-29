// Заглушка node:fs для веб-версии: файлы мира в памяти, копия — в IndexedDB браузера (переживает перезагрузку).
// Реализовано ровно то, чем пользуются world-store.mjs и safe-file.mjs.

const files = new Map(); // путь → { data: Uint8Array | string, mtime }
const dirs = new Set(['/']);
let db = null;
const dirty = new Set();
let flushTimer = 0;

const norm = (p) => ('/' + String(p).replace(/\\/g, '/')).replace(/\/+/g, '/').replace(/(.)\/$/, '$1');
const parent = (p) => norm(p).replace(/\/[^/]*$/, '') || '/';
const err = (code, p) => Object.assign(new Error(`${code}: ${p}`), { code });

function touch(p) {
  dirty.add(p);
  clearTimeout(flushTimer);
  flushTimer = setTimeout(flush, 400);
}

// Сохранить изменённое в IndexedDB (без неё — мир живёт до закрытия страницы)
export function flush() {
  if (!db || !dirty.size) return;
  try {
    const tx = db.transaction('files', 'readwrite');
    const st = tx.objectStore('files');
    for (const p of dirty) {
      const f = files.get(p);
      if (f) st.put({ data: f.data, mtime: f.mtime }, p);
      else st.delete(p);
    }
    dirty.clear();
  } catch { /* хранилище недоступно — работаем в памяти */ }
}

// Загрузить сохранённые файлы (вызывается до запуска сервера)
export async function loadStore() {
  try {
    db = await new Promise((resolve, reject) => {
      const r = indexedDB.open('kubomir-web', 1);
      r.onupgradeneeded = () => r.result.createObjectStore('files');
      r.onsuccess = () => resolve(r.result);
      r.onerror = () => reject(r.error);
    });
    await new Promise((resolve) => {
      const st = db.transaction('files').objectStore('files');
      const req = st.openCursor();
      req.onsuccess = () => {
        const c = req.result;
        if (!c) return resolve();
        files.set(c.key, c.value);
        for (let d = parent(c.key); ; d = parent(d)) { dirs.add(d); if (d === '/') break; }
        c.continue();
      };
      req.onerror = () => resolve();
    });
    return true;
  } catch {
    db = null;
    return false;
  }
}

function toData(data) {
  if (typeof data === 'string') return data;
  return new Uint8Array(data); // копия (Buffer или Uint8Array)
}

function read(p, encoding) {
  const f = files.get(norm(p));
  if (!f) throw err('ENOENT', p);
  if (typeof f.data === 'string') return encoding ? f.data : Buffer.from(f.data, 'utf8');
  return encoding ? new TextDecoder().decode(f.data) : Buffer.from(f.data);
}

function write(p, data) {
  p = norm(p);
  if (!dirs.has(parent(p))) throw err('ENOENT', p);
  files.set(p, { data: toData(data), mtime: Date.now() });
  touch(p);
}

// Дескрипторы открытых на запись файлов (openSync → writeFileSync(fd) → closeSync)
const fds = new Map();
let nextFd = 10;

const fs = {
  existsSync: (p) => files.has(norm(p)) || dirs.has(norm(p)),
  readFileSync: (p, opt) => read(p, typeof opt === 'string' ? opt : opt?.encoding ?? null),
  writeFileSync(p, data) {
    if (typeof p === 'number') { fds.get(p).data = toData(data); return; }
    write(p, data);
  },
  mkdirSync(p) {
    for (let d = norm(p); ; d = parent(d)) { dirs.add(d); if (d === '/') break; }
  },
  readdirSync(p) {
    p = norm(p);
    if (!dirs.has(p)) throw err('ENOENT', p);
    const out = new Set();
    const pre = p === '/' ? '/' : p + '/';
    for (const k of [...files.keys(), ...dirs]) if (k.startsWith(pre) && k !== p) out.add(k.slice(pre.length).split('/')[0]);
    return [...out];
  },
  statSync(p, opt) {
    const f = files.get(norm(p));
    if (!f) {
      if (dirs.has(norm(p))) return { mtimeMs: 0, mtime: new Date(0), size: 0, isDirectory: () => true, isFile: () => false };
      if (opt?.throwIfNoEntry === false) return undefined;
      throw err('ENOENT', p);
    }
    const size = typeof f.data === 'string' ? f.data.length : f.data.byteLength;
    return { mtimeMs: f.mtime, mtime: new Date(f.mtime), size, isDirectory: () => false, isFile: () => true };
  },
  renameSync(a, b) {
    a = norm(a); b = norm(b);
    if (files.has(a)) {
      files.set(b, files.get(a));
      files.delete(a);
      touch(a); touch(b);
      return;
    }
    if (!dirs.has(a)) throw err('ENOENT', a);
    for (const k of [...files.keys()]) if (k.startsWith(a + '/')) { const nk = b + k.slice(a.length); files.set(nk, files.get(k)); files.delete(k); touch(k); touch(nk); }
    for (const d of [...dirs]) if (d === a || d.startsWith(a + '/')) { dirs.delete(d); dirs.add(b + d.slice(a.length)); }
  },
  copyFileSync(a, b) {
    const f = files.get(norm(a));
    if (!f) throw err('ENOENT', a);
    write(b, f.data);
  },
  rmSync(p, opt = {}) {
    p = norm(p);
    if (files.delete(p)) { touch(p); return; }
    if (dirs.has(p) && opt.recursive) {
      for (const k of [...files.keys()]) if (k.startsWith(p + '/')) { files.delete(k); touch(k); }
      for (const d of [...dirs]) if (d === p || d.startsWith(p + '/')) dirs.delete(d);
      return;
    }
    if (!opt.force) throw err('ENOENT', p);
  },
  openSync(p) {
    const fd = nextFd++;
    fds.set(fd, { path: norm(p), data: new Uint8Array(0) });
    return fd;
  },
  fsyncSync() {},
  closeSync(fd) {
    const f = fds.get(fd);
    fds.delete(fd);
    if (f) write(f.path, f.data);
  },
  promises: {
    async mkdir(p, o) { fs.mkdirSync(p, o); },
    async rm(p, o) { fs.rmSync(p, o); },
    async open(p) {
      const fd = fs.openSync(p);
      return {
        writeFile: async (data) => fs.writeFileSync(fd, data),
        sync: async () => {},
        close: async () => fs.closeSync(fd),
      };
    },
  },
};

export default fs;
