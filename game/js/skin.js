// Раскладка текстуры игрока (64×64) и процедурный «скин»: цвет одежды зависит от ника

import { mulberry32 } from './noise.js';
import { cleanSkin, isSlim } from './skin-file.js';

// Области текстуры: [u, v, ширина, высота, глубина] куба части тела
export const PARTS = {
  head: [0, 0, 8, 8, 8], hat: [32, 0, 8, 8, 8],
  body: [16, 16, 8, 12, 4], jacket: [16, 32, 8, 12, 4],
  rArm: [40, 16, 4, 12, 4], rSleeve: [40, 32, 4, 12, 4],
  lArm: [32, 48, 4, 12, 4], lSleeve: [48, 48, 4, 12, 4],
  rLeg: [0, 16, 4, 12, 4], rPants: [0, 32, 4, 12, 4],
  lLeg: [16, 48, 4, 12, 4], lPants: [0, 48, 4, 12, 4],
};

function faceRects(u, v, w, h, d) {
  return {
    top: [u + d, v, w, d], bottom: [u + d + w, v, w, d],
    right: [u, v + d, d, h], front: [u + d, v + d, w, h],
    left: [u + d + w, v + d, d, h], back: [u + d * 2 + w, v + d, w, h],
  };
}

// Цвет одежды из ника (одинаковый у всех игроков)
export function nickColor(nick) {
  let h = 0;
  for (const ch of String(nick)) h = (Math.imul(h, 31) + ch.codePointAt(0)) | 0;
  const hue = ((h >>> 0) % 360) / 360;
  // HSL → RGB
  const s = 0.55, l = 0.48;
  const f = (n) => {
    const k = (n + hue * 12) % 12;
    return Math.round(255 * (l - s * Math.min(l, 1 - l) * Math.max(-1, Math.min(k - 3, 9 - k, 1))));
  };
  return [f(0), f(8), f(4)];
}

// Скин из файла (base64 PNG 64×64) → { data, canvas, slim }; негодный — null
export async function decodeSkin(text) {
  const data = cleanSkin(text);
  if (!data) return null;
  const img = new Image();
  img.src = `data:image/png;base64,${data}`;
  try {
    await img.decode();
  } catch {
    return null; // заголовок верный, а сама картинка битая
  }
  const canvas = document.createElement('canvas');
  canvas.width = canvas.height = 64;
  const ctx = canvas.getContext('2d', { willReadFrequently: true });
  ctx.drawImage(img, 0, 0);
  return { data, canvas, slim: isSlim(ctx.getImageData(0, 0, 64, 64).data) };
}

export function skinCanvas(shirt = [214, 128, 44]) {
  const c = document.createElement('canvas');
  c.width = c.height = 64;
  const ctx = c.getContext('2d');
  const rand = mulberry32(42);
  const tone = (rgb, k = 1) => {
    const n = k * (0.94 + rand() * 0.1);
    return `rgb(${rgb.map((v) => Math.min(255, Math.round(v * n))).join(',')})`;
  };
  const SKIN = [217, 162, 122], HAIR = [52, 36, 26], PANTS = [59, 63, 74], SHOES = [36, 30, 28];
  const paint = ([u, v, w, h, d], fn) => {
    for (const [face, [x0, y0, fw, fh]] of Object.entries(faceRects(u, v, w, h, d))) {
      for (let y = 0; y < fh; y++) {
        for (let x = 0; x < fw; x++) {
          ctx.fillStyle = fn(face, x, y, fw, fh);
          ctx.fillRect(x0 + x, y0 + y, 1, 1);
        }
      }
    }
  };
  paint(PARTS.head, (f, x, y) => {
    if (f === 'top') return tone(HAIR);
    if (f === 'bottom') return tone(SKIN, 0.9);
    if (f === 'back') return y < 7 ? tone(HAIR) : tone(SKIN);
    if (f === 'right') return y < 3 || (x < 3 && y < 6) ? tone(HAIR) : tone(SKIN);
    if (f === 'left') return y < 3 || (x > 4 && y < 6) ? tone(HAIR) : tone(SKIN);
    if (y < 2 || (y === 2 && (x === 0 || x === 7))) return tone(HAIR);
    if (y === 4 && (x === 1 || x === 6)) return '#f4f4f4';
    if (y === 4 && (x === 2 || x === 5)) return '#2f3f8f';
    if (y === 6 && (x === 3 || x === 4)) return tone([170, 100, 80]);
    return tone(SKIN);
  });
  paint(PARTS.body, (f, x, y, w, h) => (f === 'front' && y === 0 && (x === 3 || x === 4) ? tone(SKIN) : tone(shirt, y === h - 1 && f !== 'top' && f !== 'bottom' ? 0.8 : 1)));
  const arm = (f, x, y) => (f === 'top' || (f !== 'bottom' && y < 4) ? tone(shirt) : tone(SKIN));
  const leg = (f, x, y) => (f === 'bottom' || y >= 10 ? tone(SHOES) : tone(PANTS));
  paint(PARTS.rArm, arm);
  paint(PARTS.lArm, arm);
  paint(PARTS.rLeg, leg);
  paint(PARTS.lLeg, leg);
  return c;
}
