// Ровное движение существ между снимками сервера (motion.js) и урон от падения овцам и врагам
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { Playback, Track } from '../game/js/motion.js';
import { landing } from '../game/js/fall.js';
import { Enemies } from '../server/enemies.mjs';
import { SheepManager } from '../server/sheep.mjs';
import { createSheep } from '../game/js/sheep-logic.js';
import { STONE, AIR, WATER } from '../game/js/blocks.js';
import { mulberry32 } from '../game/js/noise.js';
import { startServer } from './helpers.mjs';

// Существо идёт по x со скоростью speed(t); снимки каждые gap(n) с, приходят с опозданием late(n). Скорость на экране по кадрам
function watch({ speed, gap, late, seconds = 8, fps = 60 }) {
  const play = new Playback(), track = new Track(), out = { x: 0, y: 0, z: 0 }, packets = [], shown = [];
  let x = 0;
  for (let t = 0, n = 0; t < seconds; n++) {
    const g = gap(n);
    for (let q = 0; q < g; q += 0.001) x += speed(t + q) * 0.001;
    t += g;
    packets.push({ t, x, at: t + late(n) });
  }
  packets.sort((a, b) => a.at - b.at);
  let was = null;
  for (let now = 0; now < seconds - 0.5; now += 1 / fps) {
    play.step(1 / fps);
    while (packets.length && packets[0].at <= now) {
      const p = packets.shift();
      play.receive(p.t);
      track.push(p.t, p.x, 0, 0, play.at);
    }
    if (play.at === null) continue;
    track.read(play.at, 1 / fps, out);
    if (was !== null && now > 2) shown.push({ now, v: (out.x - was) * fps });
    was = out.x;
  }
  return shown;
}

test('снимки приходят неровно — существо идёт ровно, не замирает и не рвётся вперёд', () => {
  const rnd = mulberry32(5);
  const noisy = { gap: () => (rnd() < 0.5 ? 0.047 : 0.063), late: () => rnd() * 0.015 };
  for (const [name, o] of [['Windows', noisy], ['по 100 и 150 мс', { gap: (n) => (n % 2 ? 0.1 : 0.15), late: () => 0 }]]) {
    for (const fps of [60, 144]) {
      const bad = watch({ speed: () => 4, fps, ...o }).filter(({ v }) => v < 3 || v > 5);
      assert.equal(bad.length, 0, `${name}, ${fps} FPS: ${JSON.stringify(bad.slice(0, 3))}`);
    }
  }
});

test('далёкое существо сервер двигает реже — оно всё равно не топчется на месте', () => {
  const play = new Playback(), track = new Track(), out = { x: 0, y: 0, z: 0 };
  let was = null, worst = 0;
  for (let i = 0; i < 900; i++) {
    play.step(1 / 60);
    if (i % 4 === 0) { play.receive(i / 60); track.push(i / 60, Math.floor(i / 24) * 0.8, 0, 0, play.at); } // место меняется раз в 0,4 с
    track.read(play.at, 1 / 60, out);
    if (was !== null && i > 300) worst = Math.max(worst, (out.x - was) * 60);
    was = out.x;
  }
  assert.ok(worst < 3, `наибольшая скорость ${worst} при средней 2`);
});

test('остановилось — стоит там, где на сервере; перенесли далеко — сразу на месте', () => {
  const play = new Playback(), track = new Track(), out = {};
  const go = (from, to, x) => { for (let i = from; i < to; i++) { play.step(1 / 60); if (i % 4 === 0) { play.receive(i / 60); track.push(i / 60, x(i / 60), 5, 0, play.at); } track.read(play.at, 1 / 60, out); } };
  go(0, 60, (t) => t * 4);
  go(60, 180, () => 4);
  assert.ok(Math.abs(out.x - 4) < 0.01 && out.y === 5, `x ${out.x}`);
  go(180, 200, () => 40);
  assert.ok(Math.abs(out.x - 40) < 0.01);
});

// Пол до y = 10 (верх на 11); under — чем покрыт
const world = (extra = () => null) => ({
  difficulty: 'normal', mode: 'survival', time: 100, day: 1, seed: 1,
  get: (x, y, z) => extra(x, y, z) ?? (y <= 10 ? STONE : AIR), set: () => true,
});
const enemies = (w) => new Enemies(w, new SheepManager(w, { natural: false }), new Map(), { hurt() {}, sheep() {}, drop() {}, spawns: () => [] }, mulberry32(3));
function dropEnemy(kind, height, w = world()) {
  const e = enemies(world()), m = e.add(kind, { x: 0.5, y: 11, z: 0.5 });
  e.world = w;
  m.y += height;
  m.ground = false;
  const hp = m.hp;
  for (let i = 0; i < 80; i++) e.step(0.05, [{ id: 1, x: 8, y: 11, z: 8, yaw: 0, inv: { slots: [], worn: [] } }], false);
  return hp - m.hp;
}

test('враг: с 3 блоков без урона, с 4 — как у игрока; вода спасает', () => {
  assert.equal(dropEnemy('crag', 3), 0);
  assert.equal(dropEnemy('crag', 4), 1);
  assert.equal(dropEnemy('crag', 8), 5);
  assert.equal(dropEnemy('crag', 12, world((x, y) => (y === 11 || y === 12 ? WATER : null))), 0);
  assert.ok(dropEnemy('rustle', 30) >= 1); // насмерть
});

test('овца: падение отнимает здоровье и может убить, курица слетает без урона', () => {
  const fall = (height, kind = 0) => {
    const m = new SheepManager(world(), { natural: false }), got = [];
    m.list.set(1, Object.assign(createSheep({ id: 1, x: 0.5, y: 11 + height, z: 0.5, herd: 1, yaw: 0 }), { kind }));
    for (let i = 0; i < 80; i++) got.push(...m.step(0.1, [{ id: 1, x: 9, y: 11, z: 9, yaw: 0, pitch: 0 }], 0.25).fallen);
    return got.map((e) => e.n);
  };
  assert.deepEqual([fall(3), fall(4), fall(9), fall(9, 2)], [[], [1], [6], []]);
});

test('шагая по ступеням вниз, никто не ранится', () => {
  const w = world(), m = { x: 0, y: 20, z: 0 };
  let sum = 0;
  for (let y = 20; y >= 11; y--) { m.y = y; sum += landing({ get: (a, b) => (b < y ? STONE : AIR) }, m, true); }
  assert.equal(sum, 0);
  assert.ok(w);
});

test('сервер: овца и враг, упав с высоты, гибнут, и добыча выпадает как обычно', async (t) => {
  const s = await startServer({ mode: 'survival' });
  t.after(() => s.stop());
  const a = await s.join('А'), me = s.session(a), { sheep, enemies: foes } = s.server;
  const x = Math.floor(me.x) + 3, z = Math.floor(me.z) + 3;
  const [sh] = sheep.spawnHerd(x + 0.5, z + 0.5, 1);
  sh.y += 40;
  sh.top = undefined;
  await a.waitFor('sheepHit', (m) => m.id === sh.id);
  await a.waitFor('sheepGone', (m) => m.id === sh.id && m.dead);
  assert.ok([...s.server.items.list.values()].some((e) => e.st.id === 'mutton'));
  assert.ok(foes.summon(me, 'crag'));
  const m = [...foes.list.values()].at(-1);
  m.y += 60;
  m.ground = false;
  await a.waitFor('enemies', (p) => p.list.some((e) => e[0] === m.id && e[6] === 'Death'), 8000);
  assert.equal(m.hp, 0);
});
