import { test } from 'node:test';
import assert from 'node:assert/strict';
import { startServer, waitUntil, sleep, GAME_DIR, THREE_PATH } from './helpers.mjs';
import { GameServer } from '../server/server.mjs';
import { Graves, takeAll, PER_PLAYER } from '../server/graves.mjs';
import { ItemEntities } from '../server/item-entities.mjs';
import { createInventory, addItem, RESULT } from '../game/js/inventory.js';
import { STONE } from '../game/js/blocks.js';

const flat = { get: (x, y) => (y < 5 ? STONE : 0) };
const total = (inv, id) => inv.slots.reduce((n, st, i) => n + (st?.id === id && i !== RESULT ? st.n : 0), 0);

function field() {
  let now = 0;
  const items = new ItemEntities(flat, { clock: () => now }),
    calls = [];
  const graves = new Graves(flat, items, (nick, fresh) => calls.push([nick, fresh]));
  return {
    items,
    graves,
    calls,
    run(sec, near) {
      for (let i = 0; i < sec * 20; i++) {
        now += 0.05;
        items.step(0.05, near);
      }
    },
  };
}

test('takeAll: рюкзак, сетка создания и «рука», без готового результата', () => {
  const inv = createInventory();
  addItem(inv, { id: 'planks', n: 12 });
  inv.slots[36] = { id: 'log', n: 1 };
  inv.slots[RESULT] = { id: 'planks', n: 4 };
  inv.cursor = { id: 'stone_axe', n: 1, d: 7 };
  const out = takeAll(inv);
  assert.deepEqual(out, [
    { id: 'planks', n: 12 },
    { id: 'log', n: 1 },
    { id: 'stone_axe', n: 1, d: 7 },
  ]);
  assert.ok(inv.slots.every((s) => !s) && !inv.cursor);
});

test('Вещи погибшего не исчезают со временем, обычные — исчезают', () => {
  const { items, graves, run } = field();
  graves.add('Аня', { x: 0.5, y: 5, z: 0.5 }, [{ id: 'planks', n: 3 }]);
  items.spawn({ id: 'planks', n: 1 }, 0.5, 5.2, 0.5);
  run(320);
  assert.equal(items.list.size, 1, 'обычный предмет не слился с вещами погибшего и исчез');
  assert.equal(graves.pack('Аня').length, 1);
  assert.deepEqual(graves.pack('Боря'), []);
});

test('Метка идёт за упавшими вещами и пропадает с последней', () => {
  const { items, graves, calls, run } = field();
  const [a, b] = graves.add('Аня', { x: 0.5, y: 30, z: 0.5 }, [
    { id: 'planks', n: 3 },
    { id: 'stick', n: 2 },
  ]);
  run(6);
  graves.refresh([1]);
  assert.ok(graves.pack('Аня')[0][2] < 6);
  items.remove(a.eid);
  graves.refresh([1]);
  assert.equal(graves.pack('Аня').length, 1, 'часть вещей ещё лежит');
  items.remove(b.eid);
  graves.refresh([1]);
  assert.equal(graves.pack('Аня').length, 0);
  assert.ok(calls.length >= 3); // появилось, упало, забрали (и, может быть, сдвинулось к оставшейся вещи)
  assert.deepEqual(calls.at(-1), ['Аня', undefined]);
});

test('Далёкие улёгшиеся вещи не считаются; мест не больше предела; пустой инвентарь — без метки', () => {
  const { items, graves, run } = field();
  assert.deepEqual(graves.add('Аня', { x: 0, y: 5, z: 0 }, []), []);
  assert.equal(graves.list.size, 0);
  graves.add('Аня', { x: 0.5, y: 5, z: 0.5 }, [{ id: 'planks', n: 1 }]);
  run(5);
  let reads = 0;
  items.world = {
    get: () => {
      reads++;
      return 0;
    },
  };
  items.step(0.05, () => false);
  assert.equal(reads, 0);
  items.world = flat;
  for (let i = 0; i < PER_PLAYER + 1; i++) graves.add('Аня', { x: i * 5, y: 5, z: 9 }, [{ id: 'stick', n: 1 }]);
  assert.equal(graves.of('Аня').length, PER_PLAYER);
});

test('За краем мира вещи оказываются на поверхности; битое сохранение не мешает', () => {
  const { graves } = field();
  graves.add('Аня', { x: 0.5, y: -21, z: 0.5 }, [{ id: 'planks', n: 1 }]);
  assert.equal(graves.pack('Аня')[0][2], 5);
  const two = field();
  two.graves.load([
    null,
    { nick: 'Аня', x: 1, y: 'вниз', z: 0, items: [] },
    {
      nick: 'Аня',
      x: 1,
      y: 5,
      z: 1,
      items: [
        ['такого_нет', 1],
        ['planks', 5, 0, 1, 5.2, 1],
      ],
    },
  ]);
  assert.equal(two.graves.pack('Аня')[0][4], 1);
  two.graves.load('мусор');
});

test('Сервер: смерть, метка владельцу, сохранение, сбор всего — метки нет', async (t) => {
  const ctx = await startServer({ mode: 'survival' });
  t.after(() => ctx.stop());
  const a = await ctx.join('Аня', { load: 0 }),
    b = await ctx.join('Боря', { load: 0 });
  const s = ctx.session(a);
  addItem(s.inv, { id: 'planks', n: 20 });
  addItem(s.inv, { id: 'stone_axe', n: 1, d: 4 });
  for (let x = 38; x < 43; x++) for (let z = -2; z < 3; z++) ctx.world.set(x, 49, z, STONE);
  Object.assign(s, { x: 40.5, y: 50, z: 0.5 });
  a.send({ type: 'respawn' });
  await a.waitFor('respawned');
  const g = await a.waitFor('graves', (m) => m.fresh);
  assert.equal(g.list.length, 1);
  assert.ok(Math.hypot(g.list[0][1] - 40.5, g.list[0][3] - 0.5) < 1.5);
  assert.equal(total(s.inv, 'planks'), 0);
  await b.expectNone('graves', (m) => m.list.length > 0, 100);
  // Сохранение: вещи лежат на земле и не остались у игрока
  await ctx.world.save();
  const again = new GameServer({
    worldDir: ctx.worldDir,
    port: 0,
    gameDir: GAME_DIR,
    threePath: THREE_PATH,
    log: () => {},
  });
  assert.equal(again.graves.pack('Аня').length, 1);
  const saved = [...again.items.list.values()].map((e) => [e.st.id, e.st.n, e.st.d ?? 0]).sort();
  assert.deepEqual(saved, [
    ['planks', 20, 0],
    ['stone_axe', 1, 4],
  ]);
  assert.ok(!JSON.stringify(again.world.players.get('Аня').inv).includes('planks'));
  again.world.dispose?.();
  // Вернулся и собрал
  await sleep(1000);
  await waitUntil(
    () => {
      Object.assign(s, { x: 40.5, y: 50, z: 0.5 });
      return !ctx.server.graves.list.size;
    },
    6000,
    'вещи собраны',
  );
  await a.waitFor('graves', (m) => m.list.length === 0);
  assert.equal(total(s.inv, 'planks'), 20);
  assert.equal(s.inv.slots.find((st) => st?.id === 'stone_axe').d, 4);
});

test('Сервер: в творчестве вещи остаются при игроке', async (t) => {
  const ctx = await startServer({ mode: 'creative' });
  t.after(() => ctx.stop());
  const a = await ctx.join('Аня', { load: 0 });
  a.send({ type: 'respawn' });
  await a.waitFor('respawned');
  assert.equal(ctx.server.graves.list.size, 0);
  assert.ok(ctx.session(a).inv.slots.some(Boolean));
});
