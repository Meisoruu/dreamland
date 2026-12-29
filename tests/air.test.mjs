import { test } from 'node:test';
import assert from 'node:assert/strict';
import { airBubbles, createAir, stepAir } from '../game/js/air-logic.js';
import { WATER, WATER_FLOW_1, WATER_FLOW_7, liquidContainsPoint } from '../game/js/blocks.js';

test('запас воздуха полный при создании и отображается десятью пузырьками', () => {
  const air = createAir();
  assert.equal(air.air, 15);
  assert.equal(airBubbles(air), 10);
});

test('под водой воздух убывает, а пузырьки исчезают по мере расхода', () => {
  const air = createAir();
  assert.deepEqual(stepAir(air, 4, true), []);
  assert.equal(air.air, 11);
  assert.equal(airBubbles(air), 8);
});

test('на нуле воздух наносит два HP каждую секунду', () => {
  const air = { air: 0, damageT: 0 };
  assert.deepEqual(stepAir(air, 0.9, true), []);
  assert.deepEqual(stepAir(air, 0.1, true), [{ cause: 'drown', amount: 2 }]);
  assert.deepEqual(stepAir(air, 2, true), [{ cause: 'drown', amount: 2 }, { cause: 'drown', amount: 2 }]);
  assert.equal(airBubbles(air), 0);
});

test('после выныривания запас полностью восстанавливается за секунду', () => {
  const air = { air: 3, damageT: 0.8 };
  assert.deepEqual(stepAir(air, 1, false), []);
  assert.equal(air.air, 15);
  assert.equal(air.damageT, 0);
  assert.equal(airBubbles(air), 10);
});

test('вход и возрождение получают полный запас воздуха', () => {
  assert.deepEqual(createAir(), { air: 15, damageT: 0 });
});

test('пауза с dt 0 не расходует воздух и не наносит урон', () => {
  const air = { air: 2, damageT: 0.5 };
  assert.deepEqual(stepAir(air, 0, true), []);
  assert.deepEqual(air, { air: 2, damageT: 0.5 });
});

test('голова выше поверхности мелкой воды не тонет, текучая вода учитывается по своей высоте', () => {
  const blocks = new Map([[`0,0,0`, WATER_FLOW_7], [`1,0,0`, WATER_FLOW_1], [`2,0,0`, WATER]]);
  const getBlock = (x, y, z) => blocks.get(`${x},${y},${z}`) ?? 0;
  assert.equal(liquidContainsPoint(getBlock, 0.5, 0.5, 0.5), false, 'поверхность седьмого уровня ниже головы');
  assert.equal(liquidContainsPoint(getBlock, 0.5, 0.05, 0.5), true, 'точка ниже мелкой поверхности в воде');
  assert.equal(liquidContainsPoint(getBlock, 1.5, 0.5, 0.5), true, 'уровни текучей воды тоже заполняют область');
  assert.equal(liquidContainsPoint(getBlock, 2.5, 0.5, 0.5), true, 'обычный источник воды считается так же');
});
