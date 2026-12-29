import { test } from 'node:test';
import assert from 'node:assert/strict';
import { createBurnState, stepBurn } from '../game/js/burning-logic.js';
import { CAMPFIRE, CAMPFIRE_LIT } from '../game/js/blocks.js';
import { blockIntersectsAabb } from '../game/js/block-shapes.js';

test('касание модели костра даёт урон и зажигает таймер горения', () => {
  const state = createBurnState();
  assert.deepEqual(stepBurn(state, 0.5, true, false).hits, [1]);
  assert.ok(state.remaining > 4.4 && state.remaining <= 4.5);
});

test('после отхода огонь наносит урон раз в секунду и затем затухает', () => {
  const state = createBurnState();
  stepBurn(state, 0.5, true, false);
  assert.deepEqual(stepBurn(state, 0.5, false, false).hits, [1]);
  for (let i = 0; i < 8; i++) stepBurn(state, 0.5, false, false);
  assert.equal(state.remaining, 0);
  assert.equal(stepBurn(state, 0.5, false, false).burning, false);
});

test('вода сразу тушит игрока; после выхода из воды огонь не возвращается', () => {
  const state = createBurnState();
  stepBurn(state, 0.5, true, false);
  assert.deepEqual(stepBurn(state, 0.1, false, true), { hits: [], burning: false, extinguished: true });
  assert.deepEqual(stepBurn(state, 0.5, false, false), { hits: [], burning: false, extinguished: false });
});

test('бокс костра жжёт при пересечении, соседняя клетка — нет', () => {
  const aabb = [0.2, 0.1, 0.2, 0.8, 0.8, 0.8];
  assert.equal(blockIntersectsAabb(CAMPFIRE_LIT, 0, 0, 0, aabb), true);
  assert.equal(blockIntersectsAabb(CAMPFIRE_LIT, 1, 0, 0, aabb), false);
  assert.equal(blockIntersectsAabb(CAMPFIRE, 0, 0, 0, aabb), true, 'геометрия общая, урон проверяет только горящий id');
});

