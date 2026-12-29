// Уровни света: небесный свет 0…14 по блокам (mesh-core), небо днём 14 и ночью 3, минимум 1 на экране.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { BIG, BIG_SIZE, computeLight, buildChunk } from '../game/js/mesh-core.js';
import { STONE, LEAVES, WATER } from '../game/js/blocks.js';
import { skyLevel, effectiveLevel, lightBrightness, LIGHT_MAX, NIGHT_LEVEL, SKY_GLSL, DEEP, DEEP_LEVEL, OPEN_LEVEL, depthShade } from '../game/js/sky-model.js';

// Объём 3×3 чанка: x, z — 0…47 (середина — 16…31), y — 0…63
const at = (x, y, z) => y * BIG * BIG + z * BIG + x;
function world() {
  const big = new Uint8Array(BIG_SIZE);
  for (let z = 0; z < BIG; z++) for (let x = 0; x < BIG; x++) for (let y = 0; y <= 20; y++) big[at(x, y, z)] = STONE; // земля до 20
  return big;
}
const lightOf = (big) => computeLight(big, new Uint8Array(BIG_SIZE));

test('под открытым небом — 14; в толще земли — 0', () => {
  const l = lightOf(world());
  assert.equal(l[at(20, 21, 20)], 14);
  assert.equal(l[at(20, 40, 20)], 14);
  assert.equal(l[at(20, 10, 20)], 0);
});

test('туннель со входом: от входа свет падает на 1 за блок; глубже 13 блоков — 0', () => {
  const big = world();
  // Вертикальная шахта у x=16 (вход сверху) и горизонтальный туннель вглубь по +X на высоте 15
  for (let y = 15; y <= 20; y++) big[at(16, y, 24)] = 0;
  for (let x = 17; x <= 40; x++) big[at(x, 15, 24)] = 0;
  const l = lightOf(big);
  assert.equal(l[at(16, 15, 24)], 14, 'под шахтой свет прямо с неба');
  for (let k = 1; k <= 13; k++) assert.equal(l[at(16 + k, 15, 24)], 14 - k, `в ${k} блоках от шахты`);
  assert.equal(l[at(16 + 14, 15, 24)], 0, 'дальше — темно (на экране будет 1)');
});

test('закрытая комната — 0; листва и вода гасят свет сверху', () => {
  const big = world();
  for (let y = 21; y <= 25; y++) for (let z = 20; z <= 26; z++) for (let x = 20; x <= 26; x++) {
    const wall = x === 20 || x === 26 || z === 20 || z === 26 || y === 25;
    big[at(x, y, z)] = wall ? STONE : 0;
  }
  big[at(35, 25, 35)] = LEAVES;
  big[at(35, 24, 35)] = LEAVES;
  for (let y = 15; y <= 20; y++) big[at(10, y, 10)] = WATER;
  const l = lightOf(big);
  assert.equal(l[at(23, 22, 23)], 0, 'внутри комнаты');
  assert.ok(l[at(35, 21, 35)] < 14 && l[at(35, 21, 35)] >= 10, `под двумя слоями листвы: ${l[at(35, 21, 35)]}`);
  assert.ok(l[at(10, 15, 10)] < l[at(10, 20, 10)], 'на дне воды темнее, чем у поверхности');
});

test('модель чанка: вершины в закрытой комнате — без света, снаружи — с полным', () => {
  const big = world();
  for (let y = 21; y <= 25; y++) for (let z = 20; z <= 26; z++) for (let x = 20; x <= 26; x++) {
    big[at(x, y, z)] = x === 20 || x === 26 || z === 20 || z === 26 || y === 25 ? STONE : 0;
  }
  const out = buildChunk(big, 25, 25);
  const pos = out.solid.position, lit = out.solid.light;
  let inside = null, outside = null;
  for (let v = 0; v < lit.length; v++) {
    const x = pos[v * 3] + 16, y = pos[v * 3 + 1], z = pos[v * 3 + 2] + 16; // в координатах объёма
    if (y === 21 && x > 21 && x < 25 && z > 21 && z < 25) inside = lit[v]; // пол комнаты
    if (y === 21 && x > 28 && z > 28) outside = lit[v];
  }
  assert.equal(inside, 0);
  assert.equal(outside, 1);
  assert.equal(out.light[(22 << 8) | ((23 - 16) << 4) | (23 - 16)], 0, 'уровни чанка (для игроков и F3)');
});

test('небо: днём 14, ночью 3, плавно; на экране не меньше 1; яркость растёт с уровнем', () => {
  assert.equal(skyLevel(1), LIGHT_MAX);
  assert.equal(skyLevel(-1), NIGHT_LEVEL);
  let worst = 0;
  for (let i = 0; i < 2000; i++) worst = Math.max(worst, Math.abs(skyLevel(Math.sin(((i + 1) / 2000) * 6.283)) - skyLevel(Math.sin((i / 2000) * 6.283))));
  assert.ok(worst < 0.15, `шаг за 1/2000 суток (0.3 с): ${worst}`); // рассвет — ≈40 с от 3 до 14
  assert.equal(effectiveLevel(14, 3), 3, 'ночью под открытым небом — 3');
  assert.equal(effectiveLevel(5, 3), 1, 'ночью в пещере — 1');
  assert.equal(effectiveLevel(0, 14), 1, 'не меньше 1 даже в полной темноте');
  assert.equal(lightBrightness(14, 14), 1);
  assert.ok(lightBrightness(14, 3) > 0.15 && lightBrightness(14, 3) < 0.3, `ночь: ${lightBrightness(14, 3)}`);
  assert.ok(lightBrightness(0, 14) < 0.1, 'уровень 1 — почти кромешная тьма');
  for (let l = 1; l < 14; l++) assert.ok(lightBrightness(l + 1, 14) > lightBrightness(l, 14));
});

test('под землёй темнее, а ночь на поверхности прежняя; шейдер считает так же', () => {
  assert.ok(lightBrightness(0, 14) < 0.05 && lightBrightness(0, 14) > 0.03 && lightBrightness(2, 14) < 0.08);
  assert.equal(lightBrightness(0, 14), lightBrightness(0, 3));
  assert.ok(Math.abs(lightBrightness(14, 3) - 0.2083) < 0.002, `ночь ${lightBrightness(14, 3)}`);
  assert.deepEqual([depthShade(0), depthShade(DEEP_LEVEL), depthShade(OPEN_LEVEL), depthShade(14)], [DEEP, DEEP, 1, 1]);
  assert.ok(SKY_GLSL.includes(`mix(${DEEP.toFixed(2)}, 1.0, clamp((l - ${DEEP_LEVEL.toFixed(1)}) / ${(OPEN_LEVEL - DEEP_LEVEL).toFixed(1)}`));
});
