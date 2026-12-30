// Сборка модели чанка без three.js: только видимые грани, затенение углов (ambient occlusion).
// Результат — типизированные массивы (position, uv, color, index; у листвы и воды ещё aux), которые
// основной поток превращает в BufferGeometry. Этот модуль работает и в основном потоке, и в воркере
// (там нет importmap и three.js).
// aux (2 числа на вершину): листва — [вес покачивания 0/1, 0]; вода — [глубина 0…1, доля берега 0…1].
// light (1 число на вершину): небесный свет у вершины 0…1 (уровень 0…14 / 14) — днём; ночь и сутки
// учитывает шейдер (уровень неба 14 днём, 3 ночью).
// Низкие блоки (blocks.js: LOW, костёр 7/16) — куб высотой в долю блока: верх ниже края клетки и виден всегда,
// у боковых граней — нижняя часть плитки. Соседи рисуют грани рядом с ним, как у любого непрозрачного не до конца.

import { CHUNK, HEIGHT, FEATURES } from './config.js';
import { isWater as waterBlock, isLava, lavaHeight, GRASS, SAND, DIRT, LEAVES, GRAVEL, MOSSY_STONE, LAND, LEAF_KIND, SOIL_KIND, TUFT } from './blocks.js';
import { HOME } from './home-models.js';
import {F as farmModel} from './farm-data.js';
import { hash2 } from "./noise.js";
import { TILE,OPAQUE, TILE_OF, BOX_MODELS, WATER, SPRING_WATER, WATER_FLOW, WATER_FALLING, isLiquid, liquidHeight, LOW, STONE, CULL_SAME } from './blocks.js';
import { SECTIONS, ALL } from './chunk-view.js';
import { ATLAS_COLS, ATLAS_ROWS, EDGES, STRIP_CORNERS } from './atlas.js';

// Чанк копируется в буфер с полями в 1 блок по краям — соседи читаются без проверок
export const P = CHUNK + 2;
const PP = P * P;
export const PAD_SIZE = PP * (HEIGHT + 2);
const off = (x, y, z) => y * PP + z * P + x;

// Грани куба: направление, яркость, плитка (0 верх, 1 бок, 2 низ), углы [x, y, z, u, v].
// Углы 0 и 3 противоположны, треугольники по умолчанию: (0,1,2) и (2,1,3).
const FACES = [
  { dir: [-1, 0, 0], shade: 0.72, tile: 1, corners: [[0, 1, 0, 0, 1], [0, 0, 0, 0, 0], [0, 1, 1, 1, 1], [0, 0, 1, 1, 0]] },
  { dir: [1, 0, 0], shade: 0.72, tile: 1, corners: [[1, 1, 1, 0, 1], [1, 0, 1, 0, 0], [1, 1, 0, 1, 1], [1, 0, 0, 1, 0]] },
  { dir: [0, -1, 0], shade: 0.5, tile: 2, corners: [[1, 0, 1, 1, 0], [0, 0, 1, 0, 0], [1, 0, 0, 1, 1], [0, 0, 0, 0, 1]] },
  { dir: [0, 1, 0], shade: 1.0, tile: 0, corners: [[0, 1, 1, 1, 1], [1, 1, 1, 0, 1], [0, 1, 0, 1, 0], [1, 1, 0, 0, 0]] },
  { dir: [0, 0, -1], shade: 0.86, tile: 1, corners: [[1, 0, 0, 0, 0], [0, 0, 0, 1, 0], [1, 1, 0, 0, 1], [0, 1, 0, 1, 1]] },
  { dir: [0, 0, 1], shade: 0.86, tile: 1, corners: [[0, 0, 1, 0, 0], [1, 0, 1, 1, 0], [0, 1, 1, 0, 1], [1, 1, 1, 1, 1]] },
];

// Для каждого угла заранее считаем смещения трёх соседей, которые его затеняют
for (const f of FACES) {
  const [dx, dy, dz] = f.dir;
  f.n = off(dx, dy, dz);
  const axis = dx ? 0 : dy ? 1 : 2;
  const [t1, t2] = [0, 1, 2].filter((a) => a !== axis);
  f.ao = f.corners.map((c) => {
    const s = [0, 0, 0], t = [0, 0, 0];
    s[t1] = c[t1] ? 1 : -1;
    t[t2] = c[t2] ? 1 : -1;
    return [
      off(dx + s[0], dy + s[1], dz + s[2]),
      off(dx + t[0], dy + t[1], dz + t[2]),
      off(dx + s[0] + t[0], dy + s[1] + t[1], dz + s[2] + t[2]),
    ];
  });
}

// Низкий блок (LOW — костёр): верхняя грань лежит внутри своей же клетки, поэтому «клетка перед гранью»
// для света — своя, а затеняют её соседи на том же уровне (стена рядом с костром выше его верха)
const TOP_FACE = FACES[3];
TOP_FACE.aoLow = TOP_FACE.corners.map((c) => {
  const sx = c[0] ? 1 : -1, sz = c[2] ? 1 : -1;
  return [off(sx, 0, 0), off(0, 0, sz), off(sx, 0, sz)];
});

const AO_LIGHT = [0.42, 0.6, 0.8, 1];      // яркость по уровню затенения угла (0 — темнее всего)
const WATER_DEPTH_MAX = 8;                 // глубже — вода уже не темнеет

// Затенение угла грани по трём соседям (два по сторонам и один по диагонали): 3 — открыт, 0 — в углу.
// Две стороны закрыты — угол тёмный, даже если диагональ свободна (иначе в углах стен светлые пятна).
export const cornerAO = (side1, side2, corner) => (side1 && side2 ? 0 : 3 - side1 - side2 - corner);

// Какой диагональю разрезать квадрат (углы 0 и 3 противоположны, 1 и 2 — тоже): true — по 0–3.
// Режем по паре углов с большей суммой яркости — тёмный угол оказывается вне диагонали, и затенение
// не растекается по квадрату полосой («ёлочкой»).
export const splitAlong03 = (a0, a1, a2, a3) => a0 + a3 > a1 + a2;
const TW = 1 / ATLAS_COLS, TH = 1 / ATLAS_ROWS;
const EU = TW * 0.01, EV = TH * 0.01;      // отступ от края плитки против «просачивания» соседей

// Грань сверху смотрит вдоль +Z, её правый край — со стороны −X.
const edgeOffset = [P, -1, -P, 1];
const borders = [];
for (const [id, choices] of [[SAND, EDGES.sand], [DIRT, EDGES.dirt], [GRAVEL, EDGES.gravel]]) {
  borders[id] = choices.map(({ name, turns }) => ({ tile: TILE[name], turns }));
}
const strips = [];
for (const mask of [5, 10]) {
  strips[mask << 4] = STRIP_CORNERS[mask].map(({ name, turns }) => ({ tile: TILE[name], turns }));
}
function groundEdge(pad, i, b) {
  if (pad[i + PP]) return;
  let mask = 0;
  for (let side = 0; side < 4; side++) {
    const j = i + edgeOffset[side];
    if (OPAQUE[pad[j + PP]]) continue;
    if (pad[j] === GRASS) mask |= 1 << side;
    if (b === GRAVEL && pad[j] === SAND) mask |= 16 << side;
  }
  const strip = b === GRAVEL && strips[mask];
  if (b === SAND || strip) {
    let corners = 0;
    for (let side = 0; side < 4; side++) {
      const next = (side + 1) & 3;
      if (mask & ((1 << side) | (1 << next))) continue;
      const j = i + edgeOffset[side] + edgeOffset[next];
      if (pad[j] === GRASS && !OPAQUE[pad[j + PP]]) corners |= 1 << side;
    }
    if (strip) return strip[corners] ?? borders[b][mask];
    mask |= corners << 4;
  }
  return borders[b][mask];
}

const spray = [];
spray[LEAVES] = TILE.oak_spray;
spray[LAND.birch_leaves] = TILE.birch_spray;
spray[LAND.acacia_leaves] = TILE.acacia_spray;

// --- Небесный свет 0…14 ---
// Считается по объёму 3×3 чанка вокруг собираемого (свет заходит в туннель через вход у соседа):
//  1) сверху вниз по столбцам: под открытым небом 14; листва гасит по 2, вода — по 1; непрозрачный блок — 0 ниже;
//  2) растекание во все стороны: −1 за блок (и ещё листва/вода), пока есть куда.
// Минимум на экране — 1 (почти кромешная тьма) — ставит шейдер, здесь честный 0.
export const LIGHT_MAX = 14;
export const BIG = CHUNK * 3;
const BB = BIG * BIG;
export const BIG_SIZE = BB * HEIGHT;
const ATT = LEAF_KIND.map((leaf) => leaf * 2);
ATT[WATER] = 1;
ATT[SPRING_WATER] = 1;
for (const id of [...WATER_FLOW,WATER_FALLING]) ATT[id] = 1;
const lightBig = new Uint8Array(BIG_SIZE);
const queue = new Int32Array(BIG_SIZE);
const colLevel = new Uint8Array(BB);

// --- Свет блоков 0…14 (костёр) — отдельный канал, рядом с небесным ---
// Источники — EMIT[id] (горящий костёр: LIGHT.campfire; незажжённый не светит). Растекание то же, что у неба:
// −1 за блок, листва и вода гасят сильнее (ATT), непрозрачное останавливает. Объём 3×3 чанка: источник у соседа
// освещает и этот чанк (радиус меньше 16 — дальше соседа свет не уходит).
import {EMIT} from './emission.js';
export {EMIT};
const blockBig = new Uint8Array(BIG_SIZE);
// Над самым высоким блоком свет блоков считается ещё на столько слоёв (стоящие игроки, предметы), выше — нет
export const BLOCK_ABOVE = 3;

// Объём 3×3 чанка (по BIG блоков по X и Z, HEIGHT по Y): индекс y·BB + z·BIG + x. Нет соседа — воздух.
export function fillBig(big, getChunk, c) {
  big.fill(0);
  let maxY = 0;
  for (let dz = -1; dz <= 1; dz++) {
    for (let dx = -1; dx <= 1; dx++) {
      const n = getChunk(c.cx + dx, c.cz + dz);
      if (!n) continue;
      const top = Math.min(HEIGHT - 1, n.maxY ?? HEIGHT - 1);
      if (top > maxY) maxY = top;
      for (let y = 0; y <= top; y++) {
        for (let z = 0; z < CHUNK; z++) {
          const src = (y << 8) | (z << 4);
          big.set(n.data.subarray(src, src + CHUNK), y * BB + (z + (dz + 1) * CHUNK) * BIG + (dx + 1) * CHUNK);
        }
      }
    }
  }
  return maxY;
}

// Свет по объёму big → light (BIG_SIZE). maxY — верхний занятый слой (выше — открытое небо, считать незачем)
export function computeLight(big, light = lightBig, maxY = HEIGHT - 1) {
  const yTop = Math.min(HEIGHT - 1, maxY + 1);
  // Выше самого высокого блока — открытое небо
  if (maxY + 1 < HEIGHT) light.fill(LIGHT_MAX, (maxY + 1) * BB);
  // 1) Прямой свет неба по столбцам (от верхнего блока вниз; каждая клетка ниже записывается)
  // Слой за слоем сверху вниз (память читается подряд); colLevel — текущий уровень в каждом столбце
  colLevel.fill(LIGHT_MAX);
  for (let y = Math.min(HEIGHT - 1, maxY); y >= 0; y--) {
    const base = y * BB;
    for (let k = 0; k < BB; k++) {
      const b = big[base + k];
      let level = colLevel[k];
      if (OPAQUE[b]) level = 0;
      else if (ATT[b]) level = level > ATT[b] ? level - ATT[b] : 0;
      colLevel[k] = level;
      light[base + k] = OPAQUE[b] ? 0 : level;
    }
  }
  // 2) Растекание (очередь по кругу)
  let head = 0, tail = 0;
  // Начинаем только с клеток, рядом с которыми (сбоку или снизу) есть клетка темнее: под навесом, у листвы,
  // в воде. Открытое небо, где вокруг всё 14, растекаться не может — так на порядок быстрее.
  for (let y = 0; y <= yTop; y++) {
    for (let z = 0; z < BIG; z++) {
      for (let x = 0, k = y * BB + z * BIG; x < BIG; x++, k++) {
        const l = light[k];
        if (l <= 1) continue;
        const t = l - 1;
        if ((x > 0 && light[k - 1] < t && !OPAQUE[big[k - 1]]) || (x < BIG - 1 && light[k + 1] < t && !OPAQUE[big[k + 1]])
          || (z > 0 && light[k - BIG] < t && !OPAQUE[big[k - BIG]]) || (z < BIG - 1 && light[k + BIG] < t && !OPAQUE[big[k + BIG]])
          || (y > 0 && light[k - BB] < t && !OPAQUE[big[k - BB]])) {
          queue[tail] = k;
          tail = (tail + 1) % BIG_SIZE;
        }
      }
    }
  }
  while (head !== tail) {
    const i = queue[head];
    head = (head + 1) % BIG_SIZE;
    const l = light[i];
    if (l <= 1) continue;
    const x = i % BIG, z = ((i / BIG) | 0) % BIG, y = (i / BB) | 0;
    for (let d = 0; d < 6; d++) {
      let j;
      if (d === 0) { if (x === 0) continue; j = i - 1; }
      else if (d === 1) { if (x === BIG - 1) continue; j = i + 1; }
      else if (d === 2) { if (z === 0) continue; j = i - BIG; }
      else if (d === 3) { if (z === BIG - 1) continue; j = i + BIG; }
      else if (d === 4) { if (y === 0) continue; j = i - BB; }
      else { if (y >= yTop) continue; j = i + BB; }
      const b = big[j];
      if (OPAQUE[b]) continue;
      const nl = l - 1 - ATT[b];
      if (nl > light[j]) {
        light[j] = nl;
        queue[tail] = j;
        tail = (tail + 1) % BIG_SIZE;
      }
    }
  }
  return light;
}

// Свет блоков по объёму big → out (BIG_SIZE). Нет источников в объёме — null (out не трогается: нули не нужны).
// maxY — верхний занятый слой: свет считается до maxY + BLOCK_ABOVE (выше — некому светить)
export function computeBlockLight(big, out = blockBig, maxY = HEIGHT - 1) {
  const yTop = Math.min(HEIGHT - 1, maxY + BLOCK_ABOVE);
  const end = (Math.min(HEIGHT - 1, maxY) + 1) * BB;
  let head = 0, tail = 0, any = false;
  // Один проход по таблице для всех ориентаций факела и костра.
  for(let k=0;k<end;k++){
    const level=EMIT[big[k]];
    if(!level)continue;
    if(!any){out.fill(0,0,(yTop+1)*BB);any=true;}
    out[k]=level;queue[tail++]=k;
  }
  if(!any)return null;
  while (head !== tail) {
    const i = queue[head];
    head = (head + 1) % BIG_SIZE;
    const l = out[i];
    if (l <= 1) continue;
    const x = i % BIG, z = ((i / BIG) | 0) % BIG, y = (i / BB) | 0;
    for (let d = 0; d < 6; d++) {
      let j;
      if (d === 0) { if (x === 0) continue; j = i - 1; }
      else if (d === 1) { if (x === BIG - 1) continue; j = i + 1; }
      else if (d === 2) { if (z === 0) continue; j = i - BIG; }
      else if (d === 3) { if (z === BIG - 1) continue; j = i + BIG; }
      else if (d === 4) { if (y === 0) continue; j = i - BB; }
      else { if (y >= yTop) continue; j = i + BB; }
      const b = big[j];
      if (OPAQUE[b]) continue;
      const nl = l - 1 - ATT[b];
      if (nl > out[j]) {
        out[j] = nl;
        queue[tail] = j;
        tail = (tail + 1) % BIG_SIZE;
      }
    }
  }
  return out;
}

// Чанк целиком из объёма 3×3: блоки (pad), свет (lpad), модель и уровни света самого чанка (для игроков и F3)
const padBuf = new Uint16Array(PP * (HEIGHT + 2)), lpadBuf = new Uint8Array(PP * (HEIGHT + 2)), bpadBuf = new Uint8Array(PP * (HEIGHT + 2));
export function buildChunk(big, top, maxY = HEIGHT - 1, cx = 0, cz = 0) {
  const light = computeLight(big, lightBig, maxY);
  const blight = computeBlockLight(big, blockBig, maxY); // null — костров рядом нет
  const pad = padBuf, lpad = lpadBuf, bpad = blight ? bpadBuf : null;
  pad.fill(0);
  pad.fill(STONE, 0, PP);
  lpad.fill(0);
  bpad?.fill(0);
  const yEnd = Math.min(HEIGHT - 1, top + 1);
  const bEnd = Math.min(yEnd, maxY + BLOCK_ABOVE); // выше свет блоков не считался (нули)
  for (let y = 0; y <= yEnd; y++) {
    for (let z = -1; z <= CHUNK; z++) {
      const src = y * BB + (z + CHUNK) * BIG + CHUNK - 1;
      const dst = off(0, y + 1, z + 1);
      pad.set(big.subarray(src, src + P), dst);
      lpad.set(light.subarray(src, src + P), dst);
      if (bpad && y <= bEnd) bpad.set(blight.subarray(src, src + P), dst);
    }
  }
  if (yEnd + 2 < HEIGHT + 2) lpad.fill(LIGHT_MAX, (yEnd + 2) * PP); // выше собранного — небо
  const out = buildChunkArrays(pad, top, lpad, bpad, cx, cz);
  // Уровни самого чанка (индекс как у блоков: y·256 + z·16 + x)
  const own = new Uint8Array(CHUNK * CHUNK * HEIGHT);
  for (let y = 0; y < HEIGHT; y++) {
    for (let z = 0; z < CHUNK; z++) {
      const src = y * BB + (z + CHUNK) * BIG + CHUNK;
      own.set(light.subarray(src, src + CHUNK), (y << 8) | (z << 4));
    }
  }
  out.light = own;
  out.links = sectionLinks(pad, top);
  // Самая нижняя секция, куда доходит свет неба: глубже солнечной тени не бывает
  out.litLow = Math.floor(Math.max(0, own.findIndex((v) => v > 0)) / (CHUNK ** 3));
  // Свет блоков самого чанка — только если в нём что-то светится (иначе null: память не тратим, читается как 0)
  let ownBlock = null;
  if (blight) {
    const yb = Math.min(HEIGHT - 1, maxY + BLOCK_ABOVE);
    for (let y = 0; y <= yb; y++) {
      for (let z = 0; z < CHUNK; z++) {
        const src = y * BB + (z + CHUNK) * BIG + CHUNK;
        let lit = false;
        for (let x = 0; x < CHUNK; x++) if (blight[src + x]) { lit = true; break; }
        if (!lit) continue;
        ownBlock ??= new Uint8Array(CHUNK * CHUNK * HEIGHT);
        ownBlock.set(blight.subarray(src, src + CHUNK), (y << 8) | (z << 4));
      }
    }
  }
  out.blockLight = ownBlock;
  return out;
}

// Копирует блоки чанка c и соседних полос в pad (Uint8Array длиной PAD_SIZE).
// getChunk(cx, cz) → { data } или undefined (за краем загруженного — воздух).
export function fillPad(pad, getChunk, c, top) {
  pad.fill(0);
  pad.fill(STONE, 0, PP); // под миром — сплошной камень, нижние грани не нужны
  for (let dz = -1; dz <= 1; dz++) {
    for (let dx = -1; dx <= 1; dx++) {
      const n = getChunk(c.cx + dx, c.cz + dz);
      if (!n) continue;
      const xs = dx < 0 ? CHUNK - 1 : 0, xe = dx > 0 ? 0 : CHUNK - 1;
      const zs = dz < 0 ? CHUNK - 1 : 0, ze = dz > 0 ? 0 : CHUNK - 1;
      for (let y = 0; y <= top; y++) {
        for (let z = zs; z <= ze; z++) {
          // Блок (x, y, z) соседа попадает в pad по x + 1 + dx * CHUNK
          const row = off(1 + dx * CHUNK, y + 1, z + 1 + dz * CHUNK);
          const src = (y << 8) | (z << 4);
          if (dx === 0) pad.set(n.data.subarray(src, src + CHUNK), row);
          else pad[row + xs] = n.data[src | xs];
        }
      }
    }
  }
}

// Проходы секций 16×16×16 для chunk-view.js: links[s·6 + f] — в какие грани (биты) можно выйти, войдя в секцию s
// через грань f. Грани: −x, +x, −y, +y, −z, +z. Взгляд проходит всё, кроме непрозрачных блоков.
const flood = new Uint16Array(CHUNK ** 3), seen = new Uint8Array(CHUNK ** 3);
export function sectionLinks(pad, top) {
  const links = new Uint8Array(SECTIONS * 6).fill(ALL);
  for (let s = 0; s * CHUNK <= top; s++) {
    let solid = 0;
    for (let i = 0; i < seen.length; i++) {
      const y = s * CHUNK + (i >> 8);
      solid += seen[i] = y < HEIGHT ? OPAQUE[pad[off((i & 15) + 1, y + 1, ((i >> 4) & 15) + 1)]] : 0;
    }
    if (!solid) continue;
    links.fill(0, s * 6, s * 6 + 6);
    for (let start = 0; start < seen.length; start++) {
      if (seen[start]) continue;
      let faces = 0, tail = 1;
      flood[0] = start;
      seen[start] = 1;
      const go = (j) => { if (!seen[j]) { seen[j] = 1; flood[tail++] = j; } };
      for (let head = 0; head < tail; head++) {
        const i = flood[head], x = i & 15, z = (i >> 4) & 15, y = i >> 8;
        if (x) go(i - 1); else faces |= 1;
        if (x < 15) go(i + 1); else faces |= 2;
        if (y) go(i - 256); else faces |= 4;
        if (y < 15) go(i + 256); else faces |= 8;
        if (z) go(i - 16); else faces |= 16;
        if (z < 15) go(i + 16); else faces |= 32;
      }
      for (let f = 0; f < 6; f++) if (faces & (1 << f)) links[s * 6 + f] |= faces;
    }
  }
  return links;
}

// Вершины одной группы граней на растущих типизированных массивах (без push и лишних копий)
class Builder {
  // withAux — у вершин есть aux (листва, вода)
  constructor(withAux = false) {
    this.withAux = withAux;
    this.cap = 0;
    this.count = 0; // вершин
    this.quads = 0;
    this.#grow(4096);
  }

  #grow(cap) {
    const pos = new Float32Array(cap * 3), uv = new Float32Array(cap * 2), col = new Float32Array(cap * 3), idx = new Uint32Array((cap / 4) * 6);
    const aux = this.withAux ? new Float32Array(cap * 2) : null;
    const submerged = this.withAux ? null : new Uint8Array(cap);
    const lit = new Float32Array(cap);
    const blit = new Uint8Array(cap); // свет блоков вершины: 0…255 (= уровень / 14); атрибут нормализуется в 0…1
    if (this.cap) {
      lit.set(this.lit.subarray(0, this.count));
      blit.set(this.blit.subarray(0, this.count));
      pos.set(this.pos.subarray(0, this.count * 3));
      uv.set(this.uv.subarray(0, this.count * 2));
      col.set(this.col.subarray(0, this.count * 3));
      aux?.set(this.aux.subarray(0, this.count * 2));
      submerged?.set(this.submerged.subarray(0, this.count));
      idx.set(this.idx.subarray(0, this.quads * 6));
    }
    Object.assign(this, { pos, uv, col, aux, submerged, lit, blit, idx, cap });
  }

  reset() {
    this.count = 0;
    this.quads = 0;
    this.rows = new Uint32Array(SECTIONS + 1); // с какого места index начинаются грани каждой секции
  }

  // Место под ещё один квадрат (4 вершины)
  reserve() {
    if (this.count + 4 > this.cap) this.#grow(this.cap * 2);
  }

  // Готовые массивы ровно нужной длины (свои буферы — их можно передать в другой поток) или null
  finish() {
    if (!this.count) return null;
    const n = this.count, q = this.quads;
    const index = n <= 65536 ? new Uint16Array(q * 6) : new Uint32Array(q * 6);
    index.set(this.idx.subarray(0, q * 6));
    return {
      position: this.pos.slice(0, n * 3),
      uv: this.uv.slice(0, n * 2),
      color: this.col.slice(0, n * 3),
      aux: this.withAux ? this.aux.slice(0, n * 2) : null,
      submerged: this.submerged?.slice(0, n),
      light: this.lit.slice(0, n),
      blight: this.blit.slice(0, n), // свет блоков (Uint8, 1 байт на вершину); без костров — нули
      index, rows: this.rows,
    };
  }
}

// Строители переиспользуются между чанками (в своём потоке)
const builders = { solid: null, cutout: null, water: null };

// pad — блоки чанка с полями (fillPad), top — верхний занятый слой, lpad — свет в тех же клетках
// (buildChunk; без него — везде полный свет).
// Возвращает { solid, cutout, water }: у каждой группы { position, uv, color, aux, light, index } или null.
// Листва и стекло — отдельно (cutout): им нужна проверка прозрачности, сплошным блокам — нет.
// bpad — свет блоков в тех же клетках (null — источников нет, у вершин 0).
export function buildChunkArrays(pad, top, lpad = null, bpad = null, cx = 0, cz = 0) {
  builders.solid ??= new Builder();
  builders.cutout ??= new Builder(true);
  builders.water ??= new Builder(true);
  const { solid, cutout, water } = builders;
  solid.reset();
  cutout.reset();cutout.motion=[];
  water.reset();
  const ao = [0, 0, 0, 0];
  colY.fill(-1);

  for (let y = 0; y <= top; y++) {
    if (y % CHUNK === 0) for (const b of [solid, cutout, water]) b.rows[y / CHUNK] = b.quads * 6;
    for (let z = 0; z < CHUNK; z++) {
      for (let x = 0; x < CHUNK; x++) {
        const i = off(x + 1, y + 1, z + 1);
        let b = pad[i];
        if (!b) continue;
        // Дополнительный подлесок существует только в меше и не мешает ставить блоки.
        const wild = farmModel[b]?.item;
        let decorated = false;
        if (wild === 'tall_grass' || wild === 'fern' || wild === 'bush' ||
            (TUFT[b] && !pad[i+PP] && lpad && lpad[i+PP] >= 10)) {
          const wx = cx * CHUNK + x, wz = cz * CHUNK + z;
          const r = hash2(wx, wz, 8359);
          const patch = hash2(wx >> 2, wz >> 2, 227);
          const decor = TUFT[b] > 0;
          if (!decor || r < (b === GRASS ? 0.12 + 0.36 * patch : 0.05 + 0.25 * patch) * (b === LAND.snowy_grass ? 0.3 : 1)) { // из-под снега травы видно мало
            const tile = decor ? TUFT[b] : wild === 'fern' ? TILE.wild_fern : wild === 'bush' ? TILE.wild_bush
              : patch < 0.15 ? TILE.wild_heather : patch < 0.3 ? TILE.wild_buttercup : r < 0.32 ? TILE.wild_foxtail : TILE.wild_rush;
            const j = decor ? i + PP : i;
            const scale = decor ? 0.62 + hash2(wx,wz,71)*0.36 : 1;
            const offsetX = decor ? (hash2(wx, wz, 93) - 0.5) * 0.28 : 0;
            const offsetZ = decor ? (hash2(wx, wz, 94) - 0.5) * 0.28 : 0;
            emitSprite(cutout,x+offsetX,y+Number(decor),z+offsetZ,tile,false,lpad?lpad[j]/LIGHT_MAX:1,bpad?Math.round(bpad[j]*255/LIGHT_MAX):0,scale,0.11,hash2(wx, wz, 734));
            decorated = true;
          }
          if (!decor) continue;
        }
        if (b === LAND.lily_pad) {
          emitLily(cutout, x, y, z, cx * CHUNK + x, cz * CHUNK + z, lpad ? lpad[i] / LIGHT_MAX : 1, bpad ? Math.round(bpad[i] * 255 / LIGHT_MAX) : 0);
          continue;
        }
        if (!decorated && lpad && !pad[i+PP] && lpad[i+PP] >= 5 && LITTER[b]) {
          emitGround(cutout, pad, i+PP, x, y+1, z, lpad, bpad, cx*CHUNK+x, cz*CHUNK+z, b);
        }
        const soaked=HOME[b]?.wet?HOME[b]:null;
        if (BOX_MODELS[b]) {
          emitBlockModel(cutout, pad, i, x, y, z, BOX_MODELS[b], lpad, bpad);
          if(!soaked)continue;
          b=soaked.wet===2?SPRING_WATER:WATER;
        }
        const isWater = isLiquid(b);
        const isLeaves = LEAF_KIND[b] === 1;
        // У одиночных блоков оставляем обычные грани. В кроне расправляем наружные листья.
        const crown = spray[b] && FACES.some(face => LEAF_KIND[pad[i + face.n]]);
        const out = isWater ? water : OPAQUE[b] ? solid : cutout;
        // Низкий блок: верх на высоте low, у боковых граней — нижняя доля плитки (как будто срезан сверху)
        const low = isLava(b) ? lavaHeight(b, pad[i + PP]) : LOW[b];
        const hTop = soaked?.up?.5:isWater ? liquidHeight(b, pad[i + PP]) : low || 1;

        for (let f = 0; f < 6; f++) {
          const F = FACES[f];
          const nb = pad[i + F.n];
          if(isLava(b)&&isLava(nb)&&(f===2||f===3||lavaHeight(nb,pad[i+F.n+PP])>=low))continue;
          if(soaked&&f===(soaked.up?3:2))continue;
          if((f===2||f===3)&&HOME[nb]?.slab&&HOME[nb].up===Number(f===2))continue;
          if(isWater&&HOME[nb]?.wet&&f!==2&&f!==3)continue;
          const horizontalWater = isWater && (f === 0 || f === 1 || f === 4 || f === 5) && isLiquid(nb);
          const neighborTop = horizontalWater ? liquidHeight(nb, pad[i + F.n + PP]) : 0;
          // Верх низкого блока виден всегда: между ним и блоком сверху есть зазор
          const lowTop = low > 0 && low < 1 && f === 3;
          // Грань не видна, если сосед непрозрачный (или вода рядом с водой)
          // Стекло рядом со стеклом — тоже не видно (иначе стена из стекла рябит рамками)
          if (!lowTop && (OPAQUE[nb] || (isWater && isLiquid(nb)) || (!isLava(b) && nb === b && CULL_SAME[b]))) continue;
          const aoOff = lowTop ? F.aoLow : F.ao;
          const front = lowTop ? 0 : F.n;

          const edge = f === 3 && borders[b] ? groundEdge(pad, i, b) : null;
          const fan = crown && !nb;
          const tile = fan ? spray[b] : edge?.tile ?? TILE_OF[b * 3 + F.tile];
          // Верх дёрна и его продолжение на кромках должны иметь общую ориентацию.
          const variation = fan
            ? hash2(cx * CHUNK + x, cz * CHUNK + z, 572 + y * 6 + f) : 0;
          const turns = edge?.turns ?? Math.floor(variation * 4);
          const u0 = (tile % ATLAS_COLS) * TW;
          const v1 = 1 - Math.floor(tile / ATLAS_COLS) * TH;
          const v0 = v1 - TH;
          const vTop = low && F.tile === 1 ? v0 + low * TH : v1;

          for (let k = 0; k < 4; k++) {
            if (isWater) {
              ao[k] = 3;
            } else {
              const o = aoOff[k];
              ao[k] = cornerAO(OPAQUE[pad[i + o[0]]], OPAQUE[pad[i + o[1]]], OPAQUE[pad[i + o[2]]]);
            }
          }

          out.reserve();
          const base = out.count;
          // Высота воды над основанием грани, в шестнадцатых блока. Потолки не освещаем.
          let waterLine = 0;
          if (out === solid && f !== 2 && waterBlock(nb)) {
            let j = i + F.n, depth = f === 3 ? 1 : 0;
            while (depth < 13 && waterBlock(pad[j + PP])) { j += PP; depth++; }
            waterLine = Math.round((depth + liquidHeight(pad[j])) * 16);
          }
          for (let k = 0; k < 4; k++) {
            const cn = F.corners[k];
            const v = base + k;
            if (out === solid) out.submerged[v] = waterLine ? waterLine + 16 * (1 - cn[1]) : 0;
            out.pos[v * 3] = x + cn[0];
            const sideBottom = Math.max(soaked&&!soaked.up?.5:0,horizontalWater ? neighborTop : 0);
            const surface=isWater&&!soaked?waterSurfaceCorner(pad,x+cn[0],y,z+cn[2]):hTop;
            out.pos[v * 3 + 1] = y + (cn[1] ? surface : sideBottom);
            out.pos[v * 3 + 2] = z + cn[2];
            let u = cn[3], t = cn[4];
            for (let r = 0; r < turns; r++) {
              const prev = u;
              u = 1 - t;
              t = prev;
            }
            const sway = isLeaves ? swayWeight(pad, x + cn[0], y + cn[1], z + cn[2]) : 0;
            if (fan && sway) {
              // Наклон и вылет меняются по координатам, чтобы соседние веера не лежали в одной плоскости.
              const tilt = 0.09 + 0.16 * variation + (u - 0.5) * 0.43 + (t - 0.5) * 0.29;
              for (let a = 0; a < 3; a++) {
                out.pos[v * 3 + a] += F.dir[a] ? F.dir[a] * tilt : (cn[a] - 0.5) * 0.62;
              }
            }
            out.uv[v * 2] = u ? u0 + TW - EU : u0 + EU;
            out.uv[v * 2 + 1] = t ? vTop - EV : v0 + EV;
            const light = F.shade * AO_LIGHT[ao[k]];
            out.col[v * 3] = out.col[v * 3 + 1] = out.col[v * 3 + 2] = light;
            // Свет вершины — среднее по клетке перед гранью и трём соседям угла (непрозрачные не в счёт): плавно
            if (lpad) {
              const o = aoOff[k];
              let sum = lpad[i + front], cnt = 1;
              for (let q = 0; q < 3; q++) {
                const j = i + o[q];
                if (!OPAQUE[pad[j]]) { sum += lpad[j]; cnt++; }
              }
              out.lit[v] = sum / cnt / LIGHT_MAX;
            } else out.lit[v] = 1;
            // Свет блоков — тем же усреднением по углу
            if (bpad) {
              const o = aoOff[k];
              let sum = bpad[i + front], cnt = 1;
              for (let q = 0; q < 3; q++) {
                const j = i + o[q];
                if (!OPAQUE[pad[j]]) { sum += bpad[j]; cnt++; }
              }
              out.blit[v] = Math.round((sum / cnt / LIGHT_MAX) * 255);
            } else out.blit[v] = 0;
            if (out.withAux) {
              if (isWater) {
                waterCorner(pad, x + cn[0], y, z + cn[2]);
                out.aux[v * 2] = wc[0];
                out.aux[v * 2 + 1] = wc[1];
              } else {
                out.aux[v * 2] = sway;
                out.aux[v * 2 + 1] = 0;
              }
            }
          }
          out.count += 4;

          // Диагональ квадрата выбираем так, чтобы затенение не растекалось полосой
          const q = out.quads * 6;
          const idx = out.idx;
          if (splitAlong03(ao[0], ao[1], ao[2], ao[3])) {
            idx[q] = base; idx[q + 1] = base + 1; idx[q + 2] = base + 3;
            idx[q + 3] = base; idx[q + 4] = base + 3; idx[q + 5] = base + 2;
          } else {
            idx[q] = base; idx[q + 1] = base + 1; idx[q + 2] = base + 2;
            idx[q + 3] = base + 2; idx[q + 4] = base + 1; idx[q + 5] = base + 3;
          }
          out.quads++;
        }
      }
    }
  }

  for (const b of [solid, cutout, water]) b.rows.fill(b.quads * 6, Math.floor(top / CHUNK) + 1);
  const detail=cutout.finish();
  if(detail&&cutout.motion.length)detail.motion=cutout.motion;
  return { solid: solid.finish(), cutout: detail, water: water.finish() };
}

const pebbles = [
  [[3,0,5,8,2,9], [10,0,9,13,1,12]],
  [[6,0,7,12,3,12], [3,0,3,6,1,5], [10,0,4,13,1,6]],
  [[7,0,4,11,2,9]],
].map(group => group.map(box => ({ box, tiles: Array(6).fill(TILE.stone), farmUV:true })));

// Где лежат камешки, веточки и мох: на почве и на камне, но не на снегу и не в грязи
const LITTER = SOIL_KIND.slice();
for (const id of [STONE, GRAVEL, MOSSY_STONE]) LITTER[id] = 1;
for (const id of [LAND.snowy_grass, LAND.mud, LAND.rooted_dirt]) LITTER[id] = 0;

// Плоская картинка чуть выше грани, повёрнутая на turns четвертей оборота. below — видна и снизу
function emitFlat(out, x, y, z, tile, scale, turns, light, block, below = false) {
  const u = (tile % ATLAS_COLS) * TW, v = 1 - (Math.floor(tile / ATLAS_COLS) + 1) * TH;
  for (const side of below ? [0, 1] : [0]) {
    out.reserve();
    const base = out.count;
    for (const corner of FACES[3].corners) {
      const j = out.count++;
      let a = corner[3], c = corner[4];
      for (let n = turns; n > 0; n--) [a, c] = [1 - c, a];
      out.pos.set([x + 0.5 + (corner[0] - 0.5) * scale, y, z + 0.5 + (corner[2] - 0.5) * scale], j * 3);
      out.uv.set([u + (a ? TW - EU : EU), v + (c ? TH - EV : EV)], j * 2);
      out.col.fill(1, j * 3, j * 3 + 3);
      out.lit[j] = light;
      out.blit[j] = block;
      out.aux.fill(0, j * 2, j * 2 + 2);
    }
    out.idx.set(side ? [base, base + 2, base + 1, base + 2, base + 3, base + 1] : [base, base + 1, base + 2, base + 2, base + 1, base + 3], 6 * out.quads++);
  }
}

// Кувшинка: лист на самой воде (клетка под ним), на каждой третьей — цветок
function emitLily(out, x, y, z, wx, wz, light, block) {
  const r = hash2(wx, wz, 3319);
  emitFlat(out, x, y - FEATURES.water.surfaceDrop + 0.03, z, TILE.bloom_lily_pad, 0.8 + r * 0.2, Math.floor(r * 40) % 4, light, block, true);
  if (r < 0.34) emitSprite(out, x, y - FEATURES.water.surfaceDrop + 0.03, z, TILE.lily_bloom, false, light, block, 0.72, 0.02);
}

function emitGround(out,pad,i,x,y,z,lpad,bpad,wx,wz,b) {
  const r = hash2(wx,wz,4127);
  if (r >= 0.46) return;
  const soil = SOIL_KIND[b] === 1;
  let woodland = false;
  for (let j = 1; j <= 10 && y+j < HEIGHT; j++) {
    const above = pad[i+j*PP];
    if (LEAF_KIND[above]) { woodland = true; break; }
    if (OPAQUE[above]) break;
  }
  const damp = woodland || lpad[i] <= 11 || b === MOSSY_STONE;
  const variation = hash2(wx,wz,563);
  const light = lpad[i]/LIGHT_MAX, block = bpad ? Math.round(bpad[i]*255/LIGHT_MAX) : 0;
  if (r < (soil ? 0.047 : 0.12)) {
    emitBlockModel(out,pad,i,x,y,z,pebbles[Math.floor(variation*pebbles.length)],lpad,bpad);
    return;
  }
  if (soil && damp && r < (woodland ? 0.15 : 0.095)) return;
  const twig = soil && r < (woodland ? 0.28 : damp ? 0.16 : 0.083);
  if (!twig && (!damp || r >= (woodland ? 0.46 : 0.26))) return;
  // Плоская подстилка с поворотом на четверть оборота, чуть выше грани земли.
  emitFlat(out, x, y+0.009, z, twig ? TILE.twig : TILE.moss, 0.65+hash2(wx,wz,722)*0.34, Math.floor(variation*4), light, block);
}

// Луговая трава растёт тремя пучками с разными основаниями. Цветы сохраняют две диагонали.
function emitSprite(out,x,y,z,tile,pot,light,blockLight,scale=1,sway=pot?.04:.11,rotation=0){
  const size=pot?10/16:1, radius=scale*size*Math.SQRT1_2/2;
  const u=(tile%ATLAS_COLS+(1-size)/2)*TW,v=1-(Math.floor(tile/ATLAS_COLS)+1)*TH;
  const grass = tile === TILE.wild_tuft || tile === TILE.wild_rush;
  for (let n = 0; n < (grass ? 3 : 2); n++) {
    const angle = (rotation + 0.08 + n / 3) * Math.PI * 2;
    const dx = grass ? Math.cos(angle) : 1;
    const dz = grass ? Math.sin(angle) : n ? 1 : -1;
    const height = size * scale * (grass ? [0.78, 1, 0.64][n] : 1);
    for (const side of [-1, 1]) {
      out.reserve();
      const base=out.count;
      for(let k=0;k<4;k++){
        const j=out.count++,right=k&1,up=k>>1,d=(right?1:-1)*radius*side;
        const offset = grass ? scale * (0.105 + up * 0.14) : 0;
        out.pos.set([x + 0.5 + d * dx - offset * dz, y + (pot ? 0.385 : 0) + up * height,
          z + 0.5 + d * dz + offset * dx], j * 3);
        out.uv.set([u+((side>0?right:1-right)?TW*size-EU:EU),v+(up?TH*size-EV:EV)],j*2);
        out.col.fill(1,j*3,j*3+3);
        out.lit[j]=light;out.blit[j]=blockLight;
        out.aux.set([up*sway,0],j*2);
      }
      out.idx.set([base,base+1,base+2,base+2,base+1,base+3],6*out.quads++);
    }
  }
}

function emitBlockModel(out, pad, i, x, y, z, model, lpad, bpad) {
  const plant=farmModel[pad[i]];
  if(plant?.flower||plant?.potted){
    const tile=TILE[plant.potted?'pot_'+plant.potted:'bloom_'+plant.item];
    emitSprite(out,x,y,z,tile,!!plant.potted,lpad?lpad[i]/LIGHT_MAX:1,bpad?Math.round(bpad[i]*255/LIGHT_MAX):0);
    if(plant.flower)return;
    model=model.slice(0,3);
  }
  for (const entry of model) {
    const start=out.count;
    const raw = entry.box, bounds = raw.map((v) => v / 16);
    for (let f = 0; f < FACES.length; f++) {
      const face = FACES[f], axis = face.dir.findIndex((v) => v !== 0), sign = face.dir[axis];
      const plane = sign < 0 ? bounds[axis] : bounds[axis + 3];
      const tangent = [0, 1, 2].filter((a) => a !== axis);
      const ranges = tangent.map((a) => [bounds[a], bounds[a + 3]]);
      const cuts = ranges.map(([lo, hi]) => [lo, hi]);
      for (const other of model) {
        if (other === entry||other.motion!==entry.motion) continue;
        const ob = other.box.map((v) => v / 16);
        if (plane < ob[axis] - 1e-8 || plane > ob[axis + 3] + 1e-8) continue;
        for (let t = 0; t < 2; t++) {
          const a = tangent[t], [lo, hi] = ranges[t];
          for (const edge of [ob[a], ob[a + 3]]) if (edge > lo + 1e-8 && edge < hi - 1e-8) cuts[t].push(edge);
        }
      }
      for (const list of cuts) list.sort((a, b) => a - b);
      const edgeBlock = (sign < 0 ? bounds[axis] === 0 : bounds[axis + 3] === 1);
      const neighbor = pad[i + face.n];
      if(edgeBlock&&!entry.motion&&(OPAQUE[neighbor]||(HOME[neighbor]?.slab&&ranges.every(([lo,hi],j)=>tangent[j]!==1||(HOME[neighbor].up?lo>=.5:hi<=.5))&&(axis!==1||HOME[neighbor].up===(sign>0?0:1)))))continue;
      const tile = entry.tiles[f];
      const u0 = (tile % ATLAS_COLS) * TW;
      const v1 = 1 - Math.floor(tile / ATLAS_COLS) * TH;
      const v0 = v1 - TH;
      for (let a = 0; a < cuts[0].length - 1; a++) {
        for (let b = 0; b < cuts[1].length - 1; b++) {
          const lo0 = cuts[0][a], hi0 = cuts[0][a + 1], lo1 = cuts[1][b], hi1 = cuts[1][b + 1];
          if (hi0 - lo0 < 1e-8 || hi1 - lo1 < 1e-8) continue;
          const mid0 = (lo0 + hi0) / 2, mid1 = (lo1 + hi1) / 2;
          let covered = false;
          for (const other of model) {
            if (other === entry||other.motion!==entry.motion) continue;
            const ob = other.box.map((v) => v / 16);
            if (plane >= ob[axis] - 1e-8 && plane <= ob[axis + 3] + 1e-8
              && mid0 > ob[tangent[0]] + 1e-8 && mid0 < ob[tangent[0] + 3] - 1e-8
              && mid1 > ob[tangent[1]] + 1e-8 && mid1 < ob[tangent[1] + 3] - 1e-8) { covered = true; break; }
          }
          if (covered) continue;
          out.reserve();
          const base = out.count;
          for (let k = 0; k < 4; k++) {
            const cn = face.corners[k], local = [0, 0, 0];
            local[axis] = plane;
            local[tangent[0]] = cn[tangent[0]] ? hi0 : lo0;
            local[tangent[1]] = cn[tangent[1]] ? hi1 : lo1;
            const v = base + k;
            out.pos[v * 3] = x + local[0];
            out.pos[v * 3 + 1] = y + local[1];
            out.pos[v * 3 + 2] = z + local[2];
            if (entry.farmUV || entry.blockUV) {
              // Один тексель на 1/16 блока. При разрезании грани продолжаем рисунок.
              // farmUV: середина бруска — середина плитки. blockUV: место в плитке — как в блоке плюс сдвиг; брусок чуть
              // сжат к своей середине, чтобы на ребро не попала соседняя точка.
              const aU = axis === 0 ? 2 : 0, aV = axis === 1 ? 2 : 1;
              const mU = (bounds[aU] + bounds[aU+3]) * .5, mV = (bounds[aV] + bounds[aV+3]) * .5;
              const du = entry.blockUV ? (local[aU] - mU) * .995 + mU + entry.blockUV[aU] / 16 - .5 : local[aU] - mU;
              const dv = entry.blockUV ? (local[aV] - mV) * .995 + mV + entry.blockUV[aV] / 16 - .5 : local[aV] - mV;
              out.uv[v*2] = u0 + TW * Math.max(.01, Math.min(.99, .5 + (f===1 || f===4 ? -du : du)));
              out.uv[v*2+1] = v0 + TH * Math.max(.01, Math.min(.99, .5 + (f===3 ? -dv : dv)));
            } else {
              out.uv[v * 2] = cn[3] ? u0 + TW - EU : u0 + EU;
              out.uv[v * 2 + 1] = cn[4] ? v1 - EV : v0 + EV;
            }
            out.col[v * 3] = out.col[v * 3 + 1] = out.col[v * 3 + 2] = face.shade;
            out.lit[v] = lpad ? lpad[i] / LIGHT_MAX : 1;
            out.blit[v] = bpad ? Math.round((bpad[i] / LIGHT_MAX) * 255) : 0;
            if (out.withAux) {out.aux[v * 2]=farmModel[pad[i]]?.plant?Math.max(0,local[1])*.13:farmModel[pad[i]]?.top?.04:0;out.aux[v * 2+1]=HOME[pad[i]]?.torch&&entry.motion===2?local[1]-.86:0;}
          }
          out.count += 4;
          const q = out.quads * 6, idx = out.idx;
          if (splitAlong03(face.shade, face.shade, face.shade, face.shade)) {
            idx[q] = base; idx[q + 1] = base + 1; idx[q + 2] = base + 3;
            idx[q + 3] = base; idx[q + 4] = base + 3; idx[q + 5] = base + 2;
          } else {
            idx[q] = base; idx[q + 1] = base + 1; idx[q + 2] = base + 2;
            idx[q + 3] = base + 2; idx[q + 4] = base + 1; idx[q + 5] = base + 3;
          }
          out.quads++;
        }
      }
    }
    if(entry.motion&&start<out.count)out.motion.push([x,y,z,pad[i],entry.motion,start,out.count]);
  }
}

// Покачивание листвы: вес угла (X, Y, Z — угол в координатах чанка) зависит только от самого угла —
// от восьми блоков вокруг него. Поэтому у всех граней, сходящихся в этом углу, вес одинаковый и швы между
// блоками листвы не расходятся; угол, который касается непрозрачного блока (ствол, земля), неподвижен.
export function swayWeight(pad, X, Y, Z) {
  for (let dy = 0; dy <= 1; dy++) {
    for (let dz = 0; dz <= 1; dz++) {
      // Блоки (X - 1 + dx, Y - 1 + dy, Z - 1 + dz) лежат в pad по off(X + dx, Y + dy, Z + dz)
      const row = off(X, Y + dy, Z + dz);
      if (OPAQUE[pad[row]] || OPAQUE[pad[row + 1]]) return 0;
    }
  }
  return 1;
}

// Вода: глубина и берег у угла (X, Z — угол в координатах чанка, y — слой воды). Берутся четыре столбца
// вокруг угла: глубина — средняя толщина воды вниз от слоя y (0…1, до WATER_DEPTH_MAX блоков), берег —
// доля столбцов, где на этом слое непрозрачный блок. Столбцы кэшируются на время сборки чанка.
const colY = new Int16Array(P * P).fill(-1), colD = new Uint8Array(P * P);
const wc = [0, 0];
function columnDepth(pad, px, pz, y) {
  const c = pz * P + px;
  if (colY[c] === y) return colD[c];
  let d = 0;
  for (let yy = y + 1; yy >= 1 && d < WATER_DEPTH_MAX && isLiquid(pad[yy * PP + c]); yy--) d++;
  colY[c] = y;
  colD[c] = d;
  return d;
}
// Shared corner heights join neighboring levels without a vertical step.
export function waterSurfaceCorner(pad,X,y,Z) {
  let sum=0,weight=0;
  for(let dz=0;dz<=1;dz++)for(let dx=0;dx<=1;dx++){
    const i=off(X+dx,y+1,Z+dz),id=pad[i];
    if(!isLiquid(id))continue;
    const h=liquidHeight(id,pad[i+PP]);if(h===1)return 1;
    const w=h>=.8?10:1;sum+=h*w;weight+=w;
  }
  return weight?sum/weight:0;
}
export function waterCorner(pad, X, y, Z) {
  let depth = 0, shore = 0;
  for (let dz = 0; dz <= 1; dz++) {
    for (let dx = 0; dx <= 1; dx++) {
      depth += columnDepth(pad, X + dx, Z + dz, y);
      shore += OPAQUE[pad[off(X + dx, y + 1, Z + dz)]];
    }
  }
  wc[0] = depth / (4 * WATER_DEPTH_MAX);
  wc[1] = shore / 4;
  return wc;
}

// Буферы результата — для передачи между потоками без копирования
export function arraysTransfer(out) {
  const list = [out.links.buffer];
  for (const g of [out.solid, out.cutout, out.water]) {
    if (g) list.push(g.position.buffer, g.uv.buffer, g.color.buffer, g.index.buffer, g.light.buffer, g.blight.buffer);
    if (g?.aux) list.push(g.aux.buffer);
    if (g?.submerged) list.push(g.submerged.buffer);
  }
  if (out.light) list.push(out.light.buffer);
  if (out.blockLight) list.push(out.blockLight.buffer);
  return list;
}
