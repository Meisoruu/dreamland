// Свет блоков (горящий костёр): отдельный канал рядом с небесным — источник LIGHT.campfire, −1 за блок, листва
// и вода гасят сильнее, непрозрачное останавливает, два костра — максимум; вершины модели (blit) и уровни чанка.
import { variants } from '../game/js/home-models.js';
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { BIG, BIG_SIZE, computeLight, computeBlockLight, buildChunk, EMIT } from '../game/js/mesh-core.js';
import { C as cave, STONE, LEAVES, WATER, CAMPFIRE, CAMPFIRE_LIT } from '../game/js/blocks.js';
import { LIGHT, BLOCK_LIGHT_COLOR, CHUNK } from '../game/js/config.js';
import { blockBrightness, lightBrightness, campfireFlicker, LIGHT_MAX, NIGHT_LEVEL } from '../game/js/sky-model.js';

const C = LIGHT.campfire;
// Объём 3×3 чанка: x, z — 0…47 (середина — 16…31), y — 0…63; земля до y = 20, костёр — на y = 21
const at = (x, y, z) => y * BIG * BIG + z * BIG + x;
function world() {
  const big = new Uint8Array(BIG_SIZE);
  for (let z = 0; z < BIG; z++) for (let x = 0; x < BIG; x++) for (let y = 0; y <= 20; y++) big[at(x, y, z)] = STONE;
  return big;
}
const blockOf = (big, maxY = 40) => computeBlockLight(big, new Uint8Array(BIG_SIZE), maxY);
// Туннель вдоль X на высоте 21 (каменные пол, потолок и стены), от x0 до x1 при z = 24
function tunnel(big, x0, x1) {
  for (let x = x0 - 1; x <= x1 + 1; x++) {
    for (let z = 23; z <= 25; z++) for (let y = 21; y <= 22; y++) big[at(x, y, z)] = STONE;
    big[at(x, 21, 24)] = 0;
  }
  big[at(x0 - 1, 21, 24)] = STONE;
  big[at(x1 + 1, 21, 24)] = STONE;
}

test('костёр 13: в его клетке 13, рядом 12, дальше −1 за блок, через 13 блоков — 0', () => {
  assert.equal(C, 13);
  const big = world();
  big[at(24, 21, 24)] = CAMPFIRE_LIT;
  const l = blockOf(big);
  for (let k = 0; k < C; k++) {
    assert.equal(l[at(24 + k, 21, 24)], C - k, `в ${k} блоках по X`);
    assert.equal(l[at(24, 21, 24 - k)], C - k, `в ${k} блоках по Z`);
  }
  assert.equal(l[at(24 + C, 21, 24)], 0);
  assert.equal(l[at(24, 21 + 3, 24)], C - 3, 'вверх тоже');
  assert.equal(l[at(24, 20, 24)], 0, 'в землю — нет');
});

test('незажжённый костёр не светит; нет источников — null (без расчёта и без памяти)', () => {
  const big = world();
  big[at(24, 21, 24)] = CAMPFIRE;
  assert.equal(blockOf(big), null);
  assert.equal(blockOf(world()), null);
  assert.deepEqual([...EMIT.keys()].filter((id) => EMIT[id]), [CAMPFIRE_LIT,...variants.torch.filter(Number.isInteger).sort((a,b)=>a-b),cave.magma,cave.lava,cave.lava_run,cave.lava_thin,cave.crystal,cave.amethyst,cave.lava_edge,cave.lava_falling]);
});

test('камень останавливает; листва гасит на 2 за блок сверх обычного, вода — на 1', () => {
  // Стена во всю высоту объёма
  const big = world();
  big[at(24, 21, 24)] = CAMPFIRE_LIT;
  for (let z = 0; z < BIG; z++) for (let y = 21; y < 64; y++) big[at(27, y, z)] = STONE;
  const l = blockOf(big, 63);
  assert.equal(l[at(26, 21, 24)], C - 2);
  assert.equal(l[at(28, 21, 24)], 0, 'за стеной');

  // В туннеле: костёр, три блока листвы, дальше воздух
  const t = world();
  tunnel(t, 20, 34);
  t[at(20, 21, 24)] = CAMPFIRE_LIT;
  for (let x = 21; x <= 23; x++) t[at(x, 21, 24)] = LEAVES;
  const lt = blockOf(t);
  assert.deepEqual([21, 22, 23, 24].map((x) => lt[at(x, 21, 24)]), [C - 3, C - 6, C - 9, C - 10]);

  const w = world();
  tunnel(w, 20, 34);
  w[at(20, 21, 24)] = CAMPFIRE_LIT;
  for (let x = 21; x <= 23; x++) w[at(x, 21, 24)] = WATER;
  const lw = blockOf(w);
  assert.deepEqual([21, 22, 23, 24].map((x) => lw[at(x, 21, 24)]), [C - 2, C - 4, C - 6, C - 7]);
});

test('два костра — максимум, а не сумма', () => {
  const big = world();
  big[at(20, 21, 24)] = CAMPFIRE_LIT;
  big[at(28, 21, 24)] = CAMPFIRE_LIT;
  const l = blockOf(big);
  assert.equal(l[at(24, 21, 24)], C - 4);
  assert.equal(l[at(22, 21, 24)], C - 2);
});

test('костёр в соседнем чанке освещает блоки среднего (граница — не помеха)', () => {
  const big = world();
  big[at(14, 21, 24)] = CAMPFIRE_LIT; // левый чанк, в двух блоках от границы
  const l = blockOf(big);
  assert.equal(l[at(16, 21, 24)], C - 2);
  assert.equal(l[at(20, 21, 24)], C - 6);
  const out = buildChunk(big, 40, 40);
  assert.ok(out.blockLight, 'у среднего чанка есть свет блоков');
  assert.equal(out.blockLight[(21 << 8) | (8 << 4) | 0], C - 2); // клетка (16, 21, 24) = локальная (0, 21, 8)
});

test('модель: blockLight чанка и blit вершин — у костра больше 0, дальше радиуса 0; небесный свет тот же', () => {
  const lit = world();
  lit[at(17, 21, 17)] = CAMPFIRE_LIT;
  const unlit = world();
  unlit[at(17, 21, 17)] = CAMPFIRE;
  const a = buildChunk(lit, 40, 40);
  const b = buildChunk(unlit, 40, 40);
  assert.deepEqual(a.light, b.light, 'небесный свет от костра не зависит');
  assert.equal(b.blockLight, null);
  for (const g of [b.solid, b.cutout]) if (g) assert.ok(g.blight.every((v) => v === 0));
  assert.equal(a.blockLight[(21 << 8) | (1 << 4) | 1], C, 'клетка костра (локальная 1, 21, 1)');
  assert.equal(a.blockLight[(21 << 8) | (15 << 4) | 15], 0, 'в дальнем углу чанка (28 блоков) — темно');
  // Вершины: верх земли рядом с костром светлее, вдали — 0; длина blit = числу вершин
  const g = a.solid;
  assert.equal(g.blight.length, g.position.length / 3);
  let near = 0, far = 0;
  for (let v = 0; v < g.blight.length; v++) {
    const x = g.position[v * 3], y = g.position[v * 3 + 1], z = g.position[v * 3 + 2];
    if (y !== 21) continue;
    const d = Math.abs(x - 1.5) + Math.abs(z - 1.5);
    if (d < 2) near = Math.max(near, g.blight[v]);
    if (d > 26) far = Math.max(far, g.blight[v]);
  }
  assert.ok(near > 180, `у костра ${near}/255`);
  assert.equal(far, 0);
  assert.ok(a.cutout?.blight.some((v) => v > 200), 'сам костёр (cutout) светится');
});

test('яркость света блоков: 0 при 0, растёт, при 14 не меньше ночного неба; мерцание 0.92…1; цвет тёплый', () => {
  assert.equal(blockBrightness(0), 0);
  for (let l = 1; l <= LIGHT_MAX; l++) assert.ok(blockBrightness(l) > blockBrightness(l - 1));
  assert.equal(blockBrightness(LIGHT_MAX), 1);
  assert.ok(blockBrightness(14) >= lightBrightness(14, NIGHT_LEVEL));
  assert.ok(blockBrightness(C) > lightBrightness(14, NIGHT_LEVEL) * 3, 'у костра ночью намного светлее, чем под луной');
  let lo = 1, hi = 0;
  for (let t = 0; t < 60; t += 0.013) {
    const f = campfireFlicker(t);
    lo = Math.min(lo, f);
    hi = Math.max(hi, f);
  }
  assert.ok(lo >= 0.92 - 1e-9 && hi <= 1 + 1e-9 && hi - lo > 0.04, `мерцание ${lo.toFixed(3)}…${hi.toFixed(3)}`);
  assert.ok(BLOCK_LIGHT_COLOR[0] > BLOCK_LIGHT_COLOR[1] && BLOCK_LIGHT_COLOR[1] > BLOCK_LIGHT_COLOR[2]);
  assert.equal(CHUNK, 16);
});
