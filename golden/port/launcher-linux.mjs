// Лаунчер для Linux: правила списка и среды, потом настоящее окно запускает игру. Запускать в Linux, можно под xvfb-run:
//   GAME_TOOLS=<папка с playwright-core> node golden/port/launcher-linux.mjs <electron> <dreamland-…-linux-x64> <пустая папка> <снимок.png>
// Перед этим: node tools/launcher-linux.mjs --app
import assert from 'node:assert/strict';
import { createRequire } from 'node:module';
import crypto from 'node:crypto';
import fs from 'node:fs';
import http from 'node:http';
import path from 'node:path';

const [, , electron, game, dirArg, shot] = process.argv, dir = path.resolve(dirArg), app = path.resolve('dist/launcher-linux/app');
const load = createRequire(path.join(app, 'main.js')), { _electron } = createRequire(path.resolve(process.env.GAME_TOOLS, 'package.json'))('playwright-core');
const say = (what, ok) => { console.log(`${ok ? 'да ' : 'НЕТ'} ${what}`); if (!ok) process.exitCode = 1; };
const url = (v, f) => `https://github.com/someone/dreamland/releases/download/v${v}/${f}`;
const asset = (v, end, size = 100, sha = 'a'.repeat(64)) => ({ name: `dreamland-${v}${end}`, state: 'uploaded', size, digest: `sha256:${sha}`, browser_download_url: url(v, `dreamland-${v}${end}`) });
const release = (v, assets) => ({ tag_name: `v${v}`, name: v, draft: false, prerelease: false, body: '- New logs\n\n<!-- ru -->\n---\n\n- Брёвна ложатся на бок\n', assets });

// --- Правила ---
const { parseReleases, usesSharedWorlds } = load('./lib/releases.cjs'), { ownEnv } = load('./lib/env.cjs');
const list = parseReleases([release('2.1.0', [asset('2.1.0', '-portable.exe'), asset('2.1.0', '-licenses.txt')]), release('2.2.0', ['-portable.exe', '-licenses.txt', '-linux-x64'].map((e) => asset('2.2.0', e))),
  { ...release('9.0.0', [asset('9.0.0', '-linux-x64')]), tag_name: 'launcher-linux-9.0.0' }, release('2.3.0', [{ ...asset('2.3.0', '-linux-x64'), browser_download_url: 'https://example.com/dreamland-2.3.0-linux-x64' }])]);
assert.deepEqual(list.map((v) => [v.version, v.file]), [['2.2.0', 'dreamland-2.2.0-linux-x64']]);
assert.ok(usesSharedWorlds('2.2.0', null) && usesSharedWorlds('2.3.0', '2.2.0') && !usesSharedWorlds('2.2.0', '2.3.0'));
assert.deepEqual(ownEnv({ APPDIR: '/tmp/.mount_x', APPIMAGE: '/a', PATH: '/tmp/.mount_x/usr/bin:/usr/bin', LD_LIBRARY_PATH: '/tmp/.mount_x/usr/lib:', HOME: '/home/a', DREAMLAND_API: 'x', ELECTRON_RUN: '1' }), { PATH: '/usr/bin', HOME: '/home/a' });
const words = await import(path.join(app, 'ui/i18n.js')); // тексты: ключи те же, что ждёт страница, и ни слова о Windows
assert.deepEqual(Object.keys(words.TEXT.en), Object.keys(words.TEXT.ru));
assert.ok(!/windows|антивирус|antivirus|\.exe/i.test(JSON.stringify(words.TEXT)));
say('список версий, миры, среда и тексты', true);

// --- Окно ---
const version = /^version = "([^"]+)"/m.exec(fs.readFileSync('Cargo.toml', 'utf8'))[1], file = `dreamland-${version}-linux-x64`;
const home = path.join(dir, 'launcher'), worlds = path.join(dir, 'worlds-data'), place = path.join(home, 'versions', version), bytes = fs.readFileSync(game);
fs.mkdirSync(place, { recursive: true });
fs.writeFileSync(path.join(place, file), bytes, { mode: 0o644 }); // скачанное — без права на запуск
const json = JSON.stringify([release(version, [asset(version, '-linux-x64', bytes.length, crypto.createHash('sha256').update(bytes).digest('hex'))]), release('2.1.0', [asset('2.1.0', '-portable.exe')])]);
const api = http.createServer((_, r) => r.end(json)).listen(0, '127.0.0.1');
await new Promise((ok) => api.once('listening', ok));
fs.writeFileSync(path.join(home, 'settings.json'), JSON.stringify({ lang: 'ru', nick: 'Лаунчерный', selected: 'latest', keepOpen: false }));
const env = { ...process.env, DREAMLAND_LAUNCHER_DIR: home, KUBOMIR_DATA_DIR: worlds, KUBOMIR_BIND: '127.0.0.1', DREAMLAND_API: `http://127.0.0.1:${api.address().port}/` };
const window = await _electron.launch({ executablePath: path.resolve(electron), args: [app], env });
const visible = () => window.evaluate(({ BrowserWindow }) => BrowserWindow.getAllWindows()[0].isVisible());
const until = async (what, ok, limit = 30_000) => { const from = Date.now(); while (Date.now() - from < limit) { if (await ok()) return say(`${what} (${((Date.now() - from) / 1000).toFixed(1)} с)`, true); await new Promise((r) => setTimeout(r, 200)); } say(what, false); };
const running = () => fs.readdirSync('/proc').find((p) => /^\d+$/.test(p) && (() => { try { return fs.readlinkSync(`/proc/${p}/exe`) === path.join(place, file); } catch { return false; } })());
try {
  const page = await window.firstWindow();
  await page.waitForFunction(() => document.querySelectorAll('#version option').length > 1 && !document.getElementById('go').disabled);
  await page.waitForTimeout(500);
  await page.screenshot({ path: shot });
  const state = await page.evaluate(() => globalThis.launcher.state());
  say(`видна только версия ${version}, она скачана`, state.versions.length === 1 && state.versions[0].version === version && state.versions[0].installed);
  await page.click('#go'); // «Играть»
  await until('окно лаунчера спряталось', async () => !(await visible()));
  await new Promise((r) => setTimeout(r, 6000));
  const pid = running();
  say('игра работает', !!pid);
  if (process.env.SCREEN_SHOT) (await import('node:child_process')).execFileSync('import', ['-window', 'root', process.env.SCREEN_SHOT]);
  if (pid) process.kill(+pid, 'SIGTERM'); // так её закрывает система
  await until('игра закрылась', async () => !running());
  await until('лаунчер вернулся', visible);
  const log = fs.readFileSync(path.join(worlds, 'logs', 'kubomir.log'), 'utf8');
  say('в журнале нет ошибок', !/ошибк|сбой|error/i.test(log.replace(/без ошибок/g, '')));
  say(`общая папка миров — у ${version}`, JSON.parse(fs.readFileSync(path.join(home, 'settings.json'), 'utf8')).newestPlayed === version);
  console.log(log);
} finally {
  await window.close();
  api.close();
}
