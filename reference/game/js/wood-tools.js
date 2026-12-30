// Деревянные инструменты: форма, посадка в руке и анимации — от каменных, головка вырезана из светлого дерева.
const TWIN = { wood_axe: 'stone_axe', wood_pickaxe: 'stone_pickaxe', wood_shovel: 'stone_shovel', wood_hoe: 'stone_hoe' };

// Каменный близнец деревянного инструмента; остальные предметы — как есть
export const likeStone = (id) => (id?.startsWith('iron_') && id !== 'iron_bucket' && id !== 'iron_ingot' ? 'stone_' + id.slice(5) : Object.hasOwn(TWIN, id) ? TWIN[id] : id);
export const woodTwin = (stoneId) => Object.keys(TWIN).find((id) => TWIN[id] === stoneId) ?? null;

// Головка занимает в текстуре левые 70 точек ниже кожаной обмотки; рукоять, кожу и верёвку не трогаем
const HEAD = { width: 70, top: 39 };
// Полосы текстуры сверху вниз: где кончается и из каких оттенков (тёмный → светлый)
const BANDS = [
  { end: 52, tones: ['#946a39', '#a77a44', '#b68950', '#c4985e'] },  // освещённые грани
  { end: 64, tones: ['#553a20', '#654727', '#73512d', '#805d34'] },  // грани в тени и посадочное место
  { end: 75, tones: ['#cda468', '#dfbd80', '#ebcf95', '#f5e0ae'] },  // срез по кромке
  { end: 128, tones: ['#74502b', '#8a6034', '#9b6f3d', '#ab7e49'] }, // плоскость головки
];
const RING = '#5b3c1f', KNOT = '#472d16';
const KNOTS = [[17, 90], [47, 109], [30, 122]];
const rgb = (hex) => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16));

function noise(x, y) {
  let h = Math.imul(x, 374761393) ^ Math.imul(y, 668265263);
  h = Math.imul(h ^ (h >>> 13), 1274126177);
  return ((h ^ (h >>> 16)) >>> 0) / 4294967296;
}

// Перекрасить головку в дерево прямо в точках текстуры 128×128 (RGBA).
// У лопаты волокна идут вдоль полотна, у остальных — вдоль головки.
export function carveWood(data, width, stoneId) {
  const upright = stoneId === 'stone_shovel';
  for (let v = HEAD.top; v < 128; v++) {
    const band = BANDS.find((b) => v < b.end);
    const face = band.end === 128;
    for (let u = 0; u < HEAD.width; u++) {
      const turn = upright && face;
      let along = turn ? v : u, across = turn ? u : v;
      let knot = 9;
      if (face) for (const [ku, kv] of KNOTS) {
        const a = along - (turn ? kv : ku), c = across - (turn ? ku : kv);
        const r = Math.hypot(a / 1.7, c);
        knot = Math.min(knot, r);
        if (r < 7) across += Math.sign(c) * Math.round((7 - r) * 0.45); // волокна обтекают сучок
      }
      const wave = Math.round(Math.sin(along / 13 + across / 8) * 1.3);
      const row = across + wave;
      const streak = noise(Math.floor((along + noise(row, 5) * 9) / 9), row); // длинные штрихи
      const tone = Math.min(3, Math.floor(streak * 0.75 * 4 + noise(along, across + 200) * 1.1));
      let color = band.tones[tone];
      if (face && row % 7 === 0 && noise(Math.floor(along / 6), row + 90) > 0.22) color = RING;
      if (knot < 1.6) color = KNOT;
      else if (knot < 2.6) color = RING;
      const i = (v * width + u) * 4;
      [data[i], data[i + 1], data[i + 2]] = rgb(color);
    }
  }
}
