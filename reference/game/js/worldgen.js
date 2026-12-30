// Генерация мира по seed (шум Перлина): рельеф, биомы, пещеры, гравий, вода, деревья и кактусы,
// угольные жилы в горах, родники и заброшенные шахты.
// Один и тот же код работает в игре (и в воркерах) и на сервере: чанк зависит только от seed и координат.

import { CHUNK, HEIGHT, DEPTH, SEA_LEVEL as SEA, WORLD_LIMIT, FEATURES } from './config.js';
import { IDs } from './farm-data.js';
import { mulberry32, hash2, createPerlin2D, createNoise3D } from './noise.js';
import {Caves} from "./caves.js";
import * as B from './blocks.js';
import { BIOME, BIOMES, BIOME_NAMES } from './biomes.js';
import { MARGIN, growTree, woodOf } from './trees.js';
import { LandGen, CACTUS } from './land-gen.js';

export { BIOME, BIOME_NAMES, growTree };

const TREE = 1;

const clamp = (v, a, b) => (v < a ? a : v > b ? b : v);
const smoothstep = (a, b, v) => {
  const t = clamp((v - a) / (b - a), 0, 1);
  return t * t * (3 - 2 * t);
};
const crownStyle = (x, z, seed) => Math.floor(hash2(x, z, seed ^ 0x71a4d) * 3);
const crownRadius = (style, layer) => {
  if (style === 1 && layer === -1) return 1; // более стройная верхушка
  if (style === 2 && layer === 0) return 2;  // широкая округлая крона
  return layer >= 0 ? 1 : 2;
};
const crownCornerChance = (style) => style === 1 ? 0.7 : style === 2 ? 0.35 : 0.5;

// Индекс блока в массиве чанка: слои по Y, внутри — Z, затем X
export const blockIndex = (x, y, z) => (y << 8) | (z << 4) | x;

// --- Сооружения: родники и шахты ---
// Мир поделён на клетки (у каждого вида своя сетка, размер кратен 16 — чанк целиком в одной клетке).
// По хэшу seed и координат клетки решается, есть ли в ней сооружение и где. План сооружения — список
// блоков с режимом записи — считается только из column() (чистая функция) и хэшей и целиком лежит внутри
// своей клетки вместе с кронами деревьев. Поэтому чанк накладывает свою часть плана без соседей.

const SPRING = 0, MINE = 1;
const KIND_NAMES = ['spring', 'mine'];
const KIND_OF = { spring: SPRING, mine: MINE, родник: SPRING, шахта: MINE };

// Режимы записи блока плана: что он может заменить в чанке
export const PLAN_MODE = {
  ALWAYS: 0,   // что угодно
  INTO_AIR: 1, // только воздух (листва)
  TRUNK: 2,    // воздух или листву (ствол дерева)
  FILL: 3,     // воздух, воду, песок и гравий — заделать дыру: пол, дно и края водоёма
  FIRM: 4,     // только песок и гравий (потолок шахты: сыпучее не должно падать на голову)
  IN_STONE: 5, // только камень (уголь и мох в стенах)
};
const { ALWAYS, INTO_AIR, TRUNK, FILL, FIRM, IN_STONE } = PLAN_MODE;
const REPLACE = new Uint8Array(8 << 9); // (режим << 9) | что стоит → 1: заменить
for (let id = 0; id < 512; id++) {
  // Породы пещер с номерами от 256 всегда считались здесь камнем: иначе изменились бы старые миры
  const b = id > 255 && id < B.LAND.rooted_dirt ? B.STONE : id, loose = B.FALLS.has(b);
  REPLACE[(ALWAYS << 9) | id] = 1;
  REPLACE[(INTO_AIR << 9) | id] = b === B.AIR ? 1 : 0;
  REPLACE[(TRUNK << 9) | id] = b === B.AIR || B.LEAF_KIND[b] ? 1 : 0;
  REPLACE[(FILL << 9) | id] = b === B.AIR || B.isLiquid(b) || loose ? 1 : 0;
  REPLACE[(FIRM << 9) | id] = loose ? 1 : 0;
  REPLACE[(IN_STONE << 9) | id] = b === B.STONE ? 1 : 0;
}

// Соли хэшей: у каждого решения своя последовательность
const SALT_SPRING = 0x5b1a3, SALT_MINE = 0x3e77d, SALT_COAL = 0x1c0a1, SALT_MOSS = 0x6d055;
const PLAN_CACHE = 512; // планов клеток в кэше (у каждого генератора — в каждом воркере — свой)

// Направления туннеля шахты: +X, +Z, −X, −Z
const DIR_X = [1, 0, -1, 0], DIR_Z = [0, 1, 0, -1];

export const chunkKey = (cx, cz) => (cx + 2048) * 4096 + (cz + 2048);
const randInt = (rnd, [a, b]) => a + Math.floor(rnd() * (b - a + 1));
const boxDist = (b, x, z) => Math.hypot(Math.max(b.x0 - x, 0, x - b.x1), Math.max(b.z0 - z, 0, z - b.z1));
const touches = (a, b, pad) => a.x0 - pad <= b.x1 && a.x1 + pad >= b.x0 && a.y0 - pad <= b.y1 && a.y1 + pad >= b.y0 &&
  a.z0 - pad <= b.z1 && a.z1 + pad >= b.z0;
const inZones = (zones, x, z) => {
  for (const r of zones) if (x >= r[0] && x <= r[2] && z >= r[1] && z <= r[3]) return true;
  return false;
};
const union = (boxes) => {
  const u = { ...boxes[0] };
  for (const b of boxes) {
    if (b.x0 < u.x0) u.x0 = b.x0;
    if (b.y0 < u.y0) u.y0 = b.y0;
    if (b.z0 < u.z0) u.z0 = b.z0;
    if (b.x1 > u.x1) u.x1 = b.x1;
    if (b.y1 > u.y1) u.y1 = b.y1;
    if (b.z1 > u.z1) u.z1 = b.z1;
  }
  return u;
};

// Блоки сооружения по порядку (позже записанный побеждает): x, y, z, (режим << 9) | id
class PlanBlocks {
  constructor() {
    this.v = [];
  }

  put(x, y, z, id, mode = ALWAYS) {
    if (y >= 1 && y < HEIGHT) this.v.push(x, y, z, (mode << 9) | id); // коренную породу (y = 0) не трогаем
  }

  // Разложить по чанкам: ключ чанка → { list: Uint32Array (индекс << 12 | режим << 9 | id), top }
  byChunk() {
    const groups = new Map();
    const v = this.v;
    for (let n = 0; n < v.length; n += 4) {
      const x = v[n], y = v[n + 1], z = v[n + 2], m = v[n + 3];
      const key = chunkKey(x >> 4, z >> 4);
      let g = groups.get(key);
      if (!g) groups.set(key, (g = { vals: [], top: 0 }));
      g.vals.push((blockIndex(x & 15, y, z & 15) << 12) | m);
      if ((m & 511) !== B.AIR && y > g.top) g.top = y;
    }
    const out = new Map();
    for (const [key, g] of groups) out.set(key, { list: Uint32Array.from(g.vals), top: g.top });
    return out;
  }
}

// Компактное дерево для площадки родника с ограниченным размером.
function planTree(out, x, base, z, seed, [log, leaf] = [B.LOG, B.LEAVES]) {
  const top = base + 3 + Math.floor(hash2(x, z, seed ^ 0x2c1b) * 3);
  const style = crownStyle(x, z, seed);
  for (let y = base; y <= top; y++) out.put(x, y, z, log, TRUNK);
  for (let y = top - 2; y <= top + 1; y++) {
    const layer = y - top;
    const rad = crownRadius(style, layer);
    for (let dz = -rad; dz <= rad; dz++) {
      for (let dx = -rad; dx <= rad; dx++) {
        const corner = Math.abs(dx) === rad && Math.abs(dz) === rad;
        if (corner && (rad === 1 ? y === top + 1 : hash2(x + dx * 7 + y, z + dz * 13, seed) < crownCornerChance(style))) continue;
        out.put(x + dx, y, z + dz, leaf, INTO_AIR);
      }
    }
  }
}

// Блоки плана: [[x, y, z, id, режим], …] — по чанкам, внутри чанка по порядку записи (для проверок)
export function planBlocks(plan) {
  const out = [];
  for (const [key, part] of plan.chunks) {
    const cx = Math.floor(key / 4096) - 2048, cz = (key % 4096) - 2048;
    for (const v of part.list) {
      const i = v >>> 12;
      out.push([cx * CHUNK + (i & 15), i >> 8, cz * CHUNK + ((i >> 4) & 15), v & 511, (v >> 9) & 7]);
    }
  }
  return out;
}

export class Generator {
  #plans = new Map(); // ключ клетки и вида → план сооружения или null (LRU)
  #spawn = null;      // точка появления: рядом с ней сооружений нет (считается один раз, лениво)

  // land: 2 — земля новых миров (биомы, грядки у воды), 1 — прежняя
  constructor(seed,flora=false,version=1,trees=false,land=1) { this.trees=trees; this.land=land; this.version=version; this.offset = version >= 3 ? DEPTH : 0; this.sea = SEA + this.offset; this.flora=flora;
    this.seed = seed | 0;
    const rand = mulberry32(this.seed);
    this.nCont = createPerlin2D(rand);   // суша и океаны
    this.nHill = createPerlin2D(rand);   // холмики
    this.nMount = createPerlin2D(rand);  // где холмы высокие
    this.nRidge = createPerlin2D(rand);  // форма гребней
    this.nTemp = createPerlin2D(rand);
    this.nMoist = createPerlin2D(rand);
    this.nCaveA = createNoise3D(rand);
    this.nCaveB = createNoise3D(rand);
    this.nGravel = createNoise3D(rand);
    // Новые шумы — только здесь, в конце: порядок rand() прежний, старые миры не меняются
    this.nCoal = createNoise3D(rand);    // угольные жилы в горах
    this.ground = land === 2 ? new LandGen(this, rand) : null;
    this.caves=version>=2?new Caves(this):null;
    for (const k of KIND_NAMES) {
      if (FEATURES[k].cell % CHUNK) throw new Error(`FEATURES.${k}.cell должен быть кратен ${CHUNK}`);
    }
  }

  // Фрактальный шум: сумма октав, примерно [-1, 1]
  fbm(noise, x, z, octaves) {
    let sum = 0, amp = 1, freq = 1, norm = 0;
    for (let i = 0; i < octaves; i++) {
      sum += noise(x * freq, z * freq) * amp;
      norm += amp;
      amp *= 0.5;
      freq *= 2;
    }
    return sum / norm;
  }

  // Столбец (x, z): высота поверхности, биом и из чего сложен верх
  column(x, z) {
    if (this.ground) return this.ground.column(x, z);
    const cont = this.fbm(this.nCont, x / 260 + 0.5, z / 260 + 0.5, 4) + 0.15;
    const land = clamp(cont * 5, 0, 1); // 0 — океан, 1 — глубь суши

    let h = SEA + cont * 24;
    h += this.fbm(this.nHill, x / 70, z / 70, 3) * 8 * land;
    const hills = smoothstep(0.08, 0.3, this.fbm(this.nMount, x / 200, z / 200, 2)) * land;
    if (hills > 0) {
      const ridge = 1 - Math.min(1, Math.abs(this.fbm(this.nRidge, x / 90, z / 90, 3)) * 2.5);
      h += hills * (5 + ridge * ridge * 20);
    }
    h = clamp(Math.floor(h), 3, HEIGHT - DEPTH - 10);

    const temp = this.fbm(this.nTemp, x / 300, z / 300, 2);
    const moist = this.fbm(this.nMoist, x / 280, z / 280, 2);

    let biome, top, filler, depth = 3;
    if (h < SEA) {
      biome = BIOME.OCEAN;
      top = filler = h < SEA - 5 ? B.GRAVEL : B.SAND;
    } else if (h <= SEA + 1 && cont < 0.1) {
      biome = BIOME.BEACH;
      top = filler = B.SAND;
    } else if (hills > 0.5 && h > SEA + 12) {
      biome = BIOME.HILLS;
      top = h > SEA + 20 ? B.STONE : B.GRASS;
      filler = h > SEA + 20 ? B.STONE : B.DIRT;
    } else if (temp > 0.12 && moist < 0.05) {
      biome = BIOME.DESERT;
      top = filler = B.SAND;
      depth = 4;
    } else if (moist > 0.06) {
      biome = BIOME.FOREST;
      top = B.GRASS;
      filler = B.DIRT;
    } else {
      biome = BIOME.PLAINS;
      top = B.GRASS;
      filler = B.DIRT;
    }
    return { h: h + this.offset, biome, top, filler, depth, cont }; // cont < 0 — дно океана (вода там морская)
  }

  // Что растёт в столбце: дерево (в новых мирах — порода), кактус или ничего
  plantAt(x, z, col) {
    if (this.ground) return this.ground.plantAt(x, z, col);
    if (col.h < this.sea) return 0;
    const r = hash2(x, z, this.seed);
    switch (col.biome) {
      case BIOME.FOREST: return r < 0.045 ? TREE : 0;
      case BIOME.PLAINS: return r < 0.005 ? TREE : 0;
      case BIOME.HILLS: return col.top === B.GRASS && r < 0.012 ? TREE : 0;
      case BIOME.DESERT: return r < 0.01 ? CACTUS : 0;
      default: return 0;
    }
  }

  // Полный чанк: Uint16Array блоков и наибольшая занятая высота
  generateChunk(cx, cz) {
    const data = new Uint16Array(CHUNK*CHUNK*HEIGHT);
    const x0 = cx * CHUNK, z0 = cz * CHUNK;
    const W = CHUNK + MARGIN * 2;

    const cols = new Array(W * W);
    for (let dz = 0; dz < W; dz++) {
      for (let dx = 0; dx < W; dx++) cols[dz * W + dx] = this.column(x0 + dx - MARGIN, z0 + dz - MARGIN);
    }

    const coal = FEATURES.coal;
    const coalXZ = 1 / coal.scale, coalY = 1 / (coal.scale * coal.flat), coalMin = coal.threshold;
    let maxY = this.sea;
    for (let z = 0; z < CHUNK; z++) {
      for (let x = 0; x < CHUNK; x++) {
        const col = cols[(z + MARGIN) * W + x + MARGIN];
        const { h } = col;
        const wx = x0 + x, wz = z0 + z;
        const base = (z << 4) | x;
        const ore = col.biome === BIOME.HILLS || (h > this.sea + 12 && !col.layers); // горный столбец: в его камне бывает уголь

        data[base] = B.BEDROCK; // самый нижний слой не ломается
        for (let y = 1; y <= h; y++) {
          let b = y === h ? col.top : y > h - col.depth ? (col.layers ? this.ground.layer(wx, y, wz) : col.filler) : B.STONE;
          if (b === B.STONE) {
            // Залежи гравия в камне, в горах — ещё и угольные жилы (плоские линзы: по высоте шум сжат)
            if (this.nGravel(wx / 10, y / 6, wz / 10) > 0.5) b = B.GRAVEL;
            else if (ore && this.nCoal(wx * coalXZ, y * coalY, wz * coalXZ) > coalMin) b = B.COAL_ORE;
          }
          data[(y << 8) | base] = b;
        }

        // Пещеры: «червоточины» там, где два 3D-шума близки к нулю (до поверхности не доходят)
        if(this.caves)this.caves.carve(data,base,wx,wz,h);
        const caveTop = this.caves?0:h < SEA + 2 ? h - 6 : h - 4;
        for (let y = 2; y <= caveTop; y++) {
          const a = this.nCaveA(wx / 24, y / 14, wz / 24);
          const b = this.nCaveB(wx / 24, y / 14, wz / 24);
          if (a * a + b * b < 0.008) data[(y << 8) | base] = B.AIR;
        }

        for (let y = h + 1; y <= this.sea; y++) data[(y << 8) | base] = B.WATER;
        if (col.ice) data[(this.sea << 8) | base] = B.LAND.ice;
        if (h > maxY) maxY = h;
      }
    }

    // Сооружения своих клеток: каждое целиком в своей клетке, чанк накладывает только свою часть плана
    this.caves?.ores(data,x0,z0);
    const key = chunkKey(cx, cz);
    const mine = this.#plan(MINE, Math.floor(x0 / FEATURES.mine.cell), Math.floor(z0 / FEATURES.mine.cell));
    const spring = this.#plan(SPRING, Math.floor(x0 / FEATURES.spring.cell), Math.floor(z0 / FEATURES.spring.cell));
    if (mine) maxY = this.#apply(data, mine, key, maxY);
    if (spring) maxY = this.#apply(data, spring, key, maxY);
    if (this.caves) this.#sealCaveWater(data, x0, z0, cols, W, maxY);

    // Деревья и кактусы: свои и соседние (кроны обрезаются по краю чанка). На площадке родника и у входа
    // в шахту обычные деревья не растут (их кроны — внутри коробки сооружения, а она — внутри клетки)
    for (let dz = 0; dz < W; dz++) {
      for (let dx = 0; dx < W; dx++) {
        const col = cols[dz * W + dx];
        const wx = x0 + dx - MARGIN, wz = z0 + dz - MARGIN;
        const type = this.plantAt(wx, wz, col);
        if (!type || this.caves?.opening(wx,wz)) continue;
        if ((spring && inZones(spring.zones, wx, wz)) || (mine && inZones(mine.zones, wx, wz))) continue;
        const top = type !== CACTUS
          ? this.#tree(data, dx - MARGIN, col.h + 1, dz - MARGIN, wx, wz, this.ground ? type : col.biome, mine)
          : this.#cactus(data, dx - MARGIN, col.h + 1, dz - MARGIN, wx, wz);
        if (top > maxY) maxY = top;
      }
    }
    if (this.ground) maxY = Math.max(maxY, this.ground.plant(data, x0, z0, (x, z) => cols[(z + MARGIN) * W + x + MARGIN]));
    else if(this.flora)for(let z=0;z<16;z++)for(let x=0;x<16;x++){
      const {h,biome}=cols[(z+MARGIN)*W+x+MARGIN];
      const i=blockIndex(x,h,z),xx=x0+x,zz=z0+z;
      if(h>=HEIGHT-2||data[i]!==B.GRASS||data[i+256]||data[i+512])continue;
      const r=hash2(xx,zz,this.seed^8301), group=hash2(xx>>2,zz>>2,this.seed^552);
      let name;
      if(group<.027&&r<.3) name=['crop_tomato','crop_carrot','crop_potato'][Math.floor(group/.009)];
      else if(r<.085)name='tall_grass';
      else if(r<.11)name=biome===BIOME.FOREST?(r<.103?'fern':'bush'):['daisy','poppy','cornflower','sunflower'][Math.floor((r-.085)*160)];
      if(name){data[i+256]=IDs[name].at(-1);maxY=Math.max(maxY,h+1)}
    }
    return { data, maxY: Math.min(maxY, HEIGHT - 1) };
  }

  // На границе пересчитываем только нужный столбец, без загрузки соседнего чанка.
  // Руды меняют лишь породу, поэтому для поиска пустот достаточно каменной основы.
  #borderColumn(scratch, x, z, h) {
    const base = blockIndex(x & 15, 0, z & 15);
    for (let y = 0; y < HEIGHT; y++) {
      scratch[base + y * 256] = y <= h ? B.STONE : y <= this.sea ? B.WATER : B.AIR;
    }
    this.caves.carve(scratch, base, x, z, h);
    const key = chunkKey(x >> 4, z >> 4);
    for (const kind of ['mine', 'spring']) {
      const plan = this.planAt(kind, x, z);
      if (plan) this.#apply(scratch, plan, key, 0);
    }
    return base;
  }

  #sealCaveWater(data, x0, z0, cols, width, top) {
    let scratch;
    for (let z = 0; z < CHUNK; z++) for (let x = 0; x < CHUNK; x++) {
      const base = blockIndex(x, 0, z);
      const col = (z + MARGIN) * width + x + MARGIN;
      const limit = Math.min(top, Math.max(this.sea, cols[col].h));
      let edgeX, edgeZ;
      const dx = x === 0 ? -1 : x === CHUNK - 1 ? 1 : 0;
      const dz = z === 0 ? -1 : z === CHUNK - 1 ? 1 : 0;
      for (let y = 1; y <= limit; y++) {
        const i = base + y * 256;
        if (!B.isWaterSource(data[i])) continue;
        // Сверху остаётся свободная поверхность. Заменяем только источник,
        // поэтому результат не зависит от порядка обхода и не сужает сухие ходы.
        let leak = data[i - 256] === B.AIR ||
          (x > 0 && data[i - 1] === B.AIR) || (x < 15 && data[i + 1] === B.AIR) ||
          (z > 0 && data[i - 16] === B.AIR) || (z < 15 && data[i + 16] === B.AIR);
        if (!leak && dx && (y <= cols[col + dx].h || y > this.sea)) {
          scratch ??= new Uint16Array(data.length);
          edgeX ??= this.#borderColumn(scratch, x0 + x + dx, z0 + z, cols[col + dx].h);
          leak = scratch[edgeX + y * 256] === B.AIR;
        }
        if (!leak && dz && (y <= cols[col + dz * width].h || y > this.sea)) {
          scratch ??= new Uint16Array(data.length);
          edgeZ ??= this.#borderColumn(scratch, x0 + x, z0 + z + dz, cols[col + dz * width].h);
          leak = scratch[edgeZ + y * 256] === B.AIR;
        }
        if (leak) data[i] = y < this.offset ? B.C.slate : B.STONE;
      }
    }
  }

  #put(data, x, y, z, id, overLeaves = false) {
    if (x < 0 || z < 0 || x >= CHUNK || z >= CHUNK || y < 1 || y >= HEIGHT) return;
    const i = blockIndex(x, y, z);
    if (data[i] === B.AIR || (overLeaves && B.LEAF_KIND[data[i]])) data[i] = id;
  }

  #cactus(data, x, base, z, wx, wz) {
    const h = 1 + Math.floor(hash2(wx, wz, this.seed ^ 0x51) * 3); // 1–3 блока
    for (let y = base; y < base + h; y++) this.#put(data, x, y, z, B.CACTUS);
    return base + h;
  }

  // kind — биом, а в новых мирах порода дерева
  #tree(data, x, base, z, wx, wz, kind, mine) {
    if (this.trees || this.ground) {
      const put = (dx, dy, dz, block) => {
        if (mine && base + dy <= mine.y + 3 && base + dy > mine.y &&
            mine.clearance.has(chunkKey(wx + dx, wz + dz))) return;
        this.#put(data, x + dx, base + dy, z + dz, block, B.LOG_KIND[block] === 1);
      };
      const height = this.ground ? this.ground.tree(wx, wz, kind, put) : growTree(wx, wz, this.seed, kind, put);
      return Math.min(HEIGHT - 1, base + height);
    }
    const top = base + 3 + Math.floor(hash2(wx, wz, this.seed ^ 0x2c1b) * 3); // верх ствола
    const style = crownStyle(wx, wz, this.seed);
    for (let y = base; y <= top; y++) this.#put(data, x, y, z, B.LOG, true);
    for (let y = top - 2; y <= top + 1; y++) {
      const layer = y - top;
      const rad = crownRadius(style, layer);
      for (let dz = -rad; dz <= rad; dz++) {
        for (let dx = -rad; dx <= rad; dx++) {
          const corner = Math.abs(dx) === rad && Math.abs(dz) === rad;
          if (corner && (rad === 1 ? y === top + 1 : hash2(wx + dx * 7 + y, wz + dz * 13, this.seed) < crownCornerChance(style))) continue;
          this.#put(data, x + dx, y, z + dz, B.LEAVES);
        }
      }
    }
    return top + 1;
  }

  // Точка появления: ближайшая к (0, 0) суша без деревьев рядом
  findSpawn() {
    for (let r = 0; r < 2000; r += 6) {
      const steps = Math.max(1, Math.floor(r / 2));
      for (let k = 0; k < steps; k++) {
        const a = (k / steps) * Math.PI * 2;
        const x = Math.round(Math.cos(a) * r), z = Math.round(Math.sin(a) * r);
        const col = this.column(x, z);
        if (col.h <= this.sea || col.biome === BIOME.OCEAN || col.biome === BIOME.HILLS) continue;
        if (this.ground && r < 1500 && !this.ground.friendly(x, z, col)) continue;
        let clear = true;
        for (let dz = -2; dz <= 2 && clear; dz++) {
          for (let dx = -2; dx <= 2 && clear; dx++) if (this.plantAt(x + dx, z + dz, this.column(x + dx, z + dz))) clear = false;
        }
        if (clear && !this.caves?.opening(x,z)) return { x: x + 0.5, y: col.h + 1, z: z + 0.5 };
      }
    }
    return { x: 0.5, y: HEIGHT - 8, z: 0.5 };
  }

  // --- Сооружения: поиск (для команды /locate и проверок) ---

  // Ближайшее к (x, z) сооружение вида kind ('spring' — родник, 'mine' — шахта) не дальше maxDist блоков:
  // { x, y, z } или null. Родник — середина водоёма на уровне воды, шахта — клетка пола у входа (стоять
  // на y + 1). Только по планам, чанки не генерируются.
  locate(kind, x, z, maxDist = 2000) {
    const k = KIND_OF[kind];
    if (k === undefined || !Number.isFinite(x) || !Number.isFinite(z)) return null;
    const S = FEATURES[KIND_NAMES[k]].cell;
    const ci0 = Math.floor(x / S), cj0 = Math.floor(z / S);
    let best = null, bestD = Infinity;
    for (let r = 0; (r - 1) * S <= Math.min(bestD, maxDist); r++) {
      // кольцо клеток на расстоянии r от клетки точки: ближе (r − 1) · S блоков в нём ничего нет
      for (let cj = cj0 - r; cj <= cj0 + r; cj++) {
        for (let ci = ci0 - r; ci <= ci0 + r; ci++) {
          if (Math.max(Math.abs(ci - ci0), Math.abs(cj - cj0)) !== r) continue;
          const p = this.#plan(k, ci, cj);
          if (!p) continue;
          const d = Math.hypot(p.x - x, p.z - z);
          if (d <= maxDist && d < bestD) {
            bestD = d;
            best = p;
          }
        }
      }
    }
    return best && { x: best.x, y: best.y, z: best.z };
  }

  // Ближайшее место биома: { x, y, z } или null. Столбцы — кольцами через step блоков
  locateBiome(biome, x, z, maxDist = 2400, step = 32) {
    for (let r = 0; r <= maxDist; r += step) {
      const n = Math.max(1, Math.round((2 * Math.PI * r) / step));
      for (let k = 0; k < n; k++) {
        const a = (k / n) * Math.PI * 2, X = Math.round(x + Math.cos(a) * r), Z = Math.round(z + Math.sin(a) * r);
        if (Math.max(Math.abs(X), Math.abs(Z)) > WORLD_LIMIT) continue;
        const col = this.column(X, Z);
        if (col.biome === biome) return { x: X, y: Math.max(col.h, this.sea), z: Z };
      }
    }
    return null;
  }

  // Сооружения, чья коробка задевает прямоугольник [x0, x1] × [z0, z1]:
  // [{ kind, x, y, z, box: { x0, y0, z0, x1, y1, z1 }, … }] (точка — как у locate). Только по планам.
  featuresIn(x0, z0, x1, z1) {
    if (x0 > x1) [x0, x1] = [x1, x0];
    if (z0 > z1) [z0, z1] = [z1, z0];
    const out = [];
    for (const k of [SPRING, MINE]) {
      const S = FEATURES[KIND_NAMES[k]].cell;
      for (let cj = Math.floor(z0 / S); cj <= Math.floor(z1 / S); cj++) {
        for (let ci = Math.floor(x0 / S); ci <= Math.floor(x1 / S); ci++) {
          const p = this.#plan(k, ci, cj);
          if (!p || p.box.x0 > x1 || p.box.x1 < x0 || p.box.z0 > z1 || p.box.z1 < z0) continue;
          out.push({ kind: p.kind, x: p.x, y: p.y, z: p.z, box: { ...p.box }, ...p.summary });
        }
      }
    }
    return out;
  }

  // План сооружения вида kind в клетке, где лежит (x, z), или null — для проверок и отладки
  planAt(kind, x, z) {
    const k = KIND_OF[kind];
    if (k === undefined) return null;
    const S = FEATURES[KIND_NAMES[k]].cell;
    return this.#plan(k, Math.floor(x / S), Math.floor(z / S));
  }

  // --- Сооружения: планы ---

  // План клетки (ci, cj) вида kind или null — из кэша (LRU) или посчитать
  #plan(kind, ci, cj) {
    const key = ((ci + 32768) * 65536 + (cj + 32768)) * 2 + kind;
    const cache = this.#plans;
    let p = cache.get(key);
    if (p !== undefined) {
      cache.delete(key); // освежаем порядок
      cache.set(key, p);
      return p;
    }
    p = kind === SPRING ? this.#springPlan(ci, cj) : this.#minePlan(ci, cj);
    cache.set(key, p);
    if (cache.size > PLAN_CACHE) cache.delete(cache.keys().next().value);
    return p;
  }

  // Наложить на чанк его часть плана: O(блоков плана в этом чанке)
  #apply(data, plan, key, maxY) {
    const part = plan.chunks.get(key);
    if (!part) return maxY;
    const list = part.list;
    for (let n = 0; n < list.length; n++) {
      const v = list[n], i = v >>> 12;
      if (REPLACE[(v & 0xe00) | data[i]]) data[i] = v & 511;
    }
    return part.top > maxY ? part.top : maxY;
  }

  // Случайные числа клетки: одни и те же при каждом расчёте плана
  #cellRandom(ci, cj, salt) {
    return mulberry32((hash2(ci, cj, this.seed ^ salt) * 4294967296) >>> 0);
  }

  // Столбцы для расчёта одного плана (column() — чистая функция; кэш только на время расчёта)
  #columns() {
    const cache = new Map();
    return (x, z) => {
      const k = (x + 32768) * 65536 + (z + 32768);
      let c = cache.get(k);
      if (c === undefined) cache.set(k, (c = this.column(x, z)));
      return c;
    };
  }

  #spawnPoint() {
    return (this.#spawn ??= this.findSpawn()); // findSpawn не знает о сооружениях — без рекурсии
  }

  // Задевает ли коробка какую-нибудь шахту (родники обходят шахты; шахты от родников не зависят)
  #hitsMine(box) {
    const S = FEATURES.mine.cell;
    for (let cj = Math.floor((box.z0 - 2) / S); cj <= Math.floor((box.z1 + 2) / S); cj++) {
      for (let ci = Math.floor((box.x0 - 2) / S); ci <= Math.floor((box.x1 + 2) / S); ci++) {
        const m = this.#plan(MINE, ci, cj);
        if (m && m.parts.some((p) => touches(p, box, 2))) return true;
      }
    }
    return false;
  }

  // Родник: ровная площадка на холме или лесном склоне, водоём родниковой воды в каменном с мхом крае,
  // кольцо травы и несколько деревьев. Площадка: водоём, край (1 блок) и трава (2 блока); вода — на
  // уровне самого низкого столбца площадки, всё выше срезано.
  #springPlan(ci, cj) {
    const F = FEATURES.spring, S = F.cell, ox = ci * S, oz = cj * S;
    const rnd = this.#cellRandom(ci, cj, SALT_SPRING);
    if (rnd() >= F.chance) return null;
    const col = this.#columns();
    const sp = this.#spawnPoint();
    const E = 5; // от водоёма до края коробки: край 1 + трава 2 + кроны деревьев 2
    for (let t = 0; t < F.tries; t++) {
      const a = randInt(rnd, F.size), b = randInt(rnd, F.size), depth = randInt(rnd, F.depth);
      const nTrees = randInt(rnd, F.trees);
      const px = ox + E + Math.floor(rnd() * (S - 2 * E - a + 1));
      const pz = oz + E + Math.floor(rnd() * (S - 2 * E - b + 1));
      const mx = px + (a >> 1), mz = pz + (b >> 1);
      const c = col(mx, mz);
      if (this.ground ? !this.ground.springy(c)
        : c.top !== B.GRASS || !(c.biome === BIOME.HILLS || (c.biome === BIOME.FOREST && c.h >= this.sea + 4))) continue;
      if (Math.hypot(mx - sp.x, mz - sp.z) < FEATURES.spawnClear) continue;

      // Площадка ровная и вся под травой (не песок, не камень вершин, не у самой воды)
      const qx = px - 3, qz = pz - 3, qw = a + 6, qd = b + 6;
      const hs = new Uint8Array(qw * qd);
      let lo = 255, hi = 0, ok = true;
      for (let i = 0; i < qw * qd && ok; i++) {
        const cc = col(qx + (i % qw), qz + Math.floor(i / qw));
        if (!(this.ground ? B.SOIL_KIND[cc.top] : cc.top === B.GRASS) || cc.h < this.sea + 2) ok = false;
        hs[i] = cc.h;
        if (cc.h < lo) lo = cc.h;
        if (cc.h > hi) hi = cc.h;
        if (hi - lo > F.maxSlope) ok = false;
      }
      if (!ok) continue;
      if (this.caves) {
        for (let i = 0; i < qw * qd && ok; i++) {
          if (this.caves.opening(qx + (i % qw), qz + Math.floor(i / qw))) ok = false;
        }
        if (!ok) continue;
      }
      const W = lo; // уровень воды (верхний блок воды)
      // Коробка: площадка и кроны (±2); снизу — дно, сверху — кроны деревьев (и подавленных обычных)
      const box = { x0: qx - 2, y0: W - depth, z0: qz - 2, x1: qx + qw + 1, y1: hi + 7, z1: qz + qd + 1 };
      if (boxDist(box, sp.x, sp.z) < FEATURES.spawnClear || this.#hitsMine(box)) continue;

      const out = new PlanBlocks();
      const corners = a >= 4 && b >= 4; // у большого водоёма углы — край: он круглее
      const ring = (x, z) => Math.max(px - x, x - (px + a - 1), pz - z, z - (pz + b - 1), 0);
      const isCorner = (x, z) => corners && (x === px || x === px + a - 1) && (z === pz || z === pz + b - 1);
      // 1) срезать землю над уровнем воды
      for (let i = 0; i < qw * qd; i++) {
        const x = qx + (i % qw), z = qz + Math.floor(i / qw);
        for (let y = W + 1; y <= hs[i]; y++) out.put(x, y, z, B.AIR);
      }
      // 2) вода, край из камня и мшистого камня, трава; дно и края — водонепроницаемые
      for (let i = 0; i < qw * qd; i++) {
        const x = qx + (i % qw), z = qz + Math.floor(i / qw);
        const d = ring(x, z);
        if (d === 0 && !isCorner(x, z)) {
          // полная глубина — только внутри, у края водоёма 1 блок (выбраться без прыжка)
          const inner = x > px && x < px + a - 1 && z > pz && z < pz + b - 1;
          const dd = inner ? depth : 1;
          for (let y = W - dd + 1; y <= W; y++) out.put(x, y, z, B.SPRING_WATER);
          out.put(x, W - dd, z, B.STONE, FILL);
        } else if (d <= 1) {
          out.put(x, W, z, hash2(x, z, this.seed ^ SALT_MOSS) < 0.55 ? B.MOSSY_STONE : B.STONE);
          for (let y = W - depth; y < W; y++) out.put(x, y, z, B.STONE, FILL);
        } else {
          out.put(x, W, z, this.ground ? col(x, z).top : B.GRASS);
          out.put(x, W - 1, z, B.DIRT, FILL);
        }
      }
      // 3) деревья на внешнем кольце травы (не теснее 3 блоков друг к другу)
      const spots = [];
      for (let i = 0; i < qw * qd; i++) {
        const x = qx + (i % qw), z = qz + Math.floor(i / qw);
        if (ring(x, z) >= 2) spots.push([x, z, ring(x, z) === 3 ? rnd() : 1 + rnd()]);
      }
      spots.sort((p, q) => p[2] - q[2]); // сначала внешнее кольцо, в случайном порядке
      const trees = [];
      for (const [x, z] of spots) {
        if (trees.length >= nTrees) break;
        if (trees.some(([tx, tz]) => Math.max(Math.abs(tx - x), Math.abs(tz - z)) < 3)) continue;
        trees.push([x, z]);
      }
      const wood = this.ground ? woodOf(this.ground.woodAt(c)) : undefined; // деревья — той же породы, что вокруг
      for (const [x, z] of trees) planTree(out, x, W + 1, z, this.seed, wood);

      return {
        kind: 'spring', x: mx, y: W, z: mz, box,
        zones: [[qx, qz, qx + qw - 1, qz + qd - 1]], // обычные деревья на площадке не растут
        parts: [box],
        chunks: out.byChunk(),
        summary: { size: [a, b], depth },
        info: { pool: [px, pz, a, b], corners, depth, water: W, platform: [qx, qz, qw, qd], trees },
      };
    }
    return null;
  }

  // Заброшенная шахта: вход в склон холма (рама из брёвен и досок), прямой туннель 3×3 в гору с
  // креплениями, 1–2 ответвления, иногда камера с подземным родником в конце. Пол туннеля — на уровне
  // земли у входа; над проходом везде (кроме короткого входного выреза) не меньше minCover блоков горы.
  #minePlan(ci, cj) {
    const F = FEATURES.mine, S = F.cell, ox = ci * S, oz = cj * S;
    const rnd = this.#cellRandom(ci, cj, SALT_MINE);
    if (rnd() >= F.chance) return null;
    const col = this.#columns();
    const sp = this.#spawnPoint();
    for (let t = 0; t < F.tries; t++) {
      const px = ox + 8 + Math.floor(rnd() * (S - 16)), pz = oz + 8 + Math.floor(rnd() * (S - 16));
      const dir0 = Math.floor(rnd() * 4);
      const c = col(px, pz);
      if ((c.biome !== BIOME.HILLS && c.biome !== BIOME.SNOW_HILLS) || c.h <= this.sea + 12) continue;
      if (Math.hypot(px - sp.x, pz - sp.z) < FEATURES.spawnClear) continue;
      for (let q = 0; q < 4; q++) {
        const plan = this.#tryMine(rnd, col, px, pz, c.h, (dir0 + q) & 3, ox, oz, S);
        if (plan) return plan;
      }
    }
    return null;
  }

  // Шахта от входа (px, pz) с полом на высоте yf в сторону d — или null, если склон не подходит.
  // Срез k — поперёк туннеля на расстоянии k от входа (0 — площадка у входа), j — поперёк (−1…1 — проход,
  // ±2 — стены). Ответвление — вбок от главного туннеля на срезе kb, его срезы m = 2… (m = 2 — стена главного).
  #tryMine(rnd, col, px, pz, yf, d, ox, oz, S) {
    const F = FEATURES.mine;
    const sp = this.#spawnPoint();
    const fx = DIR_X[d], fz = DIR_Z[d], rx = -fz, rz = fx; // вперёд (в гору) и вбок
    const X = (k, j) => px + k * fx + j * rx, Z = (k, j) => pz + k * fz + j * rz;
    const H = (k, j) => col(X(k, j), Z(k, j)).h;
    const low = (k, w) => { // самый низкий столбец среза шириной 2w + 1
      let m = 255;
      for (let j = -w; j <= w; j++) m = Math.min(m, H(k, j));
      return m;
    };
    const inCell = (k, j, pad) => {
      const x = X(k, j), z = Z(k, j);
      return x >= ox + pad && x < ox + S - pad && z >= oz + pad && z < oz + S - pad;
    };
    const rectIn = (k0, k1, j0, j1, pad) => inCell(k0, j0, pad) && inCell(k0, j1, pad) && inCell(k1, j0, pad) && inCell(k1, j1, pad);
    // Прямоугольник срезов в мире: коробка
    const boxKJ = (k0, k1, j0, j1, y0, y1) => {
      const xa = X(k0, j0), xb = X(k1, j1), za = Z(k0, j0), zb = Z(k1, j1);
      return { x0: Math.min(xa, xb), y0, z0: Math.min(za, zb), x1: Math.max(xa, xb), y1, z1: Math.max(za, zb) };
    };
    const roof = yf + 3 + F.minCover; // поверхность над туннелем — не ниже

    // Подход и площадка у входа почти ровные: дойти пешком, не прыгая выше блока
    const outside = H(-1, 0);
    if (outside < yf - 1 || outside > yf + 1) return null;
    for (let j = -1; j <= 1; j++) {
      const h = H(0, j);
      if (h < yf - 1 || h > yf + 2) return null;
    }
    // Рама — на первом срезе, где склон уже закрывает проход сверху; дальше гора быстро набирает толщу
    let kf = 0;
    for (let k = 1; k <= F.entrance && !kf; k++) {
      if (low(k, 2) >= yf + 4 && low(k + 1, 2) >= yf + 4 && low(k + 2, 2) >= roof) kf = k;
    }
    if (!kf) return null;
    // У входа без деревьев: срезы −3…kf+2, поперёк ±4; их кроны (ещё ±2) тоже в клетке
    if (!rectIn(-5, kf + 4, -6, 6, 0)) return null;

    // Главный туннель — пока над ним хватает горы и клетка не кончилась; за последним срезом — глухая стена
    const want = kf + randInt(rnd, F.length) - 1;
    let good = kf + 1;
    for (let k = kf + 2; k <= want + 1; k++) {
      if (!rectIn(k, k, -3, 3, 1) || low(k, 2) < roof) break;
      good = k;
    }
    let L = Math.min(want, good - 1);
    if (L - kf + 1 < F.minLength) return null;

    // Камера с подземным родником в конце: 7×7, бассейн 3×3 в полу посередине
    let lc = -1;
    if (rnd() < F.springChance) {
      for (let e = L; e >= kf + F.minLength - 1 && lc < 0; e--) {
        let ok = rectIn(e + 1, e + 8, -4, 4, 1);
        for (let k = e + 1; k <= e + 8 && ok; k++) if (low(k, 4) < roof) ok = false;
        if (ok) lc = e;
      }
      if (lc >= 0) L = lc;
    }

    // Ответвления: вбок, на том же уровне; на одной стороне — не ближе 7 срезов друг к другу
    const branches = [];
    const nb = randInt(rnd, F.branches);
    for (let attempt = 0; attempt < nb * 4 && branches.length < nb; attempt++) {
      const lo = kf + 4, hi = L - 3;
      if (hi < lo) break;
      const kb = lo + Math.floor(rnd() * (hi - lo + 1));
      const s = rnd() < 0.5 ? -1 : 1;
      const len = randInt(rnd, F.branchLength);
      if (branches.some((br) => br.s === s && Math.abs(br.kb - kb) < 7)) continue;
      let goodM = 1;
      for (let m = 2; m <= len + 2; m++) {
        if (!rectIn(kb - 3, kb + 3, s * (m + 1), s * (m + 1), 1)) break;
        let lowest = 255;
        for (let i = -2; i <= 2; i++) lowest = Math.min(lowest, H(kb + i, s * m));
        if (lowest < roof) break;
        goodM = m;
      }
      const mEnd = Math.min(len + 1, goodM - 1);
      if (mEnd < 5) continue;
      branches.push({ kb, s, mEnd });
    }
    if (!branches.length) return null;

    // Крепления каждые 4–5 срезов (первое — рама входа), не в проёме ответвления
    const nearBranch = (k) => branches.some((br) => Math.abs(br.kb - k) <= 1);
    const supports = [kf];
    for (let k = kf + randInt(rnd, F.supportEvery); k <= L - 1; k += randInt(rnd, F.supportEvery)) {
      while (nearBranch(k)) k++;
      if (k <= L - 1) supports.push(k);
    }
    const branchSupports = branches.map((br) => {
      const list = [];
      for (let m = 2 + randInt(rnd, F.supportEvery); m <= br.mEnd - 1; m += randInt(rnd, F.supportEvery)) list.push(m);
      return list;
    });

    // Коробки частей (по ним же родники обходят шахту) и общая коробка
    let zoneTop = yf;
    for (let k = -3; k <= kf + 2; k++) for (let j = -4; j <= 4; j++) zoneTop = Math.max(zoneTop, H(k, j));
    const parts = [
      boxKJ(-5, kf + 4, -6, 6, yf, zoneTop + 7),     // вход, вырез и кроны подавленных деревьев
      boxKJ(kf, L + 1, -3, 3, yf, yf + 5),            // главный туннель с углём в стенах
    ];
    for (const br of branches) parts.push(boxKJ(br.kb - 3, br.kb + 3, br.s * 2, br.s * (br.mEnd + 1), yf, yf + 5));
    if (lc >= 0) parts.push(boxKJ(lc + 1, lc + 8, -4, 4, yf - 1, yf + 5));
    const box = union(parts);
    if (box.x0 < ox || box.z0 < oz || box.x1 >= ox + S || box.z1 >= oz + S) return null;
    if (boxDist(box, sp.x, sp.z) < FEATURES.spawnClear) return null;

    // --- Блоки ---
    const out = new PlanBlocks();
    const seed = this.seed;
    const y1 = yf + 1, y3 = yf + 3, yc = yf + 4;
    const put = (k, j, y, id, mode) => out.put(X(k, j), y, Z(k, j), id, mode);
    const walk = [];   // клетки прохода (x, z): над полом yf три блока свободно
    const pool = [];   // бассейн подземного родника
    const chance = (k, j, y, salt) => hash2(X(k, j) * 31 + y, Z(k, j) * 17 - y, seed ^ salt);
    // Угольная жила в стене: блок стены, за ним вглубь и ещё один рядом (только в камне)
    const vein = (k, j, y, dk, dj, side) => {
      const r = chance(k, j, y, SALT_COAL);
      if (r >= F.coalWall) return;
      put(k, j, y, B.COAL_ORE, IN_STONE);
      put(k + dk, j + dj, y, B.COAL_ORE, IN_STONE);
      if (r < F.coalWall / 2) put(k + side[0], j + side[1], y, B.COAL_ORE, IN_STONE);
      else put(k, j, y === y3 ? y - 1 : y + 1, B.COAL_ORE, IN_STONE);
    };

    // 1) уголь в стенах и потолке (мох — в стенах камеры)
    for (let k = kf + 1; k <= L; k++) {
      for (let s = -1; s <= 1; s += 2) for (let y = y1; y <= y3; y++) vein(k, 2 * s, y, 0, s, [1, 0]);
      for (let j = -1; j <= 1; j++) {
        if (chance(k, j, yc, SALT_COAL ^ 0x77) < F.coalWall * 0.3) {
          put(k, j, yc, B.COAL_ORE, IN_STONE);
          put(k, j, yc + 1, B.COAL_ORE, IN_STONE);
        }
      }
    }
    for (const br of branches) {
      for (let m = 3; m <= br.mEnd; m++) {
        for (let s = -1; s <= 1; s += 2) for (let y = y1; y <= y3; y++) vein(br.kb + 2 * s, br.s * m, y, s, 0, [0, br.s]);
      }
    }
    if (lc >= 0) {
      for (let y = y1; y <= y3; y++) {
        for (let k = lc + 1; k <= lc + 7; k++) {
          for (let s = -1; s <= 1; s += 2) if (chance(k, 4 * s, y, SALT_MOSS) < 0.3) put(k, 4 * s, y, B.MOSSY_STONE, IN_STONE);
        }
        for (let j = -3; j <= 3; j++) if (chance(lc + 8, j, y, SALT_MOSS) < 0.3) put(lc + 8, j, y, B.MOSSY_STONE, IN_STONE);
      }
    }

    // 2) проходы: площадка и вырез у входа (5 в ширину — рама видна спереди), туннель, ответвления, камера
    for (let k = 0; k < kf; k++) {
      for (let j = -2; j <= 2; j++) {
        const top = Math.max(y3, H(k, j));
        for (let y = y1; y <= top; y++) put(k, j, y, B.AIR);
        walk.push(X(k, j), Z(k, j));
      }
    }
    const tunnel = (k, j) => {
      for (let y = y1; y <= y3; y++) put(k, j, y, B.AIR);
      walk.push(X(k, j), Z(k, j));
    };
    for (let k = kf; k <= L; k++) for (let j = -1; j <= 1; j++) tunnel(k, j);
    for (const br of branches) for (let m = 2; m <= br.mEnd; m++) for (let i = -1; i <= 1; i++) tunnel(br.kb + i, br.s * m);
    if (lc >= 0) for (let k = lc + 1; k <= lc + 7; k++) for (let j = -3; j <= 3; j++) tunnel(k, j);

    // 3) пол (дыры от пещер — досками) и потолок (без сыпучего); у входа — дощатый настил
    for (let k = 0; k < kf; k++) {
      for (let j = -2; j <= 2; j++) put(k, j, yf, B.PLANKS, Math.abs(j) <= 1 ? ALWAYS : FILL);
    }
    const floorAndRoof = (k, j) => {
      put(k, j, yf, B.PLANKS, FILL);
      put(k, j, yc, B.STONE, FIRM);
    };
    for (let k = kf; k <= L; k++) for (let j = -1; j <= 1; j++) floorAndRoof(k, j);
    for (const br of branches) for (let m = 2; m <= br.mEnd; m++) for (let i = -1; i <= 1; i++) floorAndRoof(br.kb + i, br.s * m);
    if (lc >= 0) {
      for (let k = lc + 1; k <= lc + 7; k++) {
        for (let j = -3; j <= 3; j++) {
          const dk = Math.abs(k - (lc + 4)), dj = Math.abs(j);
          if (dk <= 1 && dj <= 1) { // 4) бассейн, утопленный в пол: вода на уровне пола, под ней — камень
            put(k, j, yf, B.SPRING_WATER);
            put(k, j, yf - 1, B.STONE, FILL);
            pool.push(X(k, j), Z(k, j));
          } else if (dk <= 2 && dj <= 2) { // край бассейна
            put(k, j, yf, chance(k, j, yf, SALT_MOSS) < 0.6 ? B.MOSSY_STONE : B.STONE);
          } else {
            put(k, j, yf, B.PLANKS, FILL);
          }
          put(k, j, yc, B.STONE, FIRM);
        }
      }
    }

    // 5) крепления: брёвна-столбы в стенах, доски-балка в потолке (проход остаётся 3×3); первое — рама входа
    for (const k of supports) {
      for (let s = -1; s <= 1; s += 2) for (let y = y1; y <= y3; y++) put(k, 2 * s, y, B.LOG);
      for (let j = -2; j <= 2; j++) put(k, j, yc, B.PLANKS);
    }
    branches.forEach((br, n) => {
      for (const m of branchSupports[n]) {
        for (let s = -1; s <= 1; s += 2) for (let y = y1; y <= y3; y++) put(br.kb + 2 * s, br.s * m, y, B.LOG);
        for (let i = -2; i <= 2; i++) put(br.kb + i, br.s * m, yc, B.PLANKS);
      }
    });

    if(this.caves){
      for(let k=kf;k<L;k++)if(rnd()<.66)put(k,0,y1,fx?B.C.rail_x:B.C.rail)
      for(const k of supports){
        if(rnd()<.35)put(k,1,y3,B.C.lantern)
        for(const s of [-2,2])for(let y=yf;y>2;y--)put(k,s,y,B.LOG,FILL)
      }
      for(const br of branches){
        const j=br.s*br.mEnd
        put(br.kb-1,j,y3,B.C.web)
        if(yf>15&&br.mEnd>=9&&rnd()<.32){
          // A descending side drift under the main gallery.
          for(let m=2;m<=br.mEnd;m++){
            const floor=yf-Math.min(m-1,6),side=br.s*m
            for(let u=-1;u<=1;u++){
              put(br.kb+u,side,floor,B.PLANKS,FILL)
              for(let y=floor+1;y<=floor+4;y++)put(br.kb+u,side,y,B.AIR)
              if(m>=6)put(br.kb+u,side,yf,B.PLANKS,FILL)
            }
            if(m%4===0)for(const u of [-2,2]){
              for(let y=floor+1;y<=floor+3;y++)put(br.kb+u,side,y,B.LOG)
            }
          }
          put(br.kb-1,j,yf-5,B.C.pick)
          put(br.kb+1,j,yf-5,B.BLOCK_BY_NAME.get('barrel'))
          continue
        }
        if(rnd()<.45){
          for(let u=-2;u<=2;u++)for(let v=0;v<4;v++){
            const m=j-v*br.s
            put(br.kb+u,m,yf,B.PLANKS)
            for(let y=y1;y<=y3;y++)put(br.kb+u,m,y,B.AIR)
            if(Math.abs(u)===2&&v===3)for(let y=yf-1;y>2;y--)put(br.kb+u,m,y,B.LOG,FILL)
          }
          put(br.kb-2,j,y1,B.C.pick);put(br.kb+2,j,y1,B.BLOCK_BY_NAME.get('barrel'))
          put(br.kb+2,j,y3,B.C.web)
        }
        if(rnd()<.35)put(br.kb-1,br.s*br.mEnd,y1,B.GRAVEL)
        else put(br.kb+1,br.s*br.mEnd,y1,B.WORKBENCH)
      }
      if(rnd()<.55)put(L,1,y1,B.BLOCK_BY_NAME.get('chest'))
    }
    const zone = boxKJ(-3, kf + 2, -4, 4, 0, 0);
    const clearance = new Set();
    if (this.trees || this.ground) for (let i = 0; i < walk.length; i += 2) clearance.add(chunkKey(walk[i], walk[i+1]));
    const poolAt = lc >= 0 ? { x: X(lc + 4, 0), y: yf, z: Z(lc + 4, 0) } : null;
    return {
      kind: 'mine', x: px, y: yf, z: pz, box, clearance,
      zones: [[zone.x0, zone.z0, zone.x1, zone.z1]], // у входа обычные деревья не растут
      parts,
      chunks: out.byChunk(),
      summary: { branches: branches.length, pool: poolAt },
      info: {
        floor: yf, dir: [fx, fz], frame: kf, end: L, branches, supports: supports.length +
          branchSupports.reduce((n, l) => n + l.length, 0), pool: poolAt,
        walk: Int32Array.from(walk), poolCells: Int32Array.from(pool),
      },
    };
  }
}
