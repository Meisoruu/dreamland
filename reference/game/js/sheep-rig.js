// Модель овцы — данными, без three.js: части-боксы, их пивоты (точки вращения), иерархия, раскладка
// текстуры, поза (позиция, поворот, масштаб каждой части) и процедурная анимация, которая эту позу заполняет.
// Рендер (sheep-view.js) только перемножает матрицы по иерархии; сервер и тесты берут отсюда хитбокс.
//
// Единицы — «пиксели» модели (1/16 блока). Начало — точка овцы на земле (между ногами), нос смотрит в −Z,
// +X — правый бок овцы, +Y — вверх. Пропорции — по концепту (docs/sheep-concept-pose.png, sheep-concept-views.png): «чибби»-голова почти
// шириной с туловище, короткие ноги, второй слой шерсти поверх туловища.

export const PX = 1 / 16;

// Текстура частей (рисуется кодом в sheep-view.js). Лицо — плоскость FACE.w × FACE.h пикселей модели на передней
// грани головы со своей текстурой (лица и их имена — sheep-faces.js); сама передняя грань головы прозрачная —
// на её месте только лицо, двум поверхностям в одной плоскости мерцать нечем.
export const ATLAS = { w: 128, h: 64 };
export const FACE = { w: 12, h: 10 };

// Части. pivot — точка вращения в системе родителя; box.from/size — бокс относительно своего пивота;
// box.uv — левый верхний угол развёртки в ATLAS (развёртка «как в Minecraft»: ширина 2d+2w, высота d+h).
// rot0 — поворот в покое; mesh — общая геометрия для одинаковых частей (ноги, уши); paint — как раскрасить.
// Порядок: родитель всегда раньше детей.
const EAR_DROOP = 0.21; // уши в покое чуть свисают (рад)
export const PARTS = [
  { name: 'root', parent: null, pivot: [0, 0, 0] },
  // Туловище: пивот внизу по центру (сжатие и растяжение — от «пола» туловища)
  { name: 'body', parent: 'root', pivot: [0, 6, 0], box: { from: [-6, 0, -7], size: [12, 9, 14], uv: [0, 0] }, paint: 'bodyInner' },
  // Второй слой шерсти — на 1 пиксель крупнее со всех сторон, с «проплешинами» (видно нижний слой — объём)
  { name: 'wool', parent: 'body', pivot: [0, 0, 0], box: { from: [-7, -1, -8], size: [14, 11, 16], uv: [52, 0] }, paint: 'woolOuter' },
  // Голова на шее (верх-перед туловища): крупная, почти шириной с туловище
  { name: 'head', parent: 'body', pivot: [0, 6, -5], box: { from: [-6, -3, -8], size: [12, 10, 8], uv: [0, 27] }, paint: 'head' },
  // Пара шерстяных пучков на макушке: большой и поменьше на нём
  { name: 'tuft', parent: 'head', pivot: [0, 7, -4], box: { from: [-4.5, 0, -3.5], size: [9, 2, 7], uv: [78, 27] }, paint: 'tuft' },
  { name: 'tuftTop', parent: 'tuft', pivot: [-1, 2, -0.5], box: { from: [-2.5, 0, -2], size: [5, 2, 4], uv: [110, 27] }, paint: 'tuft' },
  // Уши: пивот у основания на боку головы; правое — та же геометрия, развёрнутая на 180°
  { name: 'earL', parent: 'head', pivot: [-6, 4.5, -4.5], rot0: [0, 0, EAR_DROOP], box: { from: [-3, -1.5, -1], size: [3, 3, 2], uv: [56, 27] }, paint: 'ear', mesh: 'ear' },
  { name: 'earR', parent: 'head', pivot: [6, 4.5, -4.5], rot0: [0, Math.PI, EAR_DROOP], box: { from: [-3, -1.5, -1], size: [3, 3, 2], uv: [56, 27] }, paint: 'ear', mesh: 'ear' },
  // Лицо: отдельная плоскость на передней грани головы (центр грани), своя текстура FACE
  { name: 'face', parent: 'head', pivot: [0, 2, -8], plane: { size: [FACE.w, FACE.h] } },
  // Хвостик сзади, пивот у основания
  { name: 'tail', parent: 'body', pivot: [0, 7.5, 7], box: { from: [-1.5, -3, 0], size: [3, 3, 3], uv: [66, 27] }, paint: 'tail' },
  // Ноги: пивот в бедре; сверху шерсть, снизу тёмно-коричневые копыта
  { name: 'legFL', parent: 'root', pivot: [-3.5, 6, -4.5], box: { from: [-2, -6, -2], size: [4, 6, 4], uv: [40, 27] }, paint: 'leg', mesh: 'leg' },
  { name: 'legFR', parent: 'root', pivot: [3.5, 6, -4.5], box: { from: [-2, -6, -2], size: [4, 6, 4], uv: [40, 27] }, paint: 'leg', mesh: 'leg' },
  { name: 'legBL', parent: 'root', pivot: [-3.5, 6, 4.5], box: { from: [-2, -6, -2], size: [4, 6, 4], uv: [40, 27] }, paint: 'leg', mesh: 'leg' },
  { name: 'legBR', parent: 'root', pivot: [3.5, 6, 4.5], box: { from: [-2, -6, -2], size: [4, 6, 4], uv: [40, 27] }, paint: 'leg', mesh: 'leg' },
];
export const PART = Object.fromEntries(PARTS.map((p, i) => [p.name, { ...p, index: i }]));

// Палитра концепта: кремово-белая шерсть, розовые уши и язык, тёмно-коричневые копыта
export const PALETTE = {
  wool: [242, 236, 226], woolShade: [232, 224, 213], skin: [246, 240, 232], ear: [232, 166, 172], earDark: [206, 138, 148],
  leg: [214, 204, 196], hoof: [76, 54, 46], tongue: [222, 112, 132], eye: [43, 36, 34], nose: [86, 62, 60],
  grass: [96, 170, 62], white: [255, 255, 255],
};

// Развёртка бокса: прямоугольники граней в ATLAS (в пикселях) — по порядку граней BoxGeometry: +X, −X, +Y, −Y, +Z, −Z
export function boxFaces({ size: [w, h, d], uv: [u, v] }) {
  return {
    px: [u + d + w, v + d, d, h],    // правый бок
    nx: [u, v + d, d, h],            // левый бок
    py: [u + d, v, w, d],            // верх
    ny: [u + d + w, v, w, d],        // низ
    pz: [u + 2 * d + w, v + d, w, h], // зад
    nz: [u + d, v + d, w, h],        // перед
  };
}

// --- Поза: у каждой части позиция (сдвиг от пивота), поворот (радианы, порядок YXZ) и масштаб ---
export function createPose() {
  const parts = {};
  for (const p of PARTS) parts[p.name] = { pos: [0, 0, 0], rot: [0, 0, 0], scl: [1, 1, 1] };
  return { parts, list: PARTS.map((p) => parts[p.name]), face: 0 }; // list — те же объекты по порядку частей
}
export function resetPose(pose) {
  for (const p of Object.values(pose.parts)) {
    p.pos[0] = p.pos[1] = p.pos[2] = 0;
    p.rot[0] = p.rot[1] = p.rot[2] = 0;
    p.scl[0] = p.scl[1] = p.scl[2] = 1;
  }
  pose.face = 0;
  return pose;
}

// Спящая лежит ниже (ноги подогнуты под туловище) — на столько пикселей; позы и анимации — в sheep-clips.js
export const SLEEP_DROP = 3;

// Лёгкое отличие оттенка шерсти у разных овец (по id, детерминированно): множители RGB около 1
export function woolTint(id) {
  let h = Math.imul((id | 0) ^ 0x9e3779b9, 0x85ebca6b) >>> 0;
  h = Math.imul(h ^ (h >>> 13), 0xc2b2ae35) >>> 0;
  const a = (h & 0xff) / 255, b = ((h >>> 8) & 0xff) / 255;
  const k = 0.955 + a * 0.06;     // светлее или темнее
  const warm = (b - 0.5) * 0.03;  // чуть теплее или холоднее
  return [k * (1 + warm), k, k * (1 - warm)];
}

// --- Матрицы без three.js (для хитбокса и проверок) ---
function rotYXZ([x, y, z]) {
  const cx = Math.cos(x), sx = Math.sin(x), cy = Math.cos(y), sy = Math.sin(y), cz = Math.cos(z), sz = Math.sin(z);
  // R = Ry · Rx · Rz (как THREE.Euler с порядком 'YXZ'), по строкам
  return [
    cy * cz + sy * sx * sz, -cy * sz + sy * sx * cz, sy * cx,
    cx * sz, cx * cz, -sx,
    -sy * cz + cy * sx * sz, sy * sz + cy * sx * cz, cy * cx,
  ];
}
const mul3 = (a, b) => [0, 1, 2].flatMap((r) => [0, 1, 2].map((c) => a[r * 3] * b[c] + a[r * 3 + 1] * b[3 + c] + a[r * 3 + 2] * b[6 + c]));
const apply3 = (m, [x, y, z]) => [m[0] * x + m[1] * y + m[2] * z, m[3] * x + m[4] * y + m[5] * z, m[6] * x + m[7] * y + m[8] * z];

// Мировые (в пикселях модели, без поворота овцы) преобразования частей для позы:
// child = parentTR · T(parentScale ⊙ (pivot + pos)) · R(rot0 + rot); геометрия части — child · S(scale).
// Масштаб родителя сдвигает пивоты детей, но не растягивает сами детали (уши не плющатся вместе с туловищем).
export function solvePose(pose) {
  const out = {};
  for (const p of PARTS) {
    const q = pose.parts[p.name];
    const r0 = p.rot0 ?? [0, 0, 0];
    const R = rotYXZ([r0[0] + q.rot[0], r0[1] + q.rot[1], r0[2] + q.rot[2]]);
    const local = [p.pivot[0] + q.pos[0], p.pivot[1] + q.pos[1], p.pivot[2] + q.pos[2]];
    if (!p.parent) out[p.name] = { R, t: local, scl: q.scl };
    else {
      const par = out[p.parent];
      const off = apply3(par.R, [local[0] * par.scl[0], local[1] * par.scl[1], local[2] * par.scl[2]]);
      out[p.name] = { R: mul3(par.R, R), t: [par.t[0] + off[0], par.t[1] + off[1], par.t[2] + off[2]], scl: q.scl };
    }
  }
  return out;
}

// Границы частей в позе (пиксели, система овцы). skip — имена частей, которые не учитывать
export function poseBounds(pose, skip = []) {
  const W = solvePose(pose);
  const lo = [Infinity, Infinity, Infinity], hi = [-Infinity, -Infinity, -Infinity];
  for (const p of PARTS) {
    if (skip.includes(p.name) || !(p.box || p.plane)) continue;
    const { R, t, scl } = W[p.name];
    const from = p.box ? p.box.from : [-p.plane.size[0] / 2, -p.plane.size[1] / 2, 0];
    const size = p.box ? p.box.size : [p.plane.size[0], p.plane.size[1], 0];
    for (let i = 0; i < 8; i++) {
      const c = [0, 1, 2].map((k) => (from[k] + ((i >> k) & 1) * size[k]) * scl[k]);
      const w = apply3(R, c);
      for (let k = 0; k < 3; k++) {
        lo[k] = Math.min(lo[k], w[k] + t[k]);
        hi[k] = Math.max(hi[k], w[k] + t[k]);
      }
    }
  }
  return { lo, hi };
}

// Хитбокс (в блоках, в системе овцы: повёрнут вместе с ней) — по модели в покое, без тонких ушей;
// округлён наружу до пикселя. Один на клиент (прицел) и сервер (дальность удара).
export const HITBOX = (() => {
  const { lo, hi } = poseBounds(createPose(), ['earL', 'earR']);
  const r = (v, up) => (up ? Math.ceil(v) : Math.floor(v)) * PX;
  return { x0: r(lo[0]), x1: r(hi[0], true), y0: 0, y1: r(hi[1], true), z0: r(lo[2]), z1: r(hi[2], true) };
})();

// Точка (world) → система овцы в (x, y, z) с поворотом yaw: [lx, ly, lz] в блоках
export function toSheepLocal(px, py, pz, x, y, z, yaw) {
  const dx = px - x, dz = pz - z, c = Math.cos(yaw), s = Math.sin(yaw);
  return [dx * c - dz * s, py - y, dx * s + dz * c];
}
// Направление (world) → система овцы
export function dirToSheepLocal(dx, dy, dz, yaw) {
  const c = Math.cos(yaw), s = Math.sin(yaw);
  return [dx * c - dz * s, dy, dx * s + dz * c];
}
