// Мини-карта: плитки чанков, вид сверху, пещеры, метки и часы.  node golden/minimap.mjs reference
import { createHash } from 'node:crypto';
import { mulberry32, saveJson, use } from './lib.mjs';
const { Generator } = await use('worldgen.js'), { AIR, BEDROCK, BLOCKS, SOLID } = await use('blocks.js');
const { MapStore, blockColor, clockText, composeCave, project } = await use('minimap-logic.js');
const print = (a) => createHash('sha256').update(a).digest('hex').slice(0, 16);
const out = { colors: BLOCKS.map((b, id) => blockColor(id)), areas: [], marks: [], clocks: [] };
for (const [seed, ox, oz] of [[20, 0, 0], [4242, 31, -18], [777, -64, 40]]) {
  const g = new Generator(seed, true, 3, true, 2), store = new MapStore(), chunks = new Map(), tiles = [];
  for (let cz = -4; cz < 4; cz++) for (let cx = -4; cx < 4; cx++) {
    const { data, maxY } = g.generateChunk(ox + cx, oz + cz), c = { cx: ox + cx, cz: oz + cz, data, maxY, version: 0 };
    chunks.set(`${c.cx},${c.cz}`, c);
    store.update(c);
    const t = store.get(c.cx, c.cz);
    tiles.push(print(Buffer.from([...t.rgb, ...t.h])));
  }
  const views = [[-64, -64, 128], [-90, -37, 124], [5, 3, 76]].map(([x, z, n]) => [x, z, n, print(store.compose(ox * 16 + x, oz * 16 + z, n))]);
  const get = (x, y, z) => { const c = chunks.get(`${x >> 4},${z >> 4}`); return y < 0 ? BEDROCK : !c ? -1 : c.data[(y << 8) | ((z & 15) << 4) | (x & 15)]; };
  // Пустоты под землёй, где игрок мог бы стоять
  const r = mulberry32(seed), caves = [];
  while (caves.length < 6) {
    const x = ox * 16 + Math.floor(r() * 110) - 55, z = oz * 16 + Math.floor(r() * 110) - 55, y = 5 + Math.floor(r() * 45);
    if (get(x, y, z) === AIR && SOLID[get(x, y - 1, z)] && store.get(x >> 4, z >> 4).h[((z & 15) << 4) | (x & 15)] > y + 4) {
      caves.push([x, y, z, print(composeCave(get, x, y, z, 76))]);
    }
  }
  out.areas.push({ seed, at: [ox, oz], tiles, views, caves });
}
const r = mulberry32(9);
for (let i = 0; i < 40; i++) {
  const v = [r() * 200 - 100, r() * 200 - 100, [36, 60, 96][i % 3], r() * 7 - 3.5], m = project(...v);
  out.marks.push([...v, m.x, m.y, m.edge]);
  const day = 600 + i * 40, time = r() * day;
  out.clocks.push([time, day, clockText(time, day)]);
}
saveJson('minimap.json.gz', out);
