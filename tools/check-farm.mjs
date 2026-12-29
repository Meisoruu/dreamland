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
import { IDs } from '../game/js/farm-data.js';
const old = process.argv.includes('--baseline'),
  scale = Number(process.argv.find((a) => a.startsWith('--plants='))?.split('=')[1]) || 0;
const herd = process.argv.includes('--stock');
const flat = old || process.argv.includes('--flat'),
  animals = scale === 2000 ? 100 : scale ? 50 : 7;
const cells = new Map();
function put(x, y, z, n) {
  cells.set([x, y, z].join(','), [x, y + 45, z, typeof n === 'string' ? n : BLOCKS[n].name]);
}

const pad = scale ? 25 : 10;
for (let x = -pad; x <= pad; x++)
  for (let z = -pad; z <= pad; z++) {
    put(x, -1, z, 'grass');
    for (let y = 0; y < 5; y++) put(x, y, z, 'air');
  }
const rows = [];
if (!flat) {
  let count = 0;
  for (let z = scale ? -25 : -7; z <= (scale ? 24 : 1); z++)
    for (let x = scale ? -20 : -6; x <= (scale ? 19 : -1); x++) {
      if (scale && count >= scale) break;
      const name = ['wheat', 'carrot', 'potato', 'tomato'][(x + 64) % 4],
        st = IDs['crop_' + name];
      put(x, -1, z, IDs.soil[1]);
      put(x, 0, z, st[Math.max(0, st.length - 1 - (z < -3 ? (-3 - z) % st.length : 0))]);
      rows.push([[x, 44, z].join(','), [0, 0, 200]]);
      count++;
    }
  if (!scale) {
    for (let z = -7; z < 2; z++) {
      put(-7, -1, z, 'water');
      put(-8, 0, z, z % 2 ? 'sunflower' : 'poppy');
    }
    for (let x = -8; x <= 8; x++) put(x, 0, -8, V('fence', 0, 10));
    for (let z = -7; z <= 2; z++) for (const x of [1, 8]) put(x, 0, z, V('fence', 0, 5));
    for (let x = 1; x <= 8; x++) put(x, 0, 2, x === 4 ? 'gate' : V('fence', 0, 10));
    put(-3, 0, -2, 'scarecrow');
    put(-3, 1, -2, IDs.scarecrow[1]);
    put(2, 0, 1, IDs.trough[3]);
    put(-3, 0, 3, 'hay');
    put(-4, 0, 3, 'hay');
    put(-4, 1, 3, 'hay');
    put(2, 0, 4, 'barrel');
    put(3, 0, 4, 'furnace');
    put(4, 0, 4, 'workbench');
    put(5, 0, 4, IDs.composter[3]);
    put(4, 1, 4, IDs.pot[2]);
    for (const x of [0, 6, -6]) {
      put(x, 0, -7, 'log');
      put(x, 1, -7, 'torch');
    }
  }
}
const ids = flat
  ? ['planks']
  : [
      'stone_hoe',
      'seeds',
      'wheat',
      'bucket',
      'tomato',
      'bread',
      'egg',
      'water_bucket',
      'carrot',
      'potato',
      'coal',
      'planks',
      'stick',
      'beef',
      'apple',
      'milk',
    ];
writeWorldFiles(w, {
  seed: 1234,
  time: 145,
  mods: [...cells.values()],
  players: { Test: { x: herd ? 4.6 : 0.5, y: 45, z: herd ? 1.45 : 4.6, inv: { s: ids.map((id) => [id, 8]) } } },
});
const file = path.join(w, 'level.json'),
  data = JSON.parse(fs.readFileSync(file));
if (!flat) {
  data.home = {
    boxes: {
      '3,45,4': [{ id: 'potato', n: 4 }, { id: 'coal', n: 5 }, null],
      '2,45,4': [
        { id: 'wheat', n: 31 },
        { id: 'carrot', n: 4 },
      ],
    },
  };
  data.farm = { plots: rows, weather: 1, auto: false, troughs: ['2,45,1'] };
}
data.sheep = {
  s: Array.from({ length: animals }, (_, i) => [
    i + 1,
    scale ? (i % 12) - 5 : 2.5 + (i % 4) * 1.5,
    45,
    scale ? -2 - Math.floor(i / 12) : 0.5 - Math.floor(i / 4) * 2.5,
    Math.PI - 0.45,
    8,
    1,
    0,
    0,
    0,
    flat ? 0 : i % 3,
    1 + i,
    i === 3 || i === 4 || i === 5 ? 890 : 0,
  ]),
};
if (herd)
  data.sheep.s = [
    [1, 3, 45, -2.6, Math.PI, 8, 1, 0, 0, 0, 1, 2],
    [2, 5, 45, -2.6, Math.PI, 8, 1, 0, 0, 0, 1, 1, 840, [1, 4]],
    [3, 5.5, 45, -1, Math.PI, 8, 1, 0, 0, 0, 2, 3],
    [4, 6.4, 45, -3.4, Math.PI, 8, 1, 0, 0, 0, 1, 1],
    [5, 4.9, 45, -0.6, Math.PI, 8, 1, 0, 0, 0, 2, 1, 850, [3]],
  ];
fs.writeFileSync(file, JSON.stringify(data));
const app = await electron.launch({
  args: [old ? path.resolve('.tmp/v110') : '.'],
  env: { ...process.env, KUBOMIR_DATA_DIR: profile, KUBOMIR_NO_UPNP: '1', KUBOMIR_BIND: '127.0.0.1' },
  timeout: 120000,
});
const out = 'docs/screenshots/1.11.0/';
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

  const aim = async (y, p) =>
    page.evaluate(
      ([y, p]) => {
        const g = globalThis.window.kubomir.game;
        g.player.yaw = y;
        g.player.pitch = p;
      },
      [y, p],
    );
  const metrics = async (name) => {
    await page.waitForTimeout(1700);
    console.log(
      name,
      await page.evaluate(() => {
        const g = globalThis.window.kubomir.game;
        return [
          globalThis.document.querySelector('#debug').textContent,
          g.renderer.info.memory,
          globalThis.performance.memory?.usedJSHeapSize,
          g.sheepView.stats,
        ];
      }),
    );
  };
  const send = (m) => page.evaluate((m) => globalThis.window.kubomir.game.net.send(m), m);
  if (herd) {
    await aim(0, -0.28);
    await shot('pasture');
  } else if (!flat && !scale) await aim(0.51, -0.29);
  await metrics(old ? '1.10' : scale || '1.11');
  if (!flat && !scale && !herd) {
    await shot('farm');
    await aim(-0.85, -0.27);
    await shot('animals');
    await aim(-1.57, -0.32);
    await shot('barn');
    await aim(-1.43, -0.48);
    await shot('textures');
    const open = async (x) => {
      await send({ type: 'home', x, y: 45, z: 4 });
      await page.locator('.chest-page').waitFor({ timeout: 5000 });
    };
    await open(3);
    await shot('furnace');
    await page.locator('.inv-close').click();
    await page.waitForTimeout(270);
    await open(2);
    await shot('barrel');
    await page.locator('.inv-close').click();
    await page.evaluate(() => {
      const g = globalThis.window.kubomir.game;
      g.useCtl.press({ target: { x: 4, y: 45, z: 4, block: g.world.getBlock(4, 45, 4) } });
    });
    await page.locator('.station-recipes').waitFor({ timeout: 4000 });
    await page.locator('.inv-station select').selectOption({ label: 'Фермерство' });
    for (const [width, height] of [
      [1920, 1080],
      [1366, 768],
      [1280, 720],
      [1024, 600],
      [844, 390],
      [390, 844],
      [360, 800],
    ]) {
      await page.setViewportSize({ width, height });
      await page.waitForTimeout(180);
      const diff = await page
        .locator('.inv-body')
        .evaluate((el) => [el.scrollWidth - el.clientWidth, el.scrollHeight - el.clientHeight]);
      console.log(width, diff);
      if (width === 1280 || width === 360 || width === 844) await shot('craft-' + width);
    }
    await page.locator('.inv-close').click();
    await page.setViewportSize({ width: 1280, height: 720 });
    await aim(0.34, -0.15);
  }
  if (!flat && !herd) {
    await send({ type: 'chat', text: '/weather гроза' });
    await metrics('rain');
    await shot('rain' + scale);
    await send({ type: 'chat', text: '/time ночь' });
    await metrics('night');
    await shot('night' + scale);
  }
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
