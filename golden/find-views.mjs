// Точки для снимков в мире проверки FPS: глубокая вода, пещера с лавой, шахта — ближайшие к точке появления.
//   node golden/find-views.mjs <папка, где лежит game> [зерно]
import path from 'node:path';
import { pathToFileURL } from 'node:url';
const [, , root, seed = 20] = process.argv;
const use = (f) => import(pathToFileURL(path.resolve(root, 'game/js', f)).href);
const { Generator } = await use('worldgen.js'), { BLOCKS, B } = await use('blocks.js');
const g = new Generator(Number(seed), true, 3, true, 2), sea = g.sea ?? 24;
let water = null;
for (let r = 8; r < 900 && !water; r += 8) for (let a = 0; a < 64 && !water; a++) {
  const x = Math.floor(Math.cos((a * Math.PI) / 32) * r), z = Math.floor(Math.sin((a * Math.PI) / 32) * r);
  if (g.column(x, z).h < sea - 5) water = { x, z, r, h: g.column(x, z).h };
}
console.log('вода', JSON.stringify(water), 'уровень', sea);
// Светлое место под землёй: из какой пустой клетки, откуда свет виден напрямую, видно побольше его источников
const chunks = new Map(), at = (x, y, z) => {
  const k = `${x >> 4},${z >> 4}`;
  if (!chunks.has(k)) chunks.set(k, g.generateChunk(x >> 4, z >> 4).data);
  return chunks.get(k)[(y << 8) | ((z & 15) << 4) | (x & 15)];
};
const id = (name) => BLOCKS.findIndex((b) => b?.name === name);
const names = { лава: ['lava'], кристаллы: ['crystal', 'amethyst'], рельсы: ['rail', 'rail_x'] };
for (const [what, list] of Object.entries(names)) {
  const ids = new Set(list.map(id).filter((i) => i > 0));
  let best = null;
  for (let cx = -5; cx <= 5; cx++) for (let cz = -5; cz <= 5; cz++) for (let i = 0; i < 256; i += 5) for (let y = 6; y < 76; y += 2) {
    const x = cx * 16 + (i & 15), z = cz * 16 + (i >> 4);
    if (at(x, y, z) !== 0 || at(x, y + 1, z) !== 0 || g.column(x, z).h < y + 6) continue;
    let n = 0, sx = 0, sy = 0, sz = 0;
    for (let a = 0; a < 32; a++) for (const slope of [-0.6, -0.3, 0]) { // лучи во все стороны
      const dx = Math.cos((a * Math.PI) / 16), dz = Math.sin((a * Math.PI) / 16);
      for (let t = 1; t < 14; t += 0.5) {
        const b = at(Math.floor(x + 0.5 + dx * t), Math.floor(y + 0.5 + slope * t), Math.floor(z + 0.5 + dz * t));
        if (ids.has(b)) { if (t > 2) { n++; sx += dx; sy += slope; sz += dz; } break; }
        if (b !== 0) break;
      }
    }
    if (n > (best?.n ?? 0)) best = { n, x: x + 0.5, y: y + 0.6, z: z + 0.5, yaw: Math.atan2(-sx, -sz), pitch: Math.atan2(sy, Math.hypot(sx, sz)) };
  }
  console.log(what, JSON.stringify(best));
}
