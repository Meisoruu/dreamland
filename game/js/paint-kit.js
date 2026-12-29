// Кисти для плиток атласа: шум без швов, земля, дёрн. Общие для textures.js и land-textures.js

export const clamp255 = (v) => (v < 0 ? 0 : v > 255 ? 255 : Math.round(v));
export const shade = (c, k, a = 255) => [clamp255(c[0] * k), clamp255(c[1] * k), clamp255(c[2] * k), a];
const smooth01 = (t) => t * t * (3 - 2 * t);

export const DIRT_COLOR = [111, 77, 40];

// Плавный шум 0…1, бесшовный на плитке: случайные значения в узлах сетки cells×cells (cells делит 16)
export function tileNoise(rand, cells) {
  const g = Array.from({ length: cells * cells }, () => rand());
  const at = (i, j) => g[(j % cells) * cells + (i % cells)];
  return (x, y) => {
    const fx = ((x + 0.5) / 16) * cells, fy = ((y + 0.5) / 16) * cells;
    const i = Math.floor(fx), j = Math.floor(fy), tx = smooth01(fx - i), ty = smooth01(fy - j);
    const a = at(i, j) + (at(i + 1, j) - at(i, j)) * tx;
    const b = at(i, j + 1) + (at(i + 1, j + 1) - at(i, j + 1)) * tx;
    return a + (b - a) * ty;
  };
}

// Земля: пятна потемнее и посветлее, редкие камешки
export function paintSoil(rand) {
  const earth = tileNoise(rand, 5);
  const grit = tileNoise(rand, 10);
  return (x, y, light = 1) => {
    const fleck = grit(x, y);
    const tone = 0.81 + earth(x, y) * 0.27 + rand() * 0.07;
    if (fleck > 0.86) return shade([152, 116, 68], light * tone);
    return shade(DIRT_COLOR, light * tone * (fleck < 0.13 ? 0.79 : 1));
  };
}

// Дёрн сверху: пятна пяти оттенков от тёмного к светлому
export const turfTop = (tones) => (rand) => {
  const patches = tileNoise(rand, 4), blades = tileNoise(rand, 8);
  return (x, y) => {
    const tone = 0.48 * patches(x, y) + 0.52 * blades(x, y);
    return shade(tones[Math.floor(tone * 5)], 0.95 + rand() * 0.1);
  };
};

// Дёрн сбоку: светлый гребень, свисающие пучки и узкая тень на грунте. Оттенков шесть, от тени к гребню
const FRINGE = [
  '4445544444554444',
  '3344443334444333',
  '2333443233443322',
  '1223342123332232',
  '0122331012321231',
  '.012320.01210221',
  '..0120...010.010',
  '...00.....0...0.',
];
export const turfSide = (tones, fringe = FRINGE) => (rand) => {
  const soil = paintSoil(rand);
  return (x, y) => {
    const leaf = fringe[y]?.[x] ?? '.';
    if (leaf !== '.') return shade(tones[Number(leaf)], 0.96 + rand() * 0.08);
    const shadow = fringe[y - 1]?.[x] === '0' ? 0.56 : fringe[y - 2]?.[x] === '0' ? 0.8 : 1;
    return soil(x, y, shadow);
  };
};

// Рисунок по строкам из символов: буква — цвет из ink, точка — пусто. Нижняя строка — нижний край плитки
export const paintRows = (rows, ink) => () => (x, y) => {
  const rgb = ink[rows[y + rows.length - 16]?.[x]];
  return rgb === undefined ? [0, 0, 0, 0] : [rgb >> 16, (rgb >> 8) & 255, rgb & 255, 255];
};
