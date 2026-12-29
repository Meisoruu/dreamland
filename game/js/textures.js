// Текстурный атлас: все плитки 16×16 рисуются кодом на одном canvas, чужих картинок нет

import * as THREE from 'three';
import {farmPainters} from './farm-textures.js';
import { TILE_NAMES } from './blocks.js';
import { mulberry32 } from './noise.js';
import { clamp255, shade, tileNoise, paintSoil, turfTop, turfSide } from './paint-kit.js';
import { landPainters } from './land-textures.js';

import { TILE_PX, ATLAS_COLS, ATLAS_ROWS } from './atlas.js';

export { TILE_PX, ATLAS_COLS, ATLAS_ROWS };

const C = {
  grass: [82, 153, 45],
  stone: [126, 126, 128],
  sand: [215, 199, 145],
  bark: [104, 82, 50],
  wood: [176, 142, 88],
  leaves: [66, 116, 57],
  planks: [168, 132, 80],
  cactus: [76, 138, 50],
  water: [48, 104, 166],
  wool: [234, 234, 228],
};

// --- Выживание: родник, костёр, руда, мшистый камень ---

// Альфа «светящегося» пикселя (угли и пламя горящего костра). Для alphaTest (0.5) он непрозрачный, а шейдер
// мира рисует такие пиксели без затенения — угли видны и ночью, и в пещере (graphics.js: kubGlow)
export const GLOW_ALPHA = 204;
const glow = (c) => [c[0], c[1], c[2], GLOW_ALPHA];
const stonePixel = (rand) => (rand() < 0.08 ? shade(C.stone, 0.7) : shade(C.stone, 0.84 + rand() * 0.22));

const SPRING = [82, 162, 226];   // родник: светлее и голубее обычной воды
const MOSS = [80, 128, 52], MOSS_LIGHT = [118, 164, 70];
const ASH = [108, 103, 98], EARTH = [80, 66, 52], SOOT = [40, 32, 28];
const CHAR = [62, 46, 34];       // обгоревшая кора
const EMBER = [[176, 46, 22], [234, 104, 30], [255, 172, 52], [255, 228, 128], [255, 246, 200]]; // от тусклого к яркому

// Угольная руда: камень с тёмными угловатыми вкраплениями (светлая грань сверху-слева, блик, тень снизу-справа)
const COAL_SHAPES = [
  ['.##.', '####', '.##.'],
  ['##..', '###.', '.###', '..#.'],
  ['.###', '###.', '##..'],
  ['###', '.##', '..#'],
  ['.#.', '###', '##.'],
];
function coalOre(rand) {
  const map = new Uint8Array(256); // 1 — уголь
  const at = (x, y) => ((y + 16) % 16) * 16 + ((x + 16) % 16);
  for (let n = 0, tries = 0; n < 6 && tries < 80; tries++) {
    const s = COAL_SHAPES[n % COAL_SHAPES.length];
    const ox = Math.floor(rand() * 16), oy = Math.floor(rand() * 16);
    let free = true;
    for (let j = -1; j <= s.length && free; j++) for (let i = -1; i <= s[0].length && free; i++) if (map[at(ox + i, oy + j)]) free = false;
    if (!free) continue;
    s.forEach((row, j) => [...row].forEach((ch, i) => { if (ch === '#') map[at(ox + i, oy + j)] = 1; }));
    n++;
  }
  return (x, y) => {
    const here = map[at(x, y)], up = map[at(x, y - 1)], left = map[at(x - 1, y)];
    if (here) {
      if (!up && !left) return [104, 104, 112, 255];                                   // блик на углу
      if (!up || !left) return shade([58, 56, 62], 0.95 + rand() * 0.1);             // светлая грань
      return shade([34, 32, 36], 0.9 + rand() * 0.2);
    }
    if (up || left) return shade(C.stone, 0.68 + rand() * 0.06);                      // тень вкрапления на камне
    return stonePixel(rand);
  };
}

// Мшистый камень: по камню расползлись пятна мха с неровным краем (бесшовно: расстояния по тору),
// в середине пятна мох гуще и светлее, на краю — редкие тёмные клочки
function mossyStone(rand) {
  // По пятну в каждой четверти плитки (со сдвигом) и одно маленькое где угодно — мох по всей плитке, без сетки
  const blobs = Array.from({ length: 5 }, (_, i) => (i < 4
    ? { x: (i % 2) * 8 + 1 + rand() * 6, y: (i >> 1) * 8 + 1 + rand() * 6, r: 2 + rand() * 1.9 }
    : { x: rand() * 16, y: rand() * 16, r: 1.2 + rand() * 0.8 }));
  const edge = tileNoise(rand, 8);
  const wrap = (d) => Math.min(Math.abs(d), 16 - Math.abs(d));
  return (x, y) => {
    let m = Infinity;
    for (const b of blobs) m = Math.min(m, Math.hypot(wrap(x + 0.5 - b.x), wrap(y + 0.5 - b.y)) / b.r);
    m += (edge(x, y) - 0.5) * 0.8;
    if (m < 0.75) return shade(m < 0.4 && rand() < 0.5 ? MOSS_LIGHT : MOSS, 0.86 + rand() * 0.22);
    if (m < 1 && rand() < 0.5) return shade(MOSS, 0.68 + rand() * 0.16);
    return stonePixel(rand);
  };
}

// Художник получает генератор случайных чисел и возвращает (x, y) → [r, g, b, a]
const PAINTERS = {
  door_oak: rand => (x,y) => {
    const rim = Math.min(x,y,15-x,15-y);
    const k = (rim === 0 ? -45 : rim === 1 ? 33 : x % 4 === 0 ? -23 : 0)
      + 10 * Math.sin(x * 7 + y * .4) + rand() * 13;
    return [167+k, 98+k, 44+k*.7, 255];
  },
  bed_linen: rand => (x,y) => {
    const k = Math.min(x,y,15-x,15-y) < 2 ? -24 : rand()*10;
    return [248+k,239+k,217+k,255];
  },
  bed_cover: rand => (x,y) => {
    const edge = Math.min(x,15-x);
    if (edge === 1 || y === 13 || (edge === 2 && y%4 === 0)) return [251,190,102,255];
    const k = ((x+y)%8===0 || (x-y)%8===0 ? 26 : 0) + rand()*14 - (edge===0 ? 34 : 0);
    return [166+k,34+k,48+k,255];
  },
  grass_top: turfTop([[55, 126, 42], [69, 141, 42], C.grass, [96, 165, 45], [114, 178, 49]]),
  grass_side: turfSide([[28, 73, 27], [36, 94, 30], [47, 112, 32], [65, 133, 36], C.grass, [101, 166, 46]]),
  dirt: paintSoil,
  stone: (rand) => () => (rand() < 0.08 ? shade(C.stone, 0.7) : shade(C.stone, 0.84 + rand() * 0.22)),
  sand: (rand) => () => shade(C.sand, rand() < 0.08 ? 0.84 : 0.92 + rand() * 0.1),
  gravel: (rand) => {
    // Серые камешки разного размера, между ними тёмные щели (бесшовно по краям)
    const stones = Array.from({ length: 16 }, () => ({ x: rand() * 16, y: rand() * 16, r: 1.4 + rand() * 1.5, k: 0.75 + rand() * 0.5 }));
    const wrap = (d) => Math.min(Math.abs(d), 16 - Math.abs(d));
    return (x, y) => {
      let best = null, bestD = Infinity;
      for (const s of stones) {
        const d = Math.hypot(wrap(x + 0.5 - s.x), wrap(y + 0.5 - s.y)) / s.r;
        if (d < bestD) { bestD = d; best = s; }
      }
      if (bestD > 1) return shade([92, 92, 96], 0.85 + rand() * 0.2);
      return shade([150, 150, 154], best.k * (bestD < 0.45 ? 1.1 : 1) * (0.93 + rand() * 0.1));
    };
  },
  cactus_side: (rand) => (x, y) => {
    if (x === 0 || x === 15) return shade(C.cactus, 0.7);
    if (x % 4 === 2 && y % 5 === 1) return [215, 225, 180, 255]; // колючки
    return shade(C.cactus, (x % 4 === 0 ? 0.85 : 1) * (0.92 + rand() * 0.12));
  },
  cactus_top: (rand) => (x, y) => {
    const edge = x === 0 || y === 0 || x === 15 || y === 15;
    const ring = (x === 3 || x === 12 || y === 3 || y === 12) && x >= 3 && x <= 12 && y >= 3 && y <= 12;
    return shade(C.cactus, edge ? 0.7 : ring ? 1.15 : 0.95 + rand() * 0.1);
  },
  log_side: (rand) => {
    const stripes = Array.from({ length: 16 }, () => 0.8 + rand() * 0.3);
    return (x) => shade(C.bark, stripes[x] * (0.9 + rand() * 0.15) * (x % 5 === 0 ? 0.8 : 1));
  },
  log_top: (rand) => (x, y) => {
    const d = Math.hypot(x - 7.5, y - 7.5);
    if (d > 6.8) return shade(C.bark, 0.9 + rand() * 0.2);
    return shade(C.wood, (Math.floor(d * 0.9) % 2 ? 0.82 : 1) * (0.93 + rand() * 0.1));
  },
  leaves: (rand) => {
    const clusters = tileNoise(rand, 6);
    return (x, y) => {
      const n = clusters(x, y) * 0.6 + rand() * 0.4;
      if (n < 0.26) return [0, 0, 0, 0];
      const tint = n > 0.68 ? [89, 146, 49] : n < 0.44 ? [41, 94, 43] : C.leaves;
      return shade(tint, 0.87 + rand() * 0.25);
    };
  },
  planks: (rand) => (x, y) => {
    const seam = (x + (Math.floor(y / 4) % 2) * 8) % 16 === 0;
    if (y % 4 === 3 || seam) return shade(C.planks, 0.62);
    return shade(C.planks, 0.9 + rand() * 0.15);
  },
  glass: () => (x, y) => {
    // Прозрачное стекло: светлая рамка и пара бликов
    if (x === 0 || y === 0 || x === 15 || y === 15) return [196, 222, 232, 255];
    if ((x - y === 4 || x - y === 5) && x > 5 && x < 11) return [232, 246, 250, 255];
    if (x - y === -6 && x > 2 && x < 6) return [232, 246, 250, 255];
    return [0, 0, 0, 0];
  },
  // Шерсть: мягкие светлые «завитки» — неровные кольца и редкие тени между ними
  wool: (rand) => (x, y) => {
    const curl = Math.sin(x * 1.3 + Math.sin(y * 0.9) * 2) + Math.cos(y * 1.1 + Math.sin(x * 0.7) * 2);
    return shade(C.wool, (curl > 1.2 ? 0.86 : curl < -1.3 ? 0.9 : 0.97) + rand() * 0.06);
  },
  water: (rand) => (x, y) => shade(C.water, (x + Math.floor(y / 2) * 3) % 8 === 0 ? 1.25 : 0.92 + rand() * 0.12),
  bedrock: (rand) => () => {
    const v = 40 + rand() * 80;
    return [v, v, v, 255].map(clamp255);
  },
  // Родниковая вода: светлее и голубее обычной; свой узор — пологие волны ряби (тень под гребнем) и искорки.
  // Рисует её тот же шейдер воды, что и обычную (graphics.js), — разница только в плитке
  spring_water: (rand) => {
    const sparks = new Set();
    while (sparks.size < 6) sparks.add(Math.floor(rand() * 256));
    return (x, y) => {
      if (sparks.has(y * 16 + x)) return [214, 246, 255, 255];
      const w = (y + Math.round(Math.sin(((x + 0.5) / 16) * Math.PI * 4) * 1.3) + 16) % 8;
      return shade(SPRING, w === 0 ? 1.16 : w === 1 ? 0.9 : w === 4 ? 1.06 : 0.95 + rand() * 0.08);
    };
  },
  coal_ore: coalOre,
  mossy_stone: mossyStone,
  workbench_top: (rand) => (x, y) => {
    if (x === 0 || y === 0 || x === 15 || y === 15 || x % 4 === 0 || y % 4 === 0) return shade(C.planks, 0.55);
    return shade(C.planks, 0.9 + rand() * 0.13);
  },
  workbench_side: (rand) => (x, y) => {
    if (y === 3 || y === 12) return shade(C.bark, 0.8);
    if (x % 5 === 0) return shade(C.bark, 0.72);
    return shade(C.planks, 0.86 + rand() * 0.16);
  },
  ...farmPainters,
  ...Object.fromEntries(Object.entries({oak:[132,74,39],iron:[70,79,85],brass:[244,170,56],quilt:[184,50,40],ember:[255,113,21],flame:[255,225,96]}).map(([name,rgb])=>[name,(rand)=>(x,y)=>{const seam=name==='oak'? (x%5===0?-22:0) : name==='quilt'? ((x+y)%8===0||(x-y)%8===0?23:0) : (x===0||y===0?18:-5);const delta=Math.round(seam+rand()*22-11);return [...rgb.map(v=>v+delta),255];}])),
  furnace_front: (rand) => (x, y) => {
    if (x < 3 || x > 12 || y < 2 || y > 13) return shade(C.stone, 0.82 + rand() * 0.14);
    if (x === 3 || x === 12 || y === 2 || y === 13) return shade(C.stone, 0.5);
    if (x === 5 || x === 10 || y === 5) return shade([58, 56, 54], 0.8);
    return shade([39, 36, 34], 0.75 + rand() * 0.12);
  },
};

import {painters} from './cave-blocks.js';
import {flowerPainters} from './flower-sprites.js';
import {fencePainters} from './fence-textures.js';
import {chestPainters} from './chest-textures.js';
import { campfirePainters } from './campfire-model.js';
import { lanternPainters } from './lantern-model.js';
Object.assign(PAINTERS,painters,flowerPainters,fencePainters,chestPainters,lanternPainters,campfirePainters,landPainters);
export const PAINTED = Object.keys(PAINTERS); // у каких плиток есть художник (проверка тестами)

// Пиксели плитки номер t (TILE_NAMES): RGBA 16×16 построчно. Без DOM — их проверяют тесты в Node
export function tilePixels(t) {
  const paint = PAINTERS[TILE_NAMES[t]](mulberry32(1000 + t * 7919));
  const out = new Uint8ClampedArray(TILE_PX * TILE_PX * 4);
  for (let y = 0; y < TILE_PX; y++) {
    for (let x = 0; x < TILE_PX; x++) out.set(paint(x, y), (y * TILE_PX + x) * 4);
  }
  return out;
}

export function createAtlas() {
  const canvas = document.createElement('canvas');
  canvas.width = TILE_PX * ATLAS_COLS;
  canvas.height = TILE_PX * ATLAS_ROWS;
  const ctx = canvas.getContext('2d');
  TILE_NAMES.forEach((name, t) => {
    const img = ctx.createImageData(TILE_PX, TILE_PX);
    img.data.set(tilePixels(t));
    ctx.putImageData(img, (t % ATLAS_COLS) * TILE_PX, Math.floor(t / ATLAS_COLS) * TILE_PX);
  });
  const texture = new THREE.CanvasTexture(canvas);
  texture.magFilter = THREE.NearestFilter; // пиксельный стиль
  texture.minFilter = THREE.NearestFilter;
  texture.generateMipmaps = false;
  texture.colorSpace = THREE.SRGBColorSpace;
  return { canvas, texture };
}

// Одна плитка как картинка (иконки панели, фон меню)
export function tileDataURL(atlasCanvas, tile, size = 64) {
  const c = document.createElement('canvas');
  c.width = c.height = size;
  const ctx = c.getContext('2d');
  ctx.imageSmoothingEnabled = false;
  ctx.drawImage(atlasCanvas, (tile % ATLAS_COLS) * TILE_PX, Math.floor(tile / ATLAS_COLS) * TILE_PX, TILE_PX, TILE_PX, 0, 0, size, size);
  return c.toDataURL();
}
