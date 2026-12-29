import { test } from 'node:test';
import assert from 'node:assert/strict';
import { Lava } from '../server/lava.mjs';
import {
  AIR,
  STONE,
  WATER,
  C,
  isLava,
  lavaAmount,
  lavaHeight,
  BLOCK_BY_NAME,
  SOLID,
  LAVA_IDS,
} from '../game/js/blocks.js';
import { HEIGHT } from '../game/js/config.js';
import { PAD_SIZE, P, buildChunkArrays } from '../game/js/mesh-core.js';

function setup({ random = () => 0, perTick = 1000 } = {}) {
  const blocks = new Map(),
    loaded = new Set();
  for (let x = -1; x <= 1; x++) for (let z = -1; z <= 1; z++) loaded.add(`${x},${z}`);
  const sent = [];
  const w = {
    isChunkLoaded: (x, z) => loaded.has(`${x},${z}`),
    getLoaded(x, y, z) {
      return blocks.get(`${x},${y},${z}`) ?? (y <= 1 ? STONE : AIR);
    },
    set(x, y, z, id) {
      assert.ok(this.isChunkLoaded(x >> 4, z >> 4), 'must not write unloaded chunks');
      const old = this.getLoaded(x, y, z);
      if (old === id) return false;
      blocks.set(`${x},${y},${z}`, id);
      lava.change(x, y, z, old, id);
      return true;
    },
  };
  const lava = new Lava(w, (...p) => sent.push(p), { random, perTick });
  const settle = () => {
    for (let i = 0; i < 300 && lava.pending; i++) lava.tick(1.5);
    assert.equal(lava.pending, 0, 'flow must settle');
  };
  return { w, lava, blocks, loaded, sent, settle };
}

test('lava waits 30 game ticks, spreads three cells, and never generates sources', () => {
  const { w, lava, settle } = setup();
  w.set(0, 2, 0, C.lava);
  lava.tick(1.49);
  assert.equal(w.getLoaded(1, 2, 0), AIR);
  lava.tick(0.01);
  assert.equal(w.getLoaded(1, 2, 0), C.lava_run);
  assert.equal(w.getLoaded(2, 2, 0), AIR, 'new cells wait for their own tick');
  settle();
  assert.deepEqual(
    [0, 1, 2, 3, 4].map((x) => w.getLoaded(x, 2, 0)),
    [C.lava, C.lava_run, C.lava_thin, C.lava_edge, AIR],
  );
  w.set(2, 2, 0, C.lava);
  settle();
  assert.equal(w.getLoaded(1, 2, 0), C.lava_run);
});

test('a falling column restores strength at the bottom and drains after source removal', () => {
  const { w, lava, settle, blocks } = setup();
  for (let y = 3; y <= 7; y++)
    for (const [x, z] of [
      [1, 0],
      [-1, 0],
      [0, 1],
      [0, -1],
    ])
      w.set(x, y, z, STONE);
  w.set(0, 7, 0, C.lava);
  lava.tick(1.5);
  assert.equal(w.getLoaded(0, 6, 0), C.lava_falling);
  assert.equal(w.getLoaded(1, 7, 0), STONE);
  settle();
  assert.equal(w.getLoaded(0, 2, 0), C.lava_falling);
  assert.equal(w.getLoaded(3, 2, 0), C.lava_edge);
  w.set(0, 7, 0, AIR);
  settle();
  assert.equal([...blocks.values()].some(isLava), false);
});

test('flow picks every shortest route to a drop within two search steps', () => {
  const { w, lava } = setup();
  for (let x = -5; x <= 5; x++) for (let z = -5; z <= 5; z++) w.set(x, 2, z, STONE);
  w.set(2, 2, 0, AIR);
  w.set(-2, 2, 0, AIR);
  w.set(0, 3, 0, C.lava);
  lava.tick(1.5);
  assert.equal(w.getLoaded(1, 3, 0), C.lava_run);
  assert.equal(w.getLoaded(-1, 3, 0), C.lava_run);
  assert.equal(w.getLoaded(0, 3, 1), AIR);
  assert.equal(w.getLoaded(0, 3, -1), AIR);
});

test('solid walls block lava; removing support starts a downward stream', () => {
  const { w, settle } = setup();
  for (let z = -5; z <= 5; z++) w.set(1, 2, z, STONE);
  w.set(0, 2, 0, C.lava);
  settle();
  assert.equal(w.getLoaded(2, 2, 0), AIR);
  w.set(0, 4, 0, STONE);
  w.set(0, 5, 0, C.lava);
  settle();
  w.set(0, 4, 0, AIR);
  settle();
  assert.equal(w.getLoaded(0, 4, 0), C.lava_falling);
});

test('water above or beside lava produces obsidian or cobblestone, not basalt', () => {
  for (const water of [
    [0, 3, 0],
    [1, 2, 0],
  ]) {
    const { w, settle } = setup();
    w.set(0, 2, 0, C.lava);
    w.set(...water, WATER);
    settle();
    assert.equal(w.getLoaded(0, 2, 0), C.obsidian);
  }
  const { w, settle } = setup();
  w.set(0, 2, 0, C.lava);
  settle();
  w.set(2, 3, 0, WATER);
  settle();
  assert.equal(w.getLoaded(2, 2, 0), C.cobblestone);
});

test('lava falling into water creates stone at the water cell and leaves its source', () => {
  const { w, lava } = setup();
  w.set(0, 3, 0, WATER);
  w.set(0, 4, 0, C.lava);
  lava.tick(1.5);
  assert.equal(w.getLoaded(0, 3, 0), STONE);
  assert.equal(w.getLoaded(0, 4, 0), C.lava);
});

test('unloaded borders preserve uncertain feeds and resume generated lava on load', () => {
  const { w, lava, loaded, blocks, settle } = setup();
  loaded.delete('1,0');
  blocks.set('15,2,0', C.lava_run);
  blocks.set('16,2,0', C.lava);
  lava.add(15, 2, 0);
  settle();
  assert.equal(w.getLoaded(15, 2, 0), C.lava_run);
  assert.equal(w.getLoaded(17, 2, 0), AIR);
  loaded.add('1,0');
  lava.load(1, 0);
  settle();
  assert.equal(w.getLoaded(17, 2, 0), C.lava_run);
});

test('flow strengthening schedules the next update four times later in 3/4 cases', () => {
  const { lava, blocks } = setup({ random: () => 0.5 });
  blocks.set('0,2,0', C.lava_edge);
  blocks.set('-1,2,0', C.lava);
  lava.add(0, 2, 0);
  lava.tick(1.5);
  assert.equal(blocks.get('0,2,0'), C.lava_run);
  assert.equal(lava.queue.get('0,2,0').due, 7.5);
});

test('bounded processing retains pending work; all lava states survive names and have proper heights', () => {
  const { w, lava, settle } = setup({ perTick: 1 });
  w.set(0, 2, 0, C.lava);
  w.set(8, 2, 0, C.lava);
  lava.tick(1.5);
  assert.equal(w.getLoaded(9, 2, 0), AIR);
  settle();
  assert.equal(w.getLoaded(11, 2, 0), C.lava_edge);
  for (const id of LAVA_IDS) {
    assert.equal(SOLID[id], 0);
    assert.equal(lavaHeight(id), lavaAmount(id) / 9);
    assert.equal(lavaHeight(id, C.lava_falling), 1);
  }
  assert.equal(BLOCK_BY_NAME.get('lava_falling'), C.lava_falling);
});

test('lava meshes render decreasing heights and continuous vertical columns', () => {
  const pad = new Uint16Array(PAD_SIZE),
    i = (x, y, z) => (y + 1) * P * P + (z + 1) * P + x + 1;
  pad[i(1, 2, 1)] = C.lava_edge;
  const mesh = buildChunkArrays(pad, 3);
  const positions = mesh.cutout.position;
  assert.ok(positions.length > 0);
  const maxY = Math.max(...Array.from(positions).filter((_, n) => n % 3 === 1));
  assert.ok(Math.abs(maxY - (2 + 2 / 9)) < 1e-5);
  pad[i(1, 2, 1)] = C.lava_falling;
  pad[i(1, 3, 1)] = C.lava_falling;
  const column = buildChunkArrays(pad, 3).cutout.position;
  assert.ok(
    Array.from(column).some((v, n) => n % 3 === 1 && v === 3),
    'lower column reaches the next cell',
  );
  assert.equal(column.length / 3, 40, 'internal horizontal faces are culled');
  assert.ok(HEIGHT > 7);
});
