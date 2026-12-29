// Заставка portable-exe: её показывает распаковщик, пока игра распаковывается во временную папку
// (10–20 секунд, иначе на экране ничего нет и exe хочется запустить ещё раз — второй запуск
// мешает первому, и Windows пишет, что не найден ffmpeg.dll).
// Рисуется кодом, как и иконка: земляной фон, блок травы, «dreamland» и «ЗАПУСК...» пиксельным шрифтом.
// Пишет build/splash.bmp (24 бита — такой ждёт NSIS). Запуск: node tools/make-splash.mjs (npm run dist — сам).

import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { renderIcon } from './make-icon.mjs';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
export const W = 360, H = 220;

// Шрифт 5×7: только нужные буквы
const FONT = {
  d: ['00001', '00001', '01111', '10001', '10001', '10001', '01111'],
  r: ['00000', '00000', '10110', '11001', '10000', '10000', '10000'],
  e: ['00000', '00000', '01110', '10001', '11111', '10000', '01111'],
  a: ['00000', '00000', '01110', '00001', '01111', '10001', '01111'],
  m: ['00000', '00000', '11010', '10101', '10101', '10101', '10101'],
  l: ['01100', '00100', '00100', '00100', '00100', '00100', '01110'],
  n: ['00000', '00000', '11110', '10001', '10001', '10001', '10001'],
  К: ['10001', '10010', '10100', '11000', '10100', '10010', '10001'],
  У: ['10001', '10001', '10001', '01111', '00001', '10001', '01110'],
  Б: ['11111', '10000', '10000', '11110', '10001', '10001', '11110'],
  О: ['01110', '10001', '10001', '10001', '10001', '10001', '01110'],
  М: ['10001', '11011', '10101', '10101', '10001', '10001', '10001'],
  И: ['10001', '10001', '10011', '10101', '11001', '10001', '10001'],
  Р: ['11110', '10001', '10001', '11110', '10000', '10000', '10000'],
  З: ['01110', '10001', '00001', '00110', '00001', '10001', '01110'],
  А: ['01110', '10001', '10001', '11111', '10001', '10001', '10001'],
  П: ['11111', '10001', '10001', '10001', '10001', '10001', '10001'],
  С: ['01110', '10001', '10000', '10000', '10000', '10001', '01110'],
  '.': ['00000', '00000', '00000', '00000', '00000', '01100', '01100'],
  ' ': ['00000', '00000', '00000', '00000', '00000', '00000', '00000'],
};

// Детерминированный шум для фона
function noise(i, j) {
  let h = (i * 19349663) ^ (j * 83492791) ^ 0x2f6b;
  h = Math.imul(h ^ (h >>> 13), 0x5bd1e995);
  return ((h ^ (h >>> 15)) >>> 0) / 4294967296;
}

export function renderSplash() {
  const px = new Uint8Array(W * H * 3);
  const set = (x, y, [r, g, b]) => {
    if (x < 0 || y < 0 || x >= W || y >= H) return;
    const o = (y * W + x) * 3;
    px[o] = r; px[o + 1] = g; px[o + 2] = b;
  };
  // Фон: тёмная земля, «пиксели» 6×6, рамка
  for (let y = 0; y < H; y++) {
    for (let x = 0; x < W; x++) {
      const k = 0.75 + noise(Math.floor(x / 6), Math.floor(y / 6)) * 0.35;
      const edge = x < 3 || y < 3 || x >= W - 3 || y >= H - 3;
      set(x, y, edge ? [28, 18, 12] : [Math.round(62 * k), Math.round(42 * k), Math.round(28 * k)]);
    }
  }
  // Блок травы (иконка) по центру сверху, с альфой поверх фона
  const S = 96, ix = Math.round((W - S) / 2), iy = 16, icon = renderIcon(S);
  for (let y = 0; y < S; y++) {
    for (let x = 0; x < S; x++) {
      const o = (y * S + x) * 4, a = icon[o + 3] / 255;
      if (!a) continue;
      const b = ((iy + y) * W + ix + x) * 3;
      set(ix + x, iy + y, [0, 1, 2].map((c) => Math.round(icon[o + c] * a + px[b + c] * (1 - a))));
    }
  }
  // Текст с тенью
  const text = (str, scale, y0, color) => {
    const step = 6 * scale, x0 = Math.round((W - (str.length * step - scale)) / 2);
    for (const [shift, col] of [[scale > 2 ? 3 : 2, [20, 12, 8]], [0, color]]) {
      [...str].forEach((ch, n) => {
        const g = FONT[ch];
        if (!g) throw new Error(`нет буквы «${ch}» в шрифте заставки`);
        for (let r = 0; r < 7; r++) for (let c = 0; c < 5; c++) {
          if (g[r][c] !== '1') continue;
          for (let dy = 0; dy < scale; dy++) for (let dx = 0; dx < scale; dx++) {
            set(x0 + n * step + c * scale + dx + shift, y0 + r * scale + dy + shift, col);
          }
        }
      });
    }
  };
  text('dreamland', 4, 124, [255, 255, 255]);
  text('ЗАПУСК...', 2, 172, [214, 200, 170]);
  return px;
}

// BMP 24 бита, строки снизу вверх, BGR, выравнивание строки до 4 байт
export function encodeBmp(rgb, w, h) {
  const row = Math.ceil((w * 3) / 4) * 4;
  const buf = Buffer.alloc(54 + row * h);
  buf.write('BM', 0, 'ascii');
  buf.writeUInt32LE(buf.length, 2);
  buf.writeUInt32LE(54, 10);
  buf.writeUInt32LE(40, 14);
  buf.writeInt32LE(w, 18);
  buf.writeInt32LE(h, 22);
  buf.writeUInt16LE(1, 26);
  buf.writeUInt16LE(24, 28);
  buf.writeUInt32LE(row * h, 34);
  buf.writeInt32LE(2835, 38);
  buf.writeInt32LE(2835, 42);
  for (let y = 0; y < h; y++) {
    for (let x = 0; x < w; x++) {
      const i = (y * w + x) * 3, o = 54 + (h - 1 - y) * row + x * 3;
      buf[o] = rgb[i + 2]; buf[o + 1] = rgb[i + 1]; buf[o + 2] = rgb[i];
    }
  }
  return buf;
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  fs.mkdirSync(path.join(ROOT, 'build'), { recursive: true });
  fs.writeFileSync(path.join(ROOT, 'build', 'splash.bmp'), encodeBmp(renderSplash(), W, H));
  console.log('Заставка: build/splash.bmp');
}
