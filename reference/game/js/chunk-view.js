// Какие части мира видно. Чанк делится по высоте на секции 16×16×16; сборщик модели (mesh-core.js) заранее считает,
// из каких граней секции в какие можно пройти по непрозрачным клеткам. Отсюда обход от камеры: секция, до которой
// взгляд по воздуху не дотягивается, не рисуется. Так под землёй не рисуется поверхность, а на поверхности — пещеры.
// Без three и DOM — проверяется в Node.

import { CHUNK, HEIGHT } from './config.js';

export const SECTIONS = Math.ceil(HEIGHT / CHUNK);
export const ALL = 63;                 // из любой грани в любую
const LAYERS = SECTIONS + 1;           // слой над миром — открытое небо
// Грани: −x, +x, −y, +y, −z, +z; противоположная — f ^ 1
const DX = [-1, 1, 0, 0, 0, 0], DY = [0, 0, -1, 1, 0, 0], DZ = [0, 0, 0, 0, -1, 1];
const open = new Uint8Array(6).fill(ALL);

let masks = new Uint8Array(0);

// Обход от точки (x, y, z). radius — чанков в каждую сторону; get(cx, cz) → чанк { links, lo, hi } или undefined.
// У всех чанков заранее lo = 99, hi = -1 (ничего не видно); обход расширяет их до видимых секций.
// Луч зрения прямой, поэтому путь, повернувший назад (сначала −x, потом +x), не продолжается.
export function markVisible(x, y, z, radius, get) {
  const w = radius * 2 + 1, cx0 = Math.floor(x / CHUNK) - radius, cz0 = Math.floor(z / CHUNK) - radius;
  const chunks = new Array(w * w);
  for (let j = 0; j < w; j++) for (let i = 0; i < w; i++) chunks[j * w + i] = get(cx0 + i, cz0 + j);
  const size = w * w * LAYERS * 6;
  if (masks.length < size) masks = new Uint8Array(size);
  masks.fill(255, 0, size); // 255 — через эту грань ещё не входили; иначе — самый свободный набор пройденных направлений

  const queue = [];
  const enter = (i, s, j, face, used) => {
    const at = j * w + i, c = chunks[at];
    if (c && s < SECTIONS) {
      if (s < c.lo) c.lo = s;
      if (s > c.hi) c.hi = s;
    }
    if (face >= 0) {
      const k = (at * LAYERS + s) * 6 + face, old = masks[k];
      if (old !== 255) {
        if ((old & used) === old) return; // уже были здесь с не меньшей свободой
        used &= old;
      }
      masks[k] = used;
    }
    queue.push(i, s, j, face, used);
  };
  enter(radius, Math.max(0, Math.min(LAYERS - 1, Math.floor(y / CHUNK))), radius, -1, 0);
  for (let q = 0; q < queue.length; q += 5) {
    const i = queue[q], s = queue[q + 1], j = queue[q + 2], face = queue[q + 3], used = queue[q + 4];
    const links = s < SECTIONS ? chunks[j * w + i]?.links : null;
    const exits = face < 0 ? ALL : links ? links[s * 6 + face] : open[face];
    for (let f = 0; f < 6; f++) {
      if (!(exits & (1 << f)) || used & (1 << (f ^ 1))) continue;
      const ni = i + DX[f], ns = s + DY[f], nj = j + DZ[f];
      if (ni < 0 || nj < 0 || ni >= w || nj >= w || ns < 0 || ns >= LAYERS) continue;
      enter(ni, ns, nj, f ^ 1, used | (1 << f));
    }
  }
}
