// Вода на сервере: набрать бутылкой (озеро — грязная, родник — чистая), выпить (удерживать holdTime; грязная
// травит с шансом), глотки пустой рукой (родник, обычная, морская), отказы по дальности, блоку, ячейке и времени,
// частота действий, рука у других (act), отравление у других (fx), творческий режим.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { startServer, sleep, groundNearSpawn } from './helpers.mjs';
import { WATER, SPRING_WATER } from '../game/js/blocks.js';
import { SEA_LEVEL } from '../game/js/config.js';
import { unpackInventory, packInventory } from '../game/js/inventory.js';

const st = (id, n = 1) => ({ id, n });
const DRINK = { holdTime: 0.3, sipTime: 0.2, lag: 0 };
const POISON = { duration: 1, damageEvery: 0.2 };
let seq = 0;

// Действие use с номером → инвентарь из ответа inv с этим ack (ответ приходит и при отказе)
async function act(bot, msg) {
  const n = ++seq;
  bot.send({ type: 'use', seq: n, ...msg });
  return unpackInventory(await bot.waitFor('inv', (m) => m.ack === n));
}
const snapshot = (ses) => unpackInventory(packInventory(ses.inv));
const count = (inv, id) => [...inv.slots, inv.cursor].reduce((n, x) => n + (x?.id === id ? x.n : 0), 0);

// Вода рядом с игроком — вместо верхнего блока земли соседнего столбца (столбец не над океанским дном)
function waterNear(s, id = WATER) {
  const g = groundNearSpawn(s.world);
  assert.ok(s.world.gen.column(g.x, g.z).cont >= 0, 'обычная вода, не морская');
  s.world.set(g.x, g.y, g.z, id);
  return { x: g.x, y: g.y, z: g.z };
}

// Ближайший к точке появления столбец над океанским дном с водой на уровне моря
function seaNear(world) {
  const sx = Math.floor(world.spawn.x), sz = Math.floor(world.spawn.z);
  for (let r = 0; r < 3000; r += 8) {
    const steps = Math.max(1, Math.floor(r / 4));
    for (let k = 0; k < steps; k++) {
      const a = (k / steps) * Math.PI * 2;
      const x = Math.round(sx + Math.cos(a) * r), z = Math.round(sz + Math.sin(a) * r);
      const col = world.gen.column(x, z);
      if (col.cont < 0 && col.h < SEA_LEVEL - 1 && world.get(x, SEA_LEVEL, z) === WATER) return { x, y: SEA_LEVEL, z };
    }
  }
  throw new Error('Моря рядом нет — смените TEST_SEED');
}

test('набрать воду: озеро — грязная, родник — чистая, опустевшая ячейка — туда же; не вода, далеко, без бутылки — отказ', async (t) => {
  const s = await startServer({ mode: 'survival' });
  t.after(() => s.stop());
  const a = await s.join('Водонос');
  const ses = s.session(a);
  ses.inv.slots[0] = st('bottle', 3);
  const w = waterNear(s, WATER);
  let inv = await act(a, { act: 'fill', ...w, slot: 0 });
  assert.deepEqual(inv.slots[0], st('bottle', 2));
  assert.deepEqual(inv.slots[1], st('bottle_dirty'));
  s.world.set(w.x, w.y, w.z, SPRING_WATER);
  inv = await act(a, { act: 'fill', ...w, slot: 0 });
  assert.deepEqual(inv.slots[0], st('bottle', 1));
  assert.deepEqual(inv.slots[2], st('bottle_clean'));
  inv = await act(a, { act: 'fill', ...w, slot: 0 }); // последняя пустая: набранная — в ту же ячейку
  assert.deepEqual(inv.slots[0], st('bottle_clean'));
  assert.deepEqual(inv.slots[2], st('bottle_clean'));
  assert.deepEqual(inv, snapshot(ses), 'клиенту — то же, что у сервера');

  // Отказы: инвентарь не меняется, ответ inv всё равно приходит
  ses.inv.slots[3] = st('bottle', 2);
  ses.inv.slots[12] = st('bottle', 1);
  const before = snapshot(ses);
  s.world.set(w.x + 9, w.y, w.z, WATER);
  const ground = { x: Math.floor(s.spawn.x), y: Math.floor(s.spawn.y) - 1, z: Math.floor(s.spawn.z) };
  for (const [why, msg] of [
    ['без пустой бутылки в руке', { ...w, slot: 0 }],
    ['не вода (блок под ногами)', { ...ground, slot: 3 }],
    ['вода далеко', { x: w.x + 9, y: w.y, z: w.z, slot: 3 }],
    ['координаты не целые', { x: w.x + 0.5, y: w.y, z: w.z, slot: 3 }],
    ['ячейка не на панели', { ...w, slot: 12 }],
    ['ячейки нет', { ...w }],
  ]) {
    assert.deepEqual(await act(a, { act: 'fill', ...msg }), before, why);
  }
});

test('выпить грязную (random 0): +6 жажды, пустая бутылка; отравление — needs, harm poison, fx у других; рука у других', async (t) => {
  const s = await startServer({ mode: 'survival', random: () => 0, survival: { drink: DRINK, poison: POISON } });
  t.after(() => s.stop());
  const a = await s.join('Пьющий');
  const b = await s.join('Сосед');
  const ses = s.session(a);
  ses.inv.slots[0] = st('bottle_dirty', 2);
  ses.needs.thirst = 10;
  a.send({ type: 'useStart', act: 'drink', slot: 0 });
  assert.equal((await b.waitFor('act', (m) => m.id === a.id)).a, 'drink', 'другие видят, что пьёт');
  await sleep(350);
  const n = ++seq;
  a.send({ type: 'use', act: 'drink', slot: 0, seq: n });
  const needs = await a.waitFor('needs', (m) => m.ps > 0);
  assert.ok(Math.abs(needs.th - 16) < 0.2, `жажда ${needs.th}`);
  assert.equal(needs.on, true);
  assert.equal(needs.ps, POISON.duration);
  const inv = unpackInventory(await a.waitFor('inv', (m) => m.ack === n));
  assert.deepEqual(inv.slots[0], st('bottle_dirty'));
  assert.deepEqual(inv.slots[1], st('bottle'), 'ячейка не опустела — пустая бутылка рядом');
  assert.equal((await b.waitFor('act', (m) => m.id === a.id)).a, null, 'допил — рука опустилась');
  assert.equal((await b.waitFor('fx', (m) => m.id === a.id)).poison, true);
  const c = await s.join('Новичок');
  assert.equal(c.welcome.players.find((p) => p.id === a.id).poison, true, 'новичок видит отравленного');
  assert.deepEqual(await a.waitFor('harm'), { type: 'harm', amount: 1, cause: 'poison', floor: 1 });
  assert.equal((await b.waitFor('fx', (m) => m.id === a.id, 3000)).poison, false, 'выздоровел');
  await a.waitFor('needs', (m) => m.ps === 0);
  assert.ok(!a.inbox.some((m) => m.type === 'fx' && m.id === a.id), 'о себе fx не приходит');
});

test('выпить: грязная с random 0.99 — без отравления, чистая — никогда (даже с random 0)', async (t) => {
  let r = 0.99;
  const s = await startServer({ mode: 'survival', random: () => r, survival: { drink: DRINK, poison: POISON } });
  t.after(() => s.stop());
  const a = await s.join('Осторожный');
  const b = await s.join('Сосед');
  const ses = s.session(a);
  ses.inv.slots[0] = st('bottle_dirty');
  ses.inv.slots[1] = st('bottle_clean');
  ses.needs.thirst = 5;
  await a.waitFor('needs', (m) => m.th === 5); // сервер заметил новое значение
  const drink = async (slot) => {
    a.send({ type: 'useStart', act: 'drink', slot });
    await sleep(350);
    const n = ++seq;
    a.send({ type: 'use', act: 'drink', slot, seq: n });
    const inv = unpackInventory(await a.waitFor('inv', (m) => m.ack === n));
    return { needs: await a.waitFor('needs'), inv }; // needs — после питья (приходит раньше inv)
  };
  let res = await drink(0);
  assert.equal(res.needs.ps, 0);
  assert.ok(Math.abs(res.needs.th - 11) < 0.2);
  assert.deepEqual(res.inv.slots[0], st('bottle'), 'опустевшая ячейка — пустая бутылка туда же');
  r = 0;
  res = await drink(1);
  assert.equal(res.needs.ps, 0, 'чистая не травит');
  assert.ok(Math.abs(res.needs.th - 17) < 0.2);
  assert.deepEqual([res.inv.slots[0], res.inv.slots[1]], [st('bottle'), st('bottle')]);
  await b.expectNone('fx', (m) => m.id === a.id, 300);
});

test('выпить: без начала, раньше holdTime, после useStop, не из той ячейки — отказ; начатое не теряется от раннего', async (t) => {
  const s = await startServer({ mode: 'survival', random: () => 0.99, survival: { drink: DRINK } });
  t.after(() => s.stop());
  const a = await s.join('Торопыга');
  const b = await s.join('Сосед');
  const ses = s.session(a);
  ses.inv.slots[0] = st('bottle_clean', 3);
  ses.needs.thirst = 5;
  const before = snapshot(ses);
  assert.deepEqual(await act(a, { act: 'drink', slot: 0 }), before, 'без useStart');
  a.send({ type: 'useStart', act: 'drink', slot: 0 });
  assert.deepEqual(await act(a, { act: 'drink', slot: 0 }), before, 'сразу — раньше holdTime');
  await sleep(350);
  assert.deepEqual(await act(a, { act: 'drink', slot: 1 }), before, 'не та ячейка');
  assert.deepEqual((await act(a, { act: 'drink', slot: 0 })).slots[0], st('bottle_clean', 2), 'дождался — выпил');
  a.send({ type: 'useStart', act: 'drink', slot: 0 });
  await sleep(350);
  a.send({ type: 'useStop' });
  assert.deepEqual((await act(a, { act: 'drink', slot: 0 })).slots[0], st('bottle_clean', 2), 'отпустил — не выпил');
  // Начать с пустой ячейки нельзя — рука у других не поднимается
  b.clearInbox();
  a.send({ type: 'useStart', act: 'drink', slot: 5 });
  await b.expectNone('act', (m) => m.id === a.id && m.a === 'drink', 300);
  assert.equal(ses.use, null);
});

test('глотки пустой рукой: родник безопасен, обычная вода травит (random 0); слишком часто или не пустой рукой — отказ', async (t) => {
  const s = await startServer({ mode: 'survival', random: () => 0, survival: { drink: DRINK, poison: POISON } });
  t.after(() => s.stop());
  const a = await s.join('Путник');
  const b = await s.join('Сосед');
  const ses = s.session(a);
  ses.needs.thirst = 10;
  await a.waitFor('needs', (m) => m.th === 10);
  const w = waterNear(s, SPRING_WATER);
  a.send({ type: 'useStart', act: 'sip', ...w, slot: 0 });
  assert.equal((await b.waitFor('act', (m) => m.id === a.id)).a, 'drink');
  await sleep(250);
  a.send({ type: 'use', act: 'sip', ...w });
  let n = await a.waitFor('needs');
  assert.ok(Math.abs(n.th - 11) < 0.2, `глоток +1: ${n.th}`);
  assert.equal(n.ps, 0, 'родник не травит');
  a.send({ type: 'use', act: 'sip', ...w }); // сразу же — слишком часто
  await a.expectNone('needs', () => true, 120);
  await sleep(150);
  a.send({ type: 'use', act: 'sip', x: w.x + 1, y: w.y, z: w.z }); // не тот блок, что в useStart
  await a.expectNone('needs', () => true, 100);
  a.send({ type: 'use', act: 'sip', ...w });
  n = await a.waitFor('needs');
  assert.ok(Math.abs(n.th - 12) < 0.2);

  s.world.set(w.x, w.y, w.z, WATER); // теперь обычная вода
  await sleep(250);
  a.send({ type: 'use', act: 'sip', ...w });
  n = await a.waitFor('needs');
  assert.ok(n.ps > 0, 'обычная вода травит');
  assert.ok(Math.abs(n.th - 13) < 0.2);
  assert.equal((await b.waitFor('fx', (m) => m.id === a.id)).poison, true);

  ses.inv.slots[0] = st('dirt'); // в руке что-то появилось
  await sleep(250);
  a.clearInbox();
  a.send({ type: 'use', act: 'sip', ...w });
  await a.expectNone('needs', (m) => m.th > 13.2, 200);
  a.send({ type: 'useStop' });
  assert.equal((await b.waitFor('act', (m) => m.id === a.id && m.a === null)).a, null);
});

test('глоток морской воды (над океанским дном) сушит: −1 жажды и не травит', async (t) => {
  const s = await startServer({ mode: 'survival', random: () => 0, survival: { drink: DRINK } });
  t.after(() => s.stop());
  const a = await s.join('Моряк');
  const ses = s.session(a);
  const sea = seaNear(s.world);
  Object.assign(ses, { x: sea.x + 0.5, y: sea.y + 1, z: sea.z + 0.5 }); // над водой
  ses.needs.thirst = 10;
  await a.waitFor('needs', (m) => m.th === 10);
  a.send({ type: 'useStart', act: 'sip', ...sea, slot: 0 });
  await sleep(250);
  a.send({ type: 'use', act: 'sip', ...sea });
  const n = await a.waitFor('needs');
  assert.ok(Math.abs(n.th - 9) < 0.2, `морская вода сушит: ${n.th}`);
  assert.equal(n.ps, 0);
});

test('частота действий: не больше useRate разом, потом — снова можно', async (t) => {
  const s = await startServer({ mode: 'survival' });
  t.after(() => s.stop());
  const a = await s.join('Спешащий');
  const ses = s.session(a);
  ses.inv.slots[0] = st('bottle', 16);
  const w = waterNear(s, WATER);
  for (let i = 0; i < 12; i++) a.send({ type: 'use', act: 'fill', ...w, slot: 0, seq: ++seq });
  const last = seq;
  const inv = unpackInventory(await a.waitFor('inv', (m) => m.ack === last));
  const filled = count(inv, 'bottle_dirty');
  assert.ok(filled >= s.server.cfg.useRate && filled <= s.server.cfg.useRate + 1, `набрано ${filled} из 12`);
  await sleep(1000);
  assert.equal(count(await act(a, { act: 'fill', ...w, slot: 0 }), 'bottle_dirty'), filled + 1);
});

test('творчество: бутылки набираются и пьются как обычно, а жажды и отравления нет', async (t) => {
  const s = await startServer({ mode: 'creative', random: () => 0, survival: { drink: DRINK } });
  t.after(() => s.stop());
  const a = await s.join('Творец');
  const ses = s.session(a);
  ses.inv.slots[0] = st('bottle');
  const w = waterNear(s, WATER);
  assert.deepEqual((await act(a, { act: 'fill', ...w, slot: 0 })).slots[0], st('bottle_dirty'));
  a.send({ type: 'useStart', act: 'drink', slot: 0 });
  await sleep(350);
  const n = ++seq;
  a.send({ type: 'use', act: 'drink', slot: 0, seq: n });
  const needs = await a.waitFor('needs');
  assert.deepEqual(needs, { type: 'needs', th: 20, ps: 0, on: false });
  assert.deepEqual(unpackInventory(await a.waitFor('inv', (m) => m.ack === n)).slots[0], st('bottle'));
});
