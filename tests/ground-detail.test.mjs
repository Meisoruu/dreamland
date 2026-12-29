import test from 'node:test';
import assert from 'node:assert/strict';
import { buildChunkArrays, P, PAD_SIZE } from '../game/js/mesh-core.js';
import { GRASS, STONE, TILE, C } from '../game/js/blocks.js';
import { ATLAS_COLS, ATLAS_ROWS } from '../game/js/atlas.js';

function surface(light, covered = false, floor = GRASS) {
  const pad = new Uint16Array(PAD_SIZE);
  for (let z=1; z<P-1; z++) for (let x=1; x<P-1; x++) {
    pad[P*P+z*P+x] = floor;
    if (covered) pad[2*P*P+z*P+x] = STONE;
  }
  return buildChunkArrays(pad, 1, new Uint8Array(PAD_SIZE).fill(light), null, -2, 4).cutout;
}

test('Подстилка стабильна при пересборке, не качается и не возникает в темноте', () => {
  const detail = surface(9);
  assert.deepEqual(detail, surface(9));
  assert.ok(detail.aux.every(v => v === 0));
  const tiles = new Set();
  for (let j=0; j<detail.uv.length; j+=2) {
    tiles.add(Math.floor(detail.uv[j]*ATLAS_COLS) + ATLAS_COLS*Math.floor((1-detail.uv[j+1])*ATLAS_ROWS));
  }
  for (const tile of [TILE.stone,TILE.moss,TILE.twig]) assert.ok(tiles.has(tile));
  assert.equal(surface(0), null);
  // На каменной плите декор возможен, внутри неё — нет.
  const covered = surface(9,true);
  for (let j=1; j<covered.position.length; j+=3) assert.ok(covered.position[j] >= 2);
});

test('на булыжнике нет ни камешков, ни мха', () => {
  assert.equal(surface(9, false, C.cobblestone), null);
  assert.ok(surface(9, false, STONE));
});
