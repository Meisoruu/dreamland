// Иконка Кубомира, нарисованная кодом (без чужих картинок и библиотек): изометрический блок травы —
// зелёный верх, земляные бока с травяной каймой, пиксели 8×8 на грань из детерминированного шума.
// Пишет build/icon.ico (16–256, для exe), build/icon.png (256) и game/icon.png (128: окно и вкладка браузера).
// Запуск: node tools/make-icon.mjs (npm run dist запускает его сам — predist).

import fs from 'node:fs';
import path from 'node:path';
import zlib from 'node:zlib';
import { fileURLToPath } from 'node:url';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const hex = (n) => [(n >> 16) & 255, (n >> 8) & 255, n & 255];
const GRASS = [0x5fa83a, 0x6cb844, 0x57992f, 0x74c24c, 0x63ad3e].map(hex);
const DIRT = [0x8a5a36, 0x7a4e2e, 0x94653f, 0x6e4429, 0x85573a].map(hex);
const N = 8; // пикселей на грань

// Детерминированный «шум» для пикселя (грань, i, j)
function pick(list, face, i, j) {
  let h = (face * 73856093) ^ (i * 19349663) ^ (j * 83492791);
  h = Math.imul(h ^ (h >>> 13), 0x5bd1e995);
  h ^= h >>> 15;
  return list[(h >>> 0) % list.length];
}

// Цвет точки на грани: face 0 — верх, 1 — левый бок, 2 — правый бок; u, v ∈ [0, 1)
function faceColor(face, u, v) {
  const i = Math.min(N - 1, Math.floor(u * N)), j = Math.min(N - 1, Math.floor(v * N));
  if (face === 0) return pick(GRASS, 0, i, j);
  // Бока: сверху кайма травы (1–2 пикселя, неровная), ниже земля
  const fringe = 1 + (pick([0, 1], face, i, 99) === 0 ? 1 : 0);
  return j < fringe ? pick(GRASS, face, i, j) : pick(DIRT, face, i, j);
}
const SHADE = [1.0, 0.64, 0.82];

// Решение P = A + u·(B − A) + v·(C − A)
function uv(px, py, A, B, C) {
  const bx = B[0] - A[0], by = B[1] - A[1], cx = C[0] - A[0], cy = C[1] - A[1];
  const det = bx * cy - by * cx;
  const dx = px - A[0], dy = py - A[1];
  return [(dx * cy - dy * cx) / det, (bx * dy - by * dx) / det];
}

// Картинка size×size RGBA (сглаживание — 4×4 выборки на пиксель)
export function renderIcon(size) {
  const S = size, w = 0.43 * S, h = w * 0.5, H = 0.46 * S, y0 = 0.05 * S, cx = S / 2;
  const T = [cx, y0], R = [cx + w, y0 + h], C = [cx, y0 + 2 * h], L = [cx - w, y0 + h];
  const Lb = [L[0], L[1] + H], Cb = [C[0], C[1] + H], Rb = [R[0], R[1] + H];
  const faces = [
    [T, R, L],   // верх: u вдоль T→R, v вдоль T→L
    [L, C, Lb],  // левый бок
    [C, R, Cb],  // правый бок
  ];
  const out = new Uint8Array(S * S * 4);
  const SS = 4;
  for (let y = 0; y < S; y++) {
    for (let x = 0; x < S; x++) {
      let r = 0, g = 0, b = 0, a = 0;
      for (let sy = 0; sy < SS; sy++) {
        for (let sx = 0; sx < SS; sx++) {
          const px = x + (sx + 0.5) / SS, py = y + (sy + 0.5) / SS;
          for (let f = 0; f < 3; f++) {
            const [A, B, Cc] = faces[f];
            const [u, v] = uv(px, py, A, B, Cc);
            if (u < 0 || v < 0 || u >= 1 || v >= 1) continue;
            const col = faceColor(f, u, v);
            // Тёмная кромка по краям граней — блок читается даже в 16×16
            const edge = Math.min(u, v, 1 - u, 1 - v) * (f === 0 ? w : H) < Math.max(0.6, S / 64) ? 0.55 : 1;
            const k = SHADE[f] * edge;
            r += col[0] * k; g += col[1] * k; b += col[2] * k; a++;
            break;
          }
        }
      }
      const o = (y * S + x) * 4;
      if (a) {
        out[o] = Math.round(r / a);
        out[o + 1] = Math.round(g / a);
        out[o + 2] = Math.round(b / a);
        out[o + 3] = Math.round((a / (SS * SS)) * 255);
      }
    }
  }
  return out;
}

// --- PNG ---
const CRC = new Int32Array(256).map((_, n) => {
  let c = n;
  for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
  return c;
});
function crc32(buf) {
  let c = -1;
  for (const byte of buf) c = CRC[(c ^ byte) & 255] ^ (c >>> 8);
  return (c ^ -1) >>> 0;
}
function chunk(type, data) {
  const len = Buffer.alloc(4);
  len.writeUInt32BE(data.length);
  const td = Buffer.concat([Buffer.from(type, 'ascii'), data]);
  const crc = Buffer.alloc(4);
  crc.writeUInt32BE(crc32(td));
  return Buffer.concat([len, td, crc]);
}
export function encodePng(rgba, S) {
  const raw = Buffer.alloc(S * (S * 4 + 1));
  for (let y = 0; y < S; y++) {
    raw[y * (S * 4 + 1)] = 0;
    Buffer.from(rgba.buffer, rgba.byteOffset + y * S * 4, S * 4).copy(raw, y * (S * 4 + 1) + 1);
  }
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(S, 0);
  ihdr.writeUInt32BE(S, 4);
  ihdr[8] = 8; ihdr[9] = 6; // 8 бит, RGBA
  return Buffer.concat([
    Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
    chunk('IHDR', ihdr), chunk('IDAT', zlib.deflateSync(raw, { level: 9 })), chunk('IEND', Buffer.alloc(0)),
  ]);
}

// --- ICO: все размеры как 32-битные BMP (их понимают и Windows, и NSIS у electron-builder) ---
export function encodeIco(sizes) {
  const images = sizes.map((S) => {
    const rgba = renderIcon(S);
    const maskRow = Math.ceil(S / 32) * 4;
    const header = Buffer.alloc(40);
    header.writeUInt32LE(40, 0);
    header.writeInt32LE(S, 4);
    header.writeInt32LE(S * 2, 8); // высота XOR + AND
    header.writeUInt16LE(1, 12);
    header.writeUInt16LE(32, 14);
    header.writeUInt32LE(S * S * 4 + maskRow * S, 20);
    const pixels = Buffer.alloc(S * S * 4);
    for (let y = 0; y < S; y++) {
      for (let x = 0; x < S; x++) {
        const i = ((S - 1 - y) * S + x) * 4, o = (y * S + x) * 4; // снизу вверх, BGRA
        pixels[i] = rgba[o + 2]; pixels[i + 1] = rgba[o + 1]; pixels[i + 2] = rgba[o]; pixels[i + 3] = rgba[o + 3];
      }
    }
    return { S, data: Buffer.concat([header, pixels, Buffer.alloc(maskRow * S)]) };
  });
  const dir = Buffer.alloc(6 + 16 * images.length);
  dir.writeUInt16LE(0, 0);
  dir.writeUInt16LE(1, 2);
  dir.writeUInt16LE(images.length, 4);
  let offset = dir.length;
  images.forEach(({ S, data }, k) => {
    const e = 6 + k * 16;
    dir[e] = S >= 256 ? 0 : S;
    dir[e + 1] = S >= 256 ? 0 : S;
    dir.writeUInt16LE(1, e + 4);
    dir.writeUInt16LE(32, e + 6);
    dir.writeUInt32LE(data.length, e + 8);
    dir.writeUInt32LE(offset, e + 12);
    offset += data.length;
  });
  return Buffer.concat([dir, ...images.map((i) => i.data)]);
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  fs.mkdirSync(path.join(ROOT, 'build'), { recursive: true });
  fs.writeFileSync(path.join(ROOT, 'build', 'icon.ico'), encodeIco([16, 24, 32, 48, 64, 128, 256]));
  fs.writeFileSync(path.join(ROOT, 'build', 'icon.png'), encodePng(renderIcon(256), 256));
  fs.writeFileSync(path.join(ROOT, 'game', 'icon.png'), encodePng(renderIcon(128), 128));
  console.log('Иконка: build/icon.ico, build/icon.png, game/icon.png');
}
