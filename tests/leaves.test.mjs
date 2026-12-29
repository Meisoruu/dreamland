// Опадающая листва (server/leaves.mjs): срубленное дерево осыпается целиком, соседние и поставленные листья — нет
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { LeafFall, REACH, FALL_TIME } from '../server/leaves.mjs';
import { growTree, BIOME } from '../game/js/worldgen.js';
import { AIR, LOG, LEAVES, GRASS } from '../game/js/blocks.js';
import { startServer, sleep, waitUntil } from './helpers.mjs';

// Мир из одних деревьев: то, что поставил генератор, — base, изменения игры — mods
function forest(trees, seed = 7) {
  const base = new Map(), mods = new Map(), k = (x, y, z) => `${x},${y},${z}`;
  for (const [tx, tz, biome = BIOME.FOREST] of trees) {
    growTree(tx, tz, seed, biome, (dx, y, dz, b) => {
      const at = k(tx + dx, 10 + y, tz + dz);
      if (b === LOG || !base.has(at)) base.set(at, b);
    });
  }
  const w = {
    base, mods,
    get: (x, y, z) => mods.get(k(x, y, z)) ?? base.get(k(x, y, z)) ?? AIR,
    changed: (x, y, z) => mods.has(k(x, y, z)),
    set: (x, y, z, id) => { mods.set(k(x, y, z), id); return true; },
    all: (id) => [...new Set([...base.keys(), ...mods.keys()])].map((s) => s.split(',').map(Number)).filter((p) => w.get(...p) === id),
  };
  return w;
}
const chop = (w, fall, logs) => { for (const p of logs) { w.set(...p, AIR); fall.logGone(...p); } };
const run = (fall, seconds) => { for (let t = 0; t < seconds; t += 0.05) fall.tick(0.05); };

test('у любого целого дерева каждый лист не дальше REACH от бревна — само оно не осыпается', () => {
  for (let i = 0; i < 400; i++) {
    for (const biome of [BIOME.FOREST, BIOME.HILLS, BIOME.PLAINS]) {
      const w = forest([[i * 3, i * 7, biome]], i), logs = w.all(LOG);
      for (const p of w.all(LEAVES)) {
        assert.ok(logs.some((q) => q.every((v, a) => Math.abs(v - p[a]) <= REACH)), `дерево ${i}, лист ${p}`);
      }
    }
  }
});

test('дерево срублено целиком — вся листва падает, но не сразу, а по листочку', () => {
  const w = forest([[0, 0]]), got = [];
  const fall = new LeafFall(w, (list) => got.push(list.length));
  const total = w.all(LEAVES).length;
  chop(w, fall, w.all(LOG));
  assert.equal(w.all(LEAVES).length, total); // топор остановился — листья ещё на месте
  run(fall, FALL_TIME[1] / 2);
  const half = w.all(LEAVES).length;
  assert.ok(half > 0 && half < total, `на полпути осталось ${half} из ${total}`);
  run(fall, FALL_TIME[1]);
  assert.equal(w.all(LEAVES).length, 0);
  assert.equal(got.reduce((a, b) => a + b, 0), total);
});

test('соседнее дерево со сросшейся кроной остаётся целым', () => {
  const alone = forest([[5, 0]]).all(LEAVES);
  const w = forest([[0, 0], [5, 0]]);
  const fall = new LeafFall(w, () => {});
  chop(w, fall, forest([[0, 0]]).all(LOG));
  run(fall, 8);
  const cut = new Set(forest([[0, 0]]).all(LOG).map(String)); // где у срубленного была ветка, листа и не было
  for (const p of alone) if (!cut.has(String(p))) assert.notEqual(w.get(...p), AIR, `у соседа пропал лист ${p}`);
  assert.ok(w.all(LEAVES).length < forest([[0, 0], [5, 0]]).all(LEAVES).length);
});

test('листья игрока не опадают; поставили бревно обратно — листва держится', () => {
  const w = forest([[0, 0]]);
  const fall = new LeafFall(w, () => {});
  const mine = [0, 12, 1];
  w.set(...mine, LEAVES);
  const logs = w.all(LOG);
  chop(w, fall, logs);
  for (const p of logs) w.set(...p, LOG);
  run(fall, 8);
  assert.equal(w.all(LEAVES).length, new Set([...forest([[0, 0]]).all(LEAVES), mine].map(String)).size);
  chop(w, fall, logs);
  run(fall, 8);
  assert.deepEqual(w.all(LEAVES), [mine]);
});

test('сервер: срубленное дерево осыпается у всех, при закрытии мира недопавшее падает сразу', async (t) => {
  const s = await startServer({ mode: 'creative' });
  t.after(() => s.stop());
  // Ближайшее к появлению дерево
  const w = s.world, { x: sx, z: sz } = w.spawn;
  let tree = null;
  for (let r = 0; r < 60 && !tree; r++) for (let x = Math.floor(sx) - r; x <= sx + r && !tree; x++) for (let z = Math.floor(sz) - r; z <= sz + r && !tree; z++) {
    for (let y = 100; y > 20; y--) if (w.get(x, y, z) === LOG && w.get(x, y - 1, z) === GRASS) { tree = [x, y, z]; break; }
  }
  assert.ok(tree, 'дерево рядом с точкой появления');
  const box = (id) => { const out = []; for (let y = tree[1]; y < tree[1] + 14; y++) for (let x = tree[0] - 3; x <= tree[0] + 3; x++) for (let z = tree[2] - 3; z <= tree[2] + 3; z++) if (w.get(x, y, z) === id) out.push([x, y, z]); return out; };
  const bot = await s.join('Лесоруб');
  const me = s.session(bot);
  const logs = box(LOG), before = box(LEAVES).length;
  assert.ok(before > 10);
  for (const [x, y, z] of logs) {
    Object.assign(me, { x: x + 0.5, y: y - 1, z: z + 2.5, blockTokens: 20, fly: true });
    bot.send({ type: 'set', x, y, z, b: 'air' });
    await waitUntil(() => w.get(x, y, z) === AIR, 2000, `бревно ${x},${y},${z}`);
  }
  const m = await bot.waitFor('blocks', (q) => q.list[3] === AIR, 4000);
  assert.ok(m.list.length % 4 === 0);
  await sleep(300);
  assert.ok(box(LEAVES).length < before);
  s.server.leafFall.finish();
  const left = box(LEAVES), others = [];
  for (let y = tree[1] - 4; y < tree[1] + 18; y++) for (let x = tree[0] - 7; x <= tree[0] + 7; x++) for (let z = tree[2] - 7; z <= tree[2] + 7; z++) if (w.get(x, y, z) === LOG) others.push([x, y, z]);
  for (const p of left) assert.ok(others.some((q) => q.every((v, a) => Math.abs(v - p[a]) <= REACH)), `висит лист ${p}`);
});
