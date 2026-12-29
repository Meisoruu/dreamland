// node tools/check-enemies.mjs [web | --packaged] — isolated profile, F9 and combat.
import assert from 'node:assert/strict';
import { _electron, chromium } from 'playwright';
import { writeWorldFiles } from '../server/world-store.mjs';
import fs from 'node:fs';
import path from 'node:path';
import os from 'node:os';
import http from 'node:http';
const web = process.argv.includes('web'),
  profile = fs.mkdtempSync(path.join(os.tmpdir(), 'kb-night-'));
fs.mkdirSync('.tmp', { recursive: true });
const errors = [];
const mods = [];
for (let x = -10; x <= 10; x++) for (let z = -10; z <= 10; z++) mods.push([x, 44, z, 'grass']);
writeWorldFiles(path.join(profile, 'worlds', 'single'), {
  seed: 1234,
  time: 313,
  mods,
  players: { Test: { x: 0.5, y: 45, z: 5.5 } },
});
let app, server, page;
try {
  if (web) {
    server = http
      .createServer((req, res) => {
        const f = path.resolve('dist-web', '.' + (req.url === '/' ? '/index.html' : req.url));
        if (!f.startsWith(path.resolve('dist-web') + path.sep) || !fs.existsSync(f)) {
          res.writeHead(404).end();
          return;
        }
        res.setHeader(
          'Content-Type',
          f.endsWith('.html')
            ? 'text/html'
            : f.endsWith('.css')
              ? 'text/css'
              : f.endsWith('js')
                ? 'text/javascript'
                : 'application/octet-stream',
        );
        fs.createReadStream(f).pipe(res);
      })
      .listen(0, '127.0.0.1');
    app = await chromium.launch({ channel: 'msedge', headless: true, args: ['--enable-unsafe-swiftshader'] });
    page = await app.newPage();
  } else {
    app = await _electron.launch({
      ...(process.argv.includes('--packaged')
        ? { executablePath: path.resolve('dist/win-unpacked/Kubomir.exe'), args: [] }
        : { args: ['.'] }),
      env: { ...process.env, KUBOMIR_DATA_DIR: profile, KUBOMIR_NO_UPNP: '1', KUBOMIR_BIND: '127.0.0.1' },
    });
    page = await app.firstWindow();
  }
  page.on('pageerror', (e) => errors.push(e.message));
  page.on('console', (m) => {
    if (m.type() === 'error') console.log(m.text().slice(0, 450));
  });
  page.on('requestfailed', (r) => console.log(r.url(), r.failure()));
  if (web) await page.goto('http://127.0.0.1:' + server.address().port);
  await page.waitForFunction(() => globalThis.document.body.classList.contains('in-app'));
  await page.fill('#nick', 'Test');
  await page.locator('#nick').blur();
  await page.click('[data-action=single]');
  if (web) {
    await page.click('[data-action=worldNew]');
    await page.fill('#world-name', 'Test');
    await page.fill('#world-seed', '1234');
    await page.selectOption('#world-mode', 'creative');
    await page.selectOption('#world-difficulty', 'hard');
    await page.click('#world-create');
  } else await page.click('#world-play');
  await page.locator('#hud').waitFor({ timeout: 90000 });
  await page.keyboard.press('F3');
  await page.waitForFunction(() => globalThis.window.kubomir?.game);
  assert.equal(await page.locator('#pause-difficulty').inputValue(), web ? 'hard' : 'normal');
  await page.keyboard.press('F9');
  console.log(
    await page.evaluate(() => {
      const g = globalThis.window.kubomir.game;
      g.player.pitch = -0.2;
      return [g.host, g.player.pos, g.enemies.setting.value, g.paused];
    }),
  );
  await page.locator('.overlays input').last().click();
  await page.waitForFunction(() => globalThis.window.kubomir.game.enemies.flags.peace.checked);
  for (let i = 0; i < 3; i++) {
    await page.evaluate((i) => {
      globalThis.window.kubomir.game.player.yaw = [0.53, 0, -0.53][i];
    }, i);
    await page.waitForTimeout(350);
    await page.locator('.enemies button').nth(i).click();
  }
  await page.evaluate(() => {
    globalThis.window.kubomir.game.player.yaw = 0;
    globalThis.window.kubomir.game.player.pitch = -0.14;
  });
  await page.waitForTimeout(500);
  await page.waitForFunction(
    () => new Set([...globalThis.window.kubomir.game.enemies.list.values()].map((m) => m.kind)).size === 3,
  );
  console.log(await page.locator('.enemies-info').innerText());
  await page.evaluate(() => globalThis.document.activeElement.blur());
  await page.keyboard.press('F9');
  await page.evaluate(() => (globalThis.window.kubomir.game.dom.debug.hidden = true));
  await page.waitForTimeout(300);
  await page.screenshot({ path: '.tmp/night-' + web + '.png' });
  await page.waitForFunction(() => globalThis.window.kubomir?.game);
  console.log(
    await page.evaluate(() => {
      const g = globalThis.window.kubomir.game;
      return [g.enemies.batch.count, g.enemies.list.size, g.rate?.stats];
    }),
  );
  if (!web) {
    await page.keyboard.press('F9');
    await page.locator('.overlays input').last().click();
    await page.waitForFunction(() => globalThis.window.kubomir.game.hp < 20);
    console.log('contact', await page.evaluate(() => globalThis.window.kubomir.game.hp));
    await page.keyboard.press('F9');
  }
  await page.evaluate(() => globalThis.window.kubomir.game.pause());
  await page.selectOption('#pause-difficulty', 'peaceful');
  await page.evaluate(() => globalThis.window.kubomir.game.resume());
  await page.waitForFunction(() => globalThis.window.kubomir.game.enemies.list.size === 0);
  assert.deepEqual(errors, []);
  console.log('peaceful OK');
} finally {
  await app?.close();
  server?.close();
}
