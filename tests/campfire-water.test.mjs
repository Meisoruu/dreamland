import { test } from 'node:test';
import assert from 'node:assert/strict';
import { startServer, groundNearSpawn } from './helpers.mjs';
import { AIR, WATER, CAMPFIRE, CAMPFIRE_LIT, CAMPFIRE_WET } from '../game/js/blocks.js';

const fireSpot = (s, dx = 0) => {
  const g = groundNearSpawn(s.world);
  return { x: g.x + dx, y: g.y + 1, z: g.z };
};

test('костёр ставится в воду мокрым и не загорается от топлива сразу', async (t) => {
  const s = await startServer({ mode: 'survival' });
  t.after(() => s.stop());
  const a = await s.join('ВодянойКостёр');
  const p = fireSpot(s);
  s.world.set(p.x, p.y, p.z, WATER);
  s.session(a).inv.slots[0] = { id: 'campfire', n: 1 };
  a.send({ type: 'set', ...p, b: 'campfire', slot: 0 });
  await a.waitFor('block', (m) => m.x === p.x && m.y === p.y && m.z === p.z && m.b === 'campfire_wet');
  assert.equal(s.world.get(p.x, p.y, p.z), CAMPFIRE_WET);
  assert.notEqual(s.world.get(p.x, p.y, p.z), CAMPFIRE_LIT);
  s.session(a).inv.slots[1] = { id: 'stick', n: 1 };
  a.send({ type: 'use', seq: 701, act: 'fuel', ...p, slot: 1 });
  await a.waitFor('chat', (m) => m.text === 'Костёр залит водой.');
  assert.equal(s.world.get(p.x, p.y, p.z), CAMPFIRE_WET);
  assert.equal(s.session(a).inv.slots[1].n, 1);
});

test('вода сверху или сбоку сразу гасит горящий костёр и удаляет топливо', async (t) => {
  const s = await startServer({ mode: 'survival' });
  t.after(() => s.stop());
  const a = await s.join('Тушитель');
  const p = fireSpot(s);
  s.world.set(p.x, p.y, p.z, CAMPFIRE_LIT);
  s.server.surv.fires.fuel(p.x, p.y, p.z, s.server.simClock.now(), 60, s.server.cfg);
  assert.equal(s.server.surv.fires.size, 1);
  s.world.set(p.x + 1, p.y, p.z, WATER);
  assert.equal(s.world.get(p.x, p.y, p.z), CAMPFIRE_WET);
  assert.equal(s.server.surv.fires.size, 0);

  const q = fireSpot(s, 3);
  s.world.set(q.x, q.y, q.z, CAMPFIRE_LIT);
  s.server.surv.fires.fuel(q.x, q.y, q.z, s.server.simClock.now(), 60, s.server.cfg);
  s.world.set(q.x, q.y + 1, q.z, WATER);
  assert.equal(s.world.get(q.x, q.y, q.z), CAMPFIRE_WET);
  assert.equal(s.server.surv.fires.size, 0);
});

test('горящий костёр рядом с водой нельзя снова разжечь топливом', async (t) => {
  const s = await startServer({ mode: 'survival' });
  t.after(() => s.stop());
  const a = await s.join('Береговой');
  const p = fireSpot(s);
  s.world.set(p.x, p.y, p.z, CAMPFIRE);
  s.world.set(p.x + 1, p.y, p.z, WATER);
  s.session(a).inv.slots[0] = { id: 'stick', n: 2 };
  let seq = 701;
  a.send({ type: 'use', seq, act: 'fuel', ...p, slot: 0 });
  await a.waitFor('chat', (m) => m.text === 'Костёр залит водой.');
  assert.equal(s.world.get(p.x, p.y, p.z), CAMPFIRE);
  assert.equal(s.session(a).inv.slots[0].n, 2);
  assert.equal(s.world.get(p.x, p.y, p.z + 1), AIR);
});

