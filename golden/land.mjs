// Эталон живой земли: вода, лава, сыпучие блоки, кактусы, корешки, листва и карта построек для облаков — вместе,
// как на сервере прежней игры. Каждый шаг — всё, что изменилось, по порядку.
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { mulberry32, saveJson, seedRandom, use, useServer } from './lib.mjs';
const { WorldStore } = await useServer('world-store.mjs');
const { WaterSimulator } = await useServer('water.mjs');
const { Lava } = await useServer('lava.mjs');
const { BlockPhysics } = await useServer('physics.mjs');
const { LeafFall } = await useServer('leaves.mjs');
const { ObstacleMap } = await useServer('obstacles.mjs');
const B = await use('blocks.js');
const { HOME } = await use('home-models.js');
const { F } = await use('farm-data.js');
const root = fs.mkdtempSync(path.join(os.tmpdir(), 'kubomir-golden-'));
const { AIR, WATER, STONE, SAND, GRAVEL, CACTUS, C } = B;
const all = B.BLOCKS.map((b, i) => i).filter((i) => B.BLOCKS[i]);
const slabs = all.filter((i) => HOME[i]?.slab), torches = all.filter((i) => HOME[i]?.torch), plants = all.filter((i) => F[i]?.plant);
const roots = B.ROOTS, logs = all.filter((i) => B.LOG_KIND[i]), leaves = all.filter((i) => B.LEAF_KIND[i]);
const mix = [[STONE, 20], [AIR, 30], [WATER, 7], [C.lava, 5], [SAND, 5], [GRAVEL, 3], [CACTUS, 4], [B.PLANKS, 6], [B.WOOL, 2], [B.CAMPFIRE, 2], [B.CAMPFIRE_LIT, 1], [B.CAMPFIRE_WET, 1], [C.rail, 1], [C.web, 1], [B.ICE ?? STONE, 1]];
const total = mix.reduce((n, m) => n + m[1], 0);
const RUNS = [
  { name: 'склон', seed: 11, steps: 420 }, { name: 'пещеры', seed: 90125, steps: 300 },
  { name: 'полигон', seed: 5, steps: 600 }, { name: 'полигон 2', seed: 6, steps: 600 }, { name: 'лес', seed: 4242, steps: 260 },
];
const runs = [];
for (const [n, run] of RUNS.entries()) {
  const { seed, name } = run;
  const level = { seed, land: 2, trees: 2, caves: 3, flora: true, time: 10, players: {} };
  const dir = path.join(root, `w${n}`);
  fs.mkdirSync(dir);
  fs.writeFileSync(path.join(dir, 'level.json'), JSON.stringify(level));
  const w = new WorldStore(dir, { log: () => {} });
  const plan = mulberry32(seed + 3), below = (k) => Math.floor(plan() * k), pick = (l) => l[below(l.length)];
  const peek = seedRandom(seed + 4);
  let news = [], acts = [];
  // Взгляд сценария на блок создаёт чанк — новая игра должна создать его тогда же
  const look = (x, y, z) => { if (!w.isChunkLoaded(x >> 4, z >> 4)) { w.chunk(x >> 4, z >> 4); acts.push(['open', x >> 4, z >> 4]); } return w.get(x, y, z); };
  const obstacles = new ObstacleMap(w);
  const physics = new BlockPhysics(w, {
    onBlock: (x, y, z, id, before) => { news.push(['b', x, y, z, id]); if (before !== undefined) news.push(['x', x, y, z, before]); },
    onFall: (x, y, z, to, id, origin) => news.push(['f', x, y, z, to, id, origin]),
  });
  const lava = new Lava(w, (x, y, z, id) => { news.push(['b', x, y, z, id]); physics.notify(x, y, z); }, { random: () => Math.random() });
  const water = new WaterSimulator(w, { onBatch: (list) => news.push(['B', list]) });
  const leafFall = new LeafFall(w, (list) => {
    news.push(['B', list.map((l) => l.slice(0, 4))]);
    for (const [x, y, z, , leaf] of list) { physics.notify(x, y, z); news.push(['x', x, y, z, leaf]); }
  }, () => Math.random());
  w.onChange = (x, y, z, before, after) => { obstacles.onBlockChange(x, y, z, before, after); lava.change(x, y, z, before, after); water.onBlockChange(x, y, z, before, after); };
  const X = Math.floor(w.spawn.x), Z = Math.floor(w.spawn.z), cx = X >> 4, cz = Z >> 4;
  const top = (x, z) => { let y = 122; while (y > 1 && !B.SOLID[look(x, y - 1, z)]) y--; return y; };
  const some = () => { let r = below(total); return mix.find((m) => (r -= m[1]) < 0)[0]; };
  const any = () => (below(6) ? some() : pick([slabs, slabs, torches, plants, roots, logs, leaves][below(7)]));
  const Y = w.gen.offset + 57, L = 9, arena = name.startsWith('полигон');
  const steps = [];
  let clock = 1000, targets = [];
  const count = { b: 0, B: 0, x: 0, f: 0 }, kinds = new Set();
  for (let i = 0; i < run.steps; i++) {
    const dt = below(5) ? 0.25 : Math.round((0.02 + plan() * 0.9) * 1e4) / 1e4;
    acts = [];
    news = [];
    const put = (x, y, z, id) => {
      const cur = look(x, y, z), ok = w.set(x, y, z, id);
      acts.push(['set', x, y, z, id, ok]);
      if (ok) physics.notify(x, y, z);
      if (ok && B.LOG_KIND[cur] && !B.LOG_KIND[id]) { leafFall.logGone(x, y, z); acts.push(['log', x, y, z]); }
    };
    const load = (r0, r1) => {
      for (let x = cx - r1; x <= cx + r1; x++) for (let z = cz - r1; z <= cz + r1; z++) if (Math.max(Math.abs(x - cx), Math.abs(z - cz)) >= r0) {
        water.onChunkLoaded(x, z, w.chunk(x, z)); lava.load(x, z); physics.scanChunk(x, z, clock);
        const mine = obstacles.chunkCells(x, z); // как их отдают игроку
        acts.push(['load', x, z, mine]);
      }
    };
    if (i === 0) load(0, arena ? 1 : 2);
    if (i === 130 && !arena) load(3, 3);
    if (arena && i === 0) {
      for (let x = -L; x <= L; x++) for (let z = -L; z <= L; z++) for (let y = 0; y < 6; y++) {
        const id = y === 0 ? (below(40) ? STONE : SAND) : y === 1 ? (below(3) ? AIR : any()) : below(5) ? AIR : any();
        if (id) { const ok = w.set(X + x, Y + y, Z + z, id); acts.push(['raw', X + x, Y + y, Z + z, id, ok]); }
      }
    } else if (arena && below(3) === 0) {
      for (let k = below(4); k >= 0; k--) put(X + below(2 * L + 1) - L, Y + 1 + below(6), Z + below(2 * L + 1) - L, below(3) ? any() : AIR);
    } else if (name === 'склон' && i % 6 === 0 && i < 330) {
      const x = X + below(60) - 30, z = Z + below(60) - 30, y = top(x, z);
      if (i < 200) { const id = below(3) ? WATER : C.lava; put(x, y, z, id); targets.push([x, y, z]); }
      else { const t = targets.shift(); if (t) put(...t, AIR); }
      if (below(3) === 0) put(x, y - 1, z, AIR);
    } else if (name === 'пещеры' && i % 4 === 0) {
      // Копаем рядом с жидкостями под землёй
      for (let k = 0; k < 400; k++) {
        const x = (cx - 2) * 16 + below(80), z = (cz - 2) * 16 + below(80), y = 2 + below(50), id = look(x, y, z);
        if (!B.isLava(id) && !(below(6) === 0 && B.isWater(id))) continue;
        const [dx, dy, dz] = pick([[1, 0, 0], [-1, 0, 0], [0, 0, 1], [0, 0, -1], [0, -1, 0]]);
        for (let s = 1; s < 5; s++) if (B.SOLID[look(x + dx * s, y + dy * s, z + dz * s)] && y + dy * s > 0) put(x + dx * s, y + dy * s, z + dz * s, AIR);
        break;
      }
    } else if (name === 'лес' && i % 5 === 0 && i < 200) {
      for (let k = 0; k < 300; k++) {
        const x = (cx - 2) * 16 + below(80), z = (cz - 2) * 16 + below(80), h = w.gen.column(x, z).h, y = h + 1 + below(9);
        if (!B.LOG_KIND[look(x, y, z)]) continue;
        for (let q = y - 9; q < y + 12; q++) if (B.LOG_KIND[look(x, q, z)] && below(12)) put(x, q, z, AIR);
        if (below(4) === 0) put(x, y, z, logs[0]);
        if (below(4) === 0) put(x + 1, y + 1, z, leaves[0]);
        break;
      }
    }
    if (i === run.steps - 1) { leafFall.finish(); acts.push(['finish']); }
    clock += dt * 1000;
    physics.tick(clock); leafFall.tick(dt); water.tick(dt); lava.tick(dt);
    for (const e of news) { count[e[0]]++; if (e[0] === 'b') kinds.add(B.BLOCKS[e[4]].name); if (e[0] === 'x') kinds.add('−' + B.BLOCKS[e[4]].name); }
    steps.push([dt, acts, news, water.pending, lava.pending, w.modCount, obstacles.takeDirty(), peek()]);
  }
  runs.push({ name, level, steps });
  const waters = steps.reduce((k, s) => k + s[2].filter((e) => e[0] === 'B').reduce((q, e) => q + e[1].length, 0), 0);
  console.log(`${name}: воды и листьев ${waters}, лавы и кактусов ${count.b}, упало ${count.f}, сломалось ${count.x}, в очереди под конец ${water.pending} и ${lava.pending}, построек ${steps.reduce((k, s) => k + s[6].length, 0)}; ${[...kinds].join(' ').slice(0, 300)}`);
}
fs.rmSync(root, { recursive: true });
saveJson('land.json.gz', { runs });
