// Иконки предметов, нарисованные кодом: блок — объёмный кубик из плиток атласа (верх и два бока с тенью;
// низкий блок, как костёр, — низкий кубик), палка и инструменты — пиксель-арт 16×16 (рукоять по диагонали
// и наконечник цвета материала; когда загрузятся модели — их объёмные снимки, tool-icons.js), бутылки и уголь — тоже пиксель-арт 16×16.

import {enemyIcons} from './enemy-icons.js'
import { gearIcons } from './gear-icons.js';
import {F,goods} from './farm-data.js';
import {farmIcon} from './farm-icons.js';
import { HOME } from './home-models.js';
import { homeIcon } from './home-icons.js';
import { ITEMS } from './items.js';
import { TILE,TILE_OF, LOW, MODEL_ITEMS } from './blocks.js';
import { TILE_PX, ATLAS_COLS } from './atlas.js';
import { toolIcon, bakeFlat, ICON_PX } from './tool-icons.js';

const cache = new Map();   // id → dataURL
const canvases = new Map(); // id → canvas 16×16 (для предметов на земле)
let atlas = null;

export function setIconAtlas(atlasCanvas) {
  atlas = atlasCanvas;
  cache.clear();
}

const HANDLE = ['#a8793f', '#80572f', '#4c351f'];
const MAT = {
  iron: { edge:'#394854', shade:'#73889a', mid:'#b5cfdb', light:'#e1f5ff', glint:'#fff' },
  wood: { edge: '#49351f', shade: '#76542f', mid: '#a77a42', light: '#d0a45f', glint: '#ead091' },
  stone: { edge: '#41474a', shade: '#686f70', mid: '#92999a', light: '#c1c5bd', glint: '#e1dfcf' },
};

// Пиксельная картинка по маске: строки из символов, '.' — пусто, цифра — оттенок (0 светлый, 1, 2 тёмный)
function paint(ctx, rows, palette, ox = 0, oy = 0) {
  rows.forEach((row, y) => {
    for (let x = 0; x < row.length; x++) {
      const c = row[x];
      if (c === '.') continue;
      ctx.fillStyle = palette[Number(c)];
      ctx.fillRect(ox + x, oy + y, 1, 1);
    }
  });
}

// Рукоять из нижнего левого угла к центру (общая для всех инструментов и палки)
const STICK = [
  '................', '................', '................', '................',
  '................', '..............0.', '.............012', '............012.',
  '...........012..', '..........012...', '.........012....', '........012.....',
  '.......012......', '......012.......', '.....012........', '....012.........',
];
const TOOL_HEADS = {
  // Кромка и две плоскости делают наконечники читаемыми и в маленькой ячейке.
  // Прямая перекладина с двумя острыми концами; посадочное место соединяется с рукоятью.
  pickaxe: ['....d........d..', '...dll......lld.', '..dllld....dllld', '...dllllllllld..', '............mdd.', '............mdd.'],
  axe:     ['........eeeeee..', '.......ellllle..', '......eelmmmle..', '......eellmmme..', '.......eellmme..', '........eee.e...',
  ],
  shovel:  ['..........eeee..', '.........elllle.', '........eelmmle.', '........ellmmle.', '.........elmmle.', '..........eeee..'],
  hoe:     ['.....eeeeeeeeee.', '....ellllllllle.', '........mm..e...', '........m...e...', '............eee.', '................'],
};

// Пиксельная картинка по маске из символов: '.' — пусто, остальное — цвет из словаря colors
function paintChars(ctx, rows, colors) {
  rows.forEach((row, y) => {
    for (let x = 0; x < row.length; x++) {
      const col = colors[row[x]];
      if (!col) continue;
      ctx.fillStyle = col;
      ctx.fillRect(x, y, 1, 1);
    }
  });
}

// Бутылка: пробка, горлышко, круглое тело. s — поверхность воды, x — вода, X — вода в тени, d — муть;
// у пустой бутылки на их месте стекло. o — контур стекла, g — стекло, h — блик.
export const BOTTLE_ROWS = [
  '................',
  '......kkkK......',
  '......kKKK......',
  '.....oooooo.....',
  '......ohgo......',
  '......ohgo......',
  '.....ohgggo.....',
  '....ohgggggo....',
  '...ohgggggggo...',
  '..ohssssssssso..',
  '..ohxxxxxxxxxo..',
  '..ohxxxdxxxxXo..',
  '..oxxxxxxxdXXo..',
  '...oXxxxxxXXo...',
  '....oooooooo....',
  '................',
];
const GLASS = { o: '#2f4552', g: 'rgba(205,235,245,0.55)', h: '#f4fbff', k: '#b98a55', K: '#86592f' };
const BOTTLES = {
  bottle: { s: GLASS.g, x: GLASS.g, X: 'rgba(160,205,222,0.6)', d: GLASS.g },
  bottle_dirty: { s: '#9a9450', x: '#706b36', X: '#504b25', d: '#3a3719' }, // мутная, буро-зелёная
  bottle_clean: { s: '#c8efff', x: '#5ab6ef', X: '#3a8bd0', d: '#5ab6ef' },  // прозрачно-голубая
};

// Уголь: два чёрных куска с гранями; 3 — блеск на изломе
export const COAL_ROWS = [
  '................',
  '................',
  '.....000000.....',
  '....01233210....',
  '...0123332110...',
  '..012333221100..',
  '..012232111100..',
  '.01122211101100.',
  '.01112111012100.',
  '.01111110123210.',
  '..0111101233210.',
  '...0011012211100',
  '.....000111000..',
  '........000.....',
  '................',
  '................',
];
const COAL = { 0: '#121214', 1: '#25252a', 2: '#3a3a42', 3: '#62626e' };

function drawItem(id) {
  const c = document.createElement('canvas');
  c.width = c.height = 16;
  const ctx = c.getContext('2d');
  if(Object.hasOwn(enemyIcons,id)){paint(ctx,...enemyIcons[id],1,1);return c}
  if (gearIcons[id]) {
    paintChars(ctx, ...gearIcons[id]);
    return c;
  }
  if (BOTTLES[id]) {
    paintChars(ctx, BOTTLE_ROWS, { ...GLASS, ...BOTTLES[id] });
    return c;
  }
  if (id.endsWith('_ingot')) {
    const metal = {iron_ingot:'#c5dfeb', gold_ingot:'#ffc746', copper_ingot:'#e48b58'}[id];
    paint(ctx, ['...0000000000.', '..033333333310', '.0332222222110', '03322222221110',
      '02222222221110', '0111111111100.', '00000000000...'], ['#372e32',metal,metal,'#fff8dc'],1,4);
    ctx.fillStyle = '#30192355';
    ctx.fillRect(2,9,10,1);
    return c;
  }
  if (id === 'coal') {
    paintChars(ctx, COAL_ROWS, COAL);
    return c;
  }
  if(goods[id]){farmIcon(ctx,id,goods[id][3]);return c}
  if(id==='shears'){
    paint(ctx,['01..........10','021........120','0121......1210','.0121....1210.','..0121..1210..','...01211210...','....013310....','....103301....','..111.00.111..','.14..1..1..41.','14...1..1...41','14...1..1...41','.1441....1441.','..11......11..'],['#3a3636','#726761','#eee3cc','#ffc05b','#cb703c'],1,1);return c;
  }
  const tool = ITEMS[id]?.tool;
  paint(ctx, STICK, HANDLE, 0, 0);
  if (tool) {
    const pal = MAT[tool.tier];
    const colors = { d: pal.shade, e: pal.edge, l: pal.light, m: pal.mid };
    paintChars(ctx, TOOL_HEADS[tool.kind] || TOOL_HEADS.shovel, colors);
    // Small polished edge and a dark socket visually joins the head to its handle.
    ctx.fillStyle = pal.glint;
    ctx.fillRect(tool.kind === 'axe' ? 9 : tool.kind === 'hoe' ? 6 : tool.kind === 'pickaxe' ? 4 : 11, 1, 1, 1);
    ctx.fillStyle = pal.shade;
    if (tool.kind !== 'pickaxe') ctx.fillRect(13, 4, 1, 2);
    // A warm grain stripe distinguishes carved wooden heads from stone facets.
    if (tool.tier === 'wood') {
      ctx.fillStyle = '#e1bd79';
      if (tool.kind === 'axe') ctx.fillRect(10, 3, 1, 1);
      else if (tool.kind === 'shovel') ctx.fillRect(11, 2, 1, 1);
      else ctx.fillRect(12, 2, 1, 1);
    }
  }
  return c;
}

// Кубик: три грани плиток атласа через аффинные преобразования (без сглаживания — пиксели чёткие)
export function drawBlock(blockId, size) {
  const plant = F[blockId]?.item;
  const t = TILE['bloom_' + plant] ?? TILE['wild_' + (plant === 'tall_grass' ? 'rush' : plant)];
  if(t!==undefined){
    const c=document.createElement('canvas');
    c.width=c.height=size;
    const ctx=c.getContext('2d');ctx.imageSmoothingEnabled=false;
    ctx.drawImage(atlas, (t % ATLAS_COLS) * TILE_PX, Math.floor(t / ATLAS_COLS) * TILE_PX, TILE_PX, TILE_PX, 0, 0, size, size);
    return c;
  }
  if(HOME[blockId]||F[blockId]||MODEL_ITEMS.has(blockId))return homeIcon(blockId,size,atlas);
  const c = document.createElement('canvas');
  c.width = c.height = size;
  const ctx = c.getContext('2d');
  ctx.imageSmoothingEnabled = false;
  const s = (size / 2 / TILE_PX) * 0.84; // половина ширины кубика на пиксель плитки
  const cx = size / 2, top = size * 0.08;
  // Низкий блок (костёр): верх ниже на (1 − h), у боков — нижняя часть плитки (как в мире, mesh-core.js)
  const h = LOW[blockId] || 1;
  const drop = (1 - h) * s * TILE_PX, srcY = Math.round((1 - h) * TILE_PX), srcH = TILE_PX - srcY;
  const tile = (k) => {
    const t = TILE_OF[blockId * 3 + k];
    return [(t % ATLAS_COLS) * TILE_PX, Math.floor(t / ATLAS_COLS) * TILE_PX];
  };
  const face = (k, a, b, cc, d, e, f, shade, side) => {
    const [u, v] = tile(k);
    const sy = side ? srcY : 0, sh = side ? srcH : TILE_PX;
    ctx.save();
    ctx.setTransform(a, b, cc, d, e, f);
    ctx.drawImage(atlas, u, v + sy, TILE_PX, sh, 0, 0, TILE_PX, sh);
    if (shade < 1) {
      ctx.globalCompositeOperation = 'source-atop';
      ctx.fillStyle = `rgba(0,0,0,${1 - shade})`;
      ctx.fillRect(0, 0, TILE_PX, sh);
    }
    ctx.restore();
  };
  // Верх: ромб; бока: параллелограммы
  face(0, s, s / 2, -s, s / 2, cx, top + drop, 1, false);
  face(1, s, s / 2, 0, s, cx - s * TILE_PX, top + s * TILE_PX / 2 + drop, 0.68, true);
  face(1, s, -s / 2, 0, s, cx, top + s * TILE_PX + drop, 0.84, true);
  return c;
}

// Картинка предмета (dataURL) для интерфейса
export function itemIcon(id, size = 48) {
  if (ITEMS[id]?.tool) size = ICON_PX; // объёмную иконку уменьшает сам браузер, без ряби
  const key = `${id}:${size}`;
  if (cache.has(key)) return cache.get(key);
  const it = ITEMS[id];
  let url = '';
  if (it?.block !== undefined && atlas) url = drawBlock(it.block, size).toDataURL();
  else if (it) {
    if (id === 'shears') bakeFlat(id, itemCanvas(id));
    const model = toolIcon(id);
    const small = model ?? itemCanvas(id);
    const c = document.createElement('canvas');
    c.width = c.height = size;
    const ctx = c.getContext('2d');
    ctx.imageSmoothingEnabled = !!model;
    ctx.imageSmoothingQuality = 'high';
    ctx.drawImage(small, 0, 0, size, size);
    url = c.toDataURL();
  }
  cache.set(key, url);
  return url;
}

// Модели инструментов загрузились: забыть плоские картинки и заменить их там, где они уже на экране
export function refreshToolIcons(root) {
  for (const id of Object.keys(ITEMS)) if (ITEMS[id].tool) cache.delete(`${id}:${ICON_PX}`);
  for (const img of root.querySelectorAll('img[data-tool]')) img.src = itemIcon(img.dataset.tool);
}

// Плоская картинка 16×16 (для предметов, лежащих на земле)
export function itemCanvas(id) {
  if (!canvases.has(id)) canvases.set(id, drawItem(id));
  return canvases.get(id);
}
