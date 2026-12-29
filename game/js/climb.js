// Подъём на уступ: до стены в два блока прыжок (1.3) не достаёт — игрок хватается за край и подтягивается.
// Здесь только счёт: где край, путь вверх по времени и куда ложатся ладони. Двигает игрока player.js, руки рисует tool-view.js.

import { PLAYER_HALF_W, boxFree } from './config.js';

export const CLIMB = {
  height: 2,                  // блоков: край не выше этого над местом, откуда прыгнули, и над ногами
  reach: 0.2,                 // блоков до стены: ближе — можно хвататься
  press: 0.35,                // насколько прямо идём в стену: 1 — прямо, 0 — вдоль неё
  fall: 12,                   // блоков/с: падаем быстрее — за край уже не ухватиться
  base: 0.17, perBlock: 0.17, // с: подъём длится base + perBlock · высота (на два блока — полсекунды)
  push: 3.4,                  // блоков/с: прижимается к стене, а над краем с той же скоростью шагает вперёд
};

// Путь вверх, доля высоты за долю времени: трогается мягко (повис на руках), к краю приходит на ходу
const END = 0.75 * Math.PI;
export const climbCurve = (t) => (t <= 0 ? 0 : t >= 1 ? 1 : (1 - Math.cos(END * t)) / (1 - Math.cos(END)));

// Поза в сети одним числом: 0 — стоит, 1 — присел, 2…4 — лезет, а сверх двойки — на сколько блоков край ещё выше ног
export const climbPose = (climb, y) => 2 + Math.round(Math.max(0, Math.min(CLIMB.height, climb.top - y)) * 100) / 100;
export const isPose = (v) => v === 0 || v === 1 || (typeof v === 'number' && v >= 2 && v <= 2 + CLIMB.height);

// Высота, на которой ноги встанут на стену в сторону (dx, dz) — вдоль одной оси; h — рост, max — выше не искать.
// null — стены нет, край выше max или там не поместиться
export function ledgeAt(isSolid, p, h, dx, dz, max) {
  const x = p.x + dx * CLIMB.reach, z = p.z + dz * CLIMB.reach;
  if (boxFree(isSolid, x, p.y, z, h)) return null; // сюда и так можно пройти
  for (let y = Math.floor(p.y * 2 + 1) / 2; y <= max + 1e-3; y += 0.5) {
    if (!boxFree(isSolid, p.x, (p.y + y) / 2, p.z, h) || !boxFree(isSolid, p.x, y, p.z, h)) return null; // потолок над головой
    if (boxFree(isSolid, x, y, z, h)) return y;
  }
  return null;
}

// Плоскость стены по оси движения: перед забором и дверью она дальше края клетки
export function wallFace(isSolid, p, h, dx, dz) {
  let gap = 0;
  while (gap < CLIMB.reach && boxFree(isSolid, p.x + dx * (gap + 0.01), p.y, p.z + dz * (gap + 0.01), h)) gap += 0.01;
  return dx ? p.x + dx * (PLAYER_HALF_W + gap) : p.z + dz * (PLAYER_HALF_W + gap);
}

// Куда ложатся ладони: [левая, правая] — точки на кромке. Там, где блока сбоку уже нет, рука берётся ближе к середине
export function handSpots(isSolid, p, { dx, dz, face, top }) {
  return [-1, 1].map((side) => {
    for (const off of [0.26, 0.13, 0]) {
      const x = dx ? face + dx * 0.05 : p.x - dz * side * off, z = dz ? face + dz * 0.05 : p.z + dx * side * off;
      const y = Math.floor(top - 0.06), touch = [x - 0.01, top - 0.12, z - 0.01, x + 0.01, top - 0.06, z + 0.01];
      if (!off || [y, y - 1].some((k) => isSolid(Math.floor(x), k, Math.floor(z), touch))) return { x, y: top, z };
    }
  });
}
