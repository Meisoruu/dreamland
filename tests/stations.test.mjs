import { test } from 'node:test';
import assert from 'node:assert/strict';
import { createInventory } from '../game/js/inventory.js';
import { canCraftStation, craftAtStation } from '../game/js/stations.js';
import { FURNACE, WORKBENCH } from '../game/js/blocks.js';
import { startServer } from './helpers.mjs';

test('рецепты станций используют свои материалы, а создание ограничено подходящей станцией', () => {
  const inv = createInventory();
  inv.slots[0] = { id: 'stone', n: 5 };
  inv.slots[1] = { id: 'coal', n: 1 };
  inv.slots[2] = { id: 'planks', n: 2 };
  assert.equal(canCraftStation(inv, 'workbench', 'furnace'), true);
  assert.equal(canCraftStation(inv, 'furnace', 'furnace'), false);
  assert.equal(craftAtStation(inv, 'workbench', 'furnace'), true);
  assert.equal(inv.slots[0]?.id, 'furnace');
  assert.equal(inv.slots[1], null);
  assert.equal(inv.slots[2], null);
  assert.ok(inv.slots.slice(0, 36).some((s) => s?.id === 'furnace'));

  inv.slots[10] = { id: 'sand', n: 2 };
  inv.slots[11] = { id: 'coal', n: 1 };
  assert.equal(craftAtStation(inv, 'furnace', 'glass'), true);
  assert.ok(inv.slots.slice(0, 36).some((s) => s?.id === 'glass'));
});

test('сервер принимает крафт только рядом с настоящей станцией', async (t) => {
  const s = await startServer({ mode: 'survival' });
  t.after(() => s.stop());
  const a = await s.join('Мастер');
  const session = s.session(a);
  const x = Math.floor(session.x) + 1, y = Math.floor(session.y), z = Math.floor(session.z);
  s.world.set(x, y, z, WORKBENCH);
  session.inv.slots[0] = { id: 'stone', n: 5 };
  session.inv.slots[1] = { id: 'coal', n: 1 };
  session.inv.slots[2] = { id: 'planks', n: 2 };
  a.clearInbox();
  a.send({ type: 'inv', op: 'stationCraft', seq: 901, recipe: 'furnace', x, y, z });
  await a.waitFor('inv', (m) => m.ack === 901);
  assert.ok(session.inv.slots.slice(0, 36).some((st) => st?.id === 'furnace'));
  assert.equal(session.inv.slots[0]?.id, 'furnace');

  session.inv.slots[0] = { id: 'stone', n: 5 };
  session.inv.slots[1] = { id: 'coal', n: 1 };
  session.inv.slots[2] = { id: 'planks', n: 2 };
  a.send({ type: 'inv', op: 'stationCraft', seq: 902, recipe: 'furnace', x: x + 30, y, z });
  await a.waitFor('inv', (m) => m.ack === 902);
  assert.deepEqual(session.inv.slots.slice(0, 3), [
    { id: 'stone', n: 5 }, { id: 'coal', n: 1 }, { id: 'planks', n: 2 },
  ]);
  assert.notEqual(s.world.get(x, y, z), FURNACE);
});

test('в печи из булыжника выходит камень; сам камень на это не тратится', () => {
  const inv = createInventory();
  inv.slots[0] = { id: 'stone', n: 4 };
  inv.slots[1] = { id: 'coal', n: 1 };
  assert.equal(canCraftStation(inv, 'furnace', 'stone'), false);
  inv.slots[2] = { id: 'cobblestone', n: 4 };
  assert.equal(craftAtStation(inv, 'furnace', 'stone'), true);
  assert.deepEqual(inv.slots.slice(0, 3), [{ id: 'stone', n: 8 }, null, null]);
});
