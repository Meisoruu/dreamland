// Блоки биомов: земли, деревья и растения. Свойства описаны здесь, таблицы по номерам собирает blocks.js,
// добычу — items.js, звуки — sound-logic.js. Порядок ключей = порядок номеров: новые — только в конец.
import { F, IDs, flowers } from './farm-data.js';

//   tiles — плитки: верх, бок, низ;          soil — держит растения и поддаётся мотыге;
//   tuft — пучки травы, что растут на дёрне;  sand — сыплется, на нём растёт кактус;
//   log, leaf — ствол и листва;               hard, tool — добыча; drop — что выпадает (нет — сам блок);
//   sound — материал звука.
const turf = (title, tile, tuft, sound = 'grass') =>
  ({ title, tiles: [`${tile}_top`, `${tile}_side`, 'dirt'], soil: true, tuft, hard: 0.6, tool: 'shovel', drop: 'dirt', sound });
const clay = (title, tile) => ({ title, tiles: [tile], hard: 0.8, tool: 'shovel', sound: 'dirt' });
const log = (title, tile) => ({ title, tiles: [`${tile}_top`, `${tile}_side`], bottom: `${tile}_top`, log: true, hard: 2, tool: 'axe', sound: 'wood' });
const leaf = (title, tiles) => ({ title, tiles, leaf: true, hard: 0.2, sound: 'leaves' });

export const grounds = {
  rooted_dirt: { title: 'Земля с корнями', tiles: ['rooted_top', 'rooted_dirt'], soil: true, hard: 0.6, tool: 'shovel', sound: 'dirt' },
  snowy_grass: { ...turf('Земля под снегом', 'snow', 'frost_tuft', 'wool'), tiles: ['snow', 'snow_side', 'dirt'] },
  snow: { title: 'Снег', tiles: ['snow'], hard: 0.3, tool: 'shovel', sound: 'wool' },
  ice: { title: 'Лёд', tiles: ['ice'], hard: 0.5, tool: 'pickaxe', sound: 'glass' },
  podzol: turf('Лесная подстилка', 'podzol', null, 'dirt'),
  dry_grass: turf('Сухая трава', 'dry', 'dry_tuft'),
  bog_grass: turf('Болотный дёрн', 'bog', 'sedge'),
  mud: { title: 'Ил', tiles: ['mud'], soil: true, hard: 0.5, tool: 'shovel', sound: 'dirt' },
  red_sand: { title: 'Красный песок', tiles: ['red_sand'], sand: true, hard: 0.5, tool: 'shovel', sound: 'sand' },
  clay_red: clay('Красная глина', 'clay_red'),
  clay_orange: clay('Рыжая глина', 'clay_orange'),
  clay_pale: clay('Светлая глина', 'clay_pale'),
  birch_log: log('Берёзовое бревно', 'birch'),
  spruce_log: log('Еловое бревно', 'spruce'),
  acacia_log: log('Бревно акации', 'acacia'),
  birch_leaves: leaf('Листва берёзы', ['birch_leaves']),
  spruce_leaves: leaf('Хвоя', ['spruce_leaves']),
  snowy_leaves: leaf('Хвоя под снегом', ['snow_leaves_top', 'snow_leaves_side', 'spruce_leaves']),
  acacia_leaves: leaf('Листва акации', ['acacia_leaves']),
  willow_leaves: leaf('Листва ивы', ['acacia_leaves', 'willow_leaves', 'acacia_leaves']),
};

// Растения: название, прицельная коробка (в шестнадцатых блока) и где ещё растут, кроме обычной земли.
// Рисунок каждого — плитка bloom_<имя>, кувшинка лежит на воде
export const plants = {
  steppe_grass: ['Степная трава', [2, 0, 2, 14, 14, 14]],
  dead_bush: ['Сухой куст', [3, 0, 3, 13, 12, 13], 'sand'],
  reeds: ['Камыш', [3, 0, 3, 13, 16, 13], 'sand'],
  lavender: ['Лаванда', [3, 0, 3, 13, 13, 13]],
  tulip: ['Тюльпан', [5, 0, 5, 11, 12, 11]],
  fly_agaric: ['Мухомор', [4, 0, 4, 12, 10, 12]],
  lily_pad: ['Кувшинка', [1, -2, 1, 15, -1, 15], 'water'],
};
const POTTED = ['lavender', 'tulip']; // эти цветы можно посадить в горшок

// Добавляет блоки в общий список (после всех прежних) → { имя: номер }
export function installLand(blocks, tile, models, def) {
  const LAND = {};
  for (const [name, b] of Object.entries(grounds)) {
    const [top, side = top, bottom = b.bottom ?? side] = b.tiles;
    LAND[name] = blocks.length;
    def(LAND[name], name, b.title, b.leaf ? 'cutout' : 'solid', top, side, bottom);
  }
  for (const [name, [title, box, on]] of Object.entries(plants)) {
    const id = LAND[name] = blocks.length, art = `bloom_${name}`;
    IDs[name] = [id];
    F[id] = { item: name, state: 0, plant: true, flower: on !== 'water', on };
    def(id, name, title, 'cutout', art);
    models[id] = [{ box, tiles: Array(6).fill(tile[art]), farmUV: true }];
  }
  for (const name of POTTED) {
    const id = blocks.length, state = IDs.pot.length, empty = IDs.pot[0];
    flowers[name] = plants[name][0]; // порядок цветов = порядок горшков
    IDs.pot.push(id);
    F[id] = { item: 'pot', state, potted: name };
    def(id, `pot_${state}`, blocks[empty].title, 'cutout', 'terracotta');
    models[id] = [...models[empty], { box: [5, 6, 5, 11, 14, 11], tiles: Array(6).fill(tile[`pot_${name}`]), farmUV: true }];
  }
  return LAND;
}
