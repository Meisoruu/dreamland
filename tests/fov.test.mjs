import { test } from 'node:test';
import assert from 'node:assert/strict';
import { SPEED, SPRINT_FOV } from '../game/js/config.js';
import { sprintFovTarget, smoothFov } from '../game/js/fov-logic.js';

test('sprint FOV grows by about ten percent for a walking sprint', () => {
  const target = sprintFovTarget({ baseFov: 75, speed: SPEED.sprint });
  assert.ok(target > 82 && target < 83);
});

test('sprint FOV smoothly approaches and returns to base independent of frame rate', () => {
  const target = sprintFovTarget({ baseFov: 75, speed: SPEED.sprint });
  const oneFrame = smoothFov(75, target, 1 / 60);
  const twoHalfFrames = smoothFov(smoothFov(75, target, 1 / 120), target, 1 / 120);
  assert.ok(oneFrame > 75 && oneFrame < target);
  assert.ok(Math.abs(oneFrame - twoHalfFrames) < 0.001);
  const returning = smoothFov(target, 75, 0.12);
  assert.ok(returning < target && returning > 75);
});

test('flight sprint is capped and stopping, sneaking or a wall interrupt returns to base', () => {
  const base = 75;
  const cap = sprintFovTarget({ baseFov: base, speed: SPEED.flySprint });
  assert.equal(cap, base * SPRINT_FOV.max);
  const interruptedTarget = sprintFovTarget({ baseFov: base, speed: SPEED.walk });
  assert.equal(interruptedTarget, base);
  assert.ok(smoothFov(cap, interruptedTarget, 0.12) < cap);
});

test('zero speed effect leaves FOV unchanged', () => {
  assert.equal(sprintFovTarget({ baseFov: 75, speed: SPEED.flySprint, effect: 0 }), 75);
});
