import { test } from 'node:test';
import assert from 'node:assert/strict';
import { startServer, makeTempDir, removeDir } from './helpers.mjs';
import { F, IDs, crops, recipes, cook } from '../game/js/farm-data.js';
import {
  AIR,
  GRASS,
  STONE,
  DIRT,
  WATER,
  SPRING_WATER,
  CAMPFIRE_LIT,
  CAMPFIRE,
  CAMPFIRE_WET,
  FURNACE,
  BLOCKS,
  BOX_MODELS,
} from '../game/js/blocks.js';
import { variant as V } from '../game/js/home-models.js';
import { createInventory } from '../game/js/inventory.js';
import { craftAtStation } from '../game/js/stations.js';
import { createSheep } from '../game/js/sheep-logic.js';
import { dropsFor } from '../game/js/items.js';
import { chestMove } from '../server/homes.mjs';
import { tilePixels } from '../game/js/textures.js';
import { TILE_NAMES } from '../game/js/blocks.js';
import { ATLAS_COLS, ATLAS_ROWS } from '../game/js/atlas.js';
import { P, PAD_SIZE, buildChunkArrays } from '../game/js/mesh-core.js';
import { farmPalette } from '../game/js/farm-textures.js';
import { landPainters } from '../game/js/land-textures.js';
test('каждая часть фермы использует новый рисунок с плотностью 16 текселей на блок', () => {
  const old = new Set(),
    farm = new Set(Object.keys(farmPalette));
  for (let n = 0; n < TILE_NAMES.length; n++) if (!farm.has(TILE_NAMES[n])) old.add(tilePixels(n).join());
  for (const name of farm) {
    const pix = tilePixels(TILE_NAMES.indexOf(name)).join();
    assert.ok(!old.has(pix), name);
    old.add(pix);
  }
  for (const id of Object.values(IDs).flat()) {
    for (const part of BOX_MODELS[id])
      for (const tile of part.tiles) assert.ok(farm.has(TILE_NAMES[tile]) || TILE_NAMES[tile] in landPainters, TILE_NAMES[tile]);
    if (F[id].on === 'water') continue; // кувшинка лежит на воде одной плиткой
    const pad = new Uint16Array(PAD_SIZE);
    pad[2 * P * P + 2 * P + 2] = id;
    const { position: p, uv } = buildChunkArrays(pad, 3).cutout;
    for (let i = 0; i < p.length / 3; i += 4)
      for (let j = i + 1; j < i + 3; j++) {
        const d = Math.hypot(...[0, 1, 2].map((a) => p[j * 3 + a] - p[i * 3 + a]));
        const u = Math.hypot((uv[j * 2] - uv[i * 2]) * ATLAS_COLS, (uv[j * 2 + 1] - uv[i * 2 + 1]) * ATLAS_ROWS);
        assert.ok(Math.abs(u - d) < 0.021, BLOCKS[id].name);
      }
  }
});
test('во время сна ускоряются часы фермы и рост при свете факела', async (t) => {
  const { s, h, world, f, p, k, x, y, z, use } = await setup(t);
  world.time = 420;
  f.set(p, IDs.soil[0]);
  use('use', 'potato');
  f.set([x + 1, y + 1, z], V('torch'));
  s.asleep = true;
  s.bed = [x - 1, y, z];
  const before = world.time;
  h.tick(1);
  const dt = world.time - before;
  assert.ok(dt > 10);
  f.tick(1, dt);
  assert.ok(f.plots.get(k)[1] > 10);
});
test('одновременный сбор томатов и доступ двух игроков к печи', async (t) => {
  const { bot, join, session, f, p, x, y, z, top, h, k, server } = await setup(t);
  const b = await join('Сосед');
  session(b).y = y;
  f.set(p, IDs.soil[0]);
  f.set(top, IDs.crop_tomato.at(-1));
  for (const c of [bot, b]) c.send({ type: 'farm', op: 'use', slot: 0, x, y: y + 1, z });
  await Promise.all([bot, b].map((c) => c.waitFor('farmFx', (m) => m.name === 'grow')));
  assert.equal(f.get(top), IDs.crop_tomato[2]);
  assert.equal([...server.items.list.values()].filter((q) => q.st.id === 'tomato').length, 1);
  f.set(p, FURNACE);
  for (const c of [bot, b]) c.send({ type: 'home', x, y, z });
  const views = await Promise.all([bot, b].map((c) => c.waitFor('chest')));
  assert.equal(views[0].slots.length, 3);
  const q = h.boxes.get(k);
  q[0] = { id: 'beef', n: 2 };
  q[1] = { id: 'coal', n: 1 };
  h.cook.kitchen(8);
  await Promise.all([bot, b].map((c) => c.waitFor('chest', (m) => m.slots[2]?.id === 'roast_beef')));
  f.set(p, AIR);
  await Promise.all([bot, b].map((c) => c.waitFor('chestClose')));
  assert.ok(!h.boxes.has(k) && !f.kitchens.has(k));
  for (const id of ['beef', 'roast_beef'])
    assert.equal([...server.items.list.values()].filter((q) => q.st.id === id).length, 1);
});
async function setup(t, opts = {}) {
  const a = await startServer({ mode: 'survival', ...opts });
  t.after(() => a.stop());
  const bot = await a.join('Фермер'),
    s = a.session(bot),
    x = Math.floor(s.x) + 2,
    y = (s.y = 45),
    z = Math.floor(s.z),
    p = [x, y, z],
    top = [x, y + 1, z],
    k = p.join(','),
    f = a.server.farm,
    h = a.server.homes;
  for (let i = -2; i < 3; i++)
    for (let j = -1; j < 2; j++)
      for (let dy = -1; dy <= 3; dy++) a.world.set(x + i, y + dy, z + j, dy === -1 ? STONE : AIR);
  a.world.time = 100;
  f.auto = false;
  f.weather = 1;
  let now = 1000;
  const use = (op, id, at = p, target = s, extra = {}) => {
    if (id) target.inv.slots[0] = { id, n: 1 };
    f.action(target, { op, slot: 0, x: at[0], y: at[1], z: at[2], ...extra }, (now += 200));
  };
  const grow = (n) => {
    f.clock += n;
    f.grow(k, f.plots.get(k));
  };
  const animal = (kind, id = 77) => {
    const b = Object.assign(createSheep({ id, x, y, z, yaw: 0, herd: 1 }), { kind, coat: 31 });
    a.server.sheep.list.set(id, b);
    return b;
  };
  return { ...a, bot, s, x, y, z, p, k, top, f, h, use, grow, animal, stock: a.server.stock };
}
test('палитра, оригинальные модели, рецепты и возврат ведра после пирога', () => {
  assert.ok(BLOCKS.length <= 512);
  for (const ids of Object.values(IDs)) for (const id of ids) assert.ok(BOX_MODELS[id]?.length);
  for (const { needs, out, id } of recipes) {
    const inv = createInventory();
    assert.equal(craftAtStation(inv, 'workbench', id), false);
    needs.forEach(([id, n], i) => (inv.slots[i] = { id, n }));
    assert.ok(craftAtStation(inv, 'workbench', id), id);
    assert.ok(
      inv.slots.some((s) => s?.id === out.id && s.n === out.n),
      id,
    );
    if (id === 'pie') assert.ok(inv.slots.some((s) => s?.id === 'bucket'));
  }
});
test('вспашка, износ, радиус воды и возврат высохшей почвы в землю', async (t) => {
  const { use, p, s, f, grow, x, y, z } = await setup(t);
  f.set(p, GRASS);
  use('till', 'stone_hoe', [x + 20, y, z]);
  assert.equal(f.get(p), GRASS);
  use('till', 'stone_hoe');
  assert.equal(f.get(p), IDs.soil[0]);
  assert.ok(s.inv.slots[0].d);
  for (const b of [WATER, SPRING_WATER, V('wood_slab', 0, 2)]) {
    f.set([x + 4, y, z], b);
    grow(12);
    assert.equal(f.get(p), IDs.soil[1]);
    f.set([x + 4, y, z], AIR);
    grow(120);
    assert.equal(f.get(p), IDs.soil[0]);
  }
  grow(300);
  assert.equal(f.get(p), DIRT);
  assert.equal(f.plots.size, 0);
});
test('крыша задерживает дождь, темнота останавливает рост, факел освещает посадку', async (t) => {
  const { use, p, f, grow, x, y, z, k, world } = await setup(t);
  f.set(p, IDs.soil[0]);
  use('use', 'seeds');
  f.weather = 4;
  f.set([x, y + 3, z], STONE);
  grow(200);
  assert.deepEqual(f.plots.get(k).slice(1), [0, -200]);
  f.set([x + 1, y + 1, z], V('torch'));
  grow(200);
  assert.ok(f.plots.get(k)[1] > 0);
  f.set([x + 1, y + 1, z], AIR);
  f.set([x, y + 3, z], AIR);
  world.time = 450;
  grow(10);
  assert.equal(f.lit(p), 0);
  assert.equal(f.get(p), IDs.soil[1]);
});
for (const [name, [count, seed]] of Object.entries(crops))
  test(name + ' — посадка, все стадии, повторная попытка сбора', async (t) => {
    const { use, p, f, grow, top, s, server } = await setup(t);
    f.set(p, IDs.soil[0]);
    f.weather = 3;
    use('use', seed);
    assert.equal(s.inv.slots[0], null);
    const stages = new Set();
    for (let i = 0; i < 105; i++) {
      stages.add(f.get(top));
      grow(10);
    }
    assert.equal(stages.size, count);
    assert.ok(F[f.get(top)].ripe);
    assert.ok(dropsFor(f.get(top), null).length > 0);
    use('use', null, top);
    const n = server.items.list.size;
    assert.ok(n > 0);
    use('use', null, top);
    assert.equal(server.items.list.size, n);
    assert.equal(f.get(top), name === 'tomato' ? IDs.crop_tomato[2] : AIR);
    f.set(top, IDs.crop_wheat[0]);
    f.set(p, DIRT);
    assert.equal(f.get(top), AIR);
  });
test('еда прерывается, требует удержания, насыщение расходуется первым, молоко лечит', async (t) => {
  const { s, f } = await setup(t);
  s.food = [3, 0];
  s.inv.slots[0] = { id: 'bread', n: 2 };
  const op = (op, n) => f.action(s, { slot: 0, op }, n);
  op('eat', 0);
  op('cancel', 400);
  op('finish', 1500);
  op('eat', 1800);
  op('finish', 1900);
  assert.equal(s.inv.slots[0].n, 2);
  op('eat', 2000);
  op('finish', 3400);
  op('finish', 3500);
  assert.equal(s.inv.slots[0].n, 1);
  assert.deepEqual(s.food, [8, 6]);
  f.tick(1, 1);
  assert.equal(s.food[0], 8);
  assert.ok(s.food[1] < 6);
  s.needs.poison = 12;
  s.inv.slots[0] = { id: 'milk', n: 1 };
  op('eat', 4000);
  op('finish', 5500);
  assert.equal(s.needs.poison, 0);
  assert.equal(s.inv.slots[0].id, 'bucket');
});
test('источник забирается один раз, ведро возвращается после полива и заливает костёр', async (t) => {
  const { f, p, s, use } = await setup(t);
  f.set(p, WATER);
  use('fill', 'bucket');
  assert.equal(f.get(p), AIR);
  assert.equal(s.inv.slots[0].id, 'water_bucket');
  f.set(p, IDs.soil[0]);
  use('pour');
  assert.equal(f.get(p), IDs.soil[1]);
  assert.equal(s.inv.slots[0].id, 'bucket');
  f.set(p, CAMPFIRE_LIT);
  use('pour', 'water_bucket');
  assert.equal(f.get(p), CAMPFIRE_WET);
  assert.equal(s.inv.slots[0].id, 'bucket');
});
test('все продукты печи, запрещённые слоты и костёр', async (t) => {
  const { f, p, h, k, server, use } = await setup(t);
  f.set(p, FURNACE);
  for (const [id, result] of Object.entries(cook)) {
    const slots = [{ id, n: 1 }, { id: 'coal', n: 1 }, null];
    h.boxes.set(k, slots);
    f.kitchen(4);
    assert.equal(slots[2], null);
    f.kitchen(4);
    assert.equal(slots[2].id, result);
    const inv = createInventory();
    inv.cursor = { id: 'stone', n: 1 };
    for (const slot of [36, 37, 38]) assert.equal(chestMove(inv, slots, { op: 'click', button: 'left', slot }), false);
  }
  f.set(p, CAMPFIRE_LIT);
  use('use', 'beef');
  f.kitchen(15);
  assert.ok([...server.items.list.values()].some((a) => a.st.id === 'roast_beef'));
});
test('компост, подкормка, горшок и обе части чучела', async (t) => {
  const { p, f, top, use } = await setup(t);
  f.set(p, IDs.composter[0]);
  for (let i = 0; i < 4; i++) use('use', 'seeds');
  assert.equal(F[f.get(p)].state, 4);
  use('use');
  assert.equal(F[f.get(p)].state, 0);
  f.set(p, IDs.soil[0]);
  use('use', 'potato');
  use('use', 'fertilizer', top);
  assert.ok(F[f.get(top)].state > 0);
  f.set(p, IDs.pot[0]);
  use('use', 'poppy');
  assert.equal(F[f.get(p)].potted, 'poppy');
  f.set(p, AIR);
  assert.ok(f.place(p, IDs.scarecrow[0]));
  assert.ok(F[f.get(top)].top);
  f.set(top, AIR);
  assert.equal(f.get(p), AIR);
});
for (const kind of [0, 1, 2])
  test(['ягнёнок', 'телёнок', 'цыплёнок'][kind] + ' — рождение, кормление и взросление', async (t) => {
    const { s, p, f, use, animal, stock, server } = await setup(t);
    const a = animal(kind),
      b = animal(kind, 78);
    b.x += 0.9;
    const food = kind === 2 ? 'seeds' : 'wheat';
    for (const id of [77, 78]) use('animal', food, p, s, { id });
    stock.step(0.5, [s]);
    const baby = [...server.sheep.list.values()].find((b) => b.young);
    assert.ok(baby);
    assert.equal(baby.kind, kind);
    assert.deepEqual(baby.parents, [77, 78]);
    assert.ok(a.cool > f.clock && b.cool > f.clock);
    const n = baby.adult;
    use('animal', food, p, s, { id: baby.id });
    assert.equal(baby.adult, n - 150);
    f.clock += 1000;
    stock.step(0.5, [s]);
    assert.equal(baby.young, 0);
  });
test('два игрока доят одну корову, курица несёт яйцо, снаряд исчезает', async (t) => {
  const { animal, use, p, s, stock, server, session, join, f } = await setup(t);
  const b = session(await join('Друг'));
  b.y = s.y;
  animal(1);
  for (const a of [s, b]) use('animal', 'bucket', p, a, { id: 77 });
  assert.deepEqual(
    [s, b].map((a) => a.inv.slots[0].id),
    ['milk', 'bucket'],
  );
  const hen = animal(2, 78);
  hen.lay = 0;
  stock.step(0.5, [s]);
  assert.ok(hen.lay > f.clock);
  assert.ok([...server.items.list.values()].some((a) => a.st.id === 'egg'));
  use('throw', 'egg');
  assert.equal(stock.eggs.length, 1);
  for (let j = 0; j < 50; j++) stock.step(0.1, [s]);
  assert.equal(stock.eggs.length, 0);
});
test('гроза при входе, права хоста, два зрителя бочки под крышей', async (t) => {
  const { bot, s, join, f, p, x, y, z, session } = await setup(t);
  f.command(s, '/weather гроза');
  assert.equal(f.weather, 1);
  s.host = true;
  f.command(s, '/hunger выкл');
  f.command(s, '/weather гроза');
  const other = await join('Лето');
  session(other).y = y;
  await other.waitFor('season', (m) => m.weather === 5 && !m.on);
  f.set(p, IDs.barrel[0]);
  f.set([x, y + 1, z], STONE);
  for (const b of [bot, other]) b.send({ type: 'home', x, y, z });
  const [u, v] = await Promise.all([bot.waitFor('chest'), other.waitFor('chest')]);
  assert.equal(u.slots.length, 18);
  s.inv.slots[0] = { id: 'tomato', n: 7 };
  const shift = (b, token, seq, slot) => b.send({ type: 'chestMove', op: 'shift', seq, slot, token });
  shift(bot, u.token, 1, 0);
  await other.waitFor('chest', (m) => m.slots[0]?.n === 7);
  shift(bot, u.token, 2, 36);
  shift(other, v.token, 1, 36);
  await bot.waitFor('chest', (m) => !m.slots[0]);
  await other.waitFor('chest', (m) => !m.slots[0]);
  assert.equal((s.inv.slots[0]?.n || 0) + (session(other).inv.slots[0]?.n || 0), 7);
});
test('перезапуск — посадки, готовка, возраст, родители, окрас, голод, отмена еды', async (t) => {
  const dir = makeTempDir();
  t.after(() => removeDir(dir));
  const { p, x, y, z, f, h, k, use, grow, s, stop, animal } = await setup(t, { dir });
  f.weather = 5;
  f.set(p, IDs.soil[0]);
  use('use', 'seeds');
  grow(200);
  const oven = [x + 1, y, z],
    key = oven.join(',');
  f.set(oven, FURNACE);
  h.boxes.set(key, [{ id: 'potato', n: 2 }, { id: 'coal', n: 1 }, null]);
  f.kitchen(3);
  Object.assign(animal(1), { adult: 1000, parents: [3, 4], young: 14 });
  s.food = [6, 2];
  use('eat', 'pie');
  await stop();
  const a = await startServer({ dir });
  t.after(() => a.stop());
  const b = a.session(await a.join('Фермер'));
  assert.equal(b.food[0], 6);
  assert.ok(!b.meal);
  assert.equal(b.inv.slots[0].id, 'pie');
  const farm = a.server.farm;
  assert.equal(farm.weather, 5);
  assert.ok(farm.plots.get(k)[1] >= 200);
  assert.ok(farm.kitchens.get(key).t >= 3);
  assert.equal(a.server.homes.boxes.get(key)[0].n, 2);
  const calf = a.server.sheep.list.get(77);
  assert.deepEqual(calf.parents, [3, 4]);
  assert.equal(calf.coat, 31);
  assert.equal(calf.adult, 1000);
});
