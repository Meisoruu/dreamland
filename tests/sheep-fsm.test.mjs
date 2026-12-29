// Овца: автомат состояний (веса, таймеры, дрёма, сон), реакции (взгляд игрока, удар → бег от источника),
// сеть отрезками пути (состояние, клип, цель, время начала) и отладочная команда /sheepstate.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import {
  createSheep, sheepStep, herdCenters, hurtSheep, looksAt, segmentPos, updateSegment, forceState,
  SHEEP, STATE_NAMES, STATE_WEIGHTS, STATE_TIMERS, FLEE_DIST, SEG_TOLERANCE,
} from '../game/js/sheep-logic.js';
import { GRASS, STONE } from '../game/js/blocks.js';
import { mulberry32 } from '../game/js/noise.js';
import { startServer, sleep } from './helpers.mjs';

const meadow = () => ({ get: (x, y, z) => (y < 9 ? STONE : y === 9 ? GRASS : 0) });
function run(sheep, secs, { phase = 0.25, players = [], from = 1000, seed = 3, onStep = () => {} } = {}) {
  const w = meadow(), rng = mulberry32(seed);
  for (let t = 0; t < secs; t += 0.1) {
    const centers = herdCenters(sheep);
    for (const sh of sheep) {
      sheepStep(sh, { world: w, dt: 0.1, phase, players, herd: centers.get(sh.herd), rng, events: [], clock: from + t });
      onStep(sh, from + t);
    }
  }
}

test('автомат: днём следующее состояние — по весам, со случайными таймерами; дрёма днём — редко и проходит сама', () => {
  const counts = {}, idleRuns = [];
  const sheep = Array.from({ length: 12 }, (_, i) => createSheep({ id: i + 1, x: 0.5 + i * 30, y: 10, z: 0.5 }));
  const prev = new Map(), since = new Map();
  run(sheep, 600, {
    onStep: (sh, t) => {
      const was = prev.get(sh.id);
      const name = sh.state === 'act' ? sh.actName : sh.state === 'sleep' ? 'nap' : sh.state;
      if (name !== was) {
        counts[name] = (counts[name] ?? 0) + 1;
        if (was === 'idle') idleRuns.push(t - since.get(sh.id));
        since.set(sh.id, t);
        prev.set(sh.id, name);
      }
    },
  });
  for (const k of ['walk', 'eat', 'yawn', 'stretch', 'nap']) assert.ok(counts[k] > 0, `${k}: ${JSON.stringify(counts)}`);
  // Чаще всего — бродить и есть, реже — зевнуть и потянуться, совсем редко — задремать (как в весах)
  assert.ok(counts.walk > counts.yawn && counts.eat > counts.stretch && counts.yawn > counts.nap, JSON.stringify(counts));
  assert.ok(STATE_WEIGHTS.nap < STATE_WEIGHTS.yawn && STATE_WEIGHTS.walk > STATE_WEIGHTS.idle);
  // Постоять — случайное время (разное), в пределах таймера
  assert.ok(new Set(idleRuns.map((v) => v.toFixed(1))).size > 5);
  // Дрёма проходит сама (по таймеру) — овца встаёт
  const sh = createSheep({ id: 99, x: 0.5, y: 10, z: 0.5 });
  forceState(sh, 'sleep', 0);
  assert.equal(sh.state, 'sleep');
  run([sh], STATE_TIMERS.nap[1] + 4, { seed: 9 });
  assert.notEqual(sh.state, 'sleep', 'проснулась');
});

test('ночью спят все (стадом), днём — только изредка дремлют', () => {
  const herd = Array.from({ length: 4 }, (_, i) => createSheep({ id: i + 1, x: 0.5 + i * 2, y: 10, z: 0.5, herd: 1 }));
  run(herd, 40, { phase: 0.75 });
  assert.ok(herd.every((s) => s.state === 'sleep' && s.clip === 'sleep'));
  const day = Array.from({ length: 4 }, (_, i) => createSheep({ id: i + 10, x: 0.5 + i * 2, y: 10, z: 0.5, herd: 2 }));
  let sleepy = 0, total = 0;
  run(day, 120, { onStep: (s) => { total++; if (s.state === 'sleep') sleepy++; } });
  assert.ok(sleepy / total < 0.25, `днём спят ${(100 * sleepy / total).toFixed(0)}% времени`);
});

test('заметила игрока, только если он рядом и смотрит на неё; отвернулся — снова своими делами', () => {
  const sh = createSheep({ id: 5, x: 0.5, y: 10, z: 0.5 });
  sh.timer = 99;
  // Игрок в 5 блоках к югу (+z), смотрит на овцу (на север: yaw 0 — взгляд в −z)
  const at = { id: 7, x: 0.5, y: 10, z: 5.5, sneak: false };
  assert.ok(looksAt({ ...at, yaw: 0, pitch: -0.2 }, sh) && !looksAt({ ...at, yaw: Math.PI, pitch: 0 }, sh));
  run([sh], 0.5, { players: [{ ...at, yaw: Math.PI, pitch: 0 }] });
  assert.notEqual(sh.state, 'alert', 'отвернулся — не замечает');
  run([sh], 0.5, { players: [{ ...at, yaw: 0, pitch: -0.2 }] });
  assert.equal(sh.state, 'alert');
  assert.equal(sh.clip, 'notice_player');
  assert.equal(sh.lookId, 7, 'смотрит на этого игрока');
  run([sh], 1.5, { players: [{ ...at, yaw: Math.PI, pitch: 0 }] });
  assert.notEqual(sh.state, 'alert');
});

test('удар: hurt, потом бег подальше от источника (цель — в FLEE_DIST блоков прочь)', () => {
  const sh = createSheep({ id: 3, x: 0.5, y: 10, z: 0.5 });
  hurtSheep(sh, 1, 2.5, 0.5, 500);
  assert.equal(sh.act, 'hurt');
  assert.ok(sh.target.x < sh.x - FLEE_DIST + 0.5, 'бежит прочь (на запад, удар — с востока)');
  const clips = [];
  run([sh], 3, { from: 500, onStep: (s) => clips.push(s.clip) });
  assert.equal(clips[0], 'hurt');
  assert.ok(clips.includes('panic_run'));
  assert.ok(Math.hypot(sh.x - 2.5, sh.z - 0.5) > 6, `убежала: ${Math.hypot(sh.x - 2.5, sh.z - 0.5).toFixed(1)} блока от источника`);
});

test('сеть отрезками: новый отрезок редко (не каждый шаг), а предсказание клиента не отходит от сервера дальше допуска', () => {
  const sheep = Array.from({ length: 6 }, (_, i) => createSheep({ id: i + 1, x: 0.5 + i * 3, y: 10, z: 0.5, herd: 1 }));
  let segs = 0, steps = 0, maxErr = 0;
  const players = [{ id: 1, x: 40, y: 10, z: 40, yaw: 0, pitch: 0, sneak: false }];
  run(sheep, 120, {
    players,
    onStep: (sh, clock) => {
      steps++;
      if (updateSegment(sh, clock)) segs++;
      const p = segmentPos(sh.seg, clock);
      maxErr = Math.max(maxErr, Math.hypot(p.x - sh.x, p.z - sh.z));
    },
  });
  assert.ok(maxErr <= SEG_TOLERANCE + 1e-6, `расхождение ${maxErr.toFixed(3)}`);
  assert.ok(segs / steps < 0.1, `новых отрезков — ${(100 * segs / steps).toFixed(1)}% шагов`);
});

test('сервер: в пакете — состояние, клип, начало, путь и взгляд; /sheepstate (только хост) включает состояние', async (t) => {
  const s = await startServer({ mode: 'creative' });
  t.after(() => s.stop());
  const host = await s.join('Пастух', { token: s.server.hostToken });
  const guest = await s.join('Гость');
  const p = host.welcome.pos;
  const [sh] = s.server.sheep.spawnHerd(p.x + 7, p.z, 1);
  await host.waitFor('sheep', (m) => m.list.some((e) => e[0] === sh.id), 3000);
  guest.send({ type: 'chat', text: '/sheepstate yawn' });
  assert.match((await guest.waitFor('chat', (m) => m.system && /хост/.test(m.text))).text, /только хост/);
  for (const name of ['eat', 'yawn', 'flee', 'sleep']) {
    host.send({ type: 'chat', text: `/sheepstate ${sh.id} ${name}` });
    await host.waitFor('chat', (m) => m.system && m.text.includes(`«${name}»`), 3000);
    const upd = await host.waitFor('sheep', (m) => m.list.some((e) => e[0] === sh.id && e[1] === STATE_NAMES.indexOf(name)), 3000);
    const e = upd.list.find((x) => x[0] === sh.id);
    assert.equal(e.length, 15);
    if (name === 'flee') assert.ok(e[11] === SHEEP.FLEE && Math.hypot(e[8] - e[4], e[9] - e[6]) > 1, 'бег: цель и скорость');
    await sleep(1100);
  }
  host.send({ type: 'chat', text: '/sheepstate нет' });
  assert.match((await host.waitFor('chat', (m) => m.system && /Нет состояния/.test(m.text))).text, /idle, walk/);
});
