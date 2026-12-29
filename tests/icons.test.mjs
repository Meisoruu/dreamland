// Иконки новых предметов: бутылки и уголь — свой пиксель-арт 16×16 (а не палка), все символы маски — в палитре.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { BOTTLE_ROWS, COAL_ROWS } from '../game/js/item-icons.js';
import { ITEMS } from '../game/js/items.js';

test('маски бутылки и угля — 16×16, бутылка симметрична по контуру', () => {
  for (const rows of [BOTTLE_ROWS, COAL_ROWS]) {
    assert.equal(rows.length, 16);
    for (const r of rows) assert.equal(r.length, 16, JSON.stringify(r));
  }
  assert.deepEqual(new Set(BOTTLE_ROWS.join('').replace(/\./g, '')), new Set('okKghsxXd'));
  assert.deepEqual(new Set(COAL_ROWS.join('').replace(/\./g, '')), new Set('0123'));
  for (const r of BOTTLE_ROWS) {
    const edge = [...r].map((c) => (c === '.' ? '.' : '#')).join('');
    assert.equal(edge, [...edge].reverse().join(''), `несимметрично: ${r}`);
  }
  for (const id of ['bottle', 'bottle_dirty', 'bottle_clean', 'coal']) assert.ok(ITEMS[id] && ITEMS[id].block === undefined, id);
});
