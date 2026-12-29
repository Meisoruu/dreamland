// Земля новых миров (land-gen.js): биомы, дикие грядки на корнях у воды, породы деревьев; старые миры — прежние.
// Правила новых блоков на сервере: опора растений, лёд, кувшинка, добыча, /locate с биомом.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import * as B from '../game/js/blocks.js';
import { Generator, blockIndex } from '../game/js/worldgen.js';
import { BIOME, BIOMES, BIOME_NAMES } from '../game/js/biomes.js';
import { growWood, woodOf, MARGIN } from '../game/js/trees.js';
import { grounds, plants } from '../game/js/land-blocks.js';
import { landPainters } from '../game/js/land-textures.js';
import { F, IDs, fuels, cook } from '../game/js/farm-data.js';
import { SURVIVAL, CHUNK } from '../game/js/config.js';
import { dropsFor, craftResult } from '../game/js/items.js';
import { REACH } from '../server/leaves.mjs';
import { createWorld } from '../server/worlds.mjs';
import { startServer, makeTempDir, removeDir, sleep } from './helpers.mjs';

const { LAND } = B;
const fresh = (seed) => new Generator(seed, true, 3, true, 2);
// Блоки мира вокруг точки: чанки (cx − r … cx + r) одним куском
function area(gen, cx, cz, r) {
  const chunks = new Map();
  for (let j = -r; j <= r; j++) for (let i = -r; i <= r; i++) chunks.set(`${cx + i},${cz + j}`, gen.generateChunk(cx + i, cz + j).data);
  const x0 = (cx - r) * CHUNK, z0 = (cz - r) * CHUNK, size = (r * 2 + 1) * CHUNK;
  return { x0, z0, size, at: (x, y, z) => chunks.get(`${x >> 4},${z >> 4}`)?.[blockIndex(x & 15, y, z & 15)] };
}

test('старые миры не изменились: чанки, высоты и точка появления — те же, что до биомов', () => {
  const before = {
    'false,1,false,1': '58be612462e7b428cc0442da', 'true,1,false,12345': '052a14c58e830f9e0f977d5e',
    'true,2,true,73': '107d131e62d78660f68a9f4f', 'true,3,true,1': 'b913c23f50c3c159ba94d0fa',
  };
  for (const [key, hash] of Object.entries(before)) {
    const [flora, version, trees, seed] = JSON.parse(`[${key}]`), g = new Generator(seed, flora, version, trees), h = createHash('sha256');
    const sp = g.findSpawn();
    h.update(JSON.stringify(sp));
    const cx = Math.floor(sp.x / 16), cz = Math.floor(sp.z / 16);
    for (const [a, b] of [[0, 0], [1, 0], [0, 1], [-9, 7], [22, -31], [60, 60], [-75, 12]]) {
      const c = g.generateChunk(cx + a, cz + b);
      h.update(Buffer.from(c.data.buffer));
      h.update(String(c.maxY));
    }
    for (let i = 0; i < 3000; i++) h.update(JSON.stringify(g.column(i * 37 - 50000, ((i * 91) % 7001) - 3500)));
    assert.equal(h.digest('hex').slice(0, 24), hash, key);
  }
});

test('биомы: номера и названия идут по порядку, прежние шесть — на своих местах; каждый есть в мире', () => {
  assert.deepEqual(BIOME_NAMES.slice(0, 6), ['Океан', 'Пляж', 'Равнины', 'Лес', 'Пустыня', 'Холмы']);
  assert.deepEqual(Object.values(BIOME), BIOMES.map((_, i) => i));
  assert.equal(new Set(BIOME_NAMES).size, BIOMES.length);
  const seen = new Set();
  for (const seed of [1, 73, 12345]) {
    const g = fresh(seed), near = new Set();
    for (let x = -1600; x <= 1600; x += 20) for (let z = -1600; z <= 1600; z += 20) {
      const c = g.column(x, z);
      near.add(c.biome);
      assert.ok(c.h >= 3 && c.h < 118, `высота ${c.h}`);
      if (c.biome === BIOME.OCEAN || c.biome === BIOME.LAKE) assert.ok(c.h < g.sea);
    }
    assert.ok(near.size >= 13, `seed ${seed}: биомов вокруг ${near.size}`);
    for (const b of near) seen.add(b);
  }
  assert.deepEqual([...seen].sort((a, b) => a - b), Object.values(BIOME));
});

test('у биома своя земля: снег, подстилка, сухая трава, болотный дёрн, красный песок и глины', () => {
  const expected = {
    [BIOME.SNOW]: LAND.snowy_grass, [BIOME.SNOW_FOREST]: LAND.snowy_grass, [BIOME.TAIGA]: LAND.podzol, [BIOME.SAVANNA]: LAND.dry_grass,
    [BIOME.SWAMP]: LAND.bog_grass, [BIOME.RED_DESERT]: LAND.red_sand, [BIOME.MEADOW]: B.GRASS, [BIOME.BIRCH]: B.GRASS, [BIOME.DESERT]: B.SAND,
  };
  const g = fresh(73), tops = {};
  for (let x = -1600; x <= 1600; x += 16) for (let z = -1600; z <= 1600; z += 16) {
    const c = g.column(x, z);
    if (c.h < g.sea) continue;
    const t = (tops[c.biome] ??= {});
    t[c.top] = (t[c.top] ?? 0) + 1;
  }
  for (const [biome, top] of Object.entries(expected)) {
    const all = Object.values(tops[biome]).reduce((a, b) => a + b), share = tops[biome][top] / all;
    assert.ok(share > 0.4, `${BIOME_NAMES[biome]}: ${B.BLOCKS[top].name} ${share.toFixed(2)}`);
  }
  assert.ok(tops[BIOME.RED_DESERT][LAND.clay_orange] && tops[BIOME.RED_DESERT][LAND.clay_red], 'на красных горах — глины');
});

test('дикие культуры растут только на земле с корнями и недалеко от воды; грядки есть у точки появления', () => {
  for (const seed of [1, 73, 12345, 5]) {
    const g = fresh(seed), sp = g.findSpawn(), w = area(g, Math.floor(sp.x / 16), Math.floor(sp.z / 16), 4);
    let crops = 0, roots = 0;
    for (let x = w.x0 + 12; x < w.x0 + w.size - 12; x++) for (let z = w.z0 + 12; z < w.z0 + w.size - 12; z++) {
      for (let y = g.sea - 1; y <= g.sea + 5; y++) {
        const id = w.at(x, y, z);
        if (id === LAND.rooted_dirt) roots++;
        if (!F[id]?.crop) continue;
        crops++;
        assert.equal(w.at(x, y - 1, z), LAND.rooted_dirt, `seed ${seed}: под культурой ${x},${y},${z}`);
        assert.ok(F[id].ripe, 'культура спелая');
        let water = false;
        for (let i = -8; i <= 8 && !water; i++) for (let j = -8; j <= 8 && !water; j++) water = B.isLiquid(w.at(x + i, g.sea, z + j));
        assert.ok(water, `seed ${seed}: рядом с ${x},${y},${z} нет воды`);
      }
    }
    assert.ok(crops >= 4 && roots > crops, `seed ${seed}: культур ${crops}, земли с корнями ${roots}`);
  }
});

test('грядка на стыке чанков целая: что решил план клетки, то и лежит в обоих чанках', () => {
  const g = fresh(12345), other = fresh(12345), sp = g.findSpawn(), ci = Math.floor(sp.x / 12), cj = Math.floor(sp.z / 12);
  let checked = 0;
  const chunks = new Map(), chunk = (cx, cz) => {
    const key = `${cx},${cz}`;
    if (!chunks.has(key)) chunks.set(key, other.generateChunk(cx, cz).data);
    return chunks.get(key);
  };
  for (let i = -14; i <= 14 && checked < 12; i++) for (let j = -14; j <= 14 && checked < 12; j++) {
    const p = g.ground.plot(ci + i, cj + j);
    if (!p || (p.x & 15) > 2 && (p.x & 15) < 13) continue; // нужны те, что у края чанка
    checked++;
    for (let x = p.x - 4; x <= p.x + 4; x++) for (let z = p.z - 4; z <= p.z + 4; z++) {
      const c = other.column(x, z), top = chunk(x >> 4, z >> 4)[blockIndex(x & 15, c.h, z & 15)];
      const inside = g.ground.plotAt(x, z) === p && Math.abs(c.h - p.h) <= 1 && c.h >= g.sea;
      if (!inside) assert.ok(top !== LAND.rooted_dirt || g.ground.plotAt(x, z), `${x},${z}: лишняя земля с корнями`);
      else if (!g.caves.opening(x, z)) assert.equal(top, LAND.rooted_dirt, `${x},${z}`);
    }
  }
  assert.ok(checked >= 4, `грядок у края чанка ${checked}`);
});

test('чанк не зависит от того, что создавали раньше: сервер и клиент видят одно и то же', () => {
  const a = fresh(73), b = fresh(73), list = [[0, 0], [1, 0], [5, -7], [-12, 9], [30, 30]];
  for (const [x, z] of list) a.generateChunk(x, z);
  for (const [x, z] of [...list].reverse()) assert.deepEqual(b.generateChunk(x, z), a.generateChunk(x, z), `${x},${z}`);
});

test('дерево любой породы: крона не шире MARGIN, каждый лист не дальше REACH от бревна, ствол стоит на земле', () => {
  for (const name of ['oak', 'birch', 'spruce', 'snowy', 'acacia', 'willow']) for (let i = 0; i < 150; i++) {
    const logs = [], leaves = [], all = new Map();
    const top = growWood(name, i * 3, i * 7, i, (x, y, z, id) => {
      if (B.LOG_KIND[id] || !all.has(`${x},${y},${z}`)) all.set(`${x},${y},${z}`, [x, y, z, id]);
    });
    for (const p of all.values()) {
      assert.ok(Math.max(Math.abs(p[0]), Math.abs(p[2])) <= MARGIN && p[1] >= 0 && p[1] <= top, `${name} ${i}: ${p}`);
      (B.LOG_KIND[p[3]] ? logs : leaves).push(p);
      assert.ok(B.LOG_KIND[p[3]] || B.LEAF_KIND[p[3]], name);
    }
    assert.ok(B.LOG_KIND[all.get('0,0,0')[3]]);
    for (const p of leaves) assert.ok(logs.some((q) => [0, 1, 2].every((a) => Math.abs(q[a] - p[a]) <= REACH)), `${name} ${i}: лист ${p}`);
  }
  assert.deepEqual(woodOf('birch'), [LAND.birch_log, LAND.birch_leaves]);
  assert.deepEqual(woodOf(undefined), [B.LOG, B.LEAVES]);
});

test('растения стоят на своей опоре, вода подо льдом и кувшинками на месте, над растением пусто', () => {
  const found = new Set();
  for (const [seed, x, z] of [[1, -27, -90], [1, 61, 137], [1, -284, 68], [1, 432, -135], [12345, -17, 93], [12345, -60, -31], [73, -535, 321]]) {
    const g = fresh(seed), w = area(g, x >> 4, z >> 4, 2);
    for (let X = w.x0; X < w.x0 + w.size; X++) for (let Z = w.z0; Z < w.z0 + w.size; Z++) for (let y = g.sea - 3; y < 122; y++) {
      const id = w.at(X, y, Z), under = w.at(X, y - 1, Z);
      if (F[id]?.plant) {
        found.add(F[id].item);
        assert.ok(B.plantHolds(id, under), `${B.BLOCKS[id].name} на ${B.BLOCKS[under].name}`);
      }
      if (id === LAND.ice) {
        found.add('ice');
        assert.equal(y, g.sea);
        assert.notEqual(under, B.AIR);
      }
    }
  }
  for (const name of ['reeds', 'lily_pad', 'steppe_grass', 'dead_bush', 'lavender', 'fly_agaric', 'fern', 'tall_grass', 'ice']) assert.ok(found.has(name), name);
});

test('родники и шахты в новых мирах есть, на площадке родника — земля своего биома', () => {
  for (const seed of [1, 777, 12345]) {
    const g = fresh(seed), sp = g.findSpawn(), list = g.featuresIn(sp.x - 700, sp.z - 700, sp.x + 700, sp.z + 700);
    assert.ok(list.filter((f) => f.kind === 'spring').length >= 10 && list.some((f) => f.kind === 'mine'), `seed ${seed}`);
    const p = g.locate('spring', sp.x, sp.z), { platform: [qx, qz], water: W } = g.planAt('spring', p.x, p.z).info;
    const w = area(g, p.x >> 4, p.z >> 4, 1);
    assert.equal(w.at(p.x, W, p.z), B.SPRING_WATER);
    assert.ok(B.SOIL_KIND[w.at(qx, W, qz)]);
  }
});

test('появление: приветливый биом, вода не дальше сорока блоков, под ногами твёрдо', () => {
  for (const seed of [1, 2, 3, 73, 777, 4242, 12345, 31337]) {
    const g = fresh(seed), sp = g.findSpawn(), x = Math.floor(sp.x), z = Math.floor(sp.z), c = g.column(x, z);
    assert.ok([BIOME.PLAINS, BIOME.MEADOW, BIOME.FOREST, BIOME.BIRCH].includes(c.biome), BIOME_NAMES[c.biome]);
    const data = g.generateChunk(x >> 4, z >> 4).data;
    assert.ok(B.SOLID[data[blockIndex(x & 15, sp.y - 1, z & 15)]] && !B.SOLID[data[blockIndex(x & 15, sp.y, z & 15)]]);
    let water = false;
    for (let i = -40; i <= 40; i += 4) for (let j = -40; j <= 40; j += 4) water ||= g.column(x + i, z + j).h < g.sea;
    assert.ok(water, `seed ${seed}`);
  }
});

test('новый мир помнит свою землю: файл мира → сервер → клиент; старый и чужой остаются прежними', async (t) => {
  const root = makeTempDir();
  t.after(() => removeDir(root));
  const made = createWorld(root, { name: 'Биомы', seed: '73' }), file = path.join(root, made.id, 'level.json');
  assert.equal(JSON.parse(fs.readFileSync(file, 'utf8')).land, 2);
  fs.renameSync(path.join(root, made.id), path.join(root, 'world'));
  const s = await startServer({ dir: root, seed: null });
  assert.equal(s.world.land, 2);
  assert.equal(s.world.gen.land, 2);
  const bot = await s.join('Новый');
  assert.equal(bot.welcome?.land ?? 2, 2);
  await s.stop({ keepDir: true });
  assert.equal(JSON.parse(fs.readFileSync(path.join(root, 'world', 'level.json'), 'utf8')).land, 2, 'сохранилось');

  const old = await startServer();
  t.after(() => old.stop());
  assert.equal(old.world.land, 1);
  assert.deepEqual(old.world.gen.column(100, 100), new Generator(old.world.seed, old.world.flora, old.world.caves, old.world.trees).column(100, 100));
});

test('опора: кувшинка — на воду, куст — и на песок, цветок — на землю; пропала опора — растение выпало', async (t) => {
  const s = await startServer();
  t.after(() => s.stop());
  const bot = await s.join('Садовник'), w = s.world, f = s.server.farm, me = s.session(bot);
  const x = Math.floor(me.x) + 2, z = Math.floor(me.z), y = Math.floor(me.y);
  for (let i = -1; i < 7; i++) for (let j = -1; j < 2; j++) for (let k = -1; k < 4; k++) w.set(x + i, y + k, z + j, k < 0 ? B.STONE : B.AIR);
  assert.equal(B.plantHolds(LAND.lily_pad, B.WATER) && !B.plantHolds(LAND.lily_pad, B.GRASS), true);
  assert.equal(B.plantHolds(LAND.dead_bush, B.SAND) && B.plantHolds(LAND.reeds, LAND.red_sand) && !B.plantHolds(LAND.tulip, B.SAND), true);
  for (const soil of [LAND.rooted_dirt, LAND.snowy_grass, LAND.podzol, LAND.dry_grass, LAND.bog_grass, LAND.mud, B.GRASS, B.DIRT]) {
    assert.ok(B.plantHolds(LAND.tulip, soil), B.BLOCKS[soil].name);
  }
  assert.ok(!B.plantHolds(LAND.tulip, LAND.ice) && !B.plantHolds(LAND.tulip, LAND.snow));
  // Вода ушла — кувшинка выпала; сняли землю — цветок выпал
  w.set(x, y, z, B.WATER);
  w.set(x, y + 1, z, LAND.lily_pad);
  f.set([x, y, z], B.AIR);
  assert.equal(w.get(x, y + 1, z), B.AIR);
  w.set(x + 2, y, z, LAND.dry_grass);
  w.set(x + 2, y + 1, z, LAND.lavender);
  f.set([x + 2, y, z], B.AIR);
  assert.equal(w.get(x + 2, y + 1, z), B.AIR);
});

test('что остаётся на месте блока: лёд над водой тает, под водой место заливает, иначе — пусто', () => {
  assert.equal(B.leftAfter(LAND.ice, B.AIR, B.WATER), B.WATER);
  assert.equal(B.leftAfter(LAND.ice, B.AIR, B.STONE), B.AIR);
  assert.equal(B.leftAfter(B.STONE, B.WATER, B.STONE), B.WATER_FLOW_1);
  assert.equal(B.leftAfter(B.STONE, B.AIR, B.WATER), B.AIR);
});

test('добыча и дела: дёрн — земля, лёд — только киркой; новые брёвна идут в доски и топливо, красный песок — в стекло', () => {
  const ids = (id, tool) => dropsFor(id, tool, () => 0.99).map((d) => d.id);
  for (const name of ['snowy_grass', 'podzol', 'dry_grass', 'bog_grass']) assert.deepEqual(ids(LAND[name], null), ['dirt'], name);
  assert.deepEqual(ids(LAND.rooted_dirt, null), ['rooted_dirt']);
  assert.deepEqual(ids(LAND.ice, null), []);
  assert.deepEqual(ids(LAND.ice, 'iron_pickaxe'), ['ice']);
  assert.deepEqual(ids(LAND.birch_log, null), ['birch_log']);
  for (const log of ['birch_log', 'spruce_log', 'acacia_log']) {
    assert.equal(craftResult([{ id: log, n: 1 }, null, null, null])?.id, 'planks', log);
    assert.ok(SURVIVAL.fire.fuel[log] > 0 && fuels[log] > 0, log);
  }
  assert.equal(cook.red_sand, 'glass');
});

test('у каждого нового блока и растения есть название, рисунок и место в инвентаре', () => {
  for (const name of [...Object.keys(grounds), ...Object.keys(plants)]) {
    const id = LAND[name];
    assert.equal(B.BLOCKS[id].name, name);
    assert.ok(B.BLOCKS[id].title && B.PLACEABLE.has(id), name);
  }
  for (const name of Object.keys(landPainters)) assert.ok(B.TILE_NAMES.includes(name), name);
  assert.ok(B.TILE_NAMES.length <= 256 && B.BLOCKS.length <= 512);
});

test('/locate с названием биома: место этого биома; в старом мире — понятный ответ', async (t) => {
  const root = makeTempDir();
  t.after(() => removeDir(root));
  const made = createWorld(root, { name: 'Поиск', seed: '73' });
  fs.renameSync(path.join(root, made.id), path.join(root, 'world'));
  const s = await startServer({ dir: root, seed: null }), old = await startServer();
  t.after(() => Promise.all([s.stop({ keepDir: true }), old.stop()]));
  const said = (re) => (m) => m.system === true && re.test(m.text);
  const host = await s.join('Хост', { token: s.server.hostToken }), host2 = await old.join('Хост', { token: old.server.hostToken });
  host.send({ type: 'chat', text: '/locate Болото' });
  host2.send({ type: 'chat', text: '/locate болото' });
  const { text } = await host.waitFor('chat', said(/Болото/)), [, x, z] = text.match(/x (-?\d+), y \d+, z (-?\d+)/).map(Number);
  assert.equal(s.world.gen.column(x, z).biome, BIOME.SWAMP);
  assert.match((await host2.waitFor('chat', said(/Болото/))).text, /только в новых мирах/);
  await sleep(1100);
  host.send({ type: 'chat', text: '/locate красная' });
  assert.match((await host.waitFor('chat', said(/Красная/))).text, /Биом «Красная пустыня»: x/);
});
