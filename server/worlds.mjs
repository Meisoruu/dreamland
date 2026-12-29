// Список миров: каждый мир — папка в root (worlds/<id>) с level.json, регионами и world.json (название, даты).
// Работает и в приложении (node:fs), и в браузере (то же API — web/shim/fs.js поверх IndexedDB).
//
// Миры прежних версий: папки single и server (и старый формат single.json / server.json) попадают в список
// сами — как «Мой мир» и «Мир сервера». Удалённый мир не стирается, а уходит в root/.trash (можно вернуть руками).

import fs from 'node:fs';
import path from 'node:path';

const META = 'world.json';
const LEVEL_FORMAT = 2;
export const NAME_MAX = 32;
const LEGACY = { single: 'Мой мир', server: 'Мир сервера' };
const ID_RE = /^[a-z0-9_-]{1,40}$/i;

export const validId = (id) => typeof id === 'string' && ID_RE.test(id) && id !== '.trash';

// Название: обрезать пробелы и управляющие символы, не длиннее NAME_MAX
export function cleanName(name) {
  const s = String(name ?? '').replace(/[\u0000-\u001f\u007f]/g, '').replace(/\s+/g, ' ').trim().slice(0, NAME_MAX);
  return s;
}

// Зерно мира из текста: число — как есть, слово — по хешу (как в других песочницах); пусто — случайное
export function seedFrom(text) {
  const t = String(text ?? '').trim();
  if (!t) return Math.floor(Math.random() * 2 ** 31);
  if (/^-?\d{1,15}$/.test(t)) return Math.abs(Number(t)) % 2 ** 31;
  let h = 2166136261;
  for (const ch of t) h = Math.imul(h ^ ch.codePointAt(0), 16777619);
  return (h >>> 0) % 2 ** 31;
}

const readJson = (file) => {
  try { return JSON.parse(fs.readFileSync(file, 'utf8')); } catch { return null; }
};
const mtime = (file) => fs.statSync(file, { throwIfNoEntry: false })?.mtimeMs ?? 0;

function folderSize(dir) {
  let n = 0;
  for (const f of fs.readdirSync(dir)) {
    const st = fs.statSync(path.join(dir, f), { throwIfNoEntry: false });
    if (st?.isFile()) n += st.size;
  }
  return n;
}

// Сведения об одном мире (или null, если это не мир)
export function worldInfo(root, id) {
  if (!validId(id)) return null;
  const dir = path.join(root, id);
  const level = readJson(path.join(dir, 'level.json'));
  const legacy = LEGACY[id] && fs.existsSync(path.join(root, `${id}.json`));
  if (!level && !legacy && !fs.existsSync(path.join(dir, META))) return null;
  const meta = readJson(path.join(dir, META)) ?? {};
  const lastFile = mtime(path.join(dir, 'level.json')) || mtime(path.join(root, `${id}.json`));
  return {
    id,
    name: cleanName(meta.name) || LEGACY[id] || id,
    mode: level?.mode === 'creative' ? 'creative' : level?.mode === 'survival' ? 'survival' : (meta.mode ?? null),
    seed: Number.isInteger(level?.seed) ? level.seed : null,
    day: Number.isInteger(level?.day) ? level.day : 0,
    created: meta.created ?? lastFile,
    lastPlayed: meta.lastPlayed ?? lastFile,
    size: fs.existsSync(dir) ? folderSize(dir) : 0,
  };
}

// Все миры — сначала недавние
export function listWorlds(root) {
  if (!fs.existsSync(root)) return [];
  const ids = new Set();
  for (const f of fs.readdirSync(root)) {
    if (f.startsWith('.')) continue;
    if (f.endsWith('.json') && LEGACY[f.slice(0, -5)]) ids.add(f.slice(0, -5)); // single.json — старый формат
    else if (validId(f) && fs.statSync(path.join(root, f), { throwIfNoEntry: false })?.isDirectory()) ids.add(f);
  }
  return [...ids].map((id) => worldInfo(root, id)).filter(Boolean).sort((a, b) => b.lastPlayed - a.lastPlayed);
}

// Новый мир: название, режим (survival | creative), зерно (текст или пусто). Возвращает сведения о нём
export function createWorld(root, { name, mode = 'survival', difficulty='normal', seed = '' } = {}) {
  const title = cleanName(name) || 'Новый мир';
  let id;
  do id = `w${Date.now().toString(36)}${Math.floor(Math.random() * 1296).toString(36)}`; while (fs.existsSync(path.join(root, id)));
  const dir = path.join(root, id);
  fs.mkdirSync(dir, { recursive: true });
  const now = Date.now();
  const m = mode === 'creative' ? 'creative' : 'survival';
  fs.writeFileSync(path.join(dir, 'level.json'), JSON.stringify({ format: LEVEL_FORMAT, seed: seedFrom(seed), time: 30, difficulty, mode: m, caves:3, trees:2, flora:true, land:2, players: {} }));
  fs.writeFileSync(path.join(dir, META), JSON.stringify({ name: title, mode: m, created: now, lastPlayed: now }));
  return worldInfo(root, id);
}

function writeMeta(root, id, patch) {
  const info = worldInfo(root, id);
  if (!info) throw new Error('Такого мира нет.');
  const dir = path.join(root, id);
  fs.mkdirSync(dir, { recursive: true });
  const meta = { ...(readJson(path.join(dir, META)) ?? {}), name: info.name, created: info.created, lastPlayed: info.lastPlayed, ...patch };
  fs.writeFileSync(path.join(dir, META), JSON.stringify(meta));
  return worldInfo(root, id);
}

export function renameWorld(root, id, name) {
  const title = cleanName(name);
  if (!title) throw new Error('Название не может быть пустым.');
  return writeMeta(root, id, { name: title });
}

// Отметить, что в мир зашли (для порядка в списке)
export const touchWorld = (root, id) => writeMeta(root, id, { lastPlayed: Date.now() });

// Удалить: папка мира (и старый файл) — в root/.trash/<id>-<время>; trash = false — стереть насовсем (браузер)
export function deleteWorld(root, id, { trash = true } = {}) {
  if (!worldInfo(root, id)) throw new Error('Такого мира нет.');
  const stamp = new Date().toISOString().replace(/[:.]/g, '-');
  for (const src of [path.join(root, id), path.join(root, `${id}.json`)]) {
    if (!fs.existsSync(src)) continue;
    if (!trash) { fs.rmSync(src, { recursive: true, force: true }); continue; }
    const bin = path.join(root, '.trash');
    fs.mkdirSync(bin, { recursive: true });
    fs.renameSync(src, path.join(bin, `${path.basename(src)}-${stamp}`));
  }
  return true;
}

// Временный мир для проверки FPS: всегда один и тот же и в списке не виден (папка с точки). Возвращает его корень и id
const BENCH_DIR = '.bench';
const BENCH_SEED = '20';
export function createBenchWorld(root) {
  clearBenchWorld(root);
  const bench = path.join(root, BENCH_DIR);
  return { root: bench, id: createWorld(bench, { name: 'Проверка FPS', mode: 'creative', difficulty: 'peaceful', seed: BENCH_SEED }).id };
}
export const clearBenchWorld = (root) => fs.rmSync(path.join(root, BENCH_DIR), { recursive: true, force: true, maxRetries: 4 });

// Папки мира для сервера
export function worldPaths(root, id) {
  if (!validId(id)) throw new Error('Неверный мир.');
  return { worldDir: path.join(root, id), legacyFile: LEGACY[id] ? path.join(root, `${id}.json`) : null };
}
