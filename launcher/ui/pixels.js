// Фон и надпись лаунчера рисуются кодом — чужих картинок нет
import { mulberry32 } from './shared/noise.js';

function tile(size, scale, paint) {
  const c = document.createElement('canvas');
  c.width = c.height = size * scale;
  const ctx = c.getContext('2d');
  for (let y = 0; y < size; y++) for (let x = 0; x < size; x++) {
    ctx.fillStyle = paint(x, y);
    ctx.fillRect(x * scale, y * scale, scale, scale);
  }
  return `url(${c.toDataURL()})`;
}

export function paintBackgrounds(root) {
  const a = mulberry32(7), b = mulberry32(19);
  // Тёмная кладка: ряды камней со сдвигом, тень снизу и справа
  root.style.setProperty('--stone', tile(16, 3, (x, y) => {
    const row = Math.floor(y / 4), at = (x + (row % 2) * 4) % 8;
    const k = (y % 4 === 3 || at === 7 ? 23 : y % 4 === 0 ? 36 : 31) + Math.floor(a() * 5);
    return `rgb(${k},${k},${k})`;
  }));
  root.style.setProperty('--dirt', tile(16, 4, () => {
    const k = 0.62 + b() * 0.5;
    return `rgb(${Math.round(74 * k)},${Math.round(50 * k)},${Math.round(34 * k)})`;
  }));
}

const FONT = {
  D: ['11110', '10001', '10001', '10001', '11110'], R: ['11110', '10001', '11110', '10010', '10001'], E: ['11111', '10000', '11110', '10000', '11111'],
  A: ['01110', '10001', '11111', '10001', '10001'], M: ['10001', '11011', '10101', '10001', '10001'], L: ['10000', '10000', '10000', '10000', '11111'], N: ['10001', '11001', '10101', '10011', '10001'],
};

// Объёмная надпись из каменных кубиков, поросших сверху травой
export function paintLogo(canvas, word = 'DREAMLAND') {
  const cell = 3, w = 5 * cell, gap = 2, h = 5 * cell, depth = 3, rand = mulberry32(3);
  canvas.width = word.length * (w + gap) - gap + 4;
  canvas.height = h + depth + 4;
  canvas.style.width = `${canvas.width * 2}px`; // точка надписи — две точки экрана
  const ctx = canvas.getContext('2d');
  const each = (fn) => [...word].forEach((ch, n) => FONT[ch].forEach((row, y) => [...row].forEach((on, x) => {
    if (on === '1') fn(2 + n * (w + gap) + x * cell, 2 + y * cell, FONT[ch][y - 1]?.[x] !== '1');
  })));
  ctx.fillStyle = '#0c0907';
  each((x, y) => ctx.fillRect(x - 1, y - 1, cell + 2, cell + depth + 2));
  ctx.fillStyle = '#3b3633';
  each((x, y) => ctx.fillRect(x, y, cell, cell + depth));
  each((x, y, top) => {
    for (let j = 0; j < cell; j++) for (let i = 0; i < cell; i++) {
      const k = 0.86 + rand() * 0.24, grass = top && (j === 0 || (j === 1 && rand() < 0.55));
      ctx.fillStyle = `rgb(${(grass ? [104, 176, 66] : [168, 162, 158]).map((v) => Math.round(v * k)).join(',')})`;
      ctx.fillRect(x + i, y + j, 1, 1);
    }
  });
}
