import test from 'node:test';
import assert from 'node:assert/strict';
import { AmbientParticles } from '../game/js/ambient-particles.js';
import { GRASS, LEAVES, AIR, WATER, STONE } from '../game/js/blocks.js';

test('Частицы зависят от времени, дождя, поверхности и света', t => {
  t.mock.method(Math, 'random', () => 0.1);
  function sample(phase, rain = 0, under = false, cover = AIR, light = 14) {
    const fx = Object.create(AmbientParticles.prototype);
    const emitted = [];
    fx.credit = 0;
    fx.world = {
      getBlock: (x, y) => y === 4 ? cover : y === 0 ? GRASS : AIR,
      getLight: () => light,
    };
    fx.emit = (kind, x, y) => emitted.push([kind, y]);
    fx.update = () => {};
    fx.tick(0.05, { rotation: { y: 0 }, position: { x: 0, y: 2, z: 0 } }, null, phase, rain, under);
    return emitted;
  }
  assert.deepEqual(sample(0.25), [['pollen', 1.44]]);
  assert.deepEqual(sample(0.75), [['firefly', 1.44]]);
  assert.deepEqual(sample(0.25, 0, false, LEAVES), [['leaf', 3.94]]);
  for (const phase of [0.25, 0.75]) {
    assert.deepEqual(sample(phase, 1), []);
    assert.deepEqual(sample(phase, 0, true), []);
    assert.deepEqual(sample(phase, 0, false, WATER), []);
    assert.deepEqual(sample(phase, 0, false, STONE), []);
    assert.deepEqual(sample(phase, 0, false, AIR, 0), []);
  }
});
