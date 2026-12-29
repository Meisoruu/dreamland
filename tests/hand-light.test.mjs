// Свет на руке и предмете: темнеет в темноте, светлеет и окрашивается у источника, меняется плавно;
// светящийся предмет в руке освещает руку и всё вокруг.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import * as THREE from 'three';
import { HandLight, HeldGlow, itemLight, lightSource } from '../game/js/hand-light.js';
import { EMIT, emitColor } from '../game/js/emission.js';
import { BLOCK_GLSL, HELD_LIGHTS, blockBrightness, lightBrightness } from '../game/js/sky-model.js';
import { BLOCK_LIGHT_COLOR } from '../game/js/config.js';
import { AIR, STONE, C, CAMPFIRE_LIT, OPAQUE } from '../game/js/blocks.js';
import { ITEMS, blockOfItem } from '../game/js/items.js';

const SIDES = [[1, 0, 0], [-1, 0, 0], [0, 1, 0], [0, -1, 0], [0, 0, 1], [0, 0, -1]];
// Маленький мир: блоки «x,y,z» → номер, свет блоков растекается как в игре, небо — одно число на всё
function room(cells, sky = 0) {
  const light = new Map(), queue = [];
  const block = (x, y, z) => cells[`${x},${y},${z}`] ?? AIR;
  for (const [k, id] of Object.entries(cells)) if (EMIT[id]) { light.set(k, EMIT[id]); queue.push(k); }
  while (queue.length) {
    const k = queue.shift(), [x, y, z] = k.split(',').map(Number);
    for (const [a, b, c] of SIDES) {
      const n = `${x + a},${y + b},${z + c}`, l = light.get(k) - 1;
      if (l > (light.get(n) ?? 0) && !OPAQUE[block(x + a, y + b, z + c)]) { light.set(n, l); queue.push(n); }
    }
  }
  return { sky, getBlock: block, getLight() { return this.sky; }, getBlockLight: (x, y, z) => light.get(`${x},${y},${z}`) ?? 0 };
}
const at = (world, x, { item = null, sky = 14 } = {}) => ({ world, base: new THREE.Color(1, 1, 1), sky, flicker: 1, x: x + 0.5, y: 1.5, z: 0.5, item });
const rgb = (c) => [c.r, c.g, c.b];
const near = (a, b, eps = 0.02) => a.forEach((v, i) => assert.ok(Math.abs(v - b[i]) < eps, `${a} ≈ ${b}`));

test('яркость руки — как у места: день, ночь, тёмная пещера', () => {
  const day = new HandLight().update(0, at(room({}, 14), 0));
  near(rgb(day), [1, 1, 1]);
  const night = new HandLight().update(0, at(room({}, 14), 0, { sky: 3 }));
  near(rgb(night), Array(3).fill(lightBrightness(14, 3)));
  const cave = new HandLight().update(0, at(room({}, 0), 0));
  assert.ok(cave.r < 0.05 && cave.r > 0.03, `в темноте темно, но видно: ${cave.r}`);
  // Шейдеры выключены — свет один на весь мир
  near(rgb(new HandLight().update(0, { ...at(room({}, 0), 0), sky: null })), [1, 1, 1]);
});

test('рядом с источником рука светлее и берёт его оттенок', () => {
  for (const [id, x] of [[CAMPFIRE_LIT, 2], [blockOfItem('torch'), 2], [C.lava, 3], [C.magma, 1], [C.crystal, 1], [C.amethyst, 1]]) {
    const world = room({ [`${x},1,0`]: id });
    const c = new HandLight().update(0, at(world, 0));
    const tint = emitColor(id), k = blockBrightness(EMIT[id] - x), dark = lightBrightness(0, 14);
    near(rgb(c), tint.map((v) => Math.max(dark, v * k)), 1e-6);
    assert.ok(Math.max(...rgb(c)) > dark, `источник ${id} освещает`);
  }
  // Источник на полу: руке достаётся свет нижней из двух клеток, где стоит игрок
  const floor = new HandLight().update(0, at(room({ '1,0,0': C.magma }), 0));
  near(rgb(floor), emitColor(C.magma).map((v) => Math.max(lightBrightness(0, 14), v * blockBrightness(EMIT[C.magma] - 1))), 1e-6);
  assert.ok(floor.r > floor.b * 1.5, 'оттенок магмы заметен');
  assert.deepEqual(emitColor(CAMPFIRE_LIT), BLOCK_LIGHT_COLOR);
  assert.ok(emitColor(C.crystal)[2] > emitColor(C.crystal)[0], 'лазурный кристалл — голубой');
  // Источник ищется по свету: за углом, из двух — тот, что освещает клетку
  const world = room({ '0,1,3': C.crystal, '-9,1,0': C.lava, '-3,1,0': STONE });
  assert.equal(lightSource(world, 0, 1, 2), C.crystal);
  assert.equal(lightSource(world, -4, 1, 0), C.lava);
  assert.equal(lightSource(world, 0, 1, 0), C.lava, 'лава ярче и достаёт в обход камня');
  assert.equal(lightSource(room({}), 0, 1, 0), 0);
});

test('переходы плавные: свет → темнота, темнота → костёр, смена предмета', () => {
  const dt = 1 / 60;
  const run = (h, args, frames) => {
    let prev = h.color.clone(), jump = 0;
    for (let i = 0; i < frames; i++) {
      const c = h.update(dt, args);
      jump = Math.max(jump, Math.abs(c.r - prev.r), Math.abs(c.g - prev.g), Math.abs(c.b - prev.b));
      prev = c.clone();
    }
    return jump;
  };
  const open = room({}, 14), dark = room({}, 0), fire = room({ '1,1,0': CAMPFIRE_LIT });
  const h = new HandLight();
  h.update(dt, at(open, 0));
  for (const [args, name] of [[at(dark, 0), 'в пещеру'], [at(fire, 0), 'к костру'], [at(dark, 0), 'от костра'], [at(dark, 0, { item: 'torch' }), 'взял факел'], [at(dark, 0), 'убрал факел']]) {
    const jump = run(h, args, 120);
    assert.ok(jump > 0.005 && jump < 0.14, `${name}: за кадр не больше ${jump.toFixed(3)}`);
  }
  const cave = new HandLight().update(0, at(dark, 0));
  near(rgb(h.color), rgb(cave), 0.01); // через 2 с — ровно свет места
});

test('светящийся предмет в руке: рука светлая, свет вокруг слабеет с расстоянием и идёт за игроком', () => {
  const dark = room({}, 0), h = new HandLight();
  for (let i = 0; i < 90; i++) h.update(1 / 60, at(dark, 0, { item: 'torch' }));
  near(rgb(h.color), BLOCK_LIGHT_COLOR.map((v) => v * blockBrightness(12)), 0.01);
  const lit = (x) => h.glow.shine(new THREE.Color(0, 0, 0), x + 0.5, 1.15, 0.5, 1).r;
  assert.ok(lit(1) > lit(3) && lit(3) > lit(5) && lit(5) > 0 && lit(7) === 0, `${[1, 3, 5, 7].map(lit)}`);
  h.update(1 / 60, at(dark, 40, { item: 'torch' }));
  assert.ok(lit(40) > 0.7 && lit(0) === 0, 'свет движется вместе с игроком');
  // Факел у друга в двух блоках освещает и мою руку
  const mine = new HandLight(), friend = new HeldGlow();
  friend.update(5, 'torch', 2.5, 1.5, 0.5);
  near(rgb(mine.update(0, { ...at(dark, 0), others: [friend] })), BLOCK_LIGHT_COLOR.map((v) => v * blockBrightness(8)), 0.01);
  // Не светится — и не светит
  const g = new HeldGlow();
  g.update(1, 'stone_pickaxe', 0, 0, 0);
  g.update(1, null, 0, 0, 0);
  assert.equal(g.level, 0);
  for (const id of ['torch', 'crystal', 'amethyst', 'magma', 'lava_bucket']) {
    assert.ok(ITEMS[id], id);
    const glow = new HeldGlow();
    glow.update(5, id, 0, 0, 0);
    assert.ok(glow.level > 3, `${id} светит`);
  }
  // Сам факел виден и в темноте, обычный предмет — нет
  const c = new THREE.Color(), gloom = new THREE.Color(0.08, 0.08, 0.08);
  near(rgb(itemLight(c, gloom, 'torch')), [1, 1, 1]);
  near(rgb(itemLight(c, gloom, 'stone')), [0.08, 0.08, 0.08]);
  near(rgb(itemLight(c, gloom, null)), [0.08, 0.08, 0.08]);
});

test('шейдер мира знает о предметах в руках нескольких игроков', () => {
  assert.ok(HELD_LIGHTS >= 2);
  assert.match(BLOCK_GLSL, new RegExp(`uniform vec4 kHeld\\[${HELD_LIGHTS}\\]`));
  assert.match(BLOCK_GLSL, /vec3 kubBlockLight\(float level, vec3 at\)/);
});
