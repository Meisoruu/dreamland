import { test } from 'node:test';
import assert from 'node:assert/strict';
import { startServer, makeTempDir, removeDir, sleep } from './helpers.mjs';
import { HOME, variant as V, variants } from '../game/js/home-models.js';
import {
  AIR,
  STONE,
  GRASS,
  PLANKS,
  WATER,
  SPRING_WATER,
  liquidContainsPoint,
  BLOCKS,
  BOX_MODELS,
  TILE_NAMES,
  isWater,
} from '../game/js/blocks.js';
import { dropsFor, breakTime, itemOfBlock } from '../game/js/items.js';
import { createInventory } from '../game/js/inventory.js';
import { craftAtStation, STATION_RECIPES } from '../game/js/stations.js';
import { modelHit, blockIntersectsAabb } from '../game/js/block-shapes.js';
import { chestMove } from '../server/homes.mjs';
import { SheepManager } from '../server/sheep.mjs';
import { standAt, createSheep } from '../game/js/sheep-logic.js';
import { Player } from '../game/js/player.js';
import { computeBlockLight, buildChunkArrays, BIG, BIG_SIZE, P, PAD_SIZE } from '../game/js/mesh-core.js';
import { tilePixels } from '../game/js/textures.js';
import { ATLAS_COLS, ATLAS_ROWS } from '../game/js/atlas.js';
import { sanitize } from '../game/js/net.js';
import { DAY_LENGTH } from '../game/js/config.js';

async function setup(t, options = {}) {
  const a = await startServer(options);
  t.after(() => a.stop());
  const bot = await a.join('Строитель'),
    s = a.session(bot);
  const x = Math.floor(s.x) + 2,
    y = Math.floor(s.y),
    z = Math.floor(s.z);
  for (let i = -1; i <= 2; i++)
    for (let j = -2; j <= 1; j++)
      for (let dy = -1; dy <= 2; dy++) a.world.set(x + i, y + dy, z + j, dy === -1 ? STONE : AIR);
  return { ...a, bot, s, x, y, z, h: a.server.homes, p: [x, y, z] };
}
test('варианты сохраняют базовую добычу, номера до 512 и рецепты верстака', () => {
  assert.ok(BLOCKS.length <= 512);
  assert.equal(new Set(BLOCKS.map((b) => b.name)).size, BLOCKS.length);
  for (const [id, h] of HOME.entries())
    if (h) {
      assert.ok(BOX_MODELS[id]?.length && Number.isFinite(breakTime(id, null)));
      assert.equal(itemOfBlock(id), h.item);
      assert.deepEqual(dropsFor(id, 'stone_pickaxe'), [{ id: h.item, n: 1 }]);
    }
  for (const name of [...Object.keys(variants), 'shears']) {
    const r = STATION_RECIPES.find((r) => r.id === name),
      inv = createInventory();
    assert.equal(craftAtStation(inv, 'workbench', name), false);
    r.needs.forEach(([id, n], i) => (inv.slots[i] = { id, n }));
    assert.ok(craftAtStation(inv, 'workbench', name));
    assert.deepEqual(inv.slots[0], r.out);
  }
});
test('27 ячеек, половинки, износ, переполненный рюкзак и недопустимые индексы', () => {
  const inv = createInventory(),
    slots = Array(27).fill(null);
  slots[26] = { id: 'log', n: 9 };
  slots[1] = { id: 'shears', n: 1, d: 11 };
  const move = (slot, op = 'click', button = 'left') => chestMove(inv, slots, { slot, op, button });
  assert.ok(move(62, 'click', 'right'));
  assert.equal(inv.cursor.n, 5);
  assert.equal(slots[26].n, 4);
  move(0);
  move(37, 'shift');
  assert.equal(inv.slots[1].d, 11);
  inv.slots.fill({ id: 'stone', n: 64 }, 0, 36);
  assert.equal(move(62, 'shift'), false);
  assert.equal(slots[26].n, 4);
  for (const i of [-1, 63, 1.5, 'cursor']) assert.equal(move(i), false);
});
test('двое забирают одну стопку, повтор команды, закрытие и выпадение содержимого', async (t) => {
  const { bot, s, x, y, z, p, h, world, join, session, server } = await setup(t, { mode: 'survival' });
  const other = await join('Гость'),
    b = session(other);
  world.set(...p, V('chest'));
  world.set(x, y + 1, z, STONE);
  const use = { type: 'home', x, y, z };
  bot.send(use);
  await bot.waitFor('chat', (m) => m.text.includes('мешает'));
  world.set(x, y + 1, z, AIR);
  await sleep(180);
  bot.send(use);
  other.send(use);
  const [u, v] = await Promise.all([bot.waitFor('chest'), other.waitFor('chest')]);
  assert.equal(u.slots.length, 27);
  s.inv.slots[0] = { id: 'coal', n: 21 };
  const send = (a, token, seq, slot) => a.send({ type: 'chestMove', op: 'shift', seq, slot, token });
  send(bot, u.token, 1, 0);
  await other.waitFor('chest', (m) => m.slots[0]?.n === 21);
  send(bot, u.token, 2, 36);
  send(other, v.token, 1, 36);
  await bot.waitFor('inv');
  await other.waitFor('inv');
  assert.equal((s.inv.slots[0]?.n ?? 0) + (b.inv.slots[0]?.n ?? 0), 21);
  h.transfer(s, { token: u.token, seq: 2, op: 'shift', slot: 0 });
  assert.equal(h.boxes.get(p.join(','))[0], null);
  const owner = s.inv.slots[0] ? s : b;
  h.transfer(owner, { token: owner.box.token, seq: 4, op: 'shift', slot: 0 });
  await other.close();
  await bot.waitFor('leave', (m) => m.id === other.id);
  assert.equal(h.viewers(p.join(',')).length, 1);
  s.dig = { x, y, z, t: -100000 };
  bot.send({ type: 'set', x, y, z, b: 'air', slot: 1, seq: 5 });
  await bot.waitFor('chestClose');
  await bot.waitFor('inv', (m) => m.ack === 5);
  assert.deepEqual([...server.items.list.values()].map((e) => [e.st.id, e.st.n]).sort(), [
    ['chest', 1],
    ['coal', 21],
  ]);
  assert.equal(h.boxes.size, 0);
});
test('сохранение сундука, кровати и личной точки при перезапуске, сброс при разрушении', async (t) => {
  const dir = makeTempDir();
  t.after(() => removeDir(dir));
  const { h, p, s, world, stop, x, y, z } = await setup(t, { dir, mode: 'survival' });
  assert.ok(h.place(s, p, V('bed'), {}));
  h.use(s, { x, y, z }, 1000);
  const q = [x - 1, y, z];
  assert.ok(h.place(s, q, V('chest'), {}));
  h.use(s, { x: x - 1, y, z }, 1300);
  s.inv.slots[0] = { id: 'shears', n: 1, d: 12 };
  h.transfer(s, { token: s.box.token, seq: 1, op: 'shift', slot: 0 });
  assert.equal(world.get(...q), V('chest'));
  await stop();
  const b = await startServer({ dir });
  try {
    const bot = await b.join('Строитель'),
      sess = b.session(bot),
      houses = b.server.homes;
    assert.deepEqual(sess.bed, [x, y, z - 1]);
    assert.deepEqual(houses.boxes.get(q.join(','))[0], { id: 'shears', n: 1, d: 12 });
    bot.send({ type: 'respawn' });
    const res = await bot.waitFor('respawned');
    assert.equal(res.z, z - 1.5);
    assert.ok(houses.break(p, b.world.get(...p), AIR));
    assert.equal(b.world.get(x, y, z - 1), AIR);
    assert.equal(sess.bed, null);
    assert.deepEqual(houses.respawn(sess), b.world.spawn);
  } finally {
    await b.stop();
  }
});
test('дверь занимает две клетки, соседние петли зеркальны, открытие меняет проход', async (t) => {
  const { h, p, s, x, y, z, world, bot } = await setup(t);
  world.set(x, y + 1, z, STONE);
  assert.equal(h.place(s, p, V('door'), {}), false);
  assert.equal(world.get(...p), AIR);
  world.set(x, y + 1, z, AIR);
  bot.send({ type: 'set', x, y, z, b: 'door' });
  await bot.waitFor('block', (m) => m.x === x && m.y === y + 1);
  assert.ok(h.place(s, [x + 1, y, z], V('door'), {}));
  assert.notEqual(HOME[world.get(...p)].right, HOME[world.get(x + 1, y, z)].right);
  const path = [x + 0.35, y, z + 0.68, x + 0.65, y + 1.7, z + 1];
  assert.ok(blockIntersectsAabb(world.get(...p), ...p, path));
  h.use(s, { x, y: y + 1, z }, 500);
  assert.ok(HOME[world.get(...p)].open);
  assert.ok(!blockIntersectsAabb(world.get(...p), ...p, path));
  h.break([x, y + 1, z], world.get(x, y + 1, z), AIR);
  assert.equal(world.get(...p), AIR);
  assert.ok(HOME[world.get(x + 1, y, z)]);
});
test('сон ждёт всех, занятое место, пробуждение, выход и рассвет', async (t) => {
  const { s, h, p, x, y, z, world, join, session } = await setup(t);
  const o = await join('Второй'),
    b = session(o);
  world.time = 400;
  h.place(s, p, V('bed'), {});
  h.place(s, [x - 1, y, z], V('bed'), {});
  h.use(s, { x, y, z }, 1000);
  h.use(b, { x, y, z }, 1000);
  assert.ok(s.asleep && !b.asleep);
  h.tick(0.5);
  assert.ok(world.time < 410);
  h.use(b, { x: x - 1, y, z }, 1200);
  assert.ok(b.asleep);
  h.tick(0.5);
  assert.ok(world.time > 410);
  h.wake(b);
  const now = world.time;
  h.tick(0.5);
  assert.equal(world.time, now);
  await o.close();
  await sleep(100);
  for (let k = 0; k < 110; k++) h.tick(0.05);
  assert.ok(world.time < DAY_LENGTH / 2 && !s.asleep);
});
test('забор и калитка: свои плитки в масштабе блока, без дырок и наложений', () => {
  const own = ['fence_side', 'fence_top'].map((n) => TILE_NAMES.indexOf(n));
  const others = new Set(TILE_NAMES.map((_, i) => i).filter((i) => !own.includes(i)).map((i) => tilePixels(i).join()));
  for (const i of own) {
    const pixels = tilePixels(i);
    assert.ok(!others.has(pixels.join()), TILE_NAMES[i]);
    for (let k = 3; k < pixels.length; k += 4) assert.equal(pixels[k], 255, 'прозрачных точек нет');
  }
  for (const id of [...variants.fence, ...variants.gate].filter(Boolean)) {
    const model = BOX_MODELS[id];
    model.forEach(({ box, tiles, blockUV }, n) => {
      assert.deepEqual(tiles, [own[0], own[0], own[1], own[1], own[0], own[0]]);
      for (let a = 0; a < 3; a++) assert.ok(box[a] + blockUV[a] >= 0 && box[a + 3] + blockUV[a] <= 16, 'рисунок не выходит за плитку');
      for (const other of model.slice(n + 1)) assert.ok(![0, 1, 2].every((a) => box[a] < other.box[a + 3] && other.box[a] < box[a + 3]), `${BLOCKS[id].name}: детали заходят друг в друга`);
    });
    const pad = new Uint8Array(PAD_SIZE);
    pad[2 * P * P + 2 * P + 2] = id;
    const { position: p, uv } = buildChunkArrays(pad, 3).cutout;
    for (let i = 0; i < p.length / 3; i += 4) for (const j of [i + 1, i + 2]) {
      const size = Math.hypot(...[0, 1, 2].map((a) => p[j * 3 + a] - p[i * 3 + a]));
      const texels = Math.hypot((uv[j * 2] - uv[i * 2]) * ATLAS_COLS, (uv[j * 2 + 1] - uv[i * 2 + 1]) * ATLAS_ROWS);
      assert.ok(Math.abs(size - texels) < 0.021, `${BLOCKS[id].name}: рисунок не растянут`);
    }
  }
});

test('сундук: свои плитки, простая модель без дыр, одинаков со всех поворотов', () => {
  const own = ['chest_side', 'chest_top', 'chest_top_turned', 'chest_inner', 'chest_lock'].map((n) => TILE_NAMES.indexOf(n));
  for (const i of own) {
    const px = tilePixels(i);
    for (let k = 3; k < px.length; k += 4) assert.equal(px[k], 255, 'прозрачных точек нет');
  }
  const inner = own[3];
  variants.chest.forEach((id, d) => {
    const model = BOX_MODELS[id];
    assert.equal(model.length, 7);
    const inside = model.slice(1, 5).map(({ box: b, tiles }) => {
      const k = b[3] - b[0] === 1 ? (b[0] < 8 ? 1 : 0) : b[2] < 8 ? 5 : 4; // грань, которая смотрит в середину
      return [0, 1, 4, 5].every((f) => (tiles[f] === inner) === (f === k));
    });
    assert.deepEqual(inside, [true, true, true, true], `поворот ${d}`);
    model.forEach(({ box }, n) => {
      for (const other of model.slice(n + 1)) assert.ok(![0, 1, 2].every((a) => box[a] < other.box[a + 3] && other.box[a] < box[a + 3]), 'детали не заходят друг в друга');
    });
    // Наружная поверхность ящика и крышки сплошная: площадь граней сбоку и сверху без вычетов
    const pad = new Uint8Array(PAD_SIZE);
    pad[2 * P * P + 2 * P + 2] = id;
    const { position: p } = buildChunkArrays(pad, 3).cutout;
    const lo = Math.min(...p.filter((_, i) => i % 3 === 0));
    const area = [0, 0, 0, 0];
    const x0 = Math.floor(lo), z0 = Math.floor(Math.min(...p.filter((_, i) => i % 3 === 2)));
    for (let i = 0; i < p.length / 3; i += 4) {
      const v = [0, 1, 2].map((a) => [0, 1, 2, 3].map((j) => p[(i + j) * 3 + a]));
      const size = v.map((c) => Math.max(...c) - Math.min(...c));
      const at = (a, value) => size[a] < 1e-6 && Math.abs(v[a][0] - value) < 1e-6;
      if (at(0, x0 + 1 / 16)) area[0] += size[1] * size[2];
      if (at(0, x0 + 15 / 16)) area[1] += size[1] * size[2];
      if (at(2, z0 + 1 / 16)) area[2] += size[1] * size[0];
      if (at(2, z0 + 15 / 16)) area[3] += size[1] * size[0];
    }
    const lock = 4 / 256; // за верхней половиной замка крышки не видно
    for (const got of area) assert.ok(got > (14 * 14) / 256 - lock - 1e-6, `поворот ${d}: дыра в стенке (${area})`);
  });
});

test('забор соединяется с калиткой, овца и игрок проходят только после открытия', async (t) => {
  const { h, s, p, x, y, z, world } = await setup(t);
  h.place(s, p, V('gate'), {});
  h.place(s, [x + 1, y, z], V('fence'), {});
  assert.equal(HOME[world.get(x + 1, y, z)].state, 8);
  const walk = () => standAt(world, x + 0.5, z + 0.5, y);
  assert.equal(walk(), null);
  const body = [x + 0.2, y + 1.27, z + 0.2, x + 0.8, y + 3, z + 0.8];
  assert.ok(blockIntersectsAabb(world.get(...p), ...p, body));
  h.use(s, { x, y, z }, 1000);
  assert.equal(walk(), y);
  assert.ok(!blockIntersectsAabb(world.get(...p), ...p, body));
  world.set(...p, AIR);
  h.flush();
  assert.equal(HOME[world.get(x + 1, y, z)].state, 0);
});
test('ступени образуют угол, две половины превращаются в целый блок', async (t) => {
  const { s, h, p, world, x, y, z } = await setup(t);
  h.place(s, p, V('wood_stairs'), {});
  s.yaw = Math.PI / 2;
  h.place(s, [x, y, z - 1], V('stone_stairs'), {});
  assert.equal(world.get(...p), V('wood_stairs', 0, 2));
  assert.ok(h.place(s, [x + 1, y, z], V('wood_slab'), { up: true }));
  assert.equal(world.get(x + 1, y, z), V('wood_slab', 0, 1));
  assert.ok(h.place(s, [x + 1, y, z], V('wood_slab'), {}));
  assert.equal(world.get(x + 1, y, z), PLANKS);
});
test('на ступени можно зайти без прыжка, забор не перепрыгнуть, прицел попадает в полублок', () => {
  const run = (id, jump) => {
    const player = new Player({ getBlock: (_x, y, z) => (y < 10 ? STONE : y === 10 && z === 0 ? id : AIR) });
    player.pos.set(0.5, 10.0001, 1.9);
    player.onGround = true;
    for (let i = 0; i < 31; i++) player.update(1 / 60, { forward: 1, strafe: 0, jump });
    return player.pos;
  };
  assert.ok(run(V('wood_stairs'), false).y > 10.98);
  assert.ok(run(V('fence', 0, 10), true).z > 0.8);
  const hit = modelHit(V('stone_slab'), 0, 0, 0, { x: 0.5, y: 2, z: 0.5 }, { x: 0, y: -1, z: 0 }, 3);
  assert.deepEqual([hit.ny, hit.distance], [1, 1.5]);
});
test('факелы на стенах и полу светят, опора ломается, поток тушит', async (t) => {
  const { p, s, x, y, z, h, world, server } = await setup(t);
  const map = new Uint8Array(BIG_SIZE),
    i = 20 * BIG * BIG + 20 * BIG + 20;
  for (const id of variants.torch.filter(Number.isInteger)) {
    map[i] = id;
    const light = computeBlockLight(map);
    assert.equal(light[i], 12);
    assert.equal(light[i + 1], 11);
    assert.equal(blockIntersectsAabb(id, 0, 0, 0), false);
  }
  world.set(x, y, z - 1, STONE);
  assert.ok(h.place(s, p, V('torch'), { wall: 0 }));
  world.set(x, y, z - 1, AIR);
  h.flush();
  assert.equal(world.get(...p), AIR);
  assert.ok(h.place(s, p, V('torch'), {}));
  world.set(x, y + 1, z, WATER);
  server.water.step();
  assert.ok(isWater(world.get(...p)));
});
test('ножницы изнашиваются один раз, после двух кормлений шерсть восстанавливается', async (t) => {
  const { bot, s, x, y, z, server, world } = await setup(t, { mode: 'survival' });
  const sh = createSheep({ id: 77, x: x + 0.5, y, z: z + 0.5 });
  server.sheep.list.set(77, sh);
  s.inv.slots[0] = { id: 'shears', n: 1 };
  bot.send({ type: 'shear', id: 77, slot: 0 });
  await bot.waitFor('homeFx', (m) => m.name === 'shear');
  assert.equal(s.inv.slots[0].d, 1);
  assert.equal(sh.sheared, true);
  assert.ok([...server.items.list.values()].some((e) => e.st.id === 'wool' && e.st.n >= 1 && e.st.n <= 3));
  const m = new SheepManager(world, { natural: false });
  m.load(server.sheep.save());
  const copy = m.list.get(77);
  assert.ok(copy.sheared);
  world.set(x, y - 1, z, GRASS);
  for (let i = 0; i < 2; i++) {
    Object.assign(copy, { x: x + 0.5, y, z: z + 0.5, state: 'eat', timer: 0 });
    m.step(0.05, [{ id: 2, x: x + 20, y, z, sneak: true }], 0.25, 1 + i);
    assert.equal(copy.sheared, !i);
  }
});
test('сетевые данные контейнера и сна проверяются до показа', () => {
  assert.equal(sanitize({ type: 'chest', token: 1, slots: [] }), null);
  assert.equal(sanitize({ type: 'homeFx', name: 'unknown', p: [0, 0, 0] }), null);
  assert.deepEqual(sanitize({ type: 'sleep', total: 2, list: [[1, 0, 1, 0, 4]] }).list, []);
});

test('вода занимает свободную половину и восстанавливается после добычи', async (t) => {
  const { p, s, x, y, z, h, world } = await setup(t);
  for (const source of [WATER, SPRING_WATER])
    for (const up of [false, true]) {
      world.set(...p, source);
      assert.ok(h.place(s, p, V('wood_slab'), { up }));
      const at = (dy) => liquidContainsPoint(world.get.bind(world), x + 0.5, y + dy, z + 0.5);
      assert.equal(at(0.2), up);
      assert.equal(at(0.7), !up);
      assert.ok(h.break(p, world.get(...p), AIR));
      assert.equal(world.get(...p), source);
    }
});
test('переподключение закрывает сундук и отменяет старые команды', async (t) => {
  const { p, s, h, x, y, z, world, bot, join, session } = await setup(t, { mode: 'survival' });
  world.set(...p, V('chest'));
  h.use(s, { x, y, z }, 1000);
  const token = s.box.token;
  s.inv.slots[0] = { id: 'wool', n: 7 };
  h.transfer(s, { token, seq: 1, op: 'shift', slot: 0 });
  const next = await join('Строитель', { resume: bot.welcome.resume }),
    b = session(next);
  assert.equal(h.viewers(p.join(',')).length, 0);
  next.send({ type: 'home', x, y, z });
  const msg = await next.waitFor('chest');
  assert.notEqual(token, msg.token);
  assert.equal(msg.slots[0].n, 7);
  h.transfer(b, { token, seq: 2, op: 'shift', slot: 36 });
  assert.equal(b.inv.slots[0], null);
  h.transfer(b, { token: msg.token, seq: 1, op: 'shift', slot: 36 });
  assert.equal(b.inv.slots[0].n, 7);
});
