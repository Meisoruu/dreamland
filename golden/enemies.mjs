// Эталон врагов: настоящие миры, ночь, лес, шахты и пещеры, стройка из заборов, воды и огня. Игроки ходят, крадутся,
// убегают, встают на столб, бьют; враги появляются сами и по команде. Каждый шаг — сумма всех чисел всех врагов,
// раз в 20 шагов — они сами. Погибшие — без места: в новой игре тело отлетает и падает, в прежней замирало.
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { mulberry32, sameTrig, saveJson, seedRandom, use, useServer } from './lib.mjs';
sameTrig();
const { WorldStore } = await useServer('world-store.mjs');
const { SheepManager } = await useServer('sheep.mjs');
const { Enemies } = await useServer('enemies.mjs');
const T = await useServer('enemy-terrain.mjs');
const B = await use('blocks.js');
const { IDs, F } = await use('farm-data.js');
const { HOME } = await use('home-models.js');
const { species, difficulty } = await use('enemy-config.js');
const { gearOf } = await use('inventory.js');
const { GEAR } = await use('gear.js');
const { ARMOR_START } = await use('inventory.js');
const { ITEMS } = await use('items.js');
const KINDS = Object.keys(species), LEVELS = Object.keys(difficulty);
const cloak = Object.keys(GEAR).find((k) => GEAR[k].sight < 1);
const hidden = { slots: [] };
hidden.slots[ARMOR_START + ITEMS[cloak].wear] = { id: cloak, n: 1 };
if (!(gearOf(hidden).sight < 1)) throw new Error('плащ не прячет');
const barrier = HOME.findIndex((h) => h?.barrier && !h.open), low = B.LOW.findIndex((v, i) => v > 0 && B.SOLID[i]);
const hay = F.findIndex((f) => f?.item === 'hay'), lava = B.BLOCKS.findIndex((b) => b?.name === 'lava'), leaves = B.LEAF_KIND.findIndex((v) => v);
if (Math.min(barrier, low, hay, leaves, lava) < 1) throw new Error('нет такого блока');
const root = fs.mkdtempSync(path.join(os.tmpdir(), 'kubomir-golden-'));
const r2 = (v) => Math.round(v * 1e6) / 1e6;
const STEPS = +(process.argv[3] ?? 1400), EVERY = +(process.argv[4] ?? 20);
const runs = [], probes = [];
const RUNS = [
  { name: 'ночь', seed: 4242, time: 270, place: 'land' },
  { name: 'шахта', seed: 7, time: 100, place: 'mine' },
  { name: 'пещера', seed: 90125, time: 380, place: 'cave' },
  { name: 'стройка', seed: 31337, time: 320, place: 'arena' },
];
for (const [n, run] of RUNS.entries()) {
  const { seed, place } = run;
  const level = { seed, land: 2, trees: 2, caves: 3, flora: true, time: run.time, players: {} };
  const dir = path.join(root, `w${n}`);
  fs.mkdirSync(dir);
  fs.writeFileSync(path.join(dir, 'level.json'), JSON.stringify(level));
  const w = new WorldStore(dir, { log: () => {} });
  const plan = mulberry32(seed + 9), below = (k) => Math.floor(plan() * k), pick = (l) => l[below(l.length)];
  const peek = seedRandom(seed + 2);
  const set = (x, y, z, b, list) => { if (w.set(x, y, z, b)) list?.push([x, y, z, b]); };
  const build = [], fires = new Map();
  const human = { ...species.dusk, r: 0.3, h: 1.8 };
  const feet = (x, z) => { let y = 122; while (y > 1 && !B.SOLID[w.get(x, y - 1, z)] && !B.LIQUID[w.get(x, y - 1, z)]) y--; return y; };
  let c = { x: Math.floor(w.spawn.x) + 0.5, y: Math.floor(w.spawn.y), z: Math.floor(w.spawn.z) + 0.5 };
  if (place === 'mine') {
    let mine = null;
    for (let r = 0; r < 12 && !mine; r++) for (let k = -r; k <= r && !mine; k++) mine = w.gen.planAt('mine', c.x + k * 96, c.z + r * 96);
    const { dir: d, frame } = mine.info;
    c = { x: mine.x + d[0] * (frame + 2) + 0.5, y: mine.y + 1, z: mine.z + d[1] * (frame + 2) + 0.5 };
  } else if (place === 'cave') {
    search: for (let r = 0; r < 60; r += 3) for (let a = 0; a < 6.28; a += 0.4) {
      const x = Math.floor(c.x + Math.cos(a) * r) + 0.5, z = Math.floor(c.z + Math.sin(a) * r) + 0.5, h = w.gen.column(Math.floor(x), Math.floor(z)).h;
      for (let y = h - 8; y > 12; y--) if (T.stand(w, human, x, y, z) && T.stand(w, human, x + 1, y, z) && T.stand(w, human, x, y, z + 1) && T.skyColumn(w, x, y, z) === 0) { c = { x, y, z }; break search; }
    }
  } else if (place === 'arena') {
    // Площадка над землёй: стены, заборы, столбы, ямы, вода, лава, кактус, сено, костры, плиты
    const Y = 100, X = Math.floor(c.x), Z = Math.floor(c.z);
    c = { x: X + 0.5, y: Y + 1, z: Z + 0.5 };
    for (let x = -20; x <= 20; x++) for (let z = -20; z <= 20; z++) set(X + x, Y, Z + z, B.STONE, build);
    for (let i = 0; i < 260; i++) {
      const x = X + below(41) - 20, z = Z + below(41) - 20;
      if (Math.abs(x - X) < 2 && Math.abs(z - Z) < 2) continue;
      const what = below(14);
      if (what < 5) for (let y = 1; y <= 1 + below(3); y++) set(x, Y + y, z, B.STONE, build);
      else if (what === 5) set(x, Y, z, B.AIR, build);
      else if (what === 6) set(x, Y, z, B.WATER, build);
      else if (what === 7 && below(3) === 0) set(x, Y, z, lava, build);
      else if (what === 8) set(x, Y + 1, z, barrier, build);
      else if (what === 9) set(x, Y + 1, z, low, build);
      else if (what === 10) set(x, Y + 1, z, B.CACTUS, build);
      else if (what === 11) set(x, Y + 1, z, hay, build);
      else if (what === 12 && fires.size < 3) { set(x, Y + 1, z, B.CAMPFIRE_LIT, build); fires.set(`${x},${Y + 1},${z}`, { x, y: Y + 1, z }); }
      else set(x, Y + 1, z, leaves, build);
    }
  }
  const X = Math.floor(c.x) >> 4, Z = Math.floor(c.z) >> 4, sheep = new SheepManager(w, { random: () => Math.random(), simNow: () => 0 });
  for (let cx = X - 6; cx <= X + 6; cx++) for (let cz = Z - 6; cz <= Z + 6; cz++) { w.chunk(cx, cz); sheep.onChunk(cx, cz); }
  // Ночью — у стада: Шорохи охотятся и на овец
  const lamb = ['land', 'arena'].includes(place) && [...sheep.list.values()].filter((a) => !a.kind).sort((a, b) => T.distance(a, c) - T.distance(b, c))[0];
  if (lamb && place === 'land') c = { x: lamb.x, y: lamb.y, z: lamb.z };
  let clock = 50, events = [];
  const spawns = place === 'arena' ? [{ x: c.x + 500, y: 60, z: c.z }] : [w.spawn];
  const e = new Enemies(w, sheep, fires, {
    drop: (m, items) => items.length && events.push(['drop', m.id, items.map((i) => [i.id, i.n])]),
    hurt: (m, p, dmg, x, z, power) => events.push(['hurt', m.kind, p.id, dmg, x, z, power]),
    sheep: (m, sh, dmg) => {
      const at = [sh.x, sh.y, sh.z], r = sheep.hit(sh.id, dmg, m.x, m.z, clock);
      if (r) events.push(['sheep', sh.id, ...at, !!r.dead]);
    },
    spawns: () => spawns,
  });
  const players = [1, 2].map((id) => ({ id, ...c, x: c.x + id - 1, yaw: 0, sneak: false, crouch: false, inv: null, goal: null, speed: 4 }));
  for (const p of players) Object.assign(p, T.settle(w, human, p) ?? c);
  const steps = [], hand = (s) => [s.x, s.y, s.z, s.yaw, s.sneak, s.crouch, gearOf(s.inv).sight, s.id];
  const row = (m) => [m.x, m.y, m.z, m.yaw, m.vy, m.kx, m.kz, m.vx, m.vz, m.hp, m.age, m.target, m.serial, m.far, m.skip, m.stuck || 0, m.route.length];
  let kills = 0, most = 0, seen = new Set(), states = new Set(), hits = 0;
  const dead = new Set();
  for (let i = 0; i < STEPS; i++) {
    const dt = below(4) ? 0.1 : r2(0.03 + plan() * 0.2), acts = [];
    clock += dt;
    events = [];
    w.time += dt * 2;
    if (w.time >= 600) { w.time -= 600; w.day++; }
    const list = [...e.list.values()], alive = list.filter((m) => m.hp);
    for (const p of players) {
      if (!p.goal || below(50) === 0) {
        const m = below(3) ? pick(alive) : null, a = plan() * 6.28, r = 4 + plan() * 12;
        p.goal = m ? { x: m.x, z: m.z, m } : { x: p.x + Math.sin(a) * r, z: p.z + Math.cos(a) * r };
        p.sneak = below(4) === 0;
        p.crouch = p.sneak && below(2) === 0;
        p.inv = below(5) === 0 ? hidden : null;
        p.speed = [0, 2, 4.3, 5.6][below(4)];
      }
      if (p.goal.m) Object.assign(p.goal, { x: p.goal.m.x, z: p.goal.m.z });
      const dx = p.goal.x - p.x, dz = p.goal.z - p.z, d = Math.hypot(dx, dz) || 1, go = Math.min(p.speed * dt, 0.9);
      const q = d > 1.2 && go ? T.settle(w, human, { x: r2(p.x + (dx / d) * go), y: p.y, z: r2(p.z + (dz / d) * go) }) : null;
      if (q) Object.assign(p, { x: q.x, y: q.y, z: q.z });
      else if (go && d > 1.2) p.goal = null;
      p.yaw = r2(Math.atan2(-dx, -dz) + (below(9) ? 0 : 2));
    }
    // Игроки ушли от стада подальше, Шорохи остались с овцами
    const hunt = lamb && i % 350 >= 250;
    if (hunt) for (const s of players) { s.goal = { x: s.x, z: s.z }; s.speed = 0; }
    const p = pick(players), what = hunt ? 99 : below(100), m = pick(alive);
    const box = (q) => alive.some((o) => q[0] + 1 > o.x - 1 && q[0] < o.x + 1 && q[2] + 1 > o.z - 1 && q[2] < o.z + 1 && q[1] < o.y + 3 && q[1] + 1 > o.y);
    let res = null;
    if (lamb && i % 350 === 250) {
      // На площадку перенесли овец, к ним — Шорохов, а игроки отошли далеко в сторону
      if (place === 'arena') for (const a of [...sheep.list.values()].filter((a) => !a.kind).slice(0, 5)) {
        const q = T.settle(w, human, { x: c.x + below(15) - 7, y: c.y, z: c.z + below(15) - 7 });
        if (q) { Object.assign(a, q); acts.push(['lamb', a.id, ...Object.values(q)]); }
      }
      Object.assign(p, c, { goal: { x: c.x, z: c.z } });
      for (let k = 0; k < 3; k++) { acts.push(['summon', 'rustle', hand(p)]); res = e.summon(p, 'rustle'); }
    } else if (lamb && i % 350 === 251) for (const s of players) { s.x = c.x + (s.id === 1 ? 45 : -45); s.z = c.z; }
    if (what < 14 && m) {
      const near = alive.filter((o) => Math.hypot(o.x - p.x, o.y - p.y, o.z - p.z) < 4), o = pick(near) ?? (below(4) ? null : m), dmg = 1 + below(7);
      if (o) { acts.push(['hit', o.id, dmg, hand(p)]); res = e.hit(o, dmg, p); hits += res; }
    } else if ((what === 14 || (what < 24 && alive.length < 4)) && !list.some((o) => !o.hp && T.distance(o, p) < 9)) {
      // Рядом с погибшим не вызываем: тело лежит там, где его в новой игре уже нет, и заняло бы место
      const kind = lamb && place === 'land' && below(2) ? 'rustle' : pick(KINDS);
      acts.push(['summon', kind, hand(p)]);
      res = e.summon(p, kind);
    } else if (what === 24) { // под игроком вырос столб
      const [x, y, z] = [Math.floor(p.x), Math.round(p.y), Math.floor(p.z)];
      for (let k = 0; k < 3; k++) { set(x, y + k, z, B.STONE); acts.push(['set', x, y + k, z, B.STONE]); }
      p.y = y + 3;
      p.speed = 0;
      p.goal = { x: p.x + 9, z: p.z };
    } else if (what === 25 || what === 26) {
      const q = [Math.floor(p.x) + below(7) - 3, Math.round(p.y) + below(2), Math.floor(p.z) + below(7) - 3];
      const under = players.some((s) => Math.abs(s.x - q[0] - 0.5) < 1 && Math.abs(s.z - q[2] - 0.5) < 1);
      if (!under && !box(q)) { const b = pick([B.STONE, B.AIR, B.AIR, B.WATER, IDs.wheat?.[3] ?? B.AIR]); set(...q, b); acts.push(['set', ...q, b]); }
      acts.push(['noise', ...q, 21]);
      e.noise({ x: q[0], y: q[1], z: q[2] }, 21);
    } else if (what === 27) {
      acts.push(['noise', p.x, p.y, p.z, 15]);
      e.noise(p, 15);
    } else if (what === 28 && below(6) === 0) {
      const key = pick(LEVELS);
      acts.push(['level', key]);
      e.setLevel(key);
    } else if (what === 29 && below(4) === 0) {
      e.aggressive = !e.aggressive;
      acts.push(['aggressive', e.aggressive]);
    } else if (what === 30 && below(5) === 0) {
      w.mode = w.mode === 'creative' ? 'survival' : 'creative';
      acts.push(['creative', w.mode === 'creative']);
    } else if (what === 31 && below(3) === 0) { // перенёсся
      const q = T.settle(w, human, { ...c, x: c.x + below(5) - 2 });
      if (q) Object.assign(p, q, { goal: null });
    } else if (what === 32 && below(3) === 0) {
      const far = { x: c.x + 100, y: c.y, z: c.z };
      Object.assign(p, { ...far, away: true, goal: { x: p.x + 200, z: p.z } });
    } else if (what === 33 && m) {
      acts.push(['lift', m.id]);
      m.y += 6;
      if (!T.free(w, m.c, m.x, m.y, m.z)) { m.y -= 6; acts.pop(); }
      else m.ground = false;
    }
    if (i % 70 === 69 && e.aggressive === false) { e.aggressive = true; acts.push(['aggressive', true]); }
    if (i % 90 === 89) { if (w.mode === 'creative') { w.mode = 'survival'; acts.push(['creative', false]); } if (w.difficulty === 'peaceful') { e.setLevel('hard'); acts.push(['level', 'hard']); } }
    for (const s of players) if (s.away && below(120) === 0) { Object.assign(s, c, { away: false, goal: null }); }
    // Как на сервере: враги держат самих игроков, а не их копии
    const active = i % 200 < 190 ? players : players.slice(0, 1);
    sheep.step(dt, active.map((s) => ({ ...s, pitch: 0 })), w.time / 600, clock);
    const natural = i % 300 < 260;
    e.step(dt, active, natural);
    const now = [...e.list.values()];
    for (const o of now) { seen.add(o.kind + (o.armed ? '+меч' : '')); states.add(o.state); if (!o.hp && !dead.has(o.id)) { dead.add(o.id); kills++; } }
    most = Math.max(most, now.length);
    let sum = 0;
    for (const o of now) sum += o.id * 3 + o.state.length + (o.hp ? row(o).reduce((a, v) => a + v, 0) : o.age);
    const detail = i % EVERY === 0 ? now.map((o) => [o.id, o.kind, o.armed, o.state, ...(o.hp ? row(o) : [])]) : null;
    const packet = i % 100 === 50 ? { ...e.packet(active[0], i % 200 === 50), ms: 0 } : null;
    steps.push([dt, r2(w.time), w.day, active.map(hand), natural, acts, res, events, now.length, sum, peek(), detail, packet]);
    w.time = r2(w.time);
  }
  // Глазами врагов: видимость, свет, где стоять, путь, шаг тела
  const list = [];
  const spot = () => { const s = pick([c, ...players]); return { x: r2(s.x + plan() * 14 - 7), y: below(2) ? s.y + below(5) - 2 : r2(s.y + plan() * 5 - 2), z: r2(s.z + plan() * 14 - 7) }; };
  const arr = (q) => (q ? [q.x, q.y, q.z] : null);
  for (let i = 0; i < 1500; i++) {
    const a = spot(), b = spot(), kind = below(KINDS.length), s = species[KINDS[kind]], sky = below(15), ha = r2(plan() * 2), hb = r2(plan() * 2);
    const from = T.settle(w, s, a), to = T.settle(w, s, b);
    const route = from && to && i % 3 === 0 ? T.path(w, { ...from, c: s }, to) : null;
    const m = { ...(from ?? a), c: s, vy: below(3) ? 0 : r2(plan() * 12 - 8), ground: below(2) === 0 }, vx = r2(plan() * 12 - 6), vz = r2(plan() * 12 - 6), dt = r2(0.02 + plan() * 0.08), before = [...arr(m), m.vy, m.ground];
    T.move(w, m, dt, vx, vz);
    list.push([arr(a), arr(b), kind, sky, ha, hb, T.visible(w, a, b, ha, hb), T.skyColumn(w, a.x, a.y, a.z), T.lit(w, a, sky, fires.values()), T.free(w, s, a.x, a.y, a.z), T.free(w, s, a.x, a.y, a.z, true), arr(from), arr(to),
      from && to ? T.clear(w, s, from, to) : null, route && [route.map(arr), !!route.reached], before, vx, vz, dt, [...arr(m), m.vy, m.ground]]);
  }
  const bones = [];
  if (place === 'mine') for (let i = 0; i < 12; i++) {
    const at = { x: c.x + below(900) - 450, y: c.y, z: c.z + below(900) - 450 };
    bones.push([arr(at), e.bones.near(at, 150).map((q) => [q.key, q.x, q.y, q.z, q.yaw])]);
  }
  runs.push({ name: run.name, seed, level, build, fires: [...fires.values()].map(arr), spawns: spawns.map(arr), center: [X, Z], steps, probes: list, bones, slain: e.bones.save(), difficulty: w.difficulty });
  console.log(`${run.name}: врагов сразу до ${most}, всего ${e.next - 1} (${[...seen].join(', ')}), погибло ${kills}, ударов ${hits}, состояния ${states.size}: ${[...states].join(' ')}, досталось игрокам ${steps.reduce((k, s) => k + s[7].filter((v) => v[0] === 'hurt').length, 0)}, овцам ${steps.reduce((k, s) => k + s[7].filter((v) => v[0] === 'sheep').length, 0)}, света ${list.filter((v) => v[8]).length}, путей ${list.filter((v) => v[14]).length}, груд ${bones.reduce((k, b) => k + b[1].length, 0)}`);
}
fs.rmSync(root, { recursive: true });
// Приёмы Камнеспина и медведь появились позже, и бой с ними другой. Новые записи — отдельным файлом; у медведя в той
// папке вместо шкуры Шорохов — bear_hide, как у нас:
//   node golden/enemies.mjs <папка новой прежней игры> 1400 20 enemies-bear.json.gz
saveJson(process.argv[5] ?? 'enemies.json.gz', { kinds: KINDS, runs });
