// Хранилище настроек прежней игры, записанное самим Electron: журнал и сжатые таблицы LevelDB.
//   GAME_TOOLS=<папка с playwright и electron> node golden/port/old-store.mjs <папка прежней игры> <пустая папка>
// Складывает файлы и то, что в них должно прочитаться, в golden/old-store.json.gz.
import { createRequire } from 'node:module';
import fs from 'node:fs';
import path from 'node:path';
import zlib from 'node:zlib';
import { fileURLToPath } from 'node:url';
const [, , rootArg, data] = process.argv, root = path.resolve(rootArg), here = path.dirname(fileURLToPath(import.meta.url));
const { _electron } = createRequire(path.resolve(process.env.GAME_TOOLS ?? root, 'package.json'))('playwright');
const electron = createRequire(path.resolve(process.env.GAME_TOOLS ?? root, 'package.json'))('electron');
const NAMES = ['settings', 'recent', 'resume'];
async function open(folder, run, arg) {
  const app = await _electron.launch({
    executablePath: electron, args: [path.join(here, 'quiet.cjs'), '--mute-audio'],
    env: { ...process.env, DREAMLAND_OLD: root, KUBOMIR_DATA_DIR: folder, KUBOMIR_NICK: '', KUBOMIR_BIND: '127.0.0.1' },
  });
  try {
    const page = await app.firstWindow();
    await page.locator('[data-action="single"]').waitFor();
    await page.evaluate(run, arg);
    await page.waitForTimeout(6000); // Chromium пишет хранилище не сразу
    return await page.evaluate((names) => Object.fromEntries(names.map((n) => [n, JSON.parse(localStorage.getItem(`kubomir-pc.${n}.v1`))])), NAMES);
  } finally { await app.close(); }
}
const key = '0123456789abcdef'.repeat(2);
const cases = [];
// Одно и то же несколько раз, русский и английский ник, удаление
const small = path.resolve(data, 'small');
await open(small, (key) => {
  const put = (n, v) => localStorage.setItem(`kubomir-pc.${n}.v1`, JSON.stringify(v));
  put('settings', { nick: 'Player', radius: 5 });
  put('recent', [{ address: '10.0.0.7:25565', at: 1700000000000 }]);
  put('resume', { '10.0.0.7:25565|игрок': key });
  put('settings', { nick: 'Игрок', radius: 9, sensitivity: 1.35, fps: 60, volume: 0.4, minimap: 'rotate', minimapZoom: 2, binds: { jump: ['KeyJ', null] } });
}, key);
let want = await open(small, () => localStorage.removeItem('kubomir-pc.resume.v1'));
cases.push({ name: 'журнал', folder: small, want });
// Много записей: журнал уходит в сжатые таблицы, поверх — новые значения
const big = path.resolve(data, 'big');
await open(big, (key) => {
  const put = (n, v) => localStorage.setItem(`kubomir-pc.${n}.v1`, JSON.stringify(v));
  put('settings', { nick: 'Старый', radius: 4, volume: 0.1 });
  put('resume', { 'пример:1|игрок': key });
  put('recent', []);
}, key);
for (let i = 0; i < 4; i++) await open(big, (i) => { for (let k = 0; k < 3; k++) localStorage.setItem(`f${i}${k}`, String.fromCharCode(97 + i).repeat(700_000)); }, i);
await open(big, () => { for (let i = 0; i < 4; i++) for (let k = 0; k < 3; k++) localStorage.removeItem(`f${i}${k}`); });
want = await open(big, () => localStorage.setItem('kubomir-pc.recent.v1', JSON.stringify([{ address: 'example.test:25565', at: 1700000000001 }])));
cases.push({ name: 'таблицы', folder: big, want });
const out = cases.map(({ name, folder, want }) => {
  const store = path.join(folder, 'Local Storage', 'leveldb');
  const files = fs.readdirSync(store).filter((f) => /\.(log|ldb)$/.test(f)).map((f) => [f, fs.readFileSync(path.join(store, f)).toString('base64')]);
  console.log(name, files.map(([f, b]) => `${f} ${Math.round(b.length * 0.75 / 1024)} КиБ`).join(', '), JSON.stringify(want));
  return { name, files, want };
});
const packed = zlib.gzipSync(JSON.stringify(out), { level: 9 });
fs.writeFileSync(path.join(here, '..', 'old-store.json.gz'), packed);
console.log('old-store.json.gz', Math.round(packed.length / 1024), 'КиБ');
