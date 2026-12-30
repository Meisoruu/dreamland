// Собрать лаунчер для Linux одним файлом AppImage. Запускать в Linux:
//   node tools/launcher-linux.mjs [--app]
// Получится dist/dreamland-launcher-linux.AppImage. --app — только папка dist/launcher-linux/app: её открывает electron.
// Страница, загрузка и мост — те же, что у лаунчера для Windows (reference/launcher); своё — в launcher-linux.
// Нужен mksquashfs. Electron и начало AppImage скачиваются один раз и сверяются по отпечатку.
import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const own = path.join(root, 'launcher-linux'), out = path.join(root, 'dist/launcher-linux'), app = path.join(out, 'app');
const ELECTRON = ['electron.zip', 'https://github.com/electron/electron/releases/download/v33.2.1/electron-v33.2.1-linux-x64.zip', '3b66a507ece29684a105b0f9609db50c88235333ddad696d01eefebefd4b1aab'];
// Начало AppImage, собранное без внешних библиотек: старое просит libfuse2, которой в новых системах нет
const RUNTIME = ['runtime', 'https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-x86_64', '2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d'];

async function fetched([name, url, sum]) {
  const folder = path.join(os.homedir(), '.cache/dreamland-build'), file = path.join(folder, `${sum.slice(0, 12)}-${name}`);
  const good = () => fs.existsSync(file) && createHash('sha256').update(fs.readFileSync(file)).digest('hex') === sum;
  if (good()) return file;
  fs.mkdirSync(folder, { recursive: true });
  const res = await fetch(url);
  if (!res.ok) throw new Error(`${url}: ${res.status}`);
  fs.writeFileSync(file, Buffer.from(await res.arrayBuffer()));
  if (!good()) throw new Error(`${url}: другой отпечаток`);
  return file;
}

// --- Сам лаунчер ---
fs.rmSync(out, { recursive: true, force: true });
fs.mkdirSync(path.join(app, 'shared'), { recursive: true });
const put = (from, to) => fs.cpSync(path.join(root, from), path.join(app, to), { recursive: true });
for (const f of ['lib/download.cjs', 'preload.js', 'config.json', 'ui']) put(`reference/launcher/${f}`, f);
for (const f of ['main.js', 'package.json', 'lib', 'ui']) put(`launcher-linux/${f}`, f);
for (const f of ['skin.js', 'skin-file.js', 'noise.js']) put(`reference/game/js/${f}`, `shared/${f}`);
fs.writeFileSync(path.join(app, 'shared/package.json'), '{ "type": "module" }\n');
put('crates/app/icon.png', 'icon.png');
if (process.argv.includes('--app')) process.exit();

// --- Папка программы: Electron, наш лаунчер и запуск ---
const dir = path.join(out, 'AppDir'), at = (...p) => path.join(dir, ...p);
fs.mkdirSync(dir);
execFileSync('unzip', ['-q', await fetched(ELECTRON), '-d', dir]);
fs.renameSync(at('electron'), at('dreamland-launcher'));
fs.rmSync(at('resources/default_app.asar'));
for (const f of fs.readdirSync(at('locales'))) if (!['en-US.pak', 'ru.pak'].includes(f)) fs.rmSync(at('locales', f));
fs.cpSync(app, at('resources/app'), { recursive: true });
fs.copyFileSync(path.join(own, 'AppRun'), at('AppRun'));
fs.copyFileSync(path.join(own, 'dreamland-launcher.desktop'), at('dreamland-launcher.desktop'));
fs.copyFileSync(path.join(root, 'crates/app/icon.png'), at('dreamland-launcher.png'));
fs.symlinkSync('dreamland-launcher.png', at('.DirIcon'));
execFileSync('chmod', ['-R', 'u=rwX,go=rX', dir]);
for (const f of ['AppRun', 'dreamland-launcher', 'chrome_crashpad_handler', 'chrome-sandbox']) fs.chmodSync(at(f), 0o755);

// --- Один файл: начало AppImage и сжатая папка следом ---
const packed = path.join(out, 'app.squashfs'), image = path.join(root, 'dist/dreamland-launcher-linux.AppImage');
execFileSync('mksquashfs', [dir, packed, '-root-owned', '-noappend', '-no-progress', '-quiet', '-comp', 'zstd', '-Xcompression-level', '19', '-mkfs-time', '0'], { stdio: 'inherit' });
fs.writeFileSync(image, Buffer.concat([fs.readFileSync(await fetched(RUNTIME)), fs.readFileSync(packed)]));
fs.chmodSync(image, 0o755);
console.log(`${path.relative(root, image)}: ${(fs.statSync(image).size / 2 ** 20).toFixed(1)} МБ`);
