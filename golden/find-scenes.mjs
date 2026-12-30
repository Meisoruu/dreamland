// Одиннадцать видов для сверки картинки (раздел 7.5): ищет подходящие места в мире проверки FPS.
//   node golden/find-scenes.mjs <папка, где лежит game> > golden/scenes.json
// Вид: место глаза, поворот, доля суток, под водой ли, какие блоки поставить.
import path from 'node:path';
import { pathToFileURL } from 'node:url';
const [, , root, seed = 20] = process.argv;
const use = (f) => import(pathToFileURL(path.resolve(root, 'game/js', f)).href);
const { Generator } = await use('worldgen.js'), { BLOCKS } = await use('blocks.js'), { BIOMES } = await use('biomes.js');
const g = new Generator(Number(seed), true, 3, true, 2), sea = g.sea ?? 24;
const id = (name) => { const i = BLOCKS.findIndex((b) => b?.name === name); if (i < 0) throw new Error(`нет блока ${name}`); return i; };
const chunks = new Map(), at = (x, y, z) => {
  const k = `${x >> 4},${z >> 4}`;
  if (!chunks.has(k)) chunks.set(k, g.generateChunk(x >> 4, z >> 4).data);
  return chunks.get(k)[(y << 8) | ((z & 15) << 4) | (x & 15)];
};
const round = (v) => Math.round(v * 1000) / 1000;
/** Самое широкое место биома недалеко от начала мира и сторона, где он тянется дальше */
function place(names, up, pitch, phase) {
  const ids = new Set(names.map((n) => BIOMES.findIndex((b) => b.name === n)));
  const same = (x, z) => ids.has(g.column(Math.floor(x), Math.floor(z)).biome);
  let best = null;
  for (let r = 16; r < 1400 && !(best?.n > 170); r += 24) for (let a = 0; a < 48; a++) {
    const x = Math.floor(Math.cos((a * Math.PI) / 24) * r), z = Math.floor(Math.sin((a * Math.PI) / 24) * r);
    if (!same(x, z)) continue;
    let n = 0, far = 0, yaw = 0;
    for (let b = 0; b < 24; b++) {
      const w = (b * Math.PI) / 12;
      let d = 4;
      while (d < 40 && same(x - Math.sin(w) * d, z - Math.cos(w) * d)) d += 4;
      n += d / 4;
      // Близкие склоны и стволы закрыли бы вид
      const h = g.column(x, z).h, open = [4, 8, 14].every((k) => g.column(Math.floor(x - Math.sin(w) * k), Math.floor(z - Math.cos(w) * k)).h <= h + 1);
      if (open && d > far) { far = d; yaw = w; }
    }
    if (n > (best?.n ?? 0)) best = { n, x, z, yaw };
  }
  const { x, z, yaw } = best;
  let y = g.column(x, z).h + 1;
  while (at(x, y, z) !== 0 || at(x, y + 1, z) !== 0) y++;
  return { at: [x + 0.5, round(y + up), z + 0.5], yaw: round(yaw), pitch, phase };
}
/** Пустое место под землёй, откуда видно побольше блоков `list` */
function under(list, mx = 0, mz = 0, top = 76, step = 5) {
  const ids = new Set(list.map(id));
  const near = top > 76 ? 2 : 5;
  let best = null;
  for (let cx = mx - near; cx <= mx + near; cx++) for (let cz = mz - near; cz <= mz + near; cz++) for (let i = 0; i < 256; i += step) for (let y = 6; y < top; y += 2) {
    const x = cx * 16 + (i & 15), z = cz * 16 + (i >> 4);
    if (at(x, y, z) !== 0 || at(x, y + 1, z) !== 0 || g.column(x, z).h < y + (top > 76 ? 3 : 6)) continue;
    let n = 0, sx = 0, sy = 0, sz = 0;
    for (let a = 0; a < 32; a++) for (const slope of [-0.6, -0.3, 0]) {
      const dx = Math.cos((a * Math.PI) / 16), dz = Math.sin((a * Math.PI) / 16);
      for (let t = 1; t < 14; t += 0.5) {
        const b = at(Math.floor(x + 0.5 + dx * t), Math.floor(y + 0.5 + slope * t), Math.floor(z + 0.5 + dz * t));
        if (ids.has(b)) { if (t > 2) { n++; sx += dx; sy += slope; sz += dz; } break; }
        if (b !== 0) break;
      }
    }
    if (n > (best?.n ?? 0)) best = { n, at: [x + 0.5, round(y + 0.6), z + 0.5], yaw: round(Math.atan2(-sx, -sz)), pitch: round(Math.atan2(sy, Math.hypot(sx, sz))) };
  }
  return best;
}
/** Шахта: ближайшая к началу мира, вид вдоль рельсов */
function mine() {
  const p = g.locate('mine', 0, 0);
  return under(['rail', 'rail_x'], Math.floor(p.x) >> 4, Math.floor(p.z) >> 4, 120, 1);
}
const col = (x, z) => g.column(Math.floor(x), Math.floor(z)).h;
/** Глубокая вода и сторона, где берег ближе всего */
function lake() {
  for (let r = 8; r < 900; r += 8) for (let a = 0; a < 64; a++) {
    const x = Math.floor(Math.cos((a * Math.PI) / 32) * r) + 0.5, z = Math.floor(Math.sin((a * Math.PI) / 32) * r) + 0.5;
    if (col(x, z) >= sea - 5) continue;
    let near = 99, yaw = 0;
    for (let b = 0; b < 64; b++) {
      const w = (b * Math.PI) / 32;
      let d = 2;
      while (d < near && col(x - Math.sin(w) * d, z - Math.cos(w) * d) <= sea) d++;
      if (d < near) { near = d; yaw = w; }
    }
    return { x, z, yaw: round(yaw) };
  }
}
const water = lake(), hill = place(['Равнины', 'Цветущий луг'], 12, -0.1, 0.47);
// Дом: дощатая коробка 9 × 5 × 9 с окнами и факелом, внутри — верстак, печь и сундук; стоит в небе над равниной
const [hx, hz] = [Math.floor(hill.at[0]), Math.floor(hill.at[2])], hy = Math.floor(hill.at[1]) + 8, blocks = [];
for (let x = 0; x < 9; x++) for (let y = 0; y < 5; y++) for (let z = 0; z < 9; z++) {
  const wall = x === 0 || x === 8 || z === 0 || z === 8, flat = y === 0 || y === 4;
  if (!wall && !flat) continue;
  const window = y === 2 && (x === 4 || z === 4);
  blocks.push([hx + x, hy + y, hz + z, id(window ? 'glass' : 'planks')]);
}
blocks.push([hx + 2, hy + 1, hz + 1, id('workbench')], [hx + 4, hy + 1, hz + 1, id('torch')], [hx + 6, hy + 1, hz + 1, id('furnace')]);
const scenes = [
  { name: 'лес', ...place(['Лес', 'Берёзовая роща'], 5, -0.1, 0.2) },
  { name: 'закат', ...hill, yaw: 1.5708, phase: 0.478 },
  { name: 'ночь', ...hill, yaw: -1.5708, pitch: 0.18, phase: 0.6 },
  { name: 'болото', ...place(['Болото'], 6, -0.2, 0.12) },
  { name: 'снег', ...place(['Снежная равнина', 'Снежный лес'], 6, -0.15, 0.1) },
  { name: 'пустыня', ...place(['Пустыня', 'Красная пустыня'], 7, -0.15, 0.32) },
  { name: 'берег', at: [water.x, sea + 4, water.z], yaw: water.yaw, pitch: -0.3, phase: 0.1 },
  { name: 'под водой', at: [water.x, sea - 2, water.z], yaw: water.yaw, pitch: -0.15, phase: 0.15, under: true },
  { name: 'лава', ...under(['lava']), phase: 0.1 },
  { name: 'шахта', ...mine(), phase: 0.1 },
  { name: 'дом', at: [hx + 7.2, hy + 2.6, hz + 7.4], yaw: 0.72, pitch: -0.16, phase: 0.75, blocks },
];
console.log(JSON.stringify({ seed: Number(seed), wind: [3, 1.5], cover: 0.3, day: 2, time: 30, sway: 12, fov: 75, size: [1280, 720], scenes }));
