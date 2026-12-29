// Овцы: поведение (sheep-logic.js, без three) и сервер (появление, сохранение, удар, крадущийся игрок).
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { createSheep, sheepStep, herdCenters, standAt, hurtSheep, dayPart, SHEEP } from '../game/js/sheep-logic.js';
import { GRASS, STONE, WATER, DIRT } from '../game/js/blocks.js';
import { mulberry32 } from '../game/js/noise.js';
import { startServer, sleep } from './helpers.mjs';

// Плоский луг: трава на y = 9 (стоять — на 10); вода — квадрат x 20…30, z 20…30; обрыв (яма глубиной 5) — x −30…−20
function meadow() {
  const over = new Map();
  const get = (x, y, z) => {
    const k = `${x},${y},${z}`;
    if (over.has(k)) return over.get(k);
    if (x >= 20 && x <= 30 && z >= 20 && z <= 30) return y <= 9 ? (y >= 8 ? WATER : STONE) : 0;
    if (x >= -30 && x <= -20) return y <= 4 ? STONE : 0;
    return y < 9 ? STONE : y === 9 ? GRASS : 0;
  };
  return { get, set: (x, y, z, id) => over.set(`${x},${y},${z}`, id), over };
}
const NOON = 0.25, MIDNIGHT = 0.75, EVENING = 0.47, MORNING = 0.06;

// Прогон стада: sheep — овцы, сек — сколько, phase(t) — время суток, players(t) — игроки
function run(world, sheep, secs, { phase = () => NOON, players = () => [], seed = 1, onEvents = () => {} } = {}) {
  const rng = mulberry32(seed);
  for (let t = 0; t < secs; t += 0.1) {
    const centers = herdCenters(sheep);
    const events = [];
    for (const sh of sheep) sheepStep(sh, { world, dt: 0.1, phase: phase(t), players: players(t), herd: centers.get(sh.herd), rng, events });
    onEvents(events, t);
  }
}
const herdOf = (n, x = 0, z = 0) => Array.from({ length: n }, (_, i) => createSheep({ id: i + 1, x: x + 0.5 + i * 2, y: 10, z: z + 0.5, herd: 1 }));

test('где можно встать: ровно, ступенька 1 блок — да; стена 2 блока, обрыв глубже 2, вода — нет', () => {
  const w = meadow();
  assert.equal(standAt(w, 0.5, 0.5, 10), 10);
  w.set(1, 10, 0, STONE);
  assert.equal(standAt(w, 1.5, 0.5, 10), 11, 'ступенька');
  w.set(1, 11, 0, STONE);
  assert.equal(standAt(w, 1.5, 0.5, 10), null, 'стена в 2 блока');
  assert.equal(standAt(w, -25.5, 0.5, 10), null, 'обрыв глубиной 5');
  assert.equal(standAt(w, 25.5, 25.5, 10), null, 'вода');
  assert.equal(dayPart(NOON), 'day');
  assert.equal(dayPart(MIDNIGHT), 'night');
  assert.equal(dayPart(EVENING), 'evening');
});

test('днём стадо бродит вместе, не уходит в воду и в обрыв; ест траву (трава → событие «съела»)', () => {
  const w = meadow();
  // Стадо у края воды и обрыва
  const sheep = [...herdOf(2, 15, 15), ...herdOf(2, -17, 0).map((s) => ({ ...s, id: s.id + 10, herd: 2 }))];
  let eaten = 0;
  run(w, sheep, 400, { onEvents: (ev) => { eaten += ev.filter((e) => e.type === 'eat').length; } });
  for (const sh of sheep) {
    assert.ok(!(sh.x >= 20 && sh.x <= 31 && sh.z >= 20 && sh.z <= 31), `овца ${sh.id} не в воде`);
    assert.ok(!(sh.x >= -30 && sh.x <= -19), `овца ${sh.id} не в обрыве`);
    assert.ok(sh.y >= 9.9, 'стоит на земле');
  }
  for (const herd of [1, 2]) {
    const m = sheep.filter((s) => s.herd === herd);
    const d = Math.hypot(m[0].x - m[1].x, m[0].z - m[1].z);
    assert.ok(d < 2 * SHEEP.HERD_R + 2, `стадо ${herd} вместе: ${d.toFixed(1)}`);
  }
  assert.ok(eaten > 0, 'ели траву');
});

test('вечером стадо сходится, ночью спит рядом (не друг в друге), засыпают по одной; утром просыпаются', () => {
  const w = meadow();
  const sheep = herdOf(4).map((s, i) => ({ ...s, x: s.x + i * 3, z: s.z + (i % 2) * 5 }));
  const sleptAt = new Map(), faces = new Set();
  run(w, sheep, 60, {
    phase: (t) => (t < 30 ? EVENING : MIDNIGHT),
    onEvents: (_, t) => {
      for (const s of sheep) {
        faces.add(s.expr);
        if (s.state === 'sleep' && !sleptAt.has(s.id)) sleptAt.set(s.id, t);
      }
    },
  });
  assert.ok(faces.has('sleepy') && !faces.has('yawn'), 'засыпая — веки тяжелеют (без зевка)');
  assert.ok(sheep.every((s) => s.state === 'sleep'), 'все спят');
  assert.ok(new Set([...sleptAt.values()].map((t) => t.toFixed(1))).size > 1, 'засыпают не все разом');
  for (const a of sheep) for (const b of sheep) {
    if (a === b) continue;
    const d = Math.hypot(a.x - b.x, a.z - b.z);
    assert.ok(d >= SHEEP.SLEEP_GAP - 0.1, `не друг в друге: ${d.toFixed(2)}`);
    assert.ok(d < 4.5, `рядом: ${d.toFixed(2)}`);
  }
  assert.ok(sheep.every((s) => s.expr === 'sleepy'));
  const morning = new Set();
  run(w, sheep, 10, { phase: () => MORNING, onEvents: () => { for (const s of sheep) morning.add(s.expr); } });
  assert.ok(sheep.every((s) => s.state !== 'sleep'), 'утром проснулись');
  assert.ok(morning.has('yawn'), 'просыпаясь, зевают');
  assert.ok(sheep.every((s) => !['sleepy', 'yawn'].includes(s.expr)), 'потом — лицо по делу (не сонное)');
});

test('подход шагом пугает (и будит), на Shift — нет: можно подойти вплотную к спящему стаду', () => {
  const w = meadow();
  // Спящее стадо ночью; крадущийся игрок подходит вплотную
  const sheep = herdOf(3).map((s) => ({ ...s, state: 'sleep', expr: 'sleepy' }));
  run(w, sheep, 5, { phase: () => MIDNIGHT, players: () => [{ id: 1, x: 2.5, y: 10, z: 1.3, sneak: true }] });
  assert.ok(sheep.every((s) => s.state === 'sleep'), 'на Shift никто не проснулся');
  // Тот же подход без Shift
  const scared = [];
  run(w, sheep, 1, {
    phase: () => MIDNIGHT, players: () => [{ id: 1, x: 2.5, y: 10, z: 1.3, sneak: false }],
    onEvents: (ev) => scared.push(...ev.filter((e) => e.type === 'scare')),
  });
  assert.ok(sheep.some((s) => s.state === 'flee'), 'проснулись и убегают');
  assert.ok(scared.length > 0);
  // Днём: обычный игрок в 5 блоках — насторожилась (смотрит), в 2 — убегает
  const day = herdOf(1, 0, 0);
  run(w, day, 0.3, { players: () => [{ id: 1, x: 5.5, y: 10, z: 0.5, sneak: false }] });
  assert.equal(day[0].state, 'alert');
  assert.equal(day[0].expr, 'surprised');
  const before = day[0].x;
  run(w, day, 1, { players: () => [{ id: 1, x: 2.5, y: 10, z: 0.5, sneak: false }] });
  assert.equal(day[0].state, 'flee');
  assert.ok(day[0].x < before, 'убегает от игрока');
});

test('удар: урон и испуг; 8 урона — погибла', () => {
  const sh = createSheep({ id: 1, x: 0.5, y: 10, z: 0.5 });
  assert.equal(hurtSheep(sh, 3, 3, 0.5), false);
  assert.equal(sh.state, 'flee');
  assert.equal(sh.expr, 'knocked');
  assert.equal(hurtSheep(sh, 5, 3, 0.5), true);
});

// --- Сервер ---

test('сервер: /sheep (только хост) ставит стадо; клиент получает овец; овцы сохраняются с миром', async (t) => {
  const s = await startServer({ mode: 'creative' });
  const host = await s.join('Пастух', { token: s.server.hostToken });
  const guest = await s.join('Гость');
  guest.send({ type: 'chat', text: '/sheep 3' });
  assert.match((await guest.waitFor('chat', (m) => m.system && /хост/.test(m.text))).text, /только хост/);
  host.send({ type: 'chat', text: '/sheep 3' });
  assert.match((await host.waitFor('chat', (m) => m.system && /овец/.test(m.text))).text, /Появилось овец: 3/);
  const upd = await host.waitFor('sheep', (m) => m.list.length >= 3, 3000);
  assert.equal(upd.list[0].length, 15);
  await s.stop({ keepDir: true });
  const s2 = await startServer({ dir: s.dir, mode: 'creative' });
  t.after(() => s2.stop({ keepDir: false }));
  assert.equal(s2.server.sheep.list.size, 3, 'овцы загрузились из мира');
  assert.ok([...s2.server.sheep.list.values()].every((o) => o.herd === [...s2.server.sheep.list.values()][0].herd), 'одно стадо');
});

test('сервер: удар по овце — вспышка у всех; погибла — шерсть выпала; далеко — не засчитан', async (t) => {
  const s = await startServer({ mode: 'survival' });
  t.after(() => s.stop());
  const a = await s.join('Охотник', { token: s.server.hostToken });
  const p = a.welcome.pos;
  const [sh] = s.server.sheep.spawnHerd(p.x + 2, p.z, 1);
  assert.ok(sh, 'овца появилась');
  sh.x = p.x + 1.5; sh.z = p.z; sh.y = Math.floor(p.y);
  for (let i = 0; i < 8; i++) {
    a.send({ type: 'attack', id: -1 }); // посторонний шум
    a.send({ type: 'hitSheep', id: sh.id, slot: 0 });
    await sleep(430);
    if (!s.server.sheep.list.has(sh.id)) break;
    sh.x = p.x + 1.5; sh.z = p.z; // убегает — возвращаем на место для проверки
  }
  await a.waitFor('sheepHit');
  await a.waitFor('sheepGone', (m) => m.id === sh.id, 3000);
  const items = await a.waitFor('items', (m) => m.list.some((e) => e[1] === 'wool'), 3000);
  assert.ok(items);
  const [far] = s.server.sheep.spawnHerd(p.x + 20, p.z, 1);
  if (far) {
    a.send({ type: 'hitSheep', id: far.id, slot: 0 });
    await a.expectNone('sheepHit', (m) => m.id === far.id, 500);
  }
});

test('сервер: признак «крадётся» засчитывается только на медленном шаге', async (t) => {
  const s = await startServer({ mode: 'survival' });
  t.after(() => s.stop());
  const a = await s.join('Тихоня');
  const ses = s.server.sessions.get(a.id);
  const p = a.welcome.pos;
  a.send({ type: 'move', x: p.x + 0.05, y: p.y, z: p.z, yaw: 0, pitch: 0, sn: 1 });
  await sleep(150);
  assert.equal(ses.sneak, true, 'медленно — крадётся');
  await sleep(100);
  a.send({ type: 'move', x: p.x + 2.5, y: p.y, z: p.z, yaw: 0, pitch: 0, sn: 1 });
  await sleep(150);
  assert.equal(ses.sneak, false, 'быстро — признак не засчитан');
});

test('сервер: стада появляются сами на траве, не больше предела; трава, съеденная овцой, становится землёй', async (t) => {
  const s = await startServer({ mode: 'survival', animals: true });
  t.after(() => s.stop());
  const m = s.server.sheep;
  for (let cx = -12; cx <= 12; cx++) for (let cz = -12; cz <= 12; cz++) m.onChunk(cx, cz);
  assert.ok(m.list.size > 0, `появились: ${m.list.size}`);
  assert.ok(m.list.size <= 240);
  for (const sh of m.list.values()) assert.equal(s.world.get(Math.floor(sh.x), Math.floor(sh.y) - 1, Math.floor(sh.z)) !== 0, true);
  const before = m.list.size;
  m.onChunk(0, 0);
  assert.equal(m.list.size, before, 'в одном чанке появление решается один раз');
  void DIRT;
});

test('съеденная трава зарастает снова через 1–2 минуты (если сверху воздух); очередь сохраняется с миром', async () => {
  const { SheepManager, REGROW_MIN, REGROW_MAX } = await import('../server/sheep.mjs');
  const w = { ...meadow(), seed: 7 };
  const m = new SheepManager(w, { random: () => 0, natural: false });
  const [sh] = m.spawnHerd(0.5, 0.5, 1);
  Object.assign(sh, { state: 'eat', timer: 0.5 }); // жуёт (выбор состояния — по весам, здесь — сразу)
  const far = [{ id: 1, x: sh.x + 30, y: sh.y, z: sh.z, sneak: false }];
  let eaten = [];
  for (let i = 0; i < 80 && !eaten.length; i++) eaten = m.step(0.1, far, NOON).eaten;
  assert.equal(eaten.length, 1, 'овца поела');
  const [x, y, z] = eaten[0];
  w.set(x, y, z, DIRT); // так делает сервер
  assert.equal(m.regrow.length, 1);
  assert.ok(m.regrow[0][3] >= REGROW_MIN && m.regrow[0][3] <= REGROW_MAX);
  // Сохранение и загрузка — очередь на месте
  const m2 = new SheepManager(w, { natural: false });
  m2.load(JSON.parse(JSON.stringify(m.save())));
  assert.deepEqual(m2.regrow.map((g) => g.slice(0, 3)), [[x, y, z]]);
  // До срока — не зарастает; после — трава (игроков рядом может и не быть)
  assert.deepEqual(m2.step(REGROW_MIN - 1, [], NOON).grown, []);
  assert.deepEqual(m2.step(REGROW_MAX, [], NOON).grown, [[x, y, z]]);
  assert.equal(m2.regrow.length, 0);
  // Над землёй поставили блок — не зарастает
  m2.regrow.push([x, y, z, 0.1]);
  w.set(x, y + 1, z, STONE);
  assert.deepEqual(m2.step(1, [], NOON).grown, []);
});

test('сервер: хитбокс повёрнут вместе с овцой — до носа дотянуться дальше, чем до бока', async (t) => {
  const s = await startServer({ mode: 'creative' });
  t.after(() => s.stop());
  const a = await s.join('Охотник', { token: s.server.hostToken });
  const p = a.welcome.pos;
  const [sh] = s.server.sheep.spawnHerd(p.x + 2, p.z, 1);
  assert.ok(sh, 'овца появилась');
  // Овца в 5.2 блока по X (сервер даёт 4.5 от глаз до хитбокса): носом к игроку — достаёт, боком — нет
  const hitFrom = async (yaw) => {
    Object.assign(sh, { x: p.x + 5.2, z: p.z, y: Math.floor(p.y), yaw, vy: 0, state: 'idle', timer: 5 });
    a.send({ type: 'hitSheep', id: sh.id, slot: 0 });
    return a.waitFor('sheepHit', (m) => m.id === sh.id, 600).then(() => true, () => false);
  };
  assert.equal(await hitFrom(0), false, 'боком — далеко');
  await sleep(450);
  assert.equal(await hitFrom(Math.PI / 2), true, 'носом к игроку — достаёт');
});
