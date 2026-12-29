import { test } from 'node:test';
import assert from 'node:assert/strict';
import { AIR, CAMPFIRE, CAMPFIRE_LIT, CAMPFIRE_WET, BOX_MODELS } from '../game/js/blocks.js';
import { boxFree } from '../game/js/config.js';
import { PAD_SIZE, P, buildChunkArrays } from '../game/js/mesh-core.js';
import { blockIntersectsAabb, rayHitsBlockModel } from '../game/js/block-shapes.js';

function worldSolid(x, y, z, aabb) {
  return blockIntersectsAabb(CAMPFIRE, x, y, z, aabb);
}

test('коробки костра ограничены клеткой и высотой 7/16', () => {
  for (const id of [CAMPFIRE, CAMPFIRE_LIT, CAMPFIRE_WET]) {
    const model = BOX_MODELS[id];
    assert.equal(model.length, 5, 'угли и четыре бревна');
    assert.deepEqual(model.reduce((r, e) => [Math.min(r[0], e.box[0]), Math.min(r[1], e.box[1]), Math.min(r[2], e.box[2]), Math.max(r[3], e.box[3]), Math.max(r[4], e.box[4]), Math.max(r[5], e.box[5])], [16, 16, 16, 0, 0, 0]), [0, 0, 0, 16, 7, 16]);
  }
});

test('меш строится из коробок модели и совпадает с её габаритами', () => {
  const pad = new Uint8Array(PAD_SIZE);
  pad[(1 + 1) * P * P + (1 + 1) * P + (1 + 1)] = CAMPFIRE;
  const mesh = buildChunkArrays(pad, 3).cutout;
  assert.ok(mesh);
  const min = [Infinity, Infinity, Infinity], max = [-Infinity, -Infinity, -Infinity];
  for (let i = 0; i < mesh.position.length; i += 3) {
    for (let axis = 0; axis < 3; axis++) {
      min[axis] = Math.min(min[axis], mesh.position[i + axis]);
      max[axis] = Math.max(max[axis], mesh.position[i + axis]);
    }
  }
  assert.deepEqual(min, [1, 1, 1]);
  assert.deepEqual(max, [2, 1 + 7 / 16, 2]);
});

test('коллизия следует коробкам: центральная щель свободна, полено и опора задевают hitbox', () => {
  assert.equal(blockIntersectsAabb(CAMPFIRE, 0, 0, 0, [0.45, 0.15, 0.45, 0.55, 0.3, 0.55]), false);
  assert.equal(boxFree(worldSolid, 0.5, 0.5, 0.5, 0.2), true, 'над моделью можно пройти');
  assert.equal(boxFree(worldSolid, 0.5, 0.15, 0.5, 0.15), false, 'высокий hitbox пересекает нижние поленья');
});

test('луч проходит сквозь пустоту, но находит полено', () => {
  // Над нижними брёвнами и в центральной щели верхнего слоя.
  const origin = { x: 0.5, y: 0.4, z: -1 }, direction = { x: 0, y: 0, z: 1 };
  assert.equal(rayHitsBlockModel(CAMPFIRE, 0, 0, 0, origin, direction, 5), false);
  assert.equal(rayHitsBlockModel(CAMPFIRE, 0, 0, 0, { ...origin, x: 0.3 }, direction, 5), true);
});

test('рисунок костра: каждое бревно попадает на свою полосу плитки, у огня — тлеющая сторона', async () => {
  const { TILE, MODEL_ITEMS } = await import('../game/js/blocks.js');
  for (const id of [CAMPFIRE, CAMPFIRE_LIT, CAMPFIRE_WET]) {
    assert.ok(MODEL_ITEMS.has(id));
    for (const { box, blockUV, tiles } of BOX_MODELS[id]) {
      assert.ok(tiles.every((t) => t !== undefined));
      for (const a of [0, 1, 2]) assert.ok(box[a] + blockUV[a] >= 0 && box[a + 3] + blockUV[a] <= 16, 'не выходит за плитку');
    }
  }
  const [bed, front, back, left, right] = BOX_MODELS[CAMPFIRE_LIT];
  assert.ok(bed.tiles.every((t) => t === TILE.campfire_lit_top));
  // front стоит у края −Z, back — у +Z, left — у −X, right — у +X: тлеет только грань к середине
  for (const [log, face] of [[front, 5], [back, 4], [left, 1], [right, 0]])
    assert.deepEqual(log.tiles.flatMap((t, i) => (t === TILE.campfire_lit_side ? [i] : [])), [face]);
});

test('пламя: кадры разные, круг замкнут, снизу горячее, не выходит за картинку', async () => {
  const { FLAME, FLAME_COLORS, flamePixel } = await import('../game/js/campfire-model.js');
  const frame = (f) => Array.from({ length: FLAME.w * FLAME.h }, (_, i) => flamePixel(f, i % FLAME.w, Math.floor(i / FLAME.w)));
  const all = Array.from({ length: FLAME.frames }, (_, f) => frame(f));
  assert.equal(new Set(all.map(String)).size, FLAME.frames);
  assert.deepEqual(frame(FLAME.frames), all[0]);
  for (const f of all) {
    assert.ok(f.every((c) => c >= -1 && c < FLAME_COLORS.length));
    const row = (y) => f.slice(y * FLAME.w, (y + 1) * FLAME.w).filter((c) => c >= 0);
    assert.ok(row(2).length >= 8 && row(FLAME.h - 1).length <= 3, 'широкое внизу, острое сверху');
  }
});

test('огонь появляется с горящим костром и исчезает, когда он погас', async () => {
  const THREE = await import('three');
  const { CampfireFX } = await import('../game/js/campfire-fx.js');
  const saved = globalThis.document;
  globalThis.document = { createElement: () => ({ getContext: () => ({ fillRect() {} }) }) };
  try {
    const scene = new THREE.Scene(), fx = new CampfireFX({ scene }), before = scene.children.length;
    fx.setFire(1, 2, 3, true);
    fx.setFire(1, 2, 3, true);
    fx.setFire(5, 2, 3, true);
    assert.equal(scene.children.length, before + 2);
    fx.setFire(1, 2, 3, false);
    assert.equal(scene.children.length, before + 1);
    fx.dispose();
    assert.ok(!scene.children.some((m) => m.geometry === fx.flameGeo));
  } finally {
    globalThis.document = saved;
  }
});
