// Настоящий лаунчер запускает новую игру: своя папка лаунчера, своя папка миров, список версий — с этого же компьютера.
//   GAME_TOOLS=<папка игры> node golden/port/launcher.mjs <reference> <dreamland…portable.exe> <пустая папка> <снимок.png>
// Окно лаунчера и окно игры на несколько секунд появляются на экране.
import { execFileSync } from 'node:child_process';
import { createRequire } from 'node:module';
import crypto from 'node:crypto';
import fs from 'node:fs';
import http from 'node:http';
import path from 'node:path';

const [, , old, exe, dirArg, shot] = process.argv, dir = path.resolve(dirArg);
const tools = createRequire(path.resolve(process.env.GAME_TOOLS, 'package.json')), { _electron } = tools('playwright');
const home = path.join(dir, 'launcher'), worlds = path.join(dir, 'worlds-data'), version = /^version = "([^"]+)"/m.exec(fs.readFileSync(new URL('../../Cargo.toml', import.meta.url), 'utf8'))[1], file = `dreamland-${version}-portable.exe`;
const place = path.join(home, 'versions', version);
fs.mkdirSync(place, { recursive: true });
fs.mkdirSync(worlds, { recursive: true });
fs.copyFileSync(exe, path.join(place, file));
const bytes = fs.readFileSync(exe), url = (v, f) => `https://github.com/someone/dreamland/releases/download/v${v}/${f}`;
const release = (v, size, sha) => ({ tag_name: `v${v}`, name: v, draft: false, prerelease: false, body: '- Rust\n\n<!-- ru -->\n---\n\n- Перенос на Rust\n',
  assets: [{ name: `dreamland-${v}-portable.exe`, state: 'uploaded', size, digest: `sha256:${sha}`, browser_download_url: url(v, `dreamland-${v}-portable.exe`) }] });
const list = JSON.stringify([release(version, bytes.length, crypto.createHash('sha256').update(bytes).digest('hex')), release('1.23.1', 100, 'a'.repeat(64))]);
const api = http.createServer((_, r) => r.end(list)).listen(0, '127.0.0.1');
await new Promise((ok) => api.once('listening', ok));
fs.writeFileSync(path.join(home, 'settings.json'), JSON.stringify({ lang: 'ru', nick: 'Лаунчерный', selected: 'latest', keepOpen: false, newestPlayed: '1.23.1' }));
if (fs.existsSync(path.join(dir, 'skin.png'))) fs.copyFileSync(path.join(dir, 'skin.png'), path.join(home, 'skin.png'));

const env = { ...process.env, DREAMLAND_LAUNCHER_DIR: home, KUBOMIR_DATA_DIR: worlds, KUBOMIR_BIND: '127.0.0.1', DREAMLAND_API: `http://127.0.0.1:${api.address().port}/` };
const app = await _electron.launch({ executablePath: tools('electron'), args: [path.join(path.resolve(old), 'launcher')], env });
const say = (what, ok) => { console.log(`${ok ? 'да ' : 'НЕТ'} ${what}`); if (!ok) process.exitCode = 1; };
const visible = () => app.evaluate(({ BrowserWindow }) => BrowserWindow.getAllWindows()[0].isVisible());
const until = async (what, ok, limit = 30_000) => { const from = Date.now(); while (Date.now() - from < limit) { if (await ok()) return say(`${what} (${((Date.now() - from) / 1000).toFixed(1)} с)`, true); await new Promise((r) => setTimeout(r, 200)); } say(what, false); };
const running = () => execFileSync('tasklist', ['/FI', `IMAGENAME eq ${file}`, '/FO', 'CSV', '/NH'], { encoding: 'utf8' }).match(/portable\.exe","(\d+)"/)?.[1];
try {
  const page = await app.firstWindow();
  await page.locator('#version').waitFor();
  await page.waitForFunction(() => document.querySelectorAll('#version option').length > 1 && !document.getElementById('go').disabled);
  await page.waitForTimeout(500);
  await page.screenshot({ path: shot });
  const state = await page.evaluate(() => window.launcher.state());
  say(`лаунчер видит версию ${version} как скачанную`, state.versions.some((v) => v.version === version && v.installed));
  const from = Date.now();
  await page.click('#go'); // «Играть»
  await until('окно лаунчера спряталось', async () => !(await visible()));
  console.log(`   от нажатия «Играть» — ${((Date.now() - from) / 1000).toFixed(1)} с`);
  await new Promise((r) => setTimeout(r, 4000));
  const pid = running();
  say('игра работает', !!pid);
  execFileSync('taskkill', ['/PID', pid]); // просьба закрыться, как крестик окна
  await until('игра закрылась', async () => !running());
  await until('лаунчер вернулся', visible);
  const log = fs.readFileSync(path.join(worlds, 'logs', 'kubomir.log'), 'utf8');
  say('в журнале нет ошибок', !/ошибк|сбой|error/i.test(log.replace(/без ошибок/g, '')));
  say(`общая папка миров перешла к ${version}`, JSON.parse(fs.readFileSync(path.join(home, 'settings.json'), 'utf8')).newestPlayed === version);
  console.log(log);
} finally {
  await app.close();
  api.close();
}
