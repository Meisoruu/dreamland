// Эталон вещей на земле и мест гибели: падают, плавают, сливаются, их забирают, мир сохраняют и открывают.
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { mulberry32, sameTrig, saveJson, seedRandom, use, useServer } from './lib.mjs';
sameTrig();
const { WorldStore } = await useServer('world-store.mjs');
const { ItemEntities } = await useServer('item-entities.mjs');
const { Graves, takeAll } = await useServer('graves.mjs');
const { SimClock } = await useServer('sim-clock.mjs');
const { STONE, AIR, WATER, SAND, SOLID } = await use('blocks.js');
const { ITEMS, maxStack } = await use('items.js');
const { unpackInventory: unpackInv, packInventory: packInv, SLOTS } = await use('inventory.js');
const names = Object.keys(ITEMS), tools = names.filter((k) => ITEMS[k].tool);
const root = fs.mkdtempSync(path.join(os.tmpdir(), 'kubomir-golden-'));
const runs = [];
for (const [n, seed] of [21, 4242, 77].entries()) {
  const level = { seed, land: 2, trees: 2, caves: 3, flora: true, time: 10, players: {} }, dir = path.join(root, `w${n}`);
  fs.mkdirSync(dir);
  fs.writeFileSync(path.join(dir, 'level.json'), JSON.stringify(level));
  const w = new WorldStore(dir, { log: () => {} }), plan = mulberry32(seed + 1), below = (k) => Math.floor(plan() * k), pick = (l) => l[below(l.length)];
  const r3 = (v) => Math.round(v * 1000) / 1000, peek = seedRandom(seed + 2);
  let now = 5, news = [], items = new ItemEntities(w, { clock: () => now }), graves = new Graves(w, items, (nick, fresh) => news.push([nick, fresh ?? null]));
  const X = Math.floor(w.spawn.x), Z = Math.floor(w.spawn.z), top = (x, z) => { let y = 122; while (y > 1 && !SOLID[w.get(x, y - 1, z)]) y--; return y; };
  const few = ['stone', 'planks', 'wool'].filter((k) => ITEMS[k]);
  const stack = () => { const id = below(3) ? pick(few) : below(3) ? pick(names) : pick(tools); return { id, n: 1 + below(Math.min(20, maxStack(id))), ...(tools.includes(id) && below(2) ? { d: 1 + below(9) } : {}) }; };
  const steps = [];
  let peak = 0, merged = 0, saves = 0;
  for (let i = 0; i < 900; i++) {
    const dt = below(4) ? 0.05 : r3(0.01 + plan() * 0.2), acts = [];
    now += dt * (i > 600 ? 6 : 1);
    news = [];
    const x = X + below(9) - 4, z = Z + below(9) - 4, what = below(20);
    if (what < 6 || i === 300) for (let k = i === 300 ? 520 : 1 + below(3); k > 0; k--) {
      const st = stack(), a = [st, r3(x + plan()), top(x, z) + r3(plan() * 6), r3(z + plan()), r3(plan() * 9 - 4.5), r3(plan() * 9 - 3), r3(plan() * 9 - 4.5), pick([0.5, 1.5])];
      acts.push(['spawn', [st.id, st.n, st.d ?? 0], ...a.slice(1)]);
      items.spawn(...a.slice(0, 7), { delay: a[7] });
    } else if (what === 6 && below(2)) {
      const at = pick([{ x: x + 0.5, y: top(x, z), z: z + 0.5 }, { x: x + 0.5, y: -4, z: z + 0.5 }, { x, y: 119.5, z }]), list = Array.from({ length: below(8) }, stack), nick = pick(['Аня', 'Боря']);
      acts.push(['die', nick, at.x, at.y, at.z, list.map((s) => [s.id, s.n, s.d ?? 0])]);
      graves.add(nick, at, list);
    } else if (what < 9) {
      const y = top(x, z), p = [x, y - below(2), z, pick([AIR, WATER, STONE, SAND])];
      w.set(...p);
      acts.push(['set', ...p]);
    } else if (what === 9) for (const e of [...items.list.values()]) if (below(4) === 0) { items.remove(e.eid); acts.push(['take', e.eid]); }
    if (i === 450 || i === 800) {
      const saved = JSON.parse(JSON.stringify(graves.save()));
      if (i === 800) saved.push(null, { nick: 5 }, { nick: 'Х', x: 1, y: 500, z: 1, items: [] }, { nick: 'Х', x: 1, y: 50, z: 1, items: [['stone', 3], ['нет', 1], 7, ['stone', 0], ['stone', 5, 0, 'a', 1, 2]] }, { nick: 'Х', x: 1, y: 50, z: 1, items: [] });
      acts.push(['reload', saved]);
      items = new ItemEntities(w, { clock: () => now });
      graves = new Graves(w, items, (nick, fresh) => news.push([nick, fresh ?? null]));
      graves.load(saved);
      saves++;
    }
    const near = i % 200 < 150, before = items.list.size, { moved, gone } = items.step(dt, near ? undefined : () => false);
    merged += moved.length - new Set(moved).size;
    graves.refresh(new Set([...graves.list.keys()]));
    peak = Math.max(peak, items.list.size);
    let sum = 0;
    for (const e of items.list.values()) sum += e.x + e.y * 2 + e.z + e.vx + e.vy + e.vz + e.st.n + e.born + e.pickAt + (e.rest ? 1 : 0) + (e.grave ?? 0) * 3 + e.eid;
    steps.push([dt, now, near, acts, moved.map((e) => e.eid), gone, items.list.size, sum, i % 60 === 0 ? [...items.list.values()].map((e) => [e.eid, e.st.id, e.st.n, e.st.d ?? 0, e.x, e.y, e.z]) : null, news, ['Аня', 'Боря'].map((k) => graves.pack(k)), peek()]);
  }
  runs.push({ level, steps, end: graves.save() });
  console.log(`мир ${n}: вещей до ${peak}, слияний ${merged}, исчезло ${steps.reduce((k, s) => k + s[5].length, 0)}, мест гибели сейчас ${graves.list.size}`);
}
fs.rmSync(root, { recursive: true });
// Что остаётся от погибшего
const plan = mulberry32(5), takes = [];
for (let i = 0; i < 60; i++) {
  const raw = { s: Array.from({ length: SLOTS }, () => (plan() < 0.4 ? [names[Math.floor(plan() * names.length)], 1 + Math.floor(plan() * 5)] : 0)), c: plan() < 0.5 ? ['stone', 2] : 0 };
  const inv = unpackInv(raw), out = takeAll(inv);
  takes.push([raw, out.map((s) => [s.id, s.n]), packInv(inv)]);
}
// Часы: идут, стоят, время компьютера прыгает назад
const clock = new SimClock({ now: () => 1000 }), ticks = [];
let real = 1000;
for (let i = 0; i < 300; i++) {
  real += Math.floor(plan() * 80) - (plan() < 0.05 ? 500 : 0);
  const op = plan() < 0.1 ? 'pause' : plan() < 0.05 ? 'reset' : 'step', on = plan() < 0.5;
  const dt = op === 'pause' ? +clock.pause(on, real) : op === 'reset' ? (clock.reset(real), 0) : clock.step(real);
  ticks.push([op, on, real, dt, clock.now()]);
}
saveJson('drops.json.gz', { runs, takes, ticks });
