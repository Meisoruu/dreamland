// Скин Minecraft в лаунчере: старый формат 64×32 → 64×64 и картинка «спереди и сзади»
import { isSlim } from './shared/skin-file.js';

// Есть ли у PNG конец (IEND) — у недокачанного файла его нет
export function isWholePng(bytes) {
  for (let i = bytes.length - 8; i > 8; i--) if (bytes[i] === 73 && bytes[i + 1] === 69 && bytes[i + 2] === 78 && bytes[i + 3] === 68) return true;
  return false;
}

// Лицо или грудь прозрачные — в игре персонаж был бы чёрным
export function isBlank(canvas) {
  const ctx = canvas.getContext('2d', { willReadFrequently: true });
  return [[8, 8, 8, 8], [20, 20, 8, 12]].some(([x, y, w, h]) => {
    const { data } = ctx.getImageData(x, y, w, h);
    let seen = 0;
    for (let i = 3; i < data.length; i += 4) if (data[i] > 127) seen++;
    return seen < w * h / 2;
  });
}

// Точки RGBA 64×32 → 64×64: левые рука и нога — зеркальные правые, как делает сама Minecraft
export function upgradeSkin(src) {
  const out = new Uint8ClampedArray(64 * 64 * 4);
  out.set(src);
  const mirror = (u, v, tu, tv) => {
    // [откуда x, y, ширина, высота, куда x]: бока меняются местами, каждая грань отражается
    const faces = [[4, 0, 4, 4, 4], [8, 0, 4, 4, 8], [0, 4, 4, 12, 8], [4, 4, 4, 12, 4], [8, 4, 4, 12, 0], [12, 4, 4, 12, 12]];
    for (const [x, y, w, h, tx] of faces) for (let j = 0; j < h; j++) for (let i = 0; i < w; i++) {
      const a = ((v + y + j) * 64 + u + x + i) * 4, b = ((tv + y + j) * 64 + tu + tx + w - 1 - i) * 4;
      for (let k = 0; k < 4; k++) out[b + k] = src[a + k];
    }
  };
  mirror(0, 16, 16, 48);  // нога
  mirror(40, 16, 32, 48); // рука
  // У старых скинов слой шапки бывает залит сплошным цветом — это не шапка
  let solid = true;
  for (let y = 0; y < 16 && solid; y++) for (let x = 32; x < 64; x++) if (src[(y * 64 + x) * 4 + 3] < 128) { solid = false; break; }
  if (solid) for (let y = 0; y < 16; y++) for (let x = 32; x < 64; x++) out[(y * 64 + x) * 4 + 3] = 0;
  return out;
}

// Нарисовать скин спереди (слева) и сзади (справа), 36×34 точки с полем в одну
export function drawSkin(target, skin) {
  const ctx = target.getContext('2d');
  ctx.clearRect(0, 0, target.width, target.height);
  ctx.imageSmoothingEnabled = false;
  const slim = isSlim(skin.getContext('2d', { willReadFrequently: true }).getImageData(0, 0, 64, 64).data);
  const a = slim ? 3 : 4, b = 8 + a; // ширина руки и начало её задней грани
  const put = (ox, parts) => { for (const [u, v, w, h, x, y] of parts) ctx.drawImage(skin, u, v, w, h, ox + x, 1 + y, w, h); };
  put(1, [
    [8, 8, 8, 8, 4, 0], [20, 20, 8, 12, 4, 8], [44, 20, a, 12, 4 - a, 8], [36, 52, a, 12, 12, 8], [4, 20, 4, 12, 4, 20], [20, 52, 4, 12, 8, 20],
    [40, 8, 8, 8, 4, 0], [20, 36, 8, 12, 4, 8], [44, 36, a, 12, 4 - a, 8], [52, 52, a, 12, 12, 8], [4, 36, 4, 12, 4, 20], [4, 52, 4, 12, 8, 20],
  ]);
  put(19, [
    [24, 8, 8, 8, 4, 0], [32, 20, 8, 12, 4, 8], [40 + b, 20, a, 12, 12, 8], [32 + b, 52, a, 12, 4 - a, 8], [12, 20, 4, 12, 8, 20], [28, 52, 4, 12, 4, 20],
    [56, 8, 8, 8, 4, 0], [32, 36, 8, 12, 4, 8], [40 + b, 36, a, 12, 12, 8], [48 + b, 52, a, 12, 4 - a, 8], [12, 36, 4, 12, 8, 20], [12, 52, 4, 12, 4, 20],
  ]);
}
