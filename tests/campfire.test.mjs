// Костёр и кипячение на сервере: поставить из инвентаря, разжечь топливом (у всех горит), горит по таймеру и гаснет,
// кипячение (готово, отошёл, погас), отказ читерским пакетам, после загрузки мира костры не горят;
// жажда сохраняется в мире и сбрасывается при возрождении.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { startServer, sleep, groundNearSpawn } from './helpers.mjs';
import { CAMPFIRE, CAMPFIRE_LIT } from '../game/js/blocks.js';
import { SURVIVAL } from '../game/js/config.js';
import { unpackInventory } from '../game/js/inventory.js';

const st = (id, n = 1) => ({ id, n });
let seq = 0;
async function act(bot, msg) {
  const n = ++seq;
  bot.send({ type: 'use', seq: n, ...msg });
  return unpackInventory(await bot.waitFor('inv', (m) => m.ack === n));
}
const count = (inv, id) => [...inv.slots, inv.cursor].reduce((n, x) => n + (x?.id === id ? x.n : 0), 0);

// Место для костра: над землёй соседнего с точкой появления столбца (рукой достать, у костра стоять)
function fireSpot(s) {
  const g = groundNearSpawn(s.world);
  return { x: g.x, y: g.y + 1, z: g.z };
}

test('костёр: поставить из руки; палкой — разгорелся у всех, палка потрачена; топливо кончилось — погас у всех', async (t) => {
  const s = await startServer({ mode: 'survival', survival: { fire: { fuel: { stick: 0.6 } } } });
  t.after(() => s.stop());
  const a = await s.join('Костровой');
  const b = await s.join('Сосед');
  const ses = s.session(a);
  ses.inv.slots[0] = st('campfire');
  ses.inv.slots[1] = st('stick', 3);
  const p = fireSpot(s);
  a.send({ type: 'set', ...p, b: 'campfire', slot: 0 });
  await b.waitFor('block', (m) => m.x === p.x && m.y === p.y && m.z === p.z && m.b === 'campfire');
  assert.equal(s.world.get(p.x, p.y, p.z), CAMPFIRE);
  assert.equal(ses.inv.slots[0], null, 'костёр ушёл из руки');

  const inv = await act(a, { act: 'fuel', ...p, slot: 1 });
  assert.equal(count(inv, 'stick'), 2);
  await b.waitFor('block', (m) => m.x === p.x && m.b === 'campfire_lit');
  assert.equal(s.world.get(p.x, p.y, p.z), CAMPFIRE_LIT);
  const t0 = Date.now();
  await b.waitFor('block', (m) => m.x === p.x && m.b === 'campfire', 3000);
  const burned = (Date.now() - t0) / 1000;
  assert.ok(burned > 0.3 && burned < 1.6, `горел ${burned.toFixed(2)} с при топливе 0.6 с`);
  assert.equal(s.world.get(p.x, p.y, p.z), CAMPFIRE);
});

test('костёр: запас горения складывается, но не больше maxBurn; почти полный топливо не берёт', async (t) => {
  const s = await startServer({ mode: 'survival', survival: { fire: { fuel: { log: 4 }, maxBurn: 10 } } });
  t.after(() => s.stop());
  const a = await s.join('Дровосек');
  const ses = s.session(a);
  ses.inv.slots[0] = st('log', 5);
  const p = fireSpot(s);
  s.world.set(p.x, p.y, p.z, CAMPFIRE);
  let inv;
  for (let i = 0; i < 3; i++) inv = await act(a, { act: 'fuel', ...p, slot: 0 });
  assert.equal(count(inv, 'log'), 2, 'три бревна: 4 + 4 + 2 (до 10 с)');
  inv = await act(a, { act: 'fuel', ...p, slot: 0 });
  assert.equal(count(inv, 'log'), 2, 'полный костёр бревно не взял');
  const f = s.server.surv.fires.get(p.x, p.y, p.z);
  const left = (f.until - s.server.simClock.now()) / 1000;
  assert.ok(left > 9 && left <= 10, `запас ${left.toFixed(1)} с`);
});

test('кипячение: на горящем костре грязная → чистая; отошёл — сброс «far»; погас — сброс «fire»', async (t) => {
  const s = await startServer({ mode: 'survival', survival: { fire: { boilTime: 0.4, fuel: { stick: 60 } } } });
  t.after(() => s.stop());
  const a = await s.join('Кашевар');
  const ses = s.session(a);
  ses.inv.slots[0] = st('stick', 2);
  ses.inv.slots[2] = st('bottle_dirty', 3);
  const p = fireSpot(s);
  s.world.set(p.x, p.y, p.z, CAMPFIRE);
  await act(a, { act: 'fuel', ...p, slot: 0 });

  await act(a, { act: 'boil', ...p, slot: 2 });
  const start = await a.waitFor('boil', (m) => m.state === 'start');
  assert.equal(start.dur, 0.4);
  await a.waitFor('boil', (m) => m.state === 'done', 2000);
  const inv = unpackInventory(await a.waitFor('inv'));
  assert.equal(count(inv, 'bottle_dirty'), 2);
  assert.equal(count(inv, 'bottle_clean'), 1);

  // Отошёл дальше boilRange — сброс (позицию сдвигаем на сервере: сеть здесь не важна)
  await act(a, { act: 'boil', ...p, slot: 2 });
  await a.waitFor('boil', (m) => m.state === 'start');
  const home = { x: ses.x, z: ses.z };
  ses.x += 12;
  assert.equal((await a.waitFor('boil', (m) => m.state !== 'start', 2000)).reason, 'far');
  Object.assign(ses, home);

  // Погас (сломали и поставили снова — без горения) — сброс
  await act(a, { act: 'boil', ...p, slot: 2 });
  await a.waitFor('boil', (m) => m.state === 'start');
  s.world.set(p.x, p.y, p.z, CAMPFIRE);
  assert.equal((await a.waitFor('boil', (m) => m.state !== 'start', 2000)).reason, 'fire');
  assert.equal(count(ses.inv, 'bottle_dirty'), 2, 'сброшенное кипячение бутылку не тратит');
});

test('читерские пакеты: топливо издалека и не топливом, кипятить не грязную и на негоревшем, ставить горящий костёр', async (t) => {
  const s = await startServer({ mode: 'survival' });
  t.after(() => s.stop());
  const a = await s.join('Хитрец');
  const ses = s.session(a);
  const p = fireSpot(s);
  s.world.set(p.x, p.y, p.z, CAMPFIRE);
  ses.inv.slots[0] = st('stick', 2);
  ses.inv.slots[1] = st('dirt', 5);
  ses.inv.slots[2] = st('bottle_clean');
  ses.inv.slots[3] = st('bottle_dirty');
  ses.inv.slots[4] = st('campfire');

  const home = { x: ses.x, z: ses.z };
  ses.x += 20; // далеко
  let inv = await act(a, { act: 'fuel', ...p, slot: 0 });
  assert.equal(count(inv, 'stick'), 2);
  Object.assign(ses, home);
  inv = await act(a, { act: 'fuel', ...p, slot: 1 }); // земля — не топливо
  assert.equal(count(inv, 'dirt'), 5);
  assert.equal(s.world.get(p.x, p.y, p.z), CAMPFIRE);
  await act(a, { act: 'boil', ...p, slot: 3 }); // костёр не горит
  await act(a, { act: 'fuel', ...p, slot: 0 });
  await act(a, { act: 'boil', ...p, slot: 2 }); // бутылка уже чистая
  await act(a, { act: 'boil', ...p, slot: 7 }); // пустая ячейка
  await act(a, { act: 'boil', x: p.x + 0.5, y: p.y, z: p.z, slot: 3 }); // не целые координаты
  await a.expectNone('boil', () => true, 300);
  // Горящий костёр поставить нельзя: такого блока в руке не бывает
  a.send({ type: 'set', x: p.x + 1, y: p.y, z: p.z, b: 'campfire_lit', slot: 4 });
  await a.waitFor('block', (m) => m.x === p.x + 1 && m.y === p.y && m.z === p.z); // откат
  assert.notEqual(s.world.get(p.x + 1, p.y, p.z), CAMPFIRE_LIT);
});

test('после перезапуска мира горящий костёр загружается погасшим, горящих костров нет', async () => {
  const s = await startServer({ mode: 'survival' });
  const p = fireSpot(s);
  s.world.set(p.x, p.y, p.z, CAMPFIRE_LIT);
  await s.stop({ keepDir: true });
  const s2 = await startServer({ dir: s.dir, mode: 'survival' });
  try {
    assert.equal(s2.world.get(p.x, p.y, p.z), CAMPFIRE);
    const a = await s2.join('Утро');
    await a.chunks([[Math.floor(p.x / 16), Math.floor(p.z / 16)]]);
    assert.equal(s2.server.surv.fires.size, 0);
  } finally {
    await s2.stop();
  }
});

test('жажда хранится в мире у каждого игрока (после перезапуска та же), при возрождении — полная', async () => {
  const s = await startServer({ mode: 'survival', survival: { thirst: { secondsPerUnit: 0.05 } } });
  const a = await s.join('Путник');
  await sleep(500);
  const th = s.session(a).needs.thirst;
  assert.ok(th < SURVIVAL.thirst.max - 3, `жажда ${th}`);
  a.ws.close();
  await sleep(200);
  await s.stop({ keepDir: true });
  const s2 = await startServer({ dir: s.dir, mode: 'survival' });
  try {
    const b = await s2.join('Путник');
    assert.ok(Math.abs(b.welcome.needs.th - th) < 1.5, `после перезапуска ${b.welcome.needs.th}, было ${th}`);
    b.send({ type: 'respawn' });
    await b.waitFor('respawned');
    const n = await b.waitFor('needs', (m) => m.th === SURVIVAL.thirst.max);
    assert.equal(n.ps, 0);
  } finally {
    await s2.stop();
  }
});
