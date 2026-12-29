import { test } from 'node:test';
import assert from 'node:assert/strict';
import { WaterSimulator } from '../server/water.mjs';
import { BlockPhysics } from '../server/physics.mjs';
import { ItemEntities } from '../server/item-entities.mjs';
import { AIR, SAND, STONE, WATER, WATER_FALLING, WATER_FLOW_1, WATER_FLOW_2, WATER_FLOW_7, CAMPFIRE, CAMPFIRE_WET, isLiquid, liquidHeight, SPRING_WATER } from '../game/js/blocks.js';
import { sanitize } from '../game/js/net.js';
import { PAD_SIZE, P, buildChunkArrays } from '../game/js/mesh-core.js';

// Expected outcomes follow Mojang-mapped FlowingFluid and WaterFluid in the installed Minecraft 26.2 client jar.
class WaterWorld {
  constructor() {
    this.blocks = new Map();
    this.loaded = new Set();
    this.onChange = () => {};
  }
  key(x, y, z) { return `${x},${y},${z}`; }
  isChunkLoaded(cx, cz) { return this.loaded.has(`${cx},${cz}`); }
  load(cx = 0, cz = 0) { this.loaded.add(`${cx},${cz}`); }
  getLoaded(x, y, z) { return this.get(x, y, z); }
  chunk(cx, cz) {
    const a = new Uint8Array(16 * 16 * 64);
    return a;
  }
  chunkMods(cx, cz) {
    const mods = [];
    for (const [k, id] of this.blocks) {
      const [x, y, z] = k.split(',').map(Number);
      if ((x >> 4) === cx && (z >> 4) === cz) mods.push((y << 8) | ((z & 15) << 4) | (x & 15), id);
    }
    return mods;
  }
  get(x, y, z) {
    if (y < 0) return 12;
    if (y >= 64) return AIR;
    return this.blocks.get(this.key(x, y, z)) ?? AIR;
  }
  set(x, y, z, id) {
    const before = this.get(x, y, z);
    if (before === id) return false;
    if (id === AIR) this.blocks.delete(this.key(x, y, z));
    else this.blocks.set(this.key(x, y, z), id);
    this.onChange(x, y, z, before, id);
    return true;
  }
  setMany(list) { for (const [x, y, z, id] of list) this.set(x, y, z, id); return true; }
}

function setup(config = {}) {
  const world = new WaterWorld();
  for (let cx = -1; cx <= 1; cx++) for (let cz = -1; cz <= 1; cz++) world.load(cx, cz);
  for (let x = -10; x <= 10; x++) for (let z = -10; z <= 10; z++) world.set(x, 0, z, STONE);
  const sim = new WaterSimulator(world, { config: { tickMs: 250, perTick: 400, infiniteSources: true, maxLevel: 7, ...config } });
  world.onChange = (x, y, z, before, after) => sim.onBlockChange(x, y, z, before, after);
  const settle = (limit = 500) => {
    for (let i = 0; i < limit && sim.pending; i++) sim.step();
    assert.equal(sim.pending, 0, 'вода должна закончить обработку очереди');
  };
  return { world, sim, settle };
}

test('лужа растекается на семь клеток и останавливается', () => {
  const { world, sim, settle } = setup();
  world.set(0, 1, 0, WATER);
  sim.onBlockChange(0, 1, 0, AIR, WATER);
  sim.step();
  assert.deepEqual([[1, 0], [-1, 0], [0, 1], [0, -1]].map(([x, z]) => isLiquid(world.get(x, 1, z))), [true, true, true, true], 'источник без ближайшей ямы течёт по всем сторонам');
  settle();
  assert.equal(world.get(7, 1, 0), WATER_FLOW_7);
  assert.equal(world.get(8, 1, 0), AIR);
  assert.equal(isLiquid(world.get(0, 1, 7)), true, 'вода растекается в стороны');
});

test('водопад доходит до земли и растекается по опоре', () => {
  const { world, sim, settle } = setup();
  world.set(0, 6, 0, WATER);
  sim.onBlockChange(0, 6, 0, AIR, WATER);
  settle();
  assert.ok(isLiquid(world.get(0, 1, 0)));
  assert.ok(isLiquid(world.get(1, 1, 0)));
});

test('канава рядом с источником заполняется водой', () => {
  const { world, sim, settle } = setup();
  world.set(0, 1, 0, STONE);
  world.set(0, 2, 0, WATER);
  sim.onBlockChange(0, 2, 0, AIR, WATER);
  settle();
  assert.ok(isLiquid(world.get(1, 1, 0)), 'вода стекает в понижение и заполняет канаву');
});

test('Minecraft 26.2: ровная площадка получает дискретный ромб до седьмого уровня', () => {
  const { world, sim, settle } = setup();
  world.set(0, 1, 0, WATER);
  sim.onBlockChange(0, 1, 0, AIR, WATER);
  settle();
  for (let x = -8; x <= 8; x++) for (let z = -8; z <= 8; z++) {
    const expected = Math.abs(x) + Math.abs(z) <= 7;
    assert.equal(isLiquid(world.get(x, 1, z)), expected, `клетка ${x},1,${z}`);
  }
});

test('Minecraft 26.2: стены закрытой комнаты удерживают воду', () => {
  const { world, sim, settle } = setup();
  for (let n = -2; n <= 2; n++) {
    for (const x of [-2, 2]) world.set(x, 1, n, STONE);
    for (const z of [-2, 2]) world.set(n, 1, z, STONE);
  }
  world.set(0, 1, 0, WATER);
  sim.onBlockChange(0, 1, 0, AIR, WATER);
  settle();
  assert.ok(isLiquid(world.get(1, 1, 1)));
  for (let n = -4; n <= 4; n++) {
    assert.equal(world.get(-3, 1, n), AIR);
    assert.equal(world.get(3, 1, n), AIR);
    assert.equal(world.get(n, 1, -3), AIR);
    assert.equal(world.get(n, 1, 3), AIR);
  }
});

test('Minecraft 26.2: стена блокирует прямой путь, поток расходится по бокам', () => {
  const { world, sim, settle } = setup();
  for (let z = -3; z <= 3; z++) world.set(1, 1, z, STONE);
  world.set(0, 1, 0, WATER);
  sim.onBlockChange(0, 1, 0, AIR, WATER);
  settle();
  assert.ok(isLiquid(world.get(0, 1, 1)));
  assert.equal(world.get(1, 1, 0), STONE);
  assert.equal(world.get(2, 1, 0), AIR, 'обход стены длиннее дальности потока');
});

test('Minecraft 26.2: вертикальная шахта получает падающую воду, затем боковой поток', () => {
  const { world, sim, settle } = setup();
  world.set(0, 6, 0, WATER);
  sim.onBlockChange(0, 6, 0, AIR, WATER);
  settle();
  for (let y = 1; y <= 5; y++) assert.ok(isLiquid(world.get(0, y, 0)), `уровень ${y}`);
  assert.ok(isLiquid(world.get(1, 1, 0)), 'на дне поток распространяется в стороны');
});

test('Minecraft 26.2: край платформы направляет воду к ближайшему обрыву', () => {
  const { world, sim, settle } = setup();
  for (let x = 0; x <= 2; x++) for (let z = -1; z <= 1; z++) world.set(x, 1, z, STONE);
  world.set(1, 2, 0, WATER);
  sim.onBlockChange(1, 2, 0, AIR, WATER);
  settle();
  assert.ok(isLiquid(world.get(3, 2, 0)) || isLiquid(world.get(-1, 2, 0)));
  assert.ok(isLiquid(world.get(1, 2, 2)) || isLiquid(world.get(1, 2, -2)));
  assert.ok(isLiquid(world.get(3, 1, 0)) || isLiquid(world.get(-1, 1, 0)));
});

test('Minecraft 26.2: вода заполняет углубление и не проходит через его бортик', () => {
  const { world, sim, settle } = setup();
  for (let n = -2; n <= 2; n++) {
    for (const x of [-2, 2]) world.set(x, 1, n, STONE);
    for (const z of [-2, 2]) world.set(n, 1, z, STONE);
  }
  world.set(0, 2, 0, WATER);
  sim.onBlockChange(0, 2, 0, AIR, WATER);
  settle();
  assert.ok(isLiquid(world.get(1, 1, 0)));
  assert.equal(world.get(2, 1, 0), STONE);
  assert.equal(world.get(3, 1, 0), AIR);
});

test('Minecraft 26.2: среди препятствий первым выбирается кратчайший путь к яме', () => {
  const { world, sim } = setup();
  for (let x = -10; x <= 10; x++) for (let z = -10; z <= 10; z++) world.set(x, 1, z, STONE);
  for (let z = -2; z <= 1; z++) world.set(1, 2, z, STONE);
  world.set(1, 1, 2, AIR); // ближайший слив за открытым концом перегородки
  world.set(0, 2, 0, WATER);
  sim.onBlockChange(0, 2, 0, AIR, WATER);
  sim.step();
  assert.ok(isLiquid(world.get(0, 2, 1)), 'короткая дуга к сливу');
  assert.equal(world.get(0, 2, -1), AIR, 'длинная дуга пока не выбрана');
});

test('Minecraft 26.2: два источника над опорой восстанавливают источник между ними', () => {
  const { world, sim, settle } = setup();
  world.set(0, 1, 0, WATER);
  world.set(2, 1, 0, WATER);
  sim.onBlockChange(0, 1, 0, AIR, WATER);
  sim.onBlockChange(2, 1, 0, AIR, WATER);
  settle();
  assert.equal(world.get(1, 1, 0), WATER);
});

test('вода заливает костёр, а мокрый костёр отдаёт воду соседней клетке', () => {
  const { world, sim, settle } = setup();
  world.set(1, 1, 0, CAMPFIRE);
  world.set(0, 1, 0, WATER);
  sim.onBlockChange(0, 1, 0, AIR, WATER);
  settle();
  assert.equal(world.get(1, 1, 0), CAMPFIRE_WET);
  assert.ok(isLiquid(world.get(2, 1, 0)));
});

test('Minecraft 26.2: источник не вытесняет поток вниз, поток обновляется своим тиком', () => {
  const { world, sim, settle } = setup({ perTick: 1 });
  world.onChange = () => {};
  world.set(0, 2, 0, WATER_FLOW_1);
  world.onChange = (x, y, z, before, after) => sim.onBlockChange(x, y, z, before, after);
  world.set(0, 3, 0, WATER);
  const first = sim.step();
  assert.equal(first.changes.some(([x, y, z]) => x === 0 && y === 2 && z === 0), false, 'тик источника не перезаписывает занятый водой блок');
  settle();
  assert.equal(world.get(0, 2, 0), WATER_FALLING, 'тик соседнего блока переводит поток в падающее состояние');
});

test('Minecraft 26.2: вода падает после удаления блока под источником', () => {
  const { world, sim, settle } = setup();
  world.set(0, 1, 0, STONE);
  world.set(0, 2, 0, WATER);
  sim.onBlockChange(0, 2, 0, AIR, WATER);
  settle();
  world.set(0, 1, 0, AIR);
  settle();
  assert.ok(isLiquid(world.get(0, 1, 0)));
  assert.ok(isLiquid(world.get(1, 1, 0)) || isLiquid(world.get(-1, 1, 0)));
});

test('после удаления источника зависимая текучая вода уходит', () => {
  const { world, sim, settle } = setup();
  world.set(0, 1, 0, WATER);
  sim.onBlockChange(0, 1, 0, AIR, WATER);
  settle();
  world.set(0, 1, 0, AIR);
  settle();
  for (let x = 1; x <= 7; x++) assert.equal(world.get(x, 1, 0), AIR, `клетка ${x}`);
});

test('два источника с опорой создают третий, отключённый режим — текучую воду', () => {
  const run = (infiniteSources) => {
    const { world, sim, settle } = setup({ infiniteSources });
    world.set(0, 1, 0, WATER);
    world.set(2, 1, 0, SPRING_WATER);
    sim.onBlockChange(0, 1, 0, AIR, WATER);
    sim.onBlockChange(2, 1, 0, AIR, SPRING_WATER);
    settle();
    return world.get(1, 1, 0);
  };
  assert.equal(run(true), WATER);
  assert.equal(run(false), WATER_FLOW_1);
});

test('камень отводит течение в соседнюю клетку', () => {
  const { world, sim, settle } = setup();
  world.set(0, 1, 0, WATER);
  world.set(1, 1, 0, STONE);
  sim.onBlockChange(0, 1, 0, AIR, WATER);
  sim.onBlockChange(1, 1, 0, AIR, STONE);
  settle();
  assert.equal(world.get(1, 1, 0), STONE);
  assert.ok(isLiquid(world.get(0, 1, 1)));
});

test('за такт обрабатывается заданный предел, очередь продолжается позже', () => {
  const { world, sim } = setup({ perTick: 3 });
  world.set(0, 1, 0, WATER);
  sim.onBlockChange(0, 1, 0, AIR, WATER);
  const first = sim.step();
  assert.ok(first.processed <= 3);
  assert.ok(first.remaining > 0);
  for (let i = 0; i < 300 && sim.pending; i++) sim.step();
  assert.equal(sim.pending, 0);
});

test('старые источники при загрузке чанка не планируют растекание', () => {
  const { world, sim } = setup();
  world.set(0, 1, 0, WATER);
  sim.queue.length = 0;
  sim.head = 0;
  sim.queued.clear();
  sim.onChunkLoaded(0, 0, world.chunk(0, 0));
  assert.equal(sim.pending, 0);
  world.set(1, 1, 0, WATER_FLOW_1);
  sim.onChunkLoaded(0, 0, world.chunk(0, 0));
  assert.ok(sim.pending > 0, 'загружаются только существующие текучие клетки');
});

test('уровни поверхности различаются, а любая вода считается жидкостью', () => {
  assert.ok(liquidHeight(WATER) > liquidHeight(WATER_FLOW_1));
  assert.ok(liquidHeight(WATER_FLOW_1) > liquidHeight(WATER_FLOW_2));
  assert.ok(liquidHeight(WATER_FLOW_1, WATER) === 1);
  assert.equal(isLiquid(WATER_FLOW_7), true);
});

test('пакетная синхронизация проверяет координаты и новые id текучей воды', () => {
  assert.deepEqual(sanitize({ type: 'blocks', list: [1, 2, 3, WATER_FLOW_1] }), { type: 'blocks', list: [1, 2, 3, WATER_FLOW_1] });
  assert.equal(sanitize({ type: 'blocks', list: [1, 2, 3, 65535] }), null);
  assert.equal(sanitize({ type: 'blocks', list: [1, 2, 3] }), null);
});

test('меш использует высоту уровня воды и скрывает грани между равными клетками', () => {
  const makePad = (...cells) => {
    const pad = new Uint8Array(PAD_SIZE);
    for (const [x, y, z, id] of cells) pad[(y + 1) * P * P + (z + 1) * P + x + 1] = id;
    return pad;
  };
  const single = buildChunkArrays(makePad([1, 1, 1, WATER_FLOW_1]), 2).water;
  const top = Math.max(...single.position.filter((_, i) => i % 3 === 1));
  assert.ok(Math.abs(top - (1 + 7 / 9)) < 1e-5);
  const adjacent = buildChunkArrays(makePad([1, 1, 1, WATER], [2, 1, 1, WATER]), 2).water;
  assert.equal(adjacent.position.length / 12, 10, 'у пары равных клеток остаётся 10 наружных граней вместо 12');
});

test('песок проходит сквозь текучую воду, а предмет держится у её поверхности', () => {
  const { world } = setup();
  world.set(0, 1, 0, STONE);
  world.set(0, 2, 0, WATER_FLOW_1);
  world.set(0, 4, 0, SAND);
  const physics = new BlockPhysics(world, { onBlock() {}, onFall() {} });
  physics.notify(0, 4, 0);
  physics.tick(0);
  assert.equal(world.get(0, 2, 0), SAND);

  const { world: pool } = setup();
  pool.set(0, 1, 0, STONE);
  pool.set(0, 2, 0, WATER_FLOW_1);
  const entities = new ItemEntities(pool);
  const item = entities.spawn({ id: 'dirt', n: 1 }, 0.5, 4, 0.5);
  for (let i = 0; i < 80; i++) entities.step(0.05);
  const expected = 2 + liquidHeight(WATER_FLOW_1) + 0.125;
  assert.ok(Math.abs(item.y - expected) < 0.02, `предмет должен плавать около ${expected}, сейчас ${item.y}`);
});
