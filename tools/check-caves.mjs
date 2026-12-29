import { _electron } from 'playwright';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { Generator } from '../game/js/worldgen.js';
import { C, WATER, MOSSY_STONE } from '../game/js/blocks.js';
import { writeWorldFiles } from '../server/world-store.mjs';
const seed = Number(process.argv[2] || 1234);
const profile = fs.mkdtempSync(path.join(os.tmpdir(), 'kb-depths-'));
const dir = path.join(profile, 'worlds', 'single');
writeWorldFiles(dir, { seed });
const file = path.join(dir, 'level.json');
fs.writeFileSync(
  file,
  JSON.stringify({
    ...JSON.parse(fs.readFileSync(file)),
    mode: 'creative',
    difficulty: 'peaceful',
    flora: true,
    caves: 2,
  }),
);
const g = new Generator(seed, true, 2),
  spots = new Map(),
  cache = new Map();
function get(x, y, z) {
  const k = [x >> 4, z >> 4].join();
  if (!cache.has(k)) cache.set(k, g.generateChunk(x >> 4, z >> 4).data);
  return cache.get(k)[y * 256 + (z & 15) * 16 + (x & 15)];
}
for (let r = 0; r < 10 && spots.size < 11; r++)
  for (let i = -r; i <= r; i++)
    for (let j = -r; j <= r; j++) {
      if (Math.max(Math.abs(i), Math.abs(j)) !== r) continue;
      const n = g.caves.node(i, j);
      if (n.height < 19) continue;
      if (n.kind < 0.12 && !spots.has('canyon'))
        spots.set('canyon', [n.x, n.height + 6, n.z, Math.atan2(-Math.cos(n.angle), -Math.sin(n.angle)), -0.97]);
      if (n.kind >= 0.5 && n.kind < 0.68 && !spots.has('shaft')) {
        let best = 0;
        for (let x = n.x - 6; x <= n.x + 6; x++)
          for (let z = n.z - 6; z <= n.z + 6; z++) {
            const h = g.column(x, z).h;
            let y = h;
            while (!get(x, y, z)) y--;
            if (h - y > best) {
              best = h - y;
              spots.set('shaft', [x, h + 3, z, 0, -1.54]);
            }
          }
      }
      if (!spots.has('tunnel')) {
        for (let x = n.x - 18; x < n.x + 18; x++)
          for (let z = n.z + 30; z < n.z + 46; z++) {
            const f = g.caves.field(x, z, g.column(x, z).h);
            if (f.type !== 'Тоннель') continue;
            const y = Math.floor((f.bands[0] + f.bands[1]) / 2);
            if ([0, 1, 2, 3, 4, 5].every((k) => !get(x, y, z - k) && !get(x, y + 1, z - k)))
              spots.set('tunnel', [x, y, z, 0, -0.22]);
          }
      }
      if (r > 3 && !n.giant && spots.has('volcano')) continue;
      for (let x = n.x - 10; x < n.x + 10; x++)
        for (let z = n.z - 10; z < n.z + 10; z++)
          for (let y = 3; y < 18; y++) {
            const b = get(x, y, z);
            let label = {
              [C.lava]: 'volcano',
              [C.cap]: 'fungi',

              [C.stalagmite]: 'limestone',
              [MOSSY_STONE]: 'moss',
              [WATER]: 'lake',
              [C.slate]: 'depths',
            }[b];
            if (b === 0 && y === 10) label = n.giant ? 'giant' : 'hall';
            if (!label || spots.has(label) || (label === 'fungi' && g.caves.climate(x, y, z).id !== 1)) continue;
            for (const [dx, dz] of [
              [1, 0],
              [-1, 0],
              [0, 1],
              [0, -1],
            ]) {
              if (
                ![1, 2, 3, 4, 5].every(
                  (k) => !get(x + dx * k, y + 2, z + dz * k) && !get(x + dx * k, y + 1, z + dz * k),
                )
              )
                continue;
              spots.set(label, [
                x + dx * 4 + 0.5,
                y + 1,
                z + dz * 4 + 0.5,
                Math.atan2(dx, dz),
                label === 'giant' || label === 'hall' ? -0.12 : -0.44,
              ]);
              break;
            }
          }
    }
const m = g.locate('mine', 0, 0);
if (m) {
  const plan = g.planAt('mine', m.x, m.z);
  const [a, b] = plan.info.dir;
  spots.set('mine', [m.x, m.y + 1, m.z, Math.atan2(-a, -b), -0.12]);
}
console.log(spots);
const dest = 'docs/screenshots/1.13.0';
fs.mkdirSync(dest, { recursive: true });
const app = await _electron.launch({
  args: ['.'],
  env: { ...process.env, KUBOMIR_DATA_DIR: profile, KUBOMIR_NO_UPNP: '1', KUBOMIR_BIND: '127.0.0.1' },
});
try {
  const page = await app.firstWindow();
  page.on('pageerror', (e) => console.log(e.message));
  page.on('console', (m) => {
    if (m.type() === 'error') console.log(m.text().slice(0, 500));
  });
  await page.waitForFunction(() => globalThis.document.body.classList.contains('in-app'));
  await page.fill('#nick', 'Test');
  await page.locator('#nick').blur();
  await page.click('[data-action=single]');
  await page.click('#world-play');
  await page.locator('#hud').waitFor({ timeout: 90000 });
  await page.keyboard.press('F3');
  await page.waitForFunction(() => globalThis.window.kubomir?.game);
  await page.evaluate(() => {
    const g = globalThis.window.kubomir.game;
    if (!g.world.gen.caves) throw Error('legacy world');
    g.dom.debug.hidden = true;
    const light = g.handLight.update.bind(g.handLight);
    g.handLight.update = (dt, o) => light(dt, { ...o, item: 'torch' }); // факел в руке
  });
  for (const [label, spot] of spots) {
    await page.evaluate(([x, y, z, a, b]) => {
      const g = globalThis.window.kubomir.game,
        p = g.player;
      g.net.send({ type: 'caveVisit', x: Math.floor(x), y, z: Math.floor(z) });
      p.vel.setScalar(0);
      p.flyAllowed = p.fly = true;
      p.yaw = a;
      p.pitch = b;
    }, spot);
    await page.waitForTimeout(450);
    await page.waitForFunction(
      () => {
        const g = globalThis.window.kubomir.game,
          p = g.player.pos;
        return g.world.progressAround(p.x, p.z, 2) === 1;
      },
      null,
      { timeout: 60000 },
    );
    await page.waitForTimeout(1300);
    console.log(
      label,
      await page.evaluate(() => {
        const g = globalThis.window.kubomir.game;
        return [g.graphics.fancy, g.rate?.stats?.fps, g.player.pos.toArray()];
      }),
    );
    if (!(await page.evaluate(([x, y, z]) => globalThis.window.kubomir.game.player.pos.distanceTo({ x, y, z }) < 2, spot))) {
      console.log('skipped', label);
      continue;
    }
    await page.screenshot({ path: dest + '/' + seed + '-' + label + '.jpg', quality: 85 });
  }
} finally {
  await app.close();
  fs.rmSync(profile, { recursive: true, force: true });
}
