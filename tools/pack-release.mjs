// Релиз для друзей: после npm run dist кладёт в release/ exe, «Как запустить.txt» и zip с ними.
// Файлы прошлых версий в release/ не трогает (у zip в имени версия). Zip — встроенным Compress-Archive Windows.
// Запуск: node tools/pack-release.mjs

import fs from 'node:fs';
import path from 'node:path';
import { execFileSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const { version } = JSON.parse(fs.readFileSync(path.join(ROOT, 'package.json'), 'utf8'));
const exeName = `dreamland-${version}-portable.exe`;
const exe = path.join(ROOT, 'dist', exeName);
const txt = path.join(ROOT, 'docs', 'Как запустить.txt');
const out = path.join(ROOT, 'release');
if (!fs.existsSync(exe)) throw new Error(`Нет ${exe} — сначала npm run dist`);

fs.mkdirSync(out, { recursive: true });
const exeOut = path.join(out, exeName), txtOut = path.join(out, 'Как запустить.txt'), zip = path.join(out, `dreamland-${version}.zip`);
fs.copyFileSync(exe, exeOut);
fs.copyFileSync(txt, txtOut);
fs.rmSync(zip, { force: true }); // zip этой же версии — пересобираем
execFileSync('powershell.exe', ['-NoProfile', '-NonInteractive', '-Command',
  `Compress-Archive -LiteralPath '${exeOut.replace(/'/g, "''")}','${txtOut.replace(/'/g, "''")}' -DestinationPath '${zip.replace(/'/g, "''")}' -CompressionLevel Optimal`], { stdio: 'inherit' });
const mb = (f) => `${(fs.statSync(f).size / 1048576).toFixed(1)} МБ`;
console.log(`release/${exeName} — ${mb(exeOut)}\nrelease/Как запустить.txt\nrelease/dreamland-${version}.zip — ${mb(zip)}`);
