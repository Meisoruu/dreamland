// Эталон стад и хозяйства: настоящий мир, игроки ходят рядом, кормят, доят, бьют, бросают яйца; трава съедается
// и растёт, детёныши взрослеют. Часы фермы идут впятеро быстрее, чтобы всё успело случиться.
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { mulberry32, sameTrig, saveJson, seedRandom, use, useServer } from './lib.mjs';
sameTrig();
const { WorldStore } = await useServer('world-store.mjs');
const { SheepManager } = await useServer('sheep.mjs');
const { Stock } = await useServer('stock.mjs');
const { IDs, F } = await use('farm-data.js');
const { DIRT, GRASS } = await use('blocks.js');
const { ITEMS } = await use('items.js');
const { STATE_NAMES } = await use('sheep-logic.js');
const DAY = 600, FEEDS = [null, 'wheat', 'seeds', 'bucket', 'egg'];
if (FEEDS.some((f) => f && !ITEMS[f])) throw new Error('нет такого предмета');
const root = fs.mkdtempSync(path.join(os.tmpdir(), 'kubomir-golden-'));
const r2 = (v) => Math.round(v * 1e6) / 1e6;
const runs = [];
for (const [n, seed] of [4242, 90125, 7].entries()) {
  const level = { seed, land: 2, trees: 2, caves: 3, flora: true, time: 30, players: {} };
  const dir = path.join(root, `w${n}`);
  fs.mkdirSync(dir);
  fs.writeFileSync(path.join(dir, 'level.json'), JSON.stringify(level));
  const w = new WorldStore(dir, { log: () => {} });
  const plan = mulberry32(seed + 5), below = (k) => Math.floor(plan() * k);
  const peek = seedRandom(seed + 1);
  let now = 0;
  let m = new SheepManager(w, { random: () => Math.random(), simNow: () => now });
  // Стада — по чанкам, как их открывает игрок
  const herds = [], X = Math.floor(w.spawn.x / 16), Z = Math.floor(w.spawn.z / 16);
  for (let cx = X - 9; cx <= X + 9; cx++) for (let cz = Z - 9; cz <= Z + 9; cz++) {
    const h = m.onChunk(cx, cz);
    if (h.length) herds.push([cx, cz, h.map((a) => a.id)]);
  }
  const first = [...m.list.values()].find((a) => a.kind === (n + 1) % 3) ?? m.list.values().next().value;
  let log = [];
  const farm = {
    clock: 0, weather: 0, troughs: new Set(), w, h: {},
    io: { around: (p, e) => log.push(['egg', e.id, e.x, e.y, e.z, e.vx, e.vy, e.vz]) },
    get: (p) => w.get(...p), set: (p, b) => w.set(...p, b),
    fx: (p, name) => log.push(['fx', p, name]),
    drop: (p, st) => log.push(['drop', p, st[0].id, st[0].n]),
    spend: (s, slot, out = null) => log.push(['spend', slot, out]),
  };
  const server = { sheep: m, farm };
  const stock = new Stock(server);
  // Кормушки у первого стада, полные
  const ground = (x, z) => { let y = 122; while (y > 1 && !w.get(x, y - 1, z)) y--; return y; };
  const troughs = [];
  for (const [dx, dz] of [[2, 1], [-3, 2]]) {
    const x = Math.floor(first.x) + dx, z = Math.floor(first.z) + dz, p = [x, ground(x, z), z];
    w.set(...p, IDs.trough[4]);
    farm.troughs.add(p.join());
    troughs.push(p);
  }
  // Игроки: идут к выбранному животному, с едой в руке, иногда крадучись
  const players = [1, 2, 3].map((id) => ({ id, x: first.x + id * 3, y: first.y, z: first.z + 4, yaw: 0, pitch: 0, sneak: false, feed: null, goal: null }));
  const steps = [];
  let clock = 100;
  for (let i = 0; i < 1500; i++) {
    const dt = below(5) ? 0.1 : 0.05 + plan() * 0.15, acts = [];
    now += dt * 1000;
    clock += dt;
    farm.clock += dt * 5;
    farm.weather = i > 700 && i < 900 ? 4 : 0;
    for (const p of players) {
      if (!p.goal || below(60) === 0) {
        const near = [...m.list.values()].filter((a) => Math.hypot(a.x - first.x, a.z - first.z) < 60);
        p.goal = near[below(near.length)] ?? first;
        p.sneak = below(3) === 0;
        p.speed = below(4) ? 1.5 : 5;
        p.feed = p.goal.kind === 1 && below(2) ? 'bucket' : FEEDS[below(4)];
      }
      const dx = p.goal.x - p.x, dz = p.goal.z - p.z, d = Math.hypot(dx, dz), go = d > 2.5 ? p.speed * dt : 0;
      p.x = r2(p.x + (dx / (d || 1)) * go);
      p.z = r2(p.z + (dz / (d || 1)) * go);
      p.y = ground(Math.floor(p.x), Math.floor(p.z));
      p.yaw = r2(Math.atan2(-dx, -dz));
    }
    log = [];
    const some = () => { const l = [...m.list.keys()]; return l[below(l.length)]; };
    const hand = players[below(3)];
    const s = { x: hand.x, y: hand.y, z: hand.z, yaw: hand.yaw, pitch: -0.4 + plan() * 0.8, crouch: hand.sneak };
    const what = below(60), mate = hand.goal?.id;
    let res = null;
    if (what < 14 || (what < 30 && i % 300 < 60)) {
      const item = what < 13 ? hand.feed : 'egg', op = item === 'egg' ? 'throw' : 'feed';
      acts.push([op, s, item, mate]);
      stock.action(s, { op, id: mate, slot: 3 }, item);
    } else if (what === 58 && below(2)) {
      const id = some(), dmg = 1 + below(5);
      acts.push(['hit', id, dmg, s.x, s.z]);
      res = m.hit(id, dmg, s.x, s.z, clock)?.dead ?? null;
    } else if (what === 57) {
      const id = some(), name = STATE_NAMES[below(STATE_NAMES.length)];
      acts.push(['state', id, name]);
      res = m.setState(id, name);
    } else if (what === 56) {
      const id = some(), sh = m.list.get(id);
      acts.push(['shear', id]);
      sh.sheared = true;
    } else if (what === 55 && mate && m.list.has(mate)) {
      acts.push(['lift', mate]); // подбросить: упадёт с высоты
      m.list.get(mate).y += 7;
    }
    if (i % 400 === 399) {
      // Мир закрыли и открыли: стада — из сохранения
      const saved = JSON.parse(JSON.stringify(m.save()));
      acts.push(['reload', saved]);
      m = new SheepManager(w, { random: () => Math.random(), simNow: () => now });
      m.load(saved);
      server.sheep = stock.m = m;
      for (const p of players) p.goal = null;
    }
    const seen = players.map((p) => ({ id: p.id, x: p.x, y: p.y, z: p.z, yaw: p.yaw, pitch: p.pitch, sneak: p.sneak, feed: p.feed }));
    stock.step(dt, seen);
    const { eaten, grown, fallen } = m.step(dt, seen, (clock % DAY) / DAY, clock);
    for (const e of fallen) {
      const a = m.list.get(e.id);
      if (a) m.hit(e.id, e.n, a.x - Math.sin(a.yaw) * 0.1, a.z - Math.cos(a.yaw) * 0.1, clock);
    }
    for (const p of eaten) w.set(...p, DIRT);
    for (const p of grown) w.set(...p, GRASS);
    steps.push([dt, clock, farm.clock, farm.weather >= 4, seen.map((p) => [p.x, p.y, p.z, p.yaw, p.sneak, FEEDS.indexOf(p.feed)]), acts, res, log, eaten, grown, fallen.map((e) => [e.id, e.n]), m.changed(), peek()]);
  }
  const all = [...m.list.values()];
  runs.push({ seed, level, herds, center: [X, Z], troughs, steps, end: m.save(), trough: troughs.map((p) => w.get(...p)) });
  console.log(`seed ${seed}: стад ${herds.length}, в конце ${all.length} животных, детёнышей ${all.filter((a) => a.parents).length}, яиц брошено ${stock.serial}, съедено ${steps.reduce((k, s) => k + s[8].length, 0)}, заросло ${steps.reduce((k, s) => k + s[9].length, 0)}, упало ${steps.reduce((k, s) => k + s[10].length, 0)}, кормушки ${troughs.map((p) => F[w.get(...p)]?.state)}, снесли яиц ${steps.reduce((k, s) => k + s[7].filter((e) => e[0] === 'drop').length, 0)}, подоили ${steps.reduce((k, s) => k + s[7].filter((e) => e[2] === 'milk').length, 0)}`);
}
fs.rmSync(root, { recursive: true });
saveJson('flock.json.gz', { feeds: FEEDS, runs });
