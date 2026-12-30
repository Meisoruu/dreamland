// Оригинальные плитки для фермы. Каждый рисунок занимает 16×16 текселей.
// Контуры объёмных деталей продолжаются в той же шкале, что и блоки мира.
export const farmPalette = {
  loam: 0x97613b,
  moist: 0x67432f,
  soilWall: 0x825336,
  wetWall: 0x503424,
  haySide: 0xdca33a,
  hayEnd: 0xe9b641,
  twine: 0x996031,
  cask: 0x985434,
  lid: 0xa76437,
  band: 0x494653,
  tap: 0xcf8939,
  slats: 0x9b603e,
  cedar: 0xb76e42,
  compost: 0x65502b,
  feed: 0xc89243,
  terracotta: 0xb85538,
  glaze: 0xe8814c,
  humus: 0x512e24,
  pole: 0x8d542e,
  smock: 0x397880,
  scarf: 0xb53936,
  sacking: 0xe5ac55,
  stitch: 0x38232b,
  brim: 0xb77932,
  crown: 0x956129,
  grain: 0xffce47,
  stem: 0x5c922e,
  sprout: 0x8ec942,
  root: 0xee7124,
  tuber: 0xc19757,
  berry: 0xe4382a,
  petal: 0xfff7da,
  poppyRed: 0xde2936,
  bluepetal: 0x456bdd,
  sun: 0xffb727,
  disk: 0x653422,
  frond: 0x397e42,
  shrub: 0x538537,
  wild: 0x79a83a,
  fruit: 0x992e57,
};
function detail(name, x, y, r) {
  const a = Math.abs(x - 7),
    b = Math.abs(y - 7),
    salt = r();
  switch (name) {
    case 'loam':
    case 'moist':
      return [-34, -9, 22, 14][x % 4] + (salt < 0.1 ? 19 : salt > 0.92 ? -18 : 0);
    case 'soilWall':
    case 'wetWall':
      return y < 3 ? [-25, 4, 17, 9][x % 4] : y === 3 ? -24 : (x + 3 * y) % 7 === 1 ? 13 : -5;
    case 'haySide':
      return [6, -10, 24, 0, -23, 9, 18, -11][(y + ((x + 3 * y) % 14 === 0 ? 1 : 0)) % 8] + (salt < 0.1 ? 32 : 0);
    case 'hayEnd':
      return (x + 3 * y) % 7 === 0 ? -39 : salt < 0.22 ? 31 : (x % 3) * 9 - 4;
    case 'twine':
      return (x + y * 2) % 3 === 0 ? -31 : 25;
    case 'band':
      return x % 5 === 2 ? 42 : y % 2 === 0 ? 9 : -9;
    case 'tap':
      return x === 7 ? 49 : -17;
    case 'cask':
      return x % 4 === 0 ? -38 : x % 4 === 1 ? 24 : Math.sin(y * 0.56 + x) * 10 + (salt < 0.09 ? -21 : 4);
    case 'lid':
      return Math.max(a, b) >= 6 ? -45 : y % 4 === 1 ? -25 : y % 4 === 2 ? 19 : (x * 7 + y) % 15 === 1 ? 26 : 0;
    case 'slats':
    case 'cedar': {
      const w = name === 'slats' ? 5 : 4;
      if ((x === 2 || x === 13) && y % w === 2) return -59;
      if (y % w === 0) return -37;
      if (y % w === 1) return 26;
      return ((x + Math.floor(y / 2)) % 8 < 4 ? 10 : -8) + (salt < 0.12 ? -26 : 0);
    }
    case 'feed':
      return (x + y * 2) % 4 < 2 ? 34 : salt < 0.4 ? -44 : -9;
    case 'compost':
    case 'humus':
      return salt < 0.12 ? 49 : salt > 0.8 ? -26 : (x + y) % 3 === 1 ? 12 : -5;
    case 'terracotta':
      return y === 6 ? 26 : y > 8 ? -17 : x === 6 ? 19 : 0;
    case 'glaze':
      return x % 3 === 1 ? -26 : 21;
    case 'pole':
      return (x + y * 4) % 5 === 2 ? 23 : -9;
    case 'smock':
      return x === 7 || x === 8 ? -39 : (x % 4 < 2 ? 19 : -7) + (y % 4 === 1 ? 12 : -7);
    case 'sacking':
      return (x % 2 ? 6 : -9) + (y % 3 ? 6 : -13) + (salt < 0.1 ? 22 : 0);
    case 'scarf':
      return (x + y) % 4 === 1 ? 33 : -6;
    case 'brim':
    case 'crown':
      return (x + 2 * y) % 4 === 1 ? 26 : y === 9 ? -28 : -6;
    case 'stitch':
      return x % 2 ? -8 : 6;
    case 'root':
    case 'tuber':
      return x === 7 && y === 7 ? 39 : y === 9 ? -27 : salt < 0.15 ? -21 : 6;
    case 'fruit':
    case 'berry':
      return x === 7 && y === 7 ? 55 : (x < 8 ? 13 : -9) + (y < 8 ? 14 : -18);
    case 'grain':
      return (x + y) % 2 === 1 ? 23 : -27;
    case 'frond':
    case 'shrub':
    case 'sprout':
    case 'wild':
    case 'stem':
      return x === 7 || y === 7 ? 22 : (x + y) % 3 === 1 ? -25 : 8;
    case 'disk':
      return (x + y) % 2 === 1 ? 21 : -13;
    default:
      return a + b < 3 ? -19 : (x + y) % 3 === 1 ? 19 : 1;
  }
}
export const farmPainters = Object.fromEntries(
  Object.entries(farmPalette).map(([name, rgb]) => [
    name,
    (rand) => (x, y) => {
      const v = Math.round(detail(name, x, y, rand) + rand() * 16 - 8);
      return [(rgb >> 16) + v, ((rgb >> 8) & 255) + v, (rgb & 255) + v, 255];
    },
  ]),
);
