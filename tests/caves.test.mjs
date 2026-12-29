import { test } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { Generator } from '../game/js/worldgen.js';
import { C, BLOCKS, BEDROCK, WATER, STONE, AIR, SOLID, isWaterSource } from '../game/js/blocks.js';
import { WaterSimulator } from '../server/water.mjs';
import { veins } from '../game/js/caves.js';
import { WorldStore, writeWorldFiles } from '../server/world-store.mjs';
import { crc32, encodeRegion, decodeRegion } from '../server/region.mjs';
import { Homes } from '../server/homes.mjs';
import { ITEMS } from '../game/js/items.js';
import { createInventory, packInventory, unpackInventory } from '../game/js/inventory.js';
import { Lava } from '../server/lava.mjs';
import { BIG, BIG_SIZE, computeBlockLight } from '../game/js/mesh-core.js';

// Блоки, которых в игре больше нет
const removed = ['cap', 'ruby_cap', 'stem', 'crown', 'stalagmite', 'stalactite', 'dripstone', 'mycelium'];

test('входы и спуски сухие, под морем остаётся сплошное дно', () => {
  for (const version of [2, 3]) {
    const g = new Generator(6, true, version);
    const seen = new Set();
    for (let i = -5; i <= 5; i++) for (let j = -5; j <= 5; j++) {
      const n = g.caves.node(i, j);
      if (n.kind >= 0.68) continue;
      const slope = n.kind >= 0.12 && n.kind < 0.5;
      const x0 = n.x + (slope ? Math.round(46 * Math.cos(n.angle)) : 0);
      const z0 = n.z + (slope ? Math.round(46 * Math.sin(n.angle)) : 0);
      const { data } = g.generateChunk(x0 >> 4, z0 >> 4);
      for (let k = 0; k < 256; k++) {
        const x = (x0 & ~15) + (k & 15), z = (z0 & ~15) + (k >> 4);
        const h = g.column(x, z).h;
        const { opening, bands, shaft } = g.caves.field(x, z, h);
        if (h < g.sea && shaft) {
          seen.add('sea');
          assert.equal(opening, false);
          for (let y = h; y > h - 4; y--) assert.ok(SOLID[data[k + y * 256]]);
        }
        if (!opening || data[k + h * 256] !== AIR) continue;
        assert.ok(h >= g.sea + 2);
        seen.add(shaft ? 'shaft' : 'slope');
        let floor = h - 8;
        for (let b = 0; b < bands.length; b += 3)
          if (bands[b + 2] === 2) floor = Math.min(floor, Math.floor(bands[b]));
        for (let y = h; y >= floor; y--) assert.ok(!isWaterSource(data[k + y * 256]));
      }
    }
    assert.deepEqual(seen, new Set(['sea', 'shaft', 'slope']));
  }
});

test('подземные озёра не заливают сухие ходы при загрузке соседних чанков', () => {
  for (const version of [2, 3]) {
    const g = new Generator(73, true, version);
    const n = g.caves.node(-1, 0);
    const chunks = new Map();
    const world = {
      isChunkLoaded: (x, z) => chunks.has(x + ',' + z),
      get: (x, y, z) => chunks.get((x >> 4) + ',' + (z >> 4))?.[y * 256 + (z & 15) * 16 + (x & 15)],
      set: (x, y, z) => assert.fail('Вода вытекла в ' + [x, y, z]),
    };
    const sim = new WaterSimulator(world);
    let sources = 0, edges = 0;
    for (let dx = -1; dx <= 1; dx++) for (let dz = -1; dz <= 1; dz++) {
      const cx = (n.x >> 4) + dx, cz = (n.z >> 4) + dz;
      const { data } = g.generateChunk(cx, cz);
      chunks.set(cx + ',' + cz, data);
      sim.onChunkLoaded(cx, cz, data);
      for (let i = 256; i < data.length; i++) {
        if (!isWaterSource(data[i])) continue;
        const x = i & 15, z = (i >> 4) & 15;
        sources++;
        if (!x || !z || x === 15 || z === 15) edges++;
        sim.onBlockChange(cx * 16 + x, i >> 8, cz * 16 + z, AIR, data[i]);
      }
    }
    assert.ok(sources > 50 && edges > 0);
    while (sim.pending) sim.step();
  }
});

test('50 seeds: deterministic borders, coverage and connected chambers', (t) => {
  const zones = new Set(),
    counts = new Uint32Array(512);
  let volume = 0,
    empty = 0,
    doors = 0,
    connected = 0,
    seams = 0;
  for (let seed = 1; seed <= 50; seed++) {
    const g = new Generator(seed, true, 2),
      other = new Generator(seed, true, 2);
    const n = g.caves.node(-1, 0),
      cx = n.x >> 4,
      cz = n.z >> 4;
    const chunks = [];
    for (let dx = -1; dx <= 1; dx++)
      for (let dz = -1; dz <= 1; dz++) {
        const { data } = g.generateChunk(cx + dx, cz + dz);
        chunks.push([cx + dx, cz + dz, data]);
        for (let k = 0; k < 256; k++) {
          const x = (cx + dx) * 16 + (k & 15),
            z = (cz + dz) * 16 + (k >> 4),
            h = g.column(x, z).h;
          if (data[k + h * 256] === AIR) doors++;
          for (let y = 2; y < h; y++) {
            const id = data[k + y * 256];
            assert.ok(BLOCKS[id]);
            counts[id]++;
            volume++;
            if (!SOLID[id]) empty++;
          }
        }
      }
    const visit = new Set(),
      queue = [];
    for (const [x, z, data] of chunks.reverse()) {
      assert.deepEqual(data, other.generateChunk(x, z).data);
      for (let y = 4; y < 20; y += 6) zones.add(g.caves.climate(x * 16, y, z * 16).id);
      for (let i = 0; i < 256 * 19; i++)
        if (!data[i] && i >> 8 < g.column(x * 16 + (i & 15), z * 16 + ((i >> 4) & 15)).h - 3)
          visit.add((i >> 8) * 4096 + ((z - cz + 1) * 16 + ((i >> 4) & 15)) * 64 + (x - cx + 1) * 16 + (i & 15));
    }
    let largest = 0;
    while (visit.size) {
      const start = visit.values().next().value;
      visit.delete(start);
      queue.length = 0;
      queue.push(start);
      for (let i = 0; i < queue.length; i++)
        for (const d of [1, -1, 64, -64, 4096, -4096])
          if (visit.delete(queue[i] + d)) {
            if (d === 1 && (queue[i] & 15) === 15) seams++;
            queue.push(queue[i] + d);
          }
      largest = Math.max(largest, queue.length);
    }
    if (largest > 300) connected++;
  }
  const ores = veins.map(([id]) => counts[id]);
  t.diagnostic(JSON.stringify({ volume, empty, doors, connected, seams, ores }));
  assert.equal(zones.size, 6);
  assert.equal(counts[C.crystal] + counts[C.amethyst], 0);
  for (const name of removed) assert.ok(!BLOCK_BY_NAME.has(name) && !ITEMS[name]);
  assert.ok(ores.every((n) => n > 0));
  assert.ok(doors > 0 && doors < 8000);
  assert.ok(empty / volume < 0.58 && connected >= 30 && seams > 50);
});
test('wide region, old world and new world persistence', (t) => {
  const all = BLOCKS.filter((b) => b.id !== BEDROCK).map((b) => [0, 512 + b.id, b.id]);
  assert.deepEqual(decodeRegion(encodeRegion(all)), all);
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'kb-caves-'));
  t.after(() => fs.rmSync(root, { recursive: true, force: true }));
  writeWorldFiles(root, { seed: 33 });
  assert.equal(new WorldStore(root).caves, 1);
  const dir = path.join(root, 'new');
  fs.mkdirSync(dir);
  const w = new WorldStore(dir);
  assert.equal(w.caves, 3);
  for (const [x, id] of [C.lava, C.abyss_ore, WATER, AIR].entries()) w.set(x, 12, 1, id);
  assert.ok(w.saveSync());
  const v = new WorldStore(dir);
  assert.equal(v.caves, 3);
  assert.equal(v.seed, w.seed);
  assert.deepEqual(
    [0, 1, 2, 3].map((x) => v.get(x, 12, 1)),
    [C.lava, C.abyss_ore, WATER, AIR],
  );
});
// Старый мир: удалённые блоки в регионе и предметы в карманах, сундуке и на месте гибели
test('old save with removed blocks and items loads', (t) => {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'kb-old-'));
  t.after(() => fs.rmSync(root, { recursive: true, force: true }));
  const w = new WorldStore(root);
  // Высоко в воздухе: в недрах там мог бы лежать такой же камень, а он в файл не пишется
  for (const [x, id] of [C.copper_ore, C.limestone, STONE].entries()) w.set(x, 118, 1, id);
  w.set(5, 118, 1, BLOCK_BY_NAME.get('chest'));
  const inv = createInventory();
  inv.slots[0] = { id: 'stone', n: 5 };
  w.players.set('Гость', { x: 1, y: 119, z: 1, inv: packInventory(inv) });
  w.extraLevel = () => ({
    home: { boxes: { '5,118,1': [['stalactite', 3], ['stone', 2]] }, looted: [] },
  });
  assert.ok(w.saveSync());
  // Те же файлы, какими их записала старая версия: названия в палитре и предметы — прежние
  const region = fs.readdirSync(root).find((f) => f.endsWith('.bin')), file = path.join(root, region);
  let raw = fs.readFileSync(file).toString('latin1').slice(0, -4);
  for (const [now, before] of [['copper_ore', 'stalactite'], ['limestone', 'dripstone']]) {
    assert.ok(raw.includes(now));
    raw = raw.replace(now, before);
  }
  const body = Buffer.from(raw, 'latin1'), sum = Buffer.alloc(4);
  sum.writeUInt32LE(crc32(body));
  fs.writeFileSync(file, Buffer.concat([body, sum]));
  const level = path.join(root, 'level.json');
  fs.writeFileSync(level, fs.readFileSync(level, 'utf8').replace('["stone",5]', '["stalactite",5]'));

  const old = new WorldStore(root);
  assert.deepEqual([0, 1, 2].map((x) => old.get(x, 118, 1)), [AIR, AIR, STONE]);
  assert.equal(unpackInventory(old.players.get('Гость').inv).slots[0], null);
  const homes = new Homes(old, new Map(), {});
  assert.deepEqual(homes.boxes.get('5,118,1').slice(0, 2), [null, { id: 'stone', n: 2 }]);
  assert.ok(old.saveSync()); // и сохраняется снова
  assert.equal(new WorldStore(root).get(2, 118, 1), STONE);
});
test('lava range and cooling', () => {
  const m = new Map(),
    get = (x, y, z) => m.get([x, y, z].join()) ?? (y <= 1 ? STONE : AIR);
  const w = {
    get,
    getLoaded: get,
    set(x, y, z, id) {
      const b = get(x, y, z);
      m.set([x, y, z].join(), id);
      lava.change(x, y, z, b, id);
      return true;
    },
    setMany(list) {
      return list.every((p) => w.set(...p));
    },
  };
  const lava = new Lava(w, () => {});
  w.set(0, 2, 0, C.lava);
  lava.tick(0.4);
  assert.equal(get(1, 2, 0), AIR);
  for (let i = 0; i < 6; i++) lava.tick(1);
  assert.equal(get(2, 2, 0), C.lava_thin);
  assert.equal(get(3, 2, 0), C.lava_edge);
  assert.equal(get(4, 2, 0), AIR);
  w.set(0, 3, 0, WATER);
  lava.tick(1.5);
  assert.equal(get(0, 2, 0), C.obsidian);
});
test('weak crystal and lava illumination across a chunk boundary', () => {
  const a = new Uint16Array(BIG_SIZE),
    k = BIG * BIG * 10 + BIG * 23 + 15;
  for (const [id, n] of [
    [C.crystal, 4],
    [C.lava, 13],
  ]) {
    a[k] = id;
    const l = computeBlockLight(a);
    assert.equal(l[k + 1], n - 1);
    assert.equal(l[k + n], 0);
  }
});

import { startServer } from './helpers.mjs';
import { BLOCK_BY_NAME } from '../game/js/blocks.js';
test('WebSocket cave seed, host access and exhausted ruins after restart', async (t) => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'kb-mine-')),
    d = path.join(dir, 'world');
  writeWorldFiles(d, { seed: 1234 });
  const f = path.join(d, 'level.json');
  fs.writeFileSync(f, JSON.stringify({ ...JSON.parse(fs.readFileSync(f)), caves: 2, flora: true }));
  let ctx = await startServer({ dir });
  t.after(async () => {
    await ctx.stop();
    fs.rmSync(dir, { recursive: true, force: true });
  });
  const host = await ctx.join('Host', { token: ctx.server.hostToken }),
    guest = await ctx.join('Guest');
  const { seed, flora, caves } = guest.welcome;
  assert.equal(caves, 2);
  const g = new Generator(seed, flora, caves);
  let chest;
  for (let i = -12; i <= 12 && !chest; i++)
    for (let j = -12; j <= 12; j++) {
      const n = g.caves.node(i, j);
      if (n.lake <= 0.94 || n.height <= 21) continue;
      const y = Math.round(n.y);
      if (ctx.world.get(n.x, y, n.z) === BLOCK_BY_NAME.get('chest')) {
        chest = { x: n.x, y, z: n.z };
        break;
      }
    }
  assert.ok(chest);
  const { x, y, z } = chest;
  const data = g.generateChunk(x >> 4, z >> 4).data;
  assert.deepEqual(data, ctx.world.chunk(x >> 4, z >> 4));
  const ore = data.findIndex((b) => veins.some((v) => v[0] === b));
  assert.ok(ore > 0);
  const pos = [(x >> 4) * 16 + (ore & 15), ore >> 8, (z >> 4) * 16 + ((ore >> 4) & 15)];
  ctx.world.set(...pos, AIR);
  const visit = { type: 'caveVisit', x: x + 1, y, z };
  guest.send(visit);
  host.send(visit);
  await host.waitFor('correct', (m) => m.x === x + 1.5);
  assert.notEqual(ctx.session(guest).x, x + 1.5);
  host.send({ type: 'home', ...chest });
  const box = await host.waitFor('chest');
  assert.equal(box.slots[13].id, 'iron_ore');
  host.send({ type: 'chestMove', op: 'shift', seq: 1, slot: 49, token: box.token });
  await host.waitFor('chest', (m) => !m.slots[13]);
  await ctx.stop();
  ctx = await startServer({ dir });
  assert.equal(ctx.world.get(...pos), AIR);
  const owner = await ctx.join('Host', { token: ctx.server.hostToken });
  owner.send(visit);
  await owner.waitFor('correct');
  owner.send({ type: 'home', ...chest });
  const saved = await owner.waitFor('chest');
  assert.equal(saved.slots[13], null);
  assert.equal(saved.slots[1].id, 'coal');
});
