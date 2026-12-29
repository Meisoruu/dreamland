import { test } from 'node:test';
import assert from 'node:assert/strict';
import { MapStore, surveyChunk, blockColor, shade, composeCave, project, clockText, MAX_TILES } from '../game/js/minimap-logic.js';
import { BLOCKS, GRASS, STONE, SAND, WATER, LEAVES, AIR } from '../game/js/blocks.js';
import { normalizeSettings, defaultSettings } from '../game/js/settings.js';
import { Generator } from '../game/js/worldgen.js';

function chunk(cx, cz, fill, version = 0) {
  const data = new Uint8Array(256 * 64);
  let maxY = 0;
  for (let y = 0; y < 64; y++) for (let i = 0; i < 256; i++) {
    const id = fill(i & 15, y, i >> 4);
    data[(y << 8) | i] = id;
    if (id) maxY = Math.max(maxY, y);
  }
  return { cx, cz, data, maxY, version, ready: true };
}
const flat = (id, h = 10) => (x, y) => (y < h ? STONE : y === h ? id : AIR);
const plant = BLOCKS.find((b) => b?.name === 'torch' || /flower|poppy|daisy/.test(b?.name ?? ''));

test('Цвета: трава зеленее, вода синее, песок светлее камня', () => {
  const g = blockColor(GRASS), w = blockColor(WATER), s = blockColor(SAND), k = blockColor(STONE);
  assert.ok(g[1] > g[0] && g[1] > g[2]);
  assert.ok(w[2] > w[0]);
  assert.ok(s[0] + s[1] > k[0] + k[1]);
  for (const b of BLOCKS) if (b?.id) assert.ok(blockColor(b.id).every(Number.isFinite), b.name);
});

test('Съёмка чанка: верхний блок, сквозь растения, глубокая вода темнее мелкой', () => {
  const t = surveyChunk(chunk(0, 0, (x, y, z) => (x === 3 && y > 10 && y < 15 ? LEAVES : flat(GRASS)(x, y, z))));
  assert.equal(t.h[0], 10);
  assert.equal(t.h[3], 14);
  if (plant) assert.equal(surveyChunk(chunk(0, 0, (x, y) => (y === 11 ? plant.id : flat(GRASS)(x, y)))).h[0], 10);
  const sea = surveyChunk(chunk(0, 0, (x, y) => (y > 20 ? AIR : y > (x < 8 ? 19 : 10) ? WATER : SAND)));
  const sum = (i) => sea.rgb[i * 3] + sea.rgb[i * 3 + 1] + sea.rgb[i * 3 + 2];
  assert.ok(sum(2) > sum(12) * 1.2);
});

test('Рельеф: склон к северо-западу светлее, за ним тень', () => {
  assert.ok(shade(20, 18, 18) > shade(20, 20, 20));
  assert.ok(shade(20, 22, 22) < shade(20, 20, 20));
});

test('Карта: место соседних и отрицательных чанков, пустоты прозрачны, правка видна', () => {
  const m = new MapStore();
  assert.ok(m.update(chunk(0, 0, flat(GRASS))));
  assert.ok(m.update(chunk(-1, -1, flat(SAND))));
  const px = m.compose(-8, -8, 16), at = (x, z) => [...px.slice(((z + 8) * 16 + x + 8) * 4, ((z + 8) * 16 + x + 8) * 4 + 4)];
  assert.equal(at(3, 3)[3], 255);
  assert.ok(at(3, 3)[1] > at(3, 3)[0]);
  assert.ok(at(-3, -3)[0] > at(-3, -3)[2]);
  assert.equal(at(3, -3)[3], 0);
  const c = chunk(0, 0, flat(GRASS));
  m.update(c);
  const rev = m.revision;
  c.version++;
  assert.equal(m.update(c), false, 'сменилась только версия');
  c.data[(10 << 8) | 5] = SAND;
  c.version++;
  assert.ok(m.update(c));
  assert.ok(m.revision > rev);
});

test('Карта помнит пройденное, но не растёт без конца', () => {
  const m = new MapStore(), c = chunk(0, 0, flat(GRASS));
  m.update(c);
  m.release(() => false);
  assert.ok(m.get(0, 0).rgb);
  assert.equal(m.get(0, 0).chunk, null);
  for (let i = 1; i <= MAX_TILES + 5; i++) m.update({ ...c, cx: i });
  assert.equal(m.tiles.size, MAX_TILES);
});

test('Пещера: видны только проходы, до которых можно дойти', () => {
  const open = (x, y, z) => y >= 5 && y <= 7 && ((z === 0 && x >= -6 && x <= 6) || (x === 0 && z > 5 && z < 9));
  const px = composeCave((x, y, z) => (open(x, y, z) ? AIR : STONE), 0, 5, 0, 24);
  const seen = (x, z) => px[((z + 12) * 24 + x + 12) * 4 + 3];
  assert.equal(seen(6, 0), 255);
  assert.equal(seen(0, 1), 255, 'стена прохода');
  assert.equal(seen(0, 7), 0, 'чужая пустота за камнем');
});

test('Метки: за краем прижаты к ободу, поворот карты', () => {
  assert.deepEqual(project(30, 0, 60), { x: 0.5, y: 0, edge: false });
  const far = project(0, -500, 60);
  assert.ok(far.edge && Math.abs(far.y + 0.9) < 1e-9);
  // Игрок смотрит на запад (yaw = π/2): то, что на западе, на вращающейся карте сверху
  const west = project(-30, 0, 60, Math.PI / 2);
  assert.ok(Math.abs(west.x) < 1e-9 && west.y < 0);
});

test('Часы и настройки', () => {
  assert.equal(clockText(0, 600), '06:00');
  assert.equal(clockText(450, 600), '00:00');
  assert.equal(defaultSettings(false).minimap, 'north');
  assert.equal(normalizeSettings({ nick: 'А' }, false).minimap, 'north');
  assert.equal(normalizeSettings({ minimap: 'off', minimapZoom: 2 }, false).minimapZoom, 2);
  assert.equal(normalizeSettings({ minimap: 'квадрат', minimapZoom: 9 }, false).minimapZoom, 1);
});

test('Настоящая местность снимается быстро', () => {
  const gen = new Generator(1234, true), list = [];
  for (let i = 0; i < 40; i++) list.push({ cx: i % 8, cz: i >> 3, version: 0, ...gen.generateChunk(i % 8, i >> 3) });
  const m = new MapStore();
  m.update(list[0]);
  const t = performance.now();
  for (const c of list) m.update(c);
  const survey = (performance.now() - t) / 40;
  assert.ok(survey < 3, survey + ' мс на чанк');
});
