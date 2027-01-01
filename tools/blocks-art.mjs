// node tools/blocks-art.mjs — картинки блоков из проекта Blockbench `art/blocks.bbmodel` в игру:
// лист `crates/art/data/blocks.png` (плитки 32×32, по 16 в ряду) и имена плиток по порядку в `blocks.txt`.
// Текстура называется так же, как плитка игры; «(образец)» — верх дёрна и песок для сверки, в игру не идут.
import fs from 'node:fs';
import zlib from 'node:zlib';

const N = 32;
const COLS = 16;
const root = new URL('../', import.meta.url);
const project = JSON.parse(fs.readFileSync(new URL('art/blocks.bbmodel', root), 'utf8'));

/** Точки PNG без чересстрочности: 8 бит, RGB, RGBA или палитра */
function readPng(file, name) {
  let at = 8;
  let head, palette, clear;
  const data = [];
  while (at < file.length) {
    const size = file.readUInt32BE(at);
    const body = file.subarray(at + 8, at + 8 + size);
    const type = file.toString('latin1', at + 4, at + 8);
    if (type === 'IHDR') head = body;
    if (type === 'PLTE') palette = body;
    if (type === 'tRNS') clear = body;
    if (type === 'IDAT') data.push(body);
    at += size + 12;
  }
  const [width, height, bits, kind, lace] = [head.readUInt32BE(0), head.readUInt32BE(4), head[8], head[9], head[12]];
  const step = { 2: 3, 3: 1, 6: 4 }[kind];
  if (width !== N || height !== N || bits !== 8 || lace || !step) throw new Error(`${name}: нужна картинка ${N}×${N}, 8 бит, без чересстрочности`);
  const raw = zlib.inflateSync(Buffer.concat(data));
  const line = N * step;
  const rows = Buffer.alloc(line * N);
  for (let y = 0; y < N; y++) {
    const filter = raw[y * (line + 1)];
    for (let i = 0; i < line; i++) {
      const a = i >= step ? rows[y * line + i - step] : 0;
      const b = y ? rows[(y - 1) * line + i] : 0;
      const c = y && i >= step ? rows[(y - 1) * line + i - step] : 0;
      const p = a + b - c;
      const [pa, pb, pc] = [Math.abs(p - a), Math.abs(p - b), Math.abs(p - c)];
      const guess = [0, a, b, (a + b) >> 1, pa <= pb && pa <= pc ? a : pb <= pc ? b : c][filter];
      rows[y * line + i] = raw[y * (line + 1) + 1 + i] + guess;
    }
  }
  const out = Buffer.alloc(N * N * 4, 255);
  for (let i = 0; i < N * N; i++) {
    if (kind === 3) {
      palette.copy(out, i * 4, rows[i] * 3, rows[i] * 3 + 3);
      out[i * 4 + 3] = clear?.[rows[i]] ?? 255;
    } else rows.copy(out, i * 4, i * step, i * step + step);
  }
  return out;
}

function writePng(width, height, pixels) {
  const uint = (n) => {
    const b = Buffer.alloc(4);
    b.writeUInt32BE(n);
    return b;
  };
  const chunk = (type, body) => {
    const data = Buffer.concat([Buffer.from(type), body]);
    return Buffer.concat([uint(body.length), data, uint(zlib.crc32(data))]);
  };
  const line = width * 4;
  const raw = Buffer.alloc((line + 1) * height);
  for (let y = 0; y < height; y++) pixels.copy(raw, y * (line + 1) + 1, y * line, (y + 1) * line);
  return Buffer.concat([
    Buffer.from('89504e470d0a1a0a', 'hex'),
    chunk('IHDR', Buffer.concat([uint(width), uint(height), Buffer.from([8, 6, 0, 0, 0])])),
    chunk('IDAT', zlib.deflateSync(raw, { level: 9 })),
    chunk('IEND', Buffer.alloc(0)),
  ]);
}

const tiles = project.textures
  .map((t) => ({ name: t.name.replace(/\.png$/, ''), source: t.source }))
  .filter((t) => !t.name.endsWith('(образец)'))
  .sort((a, b) => (a.name < b.name ? -1 : 1));
const twice = tiles.find((t, i) => tiles[i + 1]?.name === t.name);
if (twice) throw new Error(`две текстуры с именем ${twice.name}`);

const sheet = Buffer.alloc(COLS * N * Math.ceil(tiles.length / COLS) * N * 4);
tiles.forEach(({ name, source }, i) => {
  const pixels = readPng(Buffer.from(source.slice(source.indexOf(',') + 1), 'base64'), name);
  const [left, top] = [(i % COLS) * N, Math.floor(i / COLS) * N];
  for (let y = 0; y < N; y++) pixels.copy(sheet, ((top + y) * COLS * N + left) * 4, y * N * 4, (y + 1) * N * 4);
});
fs.writeFileSync(new URL('crates/art/data/blocks.png', root), writePng(COLS * N, sheet.length / (COLS * N * 4), sheet));
fs.writeFileSync(new URL('crates/art/data/blocks.txt', root), tiles.map((t) => t.name + '\n').join(''));
console.log(`плиток: ${tiles.length}`);
