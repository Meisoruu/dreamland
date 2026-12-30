// После публикации: готовый лаунчер, как у игроков, берёт версию с GitHub, скачивает её и запускает.
//   GAME_TOOLS=<папка игры> node golden/port/download.mjs <dreamland Launcher.exe> <собранный exe> <пустая папка> <снимок.png>
// Папки лаунчера и миров — свои, временные. Окна лаунчера и игры на несколько секунд появляются на экране.
import { execFileSync } from 'node:child_process';
import { createRequire } from 'node:module';
import crypto from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';

const [, , launcher, exe, dirArg, shot] = process.argv, dir = path.resolve(dirArg), file = path.basename(exe), version = file.split('-')[1];
const { _electron } = createRequire(path.resolve(process.env.GAME_TOOLS, 'package.json'))('playwright');
const home = path.join(dir, 'launcher'), worlds = path.join(dir, 'worlds-data');
fs.mkdirSync(home, { recursive: true });
fs.mkdirSync(worlds, { recursive: true });
fs.writeFileSync(path.join(home, 'settings.json'), JSON.stringify({ lang: 'ru', nick: 'Проверка', selected: 'latest', keepOpen: false, newestPlayed: '1.23.1' }));
const say = (what, ok) => { console.log(`${ok ? 'да ' : 'НЕТ'} ${what}`); if (!ok) process.exitCode = 1; };
const until = async (what, ok, limit) => {
  const from = Date.now();
  while (Date.now() - from < limit) {
    if (await ok()) return say(`${what} (${((Date.now() - from) / 1000).toFixed(1)} с)`, true);
    await new Promise((r) => setTimeout(r, 200));
  }
  say(what, false);
};
const sum = (f) => crypto.createHash('sha256').update(fs.readFileSync(f)).digest('hex');
const running = () => execFileSync('tasklist', ['/FI', `IMAGENAME eq ${file}`, '/FO', 'CSV', '/NH'], { encoding: 'utf8' }).match(/portable\.exe","(\d+)"/)?.[1];

const env = { ...process.env, DREAMLAND_LAUNCHER_DIR: home, KUBOMIR_DATA_DIR: worlds, KUBOMIR_BIND: '127.0.0.1' };
const app = await _electron.launch({ executablePath: path.resolve(launcher), env });
const visible = () => app.evaluate(({ BrowserWindow }) => BrowserWindow.getAllWindows()[0].isVisible());
try {
  const page = await app.firstWindow(), state = () => page.evaluate(() => window.launcher.state());
  await page.waitForFunction(() => document.querySelectorAll('#version option').length > 1 && !document.getElementById('go').disabled);
  const seen = (await state()).versions.find((v) => v.version === version);
  say(`лаунчер ${(await state()).launcher} видит ${version}, новая сверху: ${(await state()).versions[0].version}`, !!seen);
  console.log(seen.notes.ru.map((l) => `   · ${l}`).join('\n'));
  await page.screenshot({ path: shot });
  await page.click('#go'); // «Скачать»
  await until('скачано', async () => (await state()).versions.find((v) => v.version === version).installed, 60_000);
  say('файл тот же, что собран', sum(path.join(home, 'versions', version, file)) === sum(exe));
  await page.waitForFunction(() => !document.getElementById('go').disabled);
  await page.click('#go'); // «Играть»
  await until('игра запустилась, окно лаунчера спряталось', async () => !(await visible()), 30_000);
  await new Promise((r) => setTimeout(r, 3000));
  const pid = running();
  say('игра работает', !!pid);
  if (pid) execFileSync('taskkill', ['/PID', pid]); // просьба закрыться, как крестик окна
  await until('игра закрылась', async () => !running(), 10_000);
  await until('лаунчер вернулся', visible, 10_000);
  const log = fs.readFileSync(path.join(worlds, 'logs', 'kubomir.log'), 'utf8');
  say('в журнале нет ошибок', !/ошибк|сбой|error/i.test(log.replace(/без ошибок/g, '')));
} finally {
  await app.close();
}
