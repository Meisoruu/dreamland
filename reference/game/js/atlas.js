// Размеры текстурного атласа. Отдельный файл без three.js: его читает и воркер сборки чанков.
export const TILE_PX = 32;
export const ATLAS_COLS = 8;
export const ATLAS_ROWS = 32; // 256 мест: больше не даст TILE_OF (номер плитки — байт). Порядок в blocks.js

// Биты по часовой стрелке от верхнего края рисунка. На гравии могут встретиться оба материала.
// Сохраняем направление волн на песке. У остальных поверхностей экономим места поворотами UV.
export const EDGES = { sand: [], gravel: [], dirt: [] };
export const EDGE_TILES = [];
const rotate = m => ((m << 1) & 15) | (m >> 3);
for (const [base, choices] of Object.entries(EDGES)) {
  for (let grass = 0; grass < 16; grass++) for (let sand = 0; sand < (base === 'gravel' ? 16 : 1); sand++) {
    if (!(grass | sand) || (grass & sand) || choices[grass | (sand << 4)]) continue;
    const name = `${base}_rim_${grass}_${sand}`;
    EDGE_TILES.push({ name, base, grass, sand });
    let g = grass, s = sand;
    const fixed = base === 'sand' || (!grass && (sand === 5 || sand === 10));
    for (let turns = 0; turns < (fixed ? 1 : 4); turns++) {
      choices[g | (s << 4)] ??= { name, turns };
      g = rotate(g);
      s = rotate(s);
    }
  }
}

// На песке старшие четыре бита — трава по диагонали (начиная с правого верхнего угла).
// Угол имеет значение только между двумя свободными сторонами.
for (let grass = 0; grass < 16; grass++) {
  for (let corners = 1; corners < 16; corners++) {
    if ((corners | rotate(corners)) & grass) continue;
    const name = `sand_curve_${grass}_${corners}`;
    EDGE_TILES.push({ name, base: 'sand', grass, sand: 0, corners });
    EDGES.sand[grass | (corners << 4)] = { name, turns: 0 };
  }
}

// На узкой гравийной полосе песок с двух сторон может примыкать к повороту луга.
// Канонический рисунок — песок слева и справа, повороты полосы используют те же плитки.
export const STRIP_CORNERS = { 5: [], 10: [] };
for (const corners of [1, 2, 4, 8, 5]) {
  const name = `gravel_curve_${corners}`;
  EDGE_TILES.push({ name, base: 'gravel', grass: 0, sand: 10, corners });
  let mask = corners;
  const count = corners === 5 ? 4 : 2;
  for (let turns = 0; turns < count; turns++) {
    STRIP_CORNERS[turns % 2 ? 5 : 10][mask] ??= { name, turns };
    mask = rotate(mask);
  }
}
