// Модели снаряжения на персонаже: кубы поверх частей тела и текстура к ним, нарисованная кодом (своя у каждой грани).
// Размеры — в пикселях скина, как в avatar.js: перед смотрит в −Z, вверх — +Y. Рука и нога описаны правые
// (наружу — +X), левые — их отражение.

import * as THREE from 'three';

const PX = 1.8 / 32;
const T = 2;          // точек текстуры на пиксель скина
const SHEET_W = 512, SHEET_H = 128; // общая картинка
const EPS = 0.04;     // отступ внутрь точки, чтобы на краях граней не было чужих цветов

// [часть, [x0, y0, z0], [x1, y1, z1], материал, { особенности }]
const MODELS = {
  miner_helmet: [
    ['head', [-4.8, 5.5, -4.8], [4.8, 8.9, 4.8], 'copper', { rivets: true }],
    ['head', [-3.7, 8.9, -3.7], [3.7, 9.8, 3.7], 'copper'],
    ['head', [-0.9, 8.6, -5.1], [0.9, 10.4, 5.1], 'copperLight'],
    ['head', [-5.7, 5, -6.1], [5.7, 5.7, 5.6], 'copperDark'],
    ['head', [-2.1, 5.9, -6.3], [2.1, 9.3, -4.8], 'steel', { rivets: true }],
    ['head', [-1.4, 6.6, -6.8], [1.4, 8.6, -6.2], 'crystal'],
    ['head', [-1.8, 5.7, 4.7], [1.8, 7.9, 5.9], 'leather', { stitch: true }],
    ['head', [4.55, -0.2, -1.1], [4.95, 5.1, 0.3], 'leatherDark'],
    ['head', [-4.95, -0.2, -1.1], [-4.55, 5.1, 0.3], 'leatherDark'],
  ],
  pelt_cloak: [
    ['cape', [-5.2, -14.2, 0], [5.2, 0.3, 1.1], 'fur'],
    ['cape', [-5.2, -17.4, 0.05], [-1.9, -14.2, 1.05], 'fur', { ragged: true }],
    ['cape', [-1.9, -16, 0.05], [1.5, -14.2, 1.05], 'fur', { ragged: true }],
    ['cape', [1.5, -17.9, 0.05], [5.2, -14.2, 1.05], 'fur', { ragged: true }],
    ['torso', [-4.7, 9.7, -3], [4.7, 12, 3.4], 'furLight'],
    ['torso', [-4.1, 8.5, -2.7], [-1.6, 9.7, -2.3], 'furLight', { ragged: true }],
    ['torso', [1.6, 8.5, -2.7], [4.1, 9.7, -2.3], 'furLight', { ragged: true }],
    ['torso', [-1.2, 9.4, -3.6], [1.2, 11.2, -2.9], 'bone'],
    ['arm', [-2.5, -0.6, -2.7], [2.75, 2.5, 2.7], 'fur'],
    ['arm', [-2.4, -1.9, -2.6], [2.65, -0.6, 2.6], 'fur', { ragged: true }],
  ],
  obsidian_plate: [
    ['torso', [-4.6, 3.4, -2.8], [4.6, 12.05, 2.8], 'obsidian'],
    ['torso', [-3.9, 6.4, -3.5], [-0.35, 10.9, -2.8], 'obsidianLight'],
    ['torso', [0.35, 6.4, -3.5], [3.9, 10.9, -2.8], 'obsidianLight'],
    ['torso', [-2.6, 3.9, -3.3], [2.6, 5.9, -2.8], 'obsidianLight'],
    ['torso', [-1.2, 4.6, 2.8], [1.2, 11.4, 3.4], 'obsidianLight'],
    ['torso', [-4.45, 0.9, -2.55], [4.45, 3.4, 2.55], 'leather', { stitch: true }],
    ['torso', [-1.3, 1.2, -3], [1.3, 3.1, -2.5], 'gold'],
    ['arm', [-2.35, 0.1, -2.8], [2.9, 2.9, 2.8], 'obsidianLight'],
    ['arm', [-2.3, -1.9, -2.6], [2.65, 0.1, 2.6], 'obsidian'],
    ['arm', [0.7, 2.9, -1.3], [2.5, 4.3, 1.3], 'obsidian'],
  ],
  pocket_pants: [
    ['torso', [-4.45, -0.3, -2.45], [4.45, 1.5, 2.45], 'leatherDark', { stitch: true }],
    ['torso', [-1, -0.1, -2.9], [1, 1.3, -2.4], 'gold'],
    ['leg', [-2.02, -9.4, -2.4], [2.4, 0.1, 2.4], 'leather'],
    ['leg', [-2.03, -10.4, -2.6], [2.6, -9.2, 2.6], 'leatherLight', { stitch: true }],
    ['leg', [2.35, -6.9, -1.9], [3.6, -3.2, 1.9], 'leatherLight', { stitch: true }],
    ['leg', [2.35, -4.1, -2.1], [3.95, -2.5, 2.1], 'leatherDark', { button: true }],
    ['leg', [-1.2, -5.2, -3.2], [1.7, -2.6, -2.35], 'leatherLight', { stitch: true }],
    ['leg', [-1.4, -3.3, -3.45], [1.9, -2, -2.3], 'leatherDark', { button: true }],
  ],
  feather_boots: [
    ['leg', [-2.04, -11.4, -2.75], [2.75, -7.8, 2.75], 'leather'], // шире отворота штанин: они могут быть надеты вместе
    ['leg', [-2.04, -11.4, -3.7], [2.5, -9.7, -2.5], 'leather', { stitch: true }],
    ['leg', [-2.05, -12.04, -3.9], [2.9, -11.3, 2.9], 'leatherDark'],
    ['leg', [-2.05, -8.3, -2.95], [2.95, -6.9, 2.95], 'leatherLight', { stitch: true }],
    ['leg', [2.7, -9.6, -1.1], [3.15, -8.2, 3.6], 'feather', { ragged: true }],
    ['leg', [2.75, -8.4, -0.7], [3.25, -6.9, 4.7], 'feather', { ragged: true }],
    ['leg', [2.8, -7.1, -0.3], [3.3, -5.4, 5.9], 'feather', { ragged: true }],
  ],
};

// --- Рисунок материалов ---

const noise = (x, y, s) => {
  let h = Math.imul(x + 101, 374761393) ^ Math.imul(y + 57, 668265263) ^ Math.imul(s + 13, 1442695041);
  h = Math.imul(h ^ (h >>> 13), 1274126177);
  return ((h ^ (h >>> 16)) >>> 0) / 4294967296;
};
// Оттенки от тёмного к светлому
const TONES = {
  copper: ['#7c3d28', '#a3553a', '#c06d48', '#d5845a', '#eda679'],
  copperLight: ['#a3553a', '#c6724c', '#dd8d62', '#f0ab80', '#ffcfa6'],
  copperDark: ['#5e2f22', '#7c3d28', '#96503a', '#ad6445', '#cd8258'],
  steel: ['#232b33', '#35414c', '#475663', '#5d6e7c', '#8799a5'],
  crystal: ['#58cfff', '#8ee4ff', '#c2f4ff', '#eaffff', '#ffffff'],
  leather: ['#5a3320', '#74452a', '#8b5735', '#a16b42', '#bd8655'],
  leatherLight: ['#7a4d2e', '#96633c', '#b07c4d', '#c79462', '#dfb07d'],
  leatherDark: ['#3a2118', '#4b2c1e', '#5d3926', '#704831', '#8a5d41'],
  fur: ['#3b2a31', '#523a3a', '#6d4d45', '#8b6550', '#b58a62'],
  furLight: ['#6d4d45', '#8f6a53', '#b08863', '#cfa87c', '#ecca9c'],
  obsidian: ['#100c1a', '#191327', '#241b38', '#35284f', '#5a4582'],
  obsidianLight: ['#191327', '#261d3b', '#382b56', '#513f7a', '#8a72bd'],
  gold: ['#8a5a1e', '#b57d2a', '#dba23c', '#f3c45a', '#ffe796'],
  bone: ['#8f7a63', '#b7a083', '#d7c3a2', '#ecdcbd', '#fff6dd'],
  feather: ['#8f98a5', '#c3cad3', '#e3e6e6', '#f6f5ee', '#ffffff'],
};
const KIND = { copper: 'metal', copperLight: 'metal', copperDark: 'metal', steel: 'metal', gold: 'metal', bone: 'metal', fur: 'fur', furLight: 'fur',
  obsidian: 'stone', obsidianLight: 'stone', leather: 'leather', leatherLight: 'leather', leatherDark: 'leather' };

// Светлота точки (0…1) или null — дыра. w × h — размер грани, side — бок, перед или спина (у верха и низа ворс не висит)
const PAINT = {
  metal(x, y, w, h, s) {
    if (x === 0 || y === 0) return 0.9;
    if (x === w - 1 || y === h - 1) return 0.12;
    return 0.62 - 0.26 * (y / h) + (noise(x, y, s) - 0.5) * 0.3;
  },
  stone(x, y, w, h, s) {
    if (x === 0 || y === 0) return 0.95;
    if (x === w - 1 || y === h - 1) return 0.05;
    const facet = noise((x + y) >> 2, (x - y + 64) >> 2, s); // косые сколы
    return (x + 2 * y + s) % 11 === 0 && facet > 0.45 ? 0.85 : 0.12 + facet * 0.5;
  },
  leather(x, y, w, h, s) {
    const n = noise(x, y, s) * 0.3 + noise(x >> 1, y >> 1, s + 5) * 0.35;
    return y === 0 ? 0.85 : y === h - 1 || x === 0 || x === w - 1 ? 0.12 : 0.22 + n;
  },
  fur(x, y, w, h, s, side) {
    const lock = Math.floor(noise(x, 3, s) * 6), k = (y + lock) % 6; // прядь: тёмный корень, светлый кончик
    return side ? 0.12 + k * 0.13 + noise(x, (y + lock) / 6 | 0, s) * 0.25 : 0.3 + noise(x, y, s) * 0.45;
  },
  crystal: (x, y, w, h) => 1 - Math.hypot((x + 0.5) / w - 0.5, (y + 0.5) / h - 0.5) * 1.5,
  feather: (x, y, w, h, s) => (y === h >> 1 ? 0.12 : 0.5 + (((x + y) % 3) ? 0.3 : -0.12) + noise(x, y, s) * 0.15 - (x > w * 0.75 ? 0.35 : 0)),
};

function paintFace(ctx, [px, py, w, h], mat, o, s, side) {
  const tones = TONES[mat], kind = KIND[mat] ?? mat;
  for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) {
    // Рваный край: у меха — снизу, у пера — сзади
    if (o.ragged && side) {
      if (mat === 'feather' ? (y === 0 || y === h - 1) && x > w * 0.6 : y > h - 1 - noise(x >> 1, 9, s) * Math.min(4, h - 1)) continue;
    }
    let t = PAINT[kind](x, y, w, h, s, side);
    const inX = Math.min(x, w - 1 - x), inY = Math.min(y, h - 1 - y);
    if (o.stitch && Math.min(inX, inY) === 1 && w > 5 && h > 3 && (x + y) % 3) t = -1;
    if (o.rivets && inX % 5 === 2 && y === h - 2 && w > 5) t = 1;
    if (o.button && side && Math.abs(x - (w - 1) / 2) <= 1 && Math.abs(y - (h - 1) / 2) <= 0.6) t = -2;
    ctx.fillStyle = t === -1 ? '#e6c48f' : t === -2 ? '#f3c45a' : tones[Math.max(0, Math.min(tones.length - 1, Math.floor(t * tones.length)))];
    ctx.fillRect(px + x, py + y, 1, 1);
  }
}

// --- Геометрия ---

// Грани: углы как на картинке (верх-лево, верх-право, низ-лево, низ-право), размер в осях [ширина, высота], тень
const FACES = {
  front: { c: [[1, 1, 0], [0, 1, 0], [1, 0, 0], [0, 0, 0]], size: [0, 1], s: 0.92 },
  back: { c: [[0, 1, 1], [1, 1, 1], [0, 0, 1], [1, 0, 1]], size: [0, 1], s: 0.92 },
  right: { c: [[1, 1, 1], [1, 1, 0], [1, 0, 1], [1, 0, 0]], size: [2, 1], s: 0.76 },
  left: { c: [[0, 1, 0], [0, 1, 1], [0, 0, 0], [0, 0, 1]], size: [2, 1], s: 0.76 },
  top: { c: [[1, 1, 1], [0, 1, 1], [1, 1, 0], [0, 1, 0]], size: [0, 2], s: 1 },
  bottom: { c: [[1, 0, 0], [0, 0, 0], [1, 0, 1], [0, 0, 1]], size: [0, 2], s: 0.6 },
};
const NAMES = Object.keys(FACES);

// Место каждой грани на общей картинке: [x, y, ширина, высота] — подряд рядами. Без DOM, чтобы проверять в Node
let layout = null;
function sheetLayout() {
  if (layout) return layout;
  layout = new Map();
  let x = 0, y = 0, row = 0;
  for (const boxes of Object.values(MODELS)) for (const box of boxes) {
    const size = box[1].map((v, k) => Math.max(1, Math.round((box[2][k] - v) * T)));
    layout.set(box, NAMES.map((name) => {
      const [w, h] = FACES[name].size.map((k) => size[k]);
      if (x + w > SHEET_W) { x = 0; y += row; row = 0; }
      const rect = [x, y, w, h];
      x += w;
      row = Math.max(row, h);
      return rect;
    }));
  }
  layout.height = y + row;
  return layout;
}

let texture = null;
export function gearTexture() {
  if (texture) return texture;
  const c = document.createElement('canvas');
  c.width = SHEET_W;
  c.height = SHEET_H;
  const ctx = c.getContext('2d');
  let seed = 1;
  for (const [[, , , mat, o = {}], rects] of sheetLayout()) rects.forEach((r, k) => paintFace(ctx, r, mat, o, seed++, k < 4));
  texture = new THREE.CanvasTexture(c);
  texture.magFilter = texture.minFilter = THREE.NearestFilter;
  texture.generateMipmaps = false;
  texture.colorSpace = THREE.SRGBColorSpace;
  return texture;
}

function boxesGeometry(boxes, mirror, squeeze) {
  const pos = [], uv = [], col = [], idx = [], rects = sheetLayout();
  for (const box of boxes) {
    let x0 = box[1][0] * squeeze, x1 = box[2][0] * squeeze;
    if (mirror) [x0, x1] = [-x1, -x0];
    const lo = [x0, box[1][1], box[1][2]], hi = [x1, box[2][1], box[2][2]];
    NAMES.forEach((name, k) => {
      const f = FACES[name];
      // У отражённой части наружный рисунок остаётся наружу, а перед и спина — зеркальны
      const [rx, ry, w, h] = rects.get(box)[mirror && (k === 2 || k === 3) ? 5 - k : k];
      let u0 = (rx + EPS) / SHEET_W, u1 = (rx + w - EPS) / SHEET_W;
      if (mirror) [u0, u1] = [u1, u0];
      const v0 = 1 - (ry + EPS) / SHEET_H, v1 = 1 - (ry + h - EPS) / SHEET_H, b = pos.length / 3;
      f.c.forEach((c, i) => {
        pos.push(...c.map((on, a) => (on ? hi[a] : lo[a]) * PX));
        uv.push(i % 2 ? u1 : u0, i < 2 ? v0 : v1);
        col.push(f.s, f.s, f.s);
      });
      idx.push(b, b + 2, b + 1, b + 1, b + 2, b + 3);
    });
  }
  const g = new THREE.BufferGeometry();
  g.setAttribute('position', new THREE.Float32BufferAttribute(pos, 3));
  g.setAttribute('uv', new THREE.Float32BufferAttribute(uv, 2));
  g.setAttribute('color', new THREE.Float32BufferAttribute(col, 3));
  g.setIndex(idx);
  return g;
}

// Части вещи: [{ part, geometry, glow }]. part — head, torso, cape, rArm, lArm, rLeg, lLeg; glow — светится сама.
// Геометрия общая на всех персонажей (slim — тонкие руки), материалы у каждого свои
const parts = new Map();
export function gearParts(id, slim = false) {
  const key = `${id}${slim ? ':slim' : ''}`;
  if (parts.has(key)) return parts.get(key);
  const list = [];
  for (const [kind, names] of [['head', ['head']], ['torso', ['torso']], ['cape', ['cape']], ['arm', ['rArm', 'lArm']], ['leg', ['rLeg', 'lLeg']]]) {
    for (const glow of [false, true]) {
      const boxes = MODELS[id].filter((b) => b[0] === kind && (b[3] === 'crystal') === glow);
      if (boxes.length) names.forEach((part, k) => list.push({ part, glow, geometry: boxesGeometry(boxes, k === 1, kind === 'arm' && slim ? 0.8 : 1) }));
    }
  }
  parts.set(key, list);
  return list;
}
export const GEAR_SHEET = { size: [SHEET_W, SHEET_H], layout: sheetLayout, models: MODELS };
