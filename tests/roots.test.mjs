// Корешки: сторона по блоку, за который держатся, отваливаются без опоры, выпадают одним предметом
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { AIR, STONE, CACTUS, SAND, WATER, BLOCKS, BOX_MODELS, SOLID, ROOTS } from '../game/js/blocks.js';
import { variant } from '../game/js/home-models.js';
import { isRoots, rootsAnchor, rootsFor, rootsHeld } from '../game/js/roots.js';
import { ITEMS, breakTime, dropsFor, itemOfBlock } from '../game/js/items.js';
import { modelGeometry } from '../game/js/falling.js';
import { BlockPhysics } from '../server/physics.mjs';
import { startServer, waitUntil, sleep } from './helpers.mjs';

const field = () => {
  const m = new Map(), k = (...p) => p.join();
  return { get: (...p) => m.get(k(...p)) ?? AIR, set: (x, y, z, id) => { m.set(k(x, y, z), id); return true; }, setMany(l) { l.forEach((e) => this.set(...e)); return true; } };
};

test('шесть видов: каждый касается своей опоры и смотрит от неё', () => {
  assert.equal(ROOTS.length, 6);
  for (const id of ROOTS) {
    const a = rootsAnchor(id), axis = a.findIndex((v) => v), boxes = BOX_MODELS[id];
    assert.equal(rootsFor(-a[0], -a[1], -a[2]), id);
    for (const { box } of boxes) {
      assert.ok(box.every((v) => v >= 0 && v <= 16) && [0, 1, 2].every((i) => box[i] < box[i + 3]), BLOCKS[id].name);
      assert.equal(a[axis] > 0 ? box[axis + 3] : box[axis], a[axis] > 0 ? 16 : 0, BLOCKS[id].name);
    }
    assert.equal(SOLID[id], 0);
    assert.equal(itemOfBlock(id), 'roots');
    assert.equal(breakTime(id, null), breakTime(ROOTS[0], null));
    assert.deepEqual(dropsFor(id, null), [{ id: 'roots', n: 1 }]);
  }
  assert.deepEqual(Object.keys(ITEMS).filter((id) => id.startsWith('roots')), ['roots']);
});

test('опора — целый блок или прилегающая плита; не кактус, не вода и не другие корешки', () => {
  const at = (id, below) => rootsHeld(id, () => below, 0, 5, 0);
  const [top, floor, wall] = ROOTS;
  assert.ok(at(top, STONE) && at(floor, STONE) && at(wall, STONE));
  for (const b of [AIR, WATER, CACTUS, top]) assert.ok(!at(floor, b));
  const low = variant('stone_slab', 0, 0), high = variant('stone_slab', 0, 1);
  if (low && high) {
    assert.ok(at(top, low) && !at(top, high) && at(floor, high) && !at(floor, low) && !at(wall, low));
  }
});

test('убрали опору — корешки отваливаются; убрали другой блок — держатся', () => {
  for (const id of ROOTS) {
    const w = field(), gone = [], a = rootsAnchor(id);
    const p = new BlockPhysics(w, { onBlock: (...e) => gone.push(e), onFall() {} });
    const near = [[0, 1, 0], [0, -1, 0], [1, 0, 0], [-1, 0, 0], [0, 0, 1], [0, 0, -1]];
    for (const [x, y, z] of near) w.set(x, y + 9, z, STONE);
    w.set(0, 9, 0, id);
    for (const [x, y, z] of near.filter((d) => d.join() !== a.join())) { w.set(x, y + 9, z, AIR); p.notify(x, y + 9, z); }
    p.tick(0);
    assert.equal(w.get(0, 9, 0), id);
    w.set(a[0], a[1] + 9, a[2], AIR);
    p.notify(a[0], a[1] + 9, a[2]);
    p.tick(0);
    assert.deepEqual(gone, [[0, 9, 0, AIR, id]]);
  }
});

test('песок, на котором росли корешки, упал — корешки отвалились', () => {
  const w = field(), gone = [], p = new BlockPhysics(w, { onBlock: (...e) => gone.push(e[4]), onFall() {} });
  w.set(0, 2, 0, STONE); w.set(0, 9, 0, SAND); w.set(1, 9, 0, ROOTS[5]);
  p.notify(0, 9, 0);
  p.tick(0);
  assert.equal(w.get(0, 3, 0), SAND);
  assert.deepEqual(gone, [ROOTS[5]]);
});

test('предмет — объёмная модель из трёх корешков, а не куб', () => {
  const g = modelGeometry(ROOTS[0]);
  g.computeBoundingBox();
  assert.equal(g.attributes.position.count, 72);
  assert.ok(Math.abs(g.boundingBox.max.y - 7 / 16) < 1e-6 && Math.abs(g.boundingBox.min.y + 7 / 16) < 1e-6);
  assert.ok([...g.attributes.uv.array].every((v) => v >= 0 && v <= 1));
});

test('сервер: ставит корешки на стену, без опоры отказывает, сломали стену — выпадает предмет', async (t) => {
  const s = await startServer({ mode: 'survival' });
  t.after(() => s.stop());
  const a = await s.join('Игрок'), me = s.session(a), w = s.server.world;
  const x = Math.floor(me.x), y = Math.floor(me.y) + 1, z = Math.floor(me.z);
  await a.chunks([...new Set([x >> 4, (x + 2) >> 4])].map((cx) => [cx, z >> 4]));
  for (let i = 1; i <= 2; i++) w.set(x + i, y, z, i === 2 ? STONE : AIR);
  me.inv.slots[0] = { id: 'roots', n: 3 };
  a.send({ type: 'set', x: x + 1, y, z, b: 'roots_west', slot: 0 }); // слева пусто
  await sleep(150);
  assert.equal(w.get(x + 1, y, z), AIR);
  a.send({ type: 'set', x: x + 1, y, z, b: 'roots_east', slot: 0 });
  await waitUntil(() => w.get(x + 1, y, z) === ROOTS[3], 2000, 'корешки на стене');
  assert.equal(me.inv.slots[0].n, 2);
  w.set(x + 2, y, z, AIR);
  s.server.physics.notify(x + 2, y, z);
  await waitUntil(() => w.get(x + 1, y, z) === AIR, 2000, 'корешки отвалились');
  await a.waitFor('items', (m) => m.list.some((e) => e[1] === 'roots'));
  assert.ok(isRoots(ROOTS[3]));
});

test('погасший фонарь: своя модель под блоком, как предмет — не куб, плитки помещаются в атлас', async () => {
  const { C, MODEL_ITEMS, TILE, TILE_NAMES } = await import('../game/js/blocks.js');
  const { ATLAS_COLS, ATLAS_ROWS } = await import('../game/js/atlas.js');
  assert.ok(TILE_NAMES.length <= ATLAS_COLS * ATLAS_ROWS);
  const model = BOX_MODELS[C.lantern];
  assert.ok(MODEL_ITEMS.has(C.lantern) && Math.max(...model.map((e) => e.box[4])) === 16);
  assert.ok(model.every((e) => e.tiles.every((t) => t === TILE.lantern || t === TILE.lantern_top)));
  const g = modelGeometry(C.lantern);
  assert.equal(g.attributes.position.count, model.length * 24);
  // Стекло спереди показывает середину плитки, где нарисован огарок
  const uv = g.attributes.uv, u = (uv.getX(3 * 24 + 16) + uv.getX(3 * 24 + 17)) / 2 * ATLAS_COLS;
  assert.ok(Math.abs(u - Math.floor(u) - 0.5) < 1e-3);
  assert.deepEqual(dropsFor(C.lantern, 'stone_pickaxe'), [{ id: 'lantern', n: 1 }]);
});

test('факел в руке: объёмная модель, искры летят вверх от пламени и гаснут', async () => {
  const { MODEL_ITEMS } = await import('../game/js/blocks.js');
  const { sparkAt, torchSparks } = await import('../game/js/torch-sparks.js');
  const THREE = await import('three');
  const torch = variant('torch');
  assert.ok(MODEL_ITEMS.has(torch));
  assert.equal(modelGeometry(torch).attributes.position.count, BOX_MODELS[torch].length * 24);
  for (let i = 0; i < 11; i++) for (let t = 0; t < 4; t += 0.05) {
    const p = sparkAt(i, t);
    assert.ok(p.life >= 0 && p.life < 1 && p.size > 0 && p.size < 0.08 && p.y >= 0 && p.y < 0.7 && Math.hypot(p.x, p.z) < 0.25);
  }
  // Рука наклонена — искры всё равно вверх
  const hand = new THREE.Group(), sparks = torchSparks(0.44);
  hand.rotation.set(0.7, 0.4, -0.9);
  hand.add(sparks);
  sparks.children[0].onBeforeRender();
  const up = new THREE.Vector3(0, 1, 0).applyQuaternion(sparks.getWorldQuaternion(new THREE.Quaternion()));
  assert.ok(up.y > 0.9999);
});
