// Эталон сборки: вершины, свет и проходы нескольких чанков, как их считает игра на JavaScript.
//   mesh.mjs <папка, где лежит game> <куда писать> <имя случая …>
// Настоящие чанки создаёт генератор, искусственные — случайная смесь блоков (те же числа повторяет тест на Rust).
import { gzipSync } from 'node:zlib';
import { writeFileSync } from 'node:fs';
import path from 'node:path';
import { pathToFileURL } from 'node:url';
const [, , root, out, ...names] = process.argv;
const use = (f) => import(pathToFileURL(path.resolve(root, 'game/js', f)).href);
const { Generator } = await use('worldgen.js'), { BLOCKS } = await use('blocks.js'), { mulberry32 } = await use('noise.js');
const { BIG_SIZE, fillBig, buildChunk } = await use('mesh-core.js');
const { CASES } = await import('./mesh-cases.mjs'), { GONE, CLEAR } = await import('./lib.mjs');

const VOLUME = 16 * 16 * 124;
const [ICE, SNOW] = CLEAR.map((n) => BLOCKS.findIndex((b) => b.name === n));
function world(c) {
  const chunks = new Map();
  if (c.world) {
    const [seed, ...features] = c.world, g = new Generator(seed, ...features);
    for (let dx = -1; dx <= 1; dx++) for (let dz = -1; dz <= 1; dz++) {
      const [cx, cz] = [c.at[0] + dx, c.at[1] + dz];
      chunks.set(`${cx},${cz}`, { ...g.generateChunk(cx, cz), cx, cz });
    }
    return chunks;
  }
  // Смесь: ground — слоёв сплошной земли из первых блоков списка, выше — случайные блоки с заданной плотностью
  const { seed, ground, height, density, blocks } = c.mix, rnd = mulberry32(seed);
  const list = blocks[0] === '*' ? BLOCKS.slice(1).filter((b) => !GONE.includes(b.name)).map((b) => b.id ?? BLOCKS.indexOf(b)) : blocks.map((n) => BLOCKS.findIndex((b) => b.name === n));
  if (list.includes(-1)) throw new Error(`нет блока: ${blocks[list.indexOf(-1)]}`);
  for (let dz = -1; dz <= 1; dz++) for (let dx = -1; dx <= 1; dx++) {
    const data = new Uint16Array(VOLUME);
    let maxY = 0;
    for (let y = 0; y < ground + height; y++) for (let z = 0; z < 16; z++) for (let x = 0; x < 16; x++) {
      if (y >= ground && rnd() >= density) continue;
      data[(y << 8) | (z << 4) | x] = list[Math.floor(rnd() * list.length)];
      maxY = y;
    }
    const [cx, cz] = [c.at[0] + dx, c.at[1] + dz];
    chunks.set(`${cx},${cz}`, { data, maxY, cx, cz });
  }
  return chunks;
}

const u32 = (...v) => Buffer.from(new Uint32Array(v).buffer);
const raw = (a) => Buffer.from(a.buffer, a.byteOffset, a.byteLength);
for (const name of names.length ? names : Object.keys(CASES)) {
  const c = CASES[name], chunks = world(c);
  for (const { data } of chunks.values()) data.forEach((id, i) => { if (id === ICE) data[i] = SNOW; });
  const get = (x, z) => chunks.get(`${x},${z}`), mid = get(...c.at);
  const big = new Uint16Array(BIG_SIZE), o = buildChunk(big, mid.maxY, fillBig(big, get, mid), ...c.at);
  const parts = [];
  for (const k of ['solid', 'cutout', 'water']) {
    const g = o[k];
    if (!g) { parts.push(u32(0, 0)); continue; }
    const n = g.position.length / 3, gray = new Float32Array(n);
    for (let i = 0; i < n; i++) {
      gray[i] = g.color[i * 3];
      if (g.color[i * 3 + 1] !== gray[i] || g.color[i * 3 + 2] !== gray[i]) throw new Error('цвет вершины не серый');
    }
    parts.push(u32(n, g.index.length), raw(g.position), raw(g.uv), raw(gray), raw(g.aux ?? new Float32Array(n * 2)),
      raw(g.light), raw(new Uint32Array(g.index)), raw(g.rows), raw(g.submerged ?? new Uint8Array(n)), raw(g.blight));
  }
  const moving = (o.cutout?.motion ?? []).flat();
  parts.push(raw(o.links), u32(o.litLow, moving.length), u32(...moving), raw(o.light), u32(o.blockLight ? 1 : 0));
  if (o.blockLight) parts.push(raw(o.blockLight));
  const file = gzipSync(Buffer.concat(parts), { level: 9 });
  writeFileSync(path.join(out, `${name}.bin.gz`), file);
  console.log(name, 'граней', ['solid', 'cutout', 'water'].map((k) => (o[k]?.index.length ?? 0) / 6).join(' / '), 'подвижных', moving.length / 7, 'КБ', Math.round(file.length / 1024));
}
