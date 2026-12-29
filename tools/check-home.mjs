import { _electron as electron } from 'playwright';
import fs from 'node:fs';
import path from 'node:path';
import { writeWorldFiles } from '../server/world-store.mjs';
import { BLOCKS } from '../game/js/blocks.js';
import { variant as V } from '../game/js/home-models.js';
import assert from 'node:assert/strict';
import os from 'node:os';
const profile = fs.mkdtempSync(path.join(os.tmpdir(), 'kubomir-check-')),
  w = path.join(profile, 'worlds', 'single');
const cells = new Map();
function put(x, y, z, n) {
  cells.set([x, y, z].join(','), [x, y + 45, z, typeof n === 'string' ? n : BLOCKS[n].name]);
}
for (let x = -6; x <= 6; x++)
  for (let z = -6; z <= 6; z++) {
    put(x, -1, z, Math.abs(x) > 4 || Math.abs(z) > 4 ? 'grass' : 'planks');
    for (let y = 0; y <= 6; y++) put(x, y, z, 'air');
    if (Math.abs(x) <= 4 && Math.abs(z) <= 4) {
      put(x, 4, z, x % 3 === 0 ? 'log' : 'planks');
      if (Math.abs(x) === 4 || z === -4)
        for (let y = 0; y < 4; y++)
          put(x, y, z, (Math.abs(x) === 4 ? z : x) % 3 === 0 ? 'log' : y === 1 || y === 2 ? 'glass' : 'planks');
    }
  }
put(0, 0, -4, 'door');
put(0, 1, -4, V('door', 0, 1));
put(-2, 0, -2, 'bed');
put(-2, 0, -3, V('bed', 0, 1));
put(0, 0, -1, 'chest');
put(2, 0, -3, 'workbench');
put(3, 0, -3, 'furnace');
for (const x of [-3, 3]) {
  put(x, 2, -3, V('torch', 0, 1));
  put(x, 1, 1, V('torch', x > 0 ? 1 : 3, 1));
}
for (let i = 0; i < 4; i++) put(3, i, 3 - i, 'wood_stairs');
put(-3, 0, 0, V('wood_slab', 0, 1));
for (let i = -4; i <= 4; i++) put(i, 0, 4, i === 0 ? 'gate' : V('fence', 0, 10));
const ids = [
  'torch',
  'chest',
  'door',
  'gate',
  'fence',
  'bed',
  'wood_stairs',
  'stone_slab',
  'shears',
  'stone_stairs',
  'wood_slab',
  'stick',
  'wool',
  'stone',
  'coal',
  'planks',
  'log',
  'bottle_clean',
];
writeWorldFiles(w, {
  seed: 1234,
  time: 245,
  mods: [...cells.values()],
  players: { Test: { x: 0.5, y: 45, z: 2.35, inv: { s: ids.map((n, i) => [n, i === 8 ? 1 : 8]) } } },
});
const file = path.join(w, 'level.json'),
  data = JSON.parse(fs.readFileSync(file));
data.home = { boxes: { '0,45,-1': ids.slice(0, 9).map((n) => ({ id: n, n: 1 })) } };
fs.writeFileSync(file, JSON.stringify(data));
const app = await electron.launch({
  args: ['.'],
  env: { ...process.env, KUBOMIR_DATA_DIR: profile, KUBOMIR_NO_UPNP: '1', KUBOMIR_BIND: '127.0.0.1' },
  timeout: 120000,
});
const out = 'docs/screenshots/1.10.0/';
fs.mkdirSync(out, { recursive: true });
const page = await app.firstWindow({ timeout: 120000 });
page.setDefaultTimeout(35000);
const errors = [];
page.on('pageerror', (e) => {
  errors.push(e.message);
  console.error(e.message);
});
page.on('console', (m) => {
  if (m.type() === 'error') console.log(m.text().slice(0, 250));
});
const mobile = process.argv.includes('--touch');
const shot = async (name) => {
  await page.waitForTimeout(550);
  if (mobile && !['wide', 'phone', 'room', 'workbench'].includes(name)) return;
  if (mobile) name += '-touch';
  await page.screenshot({ path: out + name + '.png' });
};
try {
  await page.waitForFunction(() => globalThis.document.body.classList.contains('in-app'));
  const session = await page.context().newCDPSession(page);
  if (mobile) {
    await session.send('Emulation.setTouchEmulationEnabled', { enabled: true, maxTouchPoints: 5 });
    await page.setViewportSize({ width: 844, height: 390 });
    await page.reload();
    await page.waitForFunction(() => globalThis.document.body.classList.contains('in-app'));
  }
  await page.locator('#nick').fill('Test');
  await page.locator('[data-action=single]').click();
  await page.locator('#world-play').click();
  await page.locator('#hud').waitFor({ timeout: 90000 });
  await page.keyboard.press('F3');
  await page.waitForFunction(() => globalThis.window.kubomir?.game);
  await page.evaluate(() => {
    const g = globalThis.window.kubomir.game;
    g.player.pitch = -0.28;
    g.player.yaw = 0.04;
    globalThis.document.querySelector('#debug').style.display = 'none';
  });
  await page.waitForTimeout(3300);
  await shot('room');
  if (mobile) assert.ok(await page.evaluate(() => globalThis.window.kubomir.game.isTouch));
  console.log(
    await page.evaluate(() => [
      globalThis.window.kubomir.game.player.pos,
      globalThis.document.querySelector('#debug').textContent,
      globalThis.window.kubomir.game.target,
    ]),
  );
  const use = (x, y, z) =>
    page.evaluate(([x, y, z]) => globalThis.window.kubomir.game.net.send({ type: 'home', x, y, z }), [x, y, z]);
  await use(0, 45, -4);
  await page.waitForTimeout(400);
  await page.evaluate(() => globalThis.window.kubomir.game.input.actions.push('place'));
  await page.locator('.chest-page').waitFor();
  await shot('chest');
  const css = await page.addStyleTag({ content: '.inv-screen.with-chest {opacity:0}' });
  await shot('lid');
  await css.evaluate((el) => el.remove());
  const edges = async () => {
    const sizes = await page
      .locator('.inv-body')
      .evaluate((el) => [el.scrollWidth, el.clientWidth, el.scrollHeight, el.clientHeight]);
    console.log('size', sizes);
    assert.equal(sizes[0], sizes[1]);
    assert.equal(sizes[2], sizes[3]);
  };
  await edges();
  await page
    .locator('.chest-grid .islot')
    .first()
    .click({ modifiers: ['Shift'] });
  await page.waitForFunction(() => !globalThis.window.kubomir.game.invUI.chest.slots[0]);
  console.log('shift ok');
  await page.setViewportSize({ width: 844, height: 390 });
  await page.mouse.move(1, 1);
  await shot('wide');
  await edges();
  await page.setViewportSize({ width: 390, height: 844 });
  await shot('phone');
  await edges();
  const touch = async (loc, ms) => {
    const { x, y, width, height } = await loc.boundingBox();
    await session.send('Input.dispatchTouchEvent', {
      type: 'touchStart',
      touchPoints: [{ x: x + width / 2, y: y + height / 2 }],
    });
    await page.waitForTimeout(ms);
    await session.send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
  };
  await touch(page.locator('.chest-bag .islot').first(), 580);
  await page.waitForFunction(() => globalThis.window.kubomir.game.inv.cursor?.n === 4, null, { timeout: 3000 });
  await touch(page.locator('.chest-grid .islot').first(), 80);
  await page.waitForFunction(() => globalThis.window.kubomir.game.invUI.chest.slots[0]?.n === 4, null, {
    timeout: 3000,
  });
  console.log('touch ok');
  const cells = page.locator('.chest-grid .islot');
  await cells.first().dragTo(cells.nth(15));
  await page.waitForFunction(() => globalThis.window.kubomir.game.invUI.chest.slots[15]?.n === 4, null, {
    timeout: 3000,
  });
  console.log('drag ok');
  await page.setViewportSize({ width: 1280, height: 720 });
  await page.keyboard.press('Escape');
  await page.evaluate(() => {
    const g = globalThis.window.kubomir.game;
    g.net.send({ type: 'chat', text: '/time ночь' });
    g.player.pitch = -0.14;
    g.player.yaw = 0.12;
    g.input.actions.push('slot:1');
  });
  await page.waitForTimeout(1200);
  await shot('night');
  await page.evaluate(() => {
    const g = globalThis.window.kubomir.game;
    g.useCtl.press({ target: { x: 2, y: 45, z: -3, block: g.world.getBlock(2, 45, -3) } });
  });
  if (mobile) await page.setViewportSize({ width: 390, height: 844 });
  await page.locator('.station-recipes').waitFor();
  await shot('workbench');
  if (mobile) await page.setViewportSize({ width: 844, height: 390 });
  await page.keyboard.press('Escape');
  await page.evaluate(() => {
    const g = globalThis.window.kubomir.game;
    g.player.yaw = Math.PI;
    g.player.pitch = -0.34;
  });
  await shot('gate');
  await use(0, 45, 4);
  await shot('gate-open');
  await page.evaluate(() => {
    const g = globalThis.window.kubomir.game;
    g.player.yaw = -1.38;
    g.player.pitch = -0.24;
  });
  await shot('stairs');
  await use(-2, 45, -2);
  await page.waitForTimeout(750);
  await shot('sleep');
  assert.equal(await page.evaluate(() => globalThis.window.kubomir.game.home.sleeping), true);
  console.log(
    await page.evaluate(() => [
      globalThis.window.kubomir.game.home.sleeping,
      globalThis.window.kubomir.game.renderer.info.memory,
    ]),
  );
  await page.waitForTimeout(5000);
  console.log(
    await page.evaluate(() => [
      globalThis.window.kubomir.game.home.sleeping,
      globalThis.window.kubomir.game.time,
      globalThis.window.kubomir.game.renderer.info.memory,
    ]),
  );

  assert.equal(await page.evaluate(() => !!globalThis.window.kubomir.game.home.sleeping), false);
  for (let i = 0; i < 12; i++) {
    await use(0, 45, -4);
    await page.waitForTimeout(410);
  }
  console.log(
    'after',
    await page.evaluate(() => [
      globalThis.window.kubomir.game.renderer.info.memory,
      globalThis.document.querySelector('#debug').textContent,
    ]),
  );

  await page.addScriptTag({ path: path.resolve('node_modules/spectorjs/dist/spector.bundle.js') });
  const frame = await page.evaluate(
    () =>
      new Promise((resolve) => {
        const s = new globalThis.window.SPECTOR.Spector();
        s.onCapture.add((c) =>
          resolve({ commands: c.commands?.length, draws: c.commands?.filter((v) => v.name.startsWith('draw')).length }),
        );
        s.captureContext(globalThis.window.kubomir.game.renderer.getContext(), 0, true);
        setTimeout(() => resolve(null), 10000);
      }),
  );
  console.log('Spector.js', frame);
  assert.deepEqual(errors, []);
} finally {
  await app.close();
  fs.rmSync(profile, { recursive: true, force: true });
}
