// Земля новых миров: климат → биом, рельеф, деревья, растения и дикие грядки у воды.
// Как и весь генератор — только от seed и координат: чанк считается без соседей, сервер и клиент видят одно и то же.
// Старые миры сюда не заходят: у них свой column() в worldgen.js.

import { SEA_LEVEL as SEA, DEPTH, HEIGHT } from './config.js';
import { BIOME } from './biomes.js';
import { IDs } from './farm-data.js';
import { hash2, mulberry32, createPerlin2D } from './noise.js';
import { growWood } from './trees.js';
import { AIR, GRASS, DIRT, STONE, SAND, GRAVEL, WATER, C, LAND, SOIL_KIND, SAND_KIND } from './blocks.js';

const clamp = (v, a, b) => (v < a ? a : v > b ? b : v);
const smoothstep = (a, b, v) => {
  const t = clamp((v - a) / (b - a), 0, 1);
  return t * t * (3 - 2 * t);
};
const { OCEAN, BEACH, PLAINS, FOREST, DESERT, HILLS, SNOW, SNOW_FOREST, TAIGA, BIRCH, MEADOW, SWAMP, SAVANNA, RED_DESERT, LAKE, SNOW_HILLS } = BIOME;

// Климат: пояса от мороза к жаре, в каждом — от сухого к влажному. Число — верхняя граница
const COLD = -0.195, HOT = 0.19;
const CLIMATE = [
  [COLD, [[0.02, SNOW], [9, SNOW_FOREST]]],
  [-0.08, [[-0.05, PLAINS], [9, TAIGA]]],
  [0.085, [[-0.1, PLAINS], [-0.01, MEADOW], [0.075, BIRCH], [0.2, FOREST], [9, SWAMP]]],
  [HOT, [[0.05, SAVANNA], [0.2, FOREST], [9, SWAMP]]],
  [9, [[-0.07, RED_DESERT], [0.08, DESERT], [9, SAVANNA]]],
];
const upTo = (list, v) => {
  for (const [to, what] of list) if (v < to) return what;
};
const climate = (temp, moist) => upTo(upTo(CLIMATE, temp), moist);

// Деревья биома: доля столбцов, порода и примесь другой породы
export const CACTUS = 'cactus';
const WOODS = {
  [PLAINS]: [0.005, 'oak'],
  [MEADOW]: [0.002, 'oak', 'birch', 0.4],
  [FOREST]: [0.042, 'oak', 'birch', 0.12],
  [BIRCH]: [0.042, 'birch', 'oak', 0.06],
  [TAIGA]: [0.034, 'spruce'],
  [SNOW_FOREST]: [0.03, 'snowy'],
  [SNOW]: [0.0015, 'snowy'],
  [SWAMP]: [0.009, 'willow'],
  [SAVANNA]: [0.006, 'acacia'],
  [DESERT]: [0.008, CACTUS],
  [RED_DESERT]: [0.004, CACTUS],
  [HILLS]: [0.012, 'spruce', 'oak', 0.3],
  [SNOW_HILLS]: [0.009, 'snowy'],
};

// Что растёт на земле биома: накопленная доля столбцов и растение; BLOOM — цветок своей поляны
const BLOOM = 0;
const FLORA = {
  [PLAINS]: [[0.085, 'tall_grass'], [0.11, BLOOM]],
  [MEADOW]: [[0.12, 'tall_grass'], [0.32, BLOOM]],
  [FOREST]: [[0.06, 'tall_grass'], [0.085, 'fern'], [0.1, 'bush'], [0.103, 'fly_agaric']],
  [BIRCH]: [[0.07, 'tall_grass'], [0.095, BLOOM], [0.103, 'bush'], [0.108, 'fly_agaric']],
  [TAIGA]: [[0.06, 'fern'], [0.075, 'bush'], [0.083, 'fly_agaric']],
  [SNOW]: [[0.004, 'dead_bush']],
  [SNOW_FOREST]: [[0.004, 'dead_bush']],
  [SWAMP]: [[0.06, 'tall_grass'], [0.08, 'fern'], [0.09, 'fly_agaric']],
  [SAVANNA]: [[0.2, 'steppe_grass'], [0.204, 'dead_bush']],
  [DESERT]: [[0.007, 'dead_bush']],
  [RED_DESERT]: [[0.015, 'dead_bush']],
  [HILLS]: [[0.05, 'tall_grass'], [0.065, BLOOM]],
};
const BLOOMS = {
  [MEADOW]: ['daisy', 'poppy', 'cornflower', 'sunflower', 'lavender', 'tulip'],
  [BIRCH]: ['daisy', 'tulip', 'cornflower'],
  [HILLS]: ['lavender', 'daisy'],
  [PLAINS]: ['daisy', 'poppy', 'cornflower', 'sunflower'],
};

// Прослойки красных гор снизу вверх
const { clay_red: R, clay_orange: O, clay_pale: P } = LAND;
const LAYERS = [O, O, R, R, O, P, O, R, R, R, O, O, P, P, O, R, O, O];

// Дикие грядки: земля с корнями у самой воды. Мир поделён на клетки, в клетке — не больше одной
const PLOT = { cell: 12, chance: 0.6, tries: 5, water: 5, crops: 0.62 };
const ROUND = [[1, 0], [1, 1], [0, 1], [-1, 1], [-1, 0], [-1, -1], [0, -1], [1, -1]];
// Где что растёт: холоднее — картофель, жарче — помидоры
const CROPS = [[-0.08, ['potato', 'potato', 'carrot']], [0.085, ['carrot', 'potato', 'tomato']], [9, ['tomato', 'tomato', 'carrot']]];
// Где игрок появляется впервые: рядом деревья и трава, не мороз и не пустыня
const FRIENDLY = new Set([PLAINS, MEADOW, FOREST, BIRCH]);
// Где на склонах бьют родники
const SPRINGY = new Set([FOREST, BIRCH, TAIGA, SNOW_FOREST]);

export class LandGen {
  #plots = new Map(); // клетка → грядка или null

  // rand — продолжение последовательности генератора: прежние шумы уже созданы
  constructor(gen, rand) {
    this.gen = gen;
    this.seed = gen.seed;
    this.nShape = createPerlin2D(rand); // болотные озерца, столовые горы, песчаные берега
    this.nEdge = createPerlin2D(rand);  // рваные границы, пятна на земле
  }

  // Столбец: высота, биом, верх и то, что под ним.
  //   biome — ровно по климату (подпись, звуки, погода); kind — с рваной границей (земля, деревья, трава);
  //   layers — внутри цветные прослойки; ice — вода сверху замёрзла
  column(x, z) {
    const g = this.gen;
    const cont = g.fbm(g.nCont, x / 260 + 0.5, z / 260 + 0.5, 4) + 0.15; // меньше 0 — море
    const land = clamp(cont * 5, 0, 1);
    // Климат берём чуть в стороне, каждый раз по-разному: границы биомов извилистые, без прямых отрезков
    const u = x + this.nShape(x / 130, z / 130 + 70) * 60, v = z + this.nShape(x / 130 + 70, z / 130) * 60;
    const temp = g.fbm(g.nTemp, u / 300, v / 300, 2), moist = g.fbm(g.nMoist, u / 280, v / 280, 2);
    // Болото — ровное, у самой воды; красная пустыня — уступами. Доли плавные: на границе нет обрыва
    const bog = smoothstep(0.15, 0.24, moist) * smoothstep(-0.13, -0.06, temp) * (1 - smoothstep(0.17, 0.25, temp)) * land;
    const mesa = smoothstep(0.15, 0.23, temp) * (1 - smoothstep(-0.11, -0.04, moist)) * land;

    let h = SEA + cont * 24 + g.fbm(g.nHill, x / 70, z / 70, 3) * 8 * land;
    const hills = smoothstep(0.08, 0.3, g.fbm(g.nMount, x / 200, z / 200, 2)) * land * (1 - bog) * (1 - mesa);
    if (hills > 0) {
      const ridge = 1 - Math.min(1, Math.abs(g.fbm(g.nRidge, x / 90, z / 90, 3)) * 2.5);
      h += hills * (5 + ridge * ridge * 20);
    }
    // Озёра — в низинах, с пологими берегами
    const pool = smoothstep(0.24, 0.4, g.fbm(this.nShape, x / 62 + 30, z / 62, 2)) * land * (1 - mesa) * (1 - smoothstep(6, 11, h - SEA));
    if (pool > 0) h += (SEA - 3.5 - h) * pool;
    if (bog > 0) h += (SEA + 0.5 + g.fbm(this.nShape, x / 24, z / 24, 2) * 5 - h) * bog;
    if (mesa > 0) {
      const p = g.fbm(this.nShape, x / 80, z / 80, 2);
      h += mesa * (smoothstep(0.03, 0.07, p) * 6 + smoothstep(0.15, 0.19, p) * 6 + smoothstep(0.27, 0.31, p) * 5);
    }
    h = clamp(Math.floor(h), 3, HEIGHT - DEPTH - 10);

    // Граница биомов рваная: климат чуть дрожит от места к месту
    const spots = this.nEdge(x / 8, z / 8), shake = spots * 0.018 + this.nEdge(x / 3 + 40, z / 3) * 0.012;
    const zone = climate(temp, moist), near = climate(temp + shake, moist - shake);
    const cold = temp < COLD;

    let biome = zone, kind = near, top = GRASS, filler = DIRT, depth = 3, layers = false, ice = false;
    if (h < SEA) {
      biome = kind = cont < 0 ? OCEAN : bog > 0.5 ? SWAMP : LAKE;
      ice = cold && (h > SEA - 5 || spots > -0.15);
      top = biome === SWAMP ? LAND.mud : zone === RED_DESERT ? LAND.red_sand : h < SEA - 5 || cold ? GRAVEL : biome === LAKE && spots > 0.3 ? C.clay : SAND;
      filler = top;
    } else if (hills > 0.5 && h > SEA + 12) {
      const bare = h > SEA + 20;
      biome = kind = cold ? SNOW_HILLS : HILLS;
      if (cold) top = bare ? LAND.snow : LAND.snowy_grass;
      else if (h > SEA + 27 && temp < HOT) top = LAND.snow;
      else if (bare) top = STONE;
      else if (temp >= HOT) top = LAND.dry_grass;
      if (bare) filler = STONE;
    } else if (h <= SEA + 1 && cont < 0.1 && !cold && zone !== SWAMP && zone !== RED_DESERT && this.nShape(x / 95, z / 95) > -0.1) {
      biome = kind = BEACH;
      top = filler = SAND;
    } else {
      switch (near) {
        case SNOW: case SNOW_FOREST: top = LAND.snowy_grass; break;
        case TAIGA: if (spots > -0.1) top = LAND.podzol; break;
        case SWAMP: top = h <= SEA && spots > 0.1 ? LAND.mud : LAND.bog_grass; break;
        case SAVANNA: if (h > SEA + 1 || spots > 0) top = LAND.dry_grass; break; // у воды — зелень
        case DESERT: if (pool < 0.2 || h > SEA + 1) { top = filler = SAND; depth = 4; } break; // у озера — оазис
        case RED_DESERT:
          layers = true;
          depth = 26;
          top = h < SEA + 11 || spots > 0.35 ? LAND.red_sand : this.layer(x, h + this.gen.offset, z);
          break;
      }
    }
    return { h: h + g.offset, biome, top, filler, depth, cont, kind, layers, ice, temp };
  }

  // Прослойка красной горы на высоте y: слои чуть волнистые
  layer(x, y, z) {
    const wave = Math.round(this.nEdge(x / 50, z / 50) * 2);
    return LAYERS[(y + wave + LAYERS.length) % LAYERS.length];
  }

  // Порода дерева в столбце, 'cactus' или 0
  plantAt(x, z, col) {
    if (col.h < this.gen.sea) return 0;
    const [share, wood, other, part] = WOODS[col.kind] ?? [0];
    const r = hash2(x, z, this.seed);
    if (r >= share || !(wood === CACTUS ? SAND_KIND : SOIL_KIND)[col.top]) return 0;
    // Стволы не стоят вплотную: из соседних побеждает меньшее число
    for (const [dx, dz] of ROUND) if (hash2(x + dx, z + dz, this.seed) < r) return 0;
    if (this.plotAt(x, z)) return 0;
    return other && hash2(x, z, this.seed ^ 0x3d1) < part ? other : wood;
  }

  tree(x, z, name, put) {
    return growWood(name, x, z, this.seed, put);
  }

  // Главная порода места — для деревьев у родника
  woodAt(col) {
    return WOODS[col.kind]?.[1];
  }

  // Подходит ли место для родника: горы и лесные склоны, не у самого моря
  springy(col) {
    return SOIL_KIND[col.top] === 1 && (col.kind === HILLS || col.kind === SNOW_HILLS || (SPRINGY.has(col.kind) && col.h >= this.gen.sea + 4));
  }

  // --- Дикие грядки ---

  // Грядка, на которую попадает столбец, или null
  plotAt(x, z) {
    const p = this.plot(Math.floor(x / PLOT.cell), Math.floor(z / PLOT.cell));
    if (!p) return null;
    const dx = x - p.x, dz = z - p.z, edge = 0.72 + hash2(x, z, this.seed ^ 0x6a3) * 0.5;
    return (dx * dx) / p.a + (dz * dz) / p.b <= edge ? p : null;
  }

  // Грядка клетки (i, j): { x, z — середина, h — уровень, a, b — квадраты полуосей, crop } или null.
  // Середина — на ровном берегу, вода в 2–5 блоках; вся грядка внутри клетки
  plot(i, j) {
    const key = i * 65536 + j;
    let p = this.#plots.get(key);
    if (p === undefined) {
      this.#plots.set(key, (p = this.#makePlot(i, j)));
      if (this.#plots.size > 4096) this.#plots.delete(this.#plots.keys().next().value);
    }
    return p;
  }

  #makePlot(i, j) {
    const rnd = mulberry32((hash2(i, j, this.seed ^ 0x4c0b) * 4294967296) >>> 0), { sea } = this.gen;
    if (rnd() >= PLOT.chance) return null;
    for (let n = 0; n < PLOT.tries; n++) {
      const x = i * PLOT.cell + 3 + Math.floor(rnd() * (PLOT.cell - 6)), z = j * PLOT.cell + 3 + Math.floor(rnd() * (PLOT.cell - 6));
      const c = this.column(x, z);
      if (c.h < sea || c.h > sea + 2 || c.temp < COLD || c.kind === RED_DESERT || (c.kind === DESERT && c.top === SAND)) continue;
      if (!SOIL_KIND[c.top] && c.top !== SAND) continue;
      let water = 0;
      for (let d = 2; d <= PLOT.water && !water; d++) {
        for (const [dx, dz] of ROUND) {
          const w = this.column(x + dx * d, z + dz * d);
          if (w.h < sea && !w.ice) water = d;
        }
      }
      if (!water) continue;
      const crops = upTo(CROPS, c.temp);
      return { x, z, h: c.h, water, a: (1.7 + rnd() * 1.1) ** 2, b: (1.7 + rnd() * 1.1) ** 2, crop: crops[Math.floor(rnd() * crops.length)] };
    }
    return null;
  }

  // --- Всё, что растёт на готовой земле чанка ---

  // data — блоки чанка, at(x, z) — столбцы (и на соседние блоки), x0, z0 — угол. Возвращает высоту верхнего растения
  plant(data, x0, z0, at) {
    const { sea } = this.gen;
    let highest = 0;
    const put = (i, y, id) => {
      data[i] = id;
      if (y > highest) highest = y;
    };
    for (let z = 0; z < 16; z++) for (let x = 0; x < 16; x++) {
      const col = at(x, z), { h } = col;
      if (h >= HEIGHT - 2) continue;
      const wx = x0 + x, wz = z0 + z, r = hash2(wx, wz, this.seed ^ 8301);
      const fresh = col.cont >= 0 && !col.ice;
      if (h < sea) { // кувшинки: тихая пресная вода, стайками
        const i = (sea + 1 << 8) | (z << 4) | x;
        const many = hash2(wx >> 3, wz >> 3, this.seed ^ 0x77) < (col.kind === SWAMP ? 0.7 : 0.25);
        if (fresh && many && h >= sea - 4 && col.temp < HOT && r < 0.13 && !data[i] && data[i - 256] === WATER) put(i, sea + 1, IDs.lily_pad[0]);
        continue;
      }
      const i = (h << 8) | (z << 4) | x;
      if (data[i] !== col.top) continue; // тут пещера, родник или вход в шахту
      const plot = this.plotAt(wx, wz), open = data[i + 256] === AIR;
      if (plot && Math.abs(h - plot.h) <= 1) {
        data[i] = LAND.rooted_dirt;
        if (open && hash2(wx, wz, this.seed ^ 0x2be) < PLOT.crops) put(i + 256, h + 1, IDs[`crop_${plot.crop}`].at(-1));
        continue;
      }
      if (!open || data[i + 512] !== AIR || (!SOIL_KIND[col.top] && !SAND_KIND[col.top])) continue;
      // Камыш — у самой воды, зарослями
      if (h === sea && fresh && col.temp >= COLD && hash2(wx >> 2, wz >> 2, this.seed ^ 0x91) < (col.kind === SWAMP ? 0.75 : 0.4) &&
          r < 0.7 && (at(x - 1, z).h < sea || at(x + 1, z).h < sea || at(x, z - 1).h < sea || at(x, z + 1).h < sea)) {
        put(i + 256, h + 1, IDs.reeds[0]);
        continue;
      }
      let name = upTo(FLORA[col.kind] ?? [], r);
      if (name === undefined) continue;
      if (name === BLOOM) {
        // Поляны одного цвета с размытым краем
        const list = BLOOMS[col.kind], jump = Math.floor(hash2(wz, wx, this.seed ^ 0x5f) * 4);
        name = list[Math.floor(hash2((wx + jump) >> 3, (wz - jump) >> 3, this.seed ^ 0x5f1) * list.length)];
      } else if (name === 'steppe_grass' && col.top === GRASS) name = 'tall_grass';
      put(i + 256, h + 1, IDs[name][0]);
    }
    return highest;
  }

  // Годится ли место для первого появления: приветливый биом и вода не дальше сорока блоков
  friendly(x, z, col) {
    if (!FRIENDLY.has(col.biome)) return false;
    for (let d = 8; d <= 40; d += 8) for (const [dx, dz] of ROUND) if (this.column(x + dx * d, z + dz * d).h < this.gen.sea) return true;
    return false;
  }
}
