// Независимый от DOM справочник для воркеров, клиента и сервера.
export const F = [],
  IDs = {},
  base = [],
  crops = {
    wheat: [7, 'seeds', 'Пшеница'],
    carrot: [5, 'carrot', 'Морковь'],
    potato: [5, 'potato', 'Картофель'],
    tomato: [6, 'tomato_seed', 'Помидор'],
  };
export const flowers = { daisy: 'Ромашка', poppy: 'Мак', cornflower: 'Василёк', sunflower: 'Подсолнух' };
export const goods = {
  seeds: ['Семена пшеницы', 0, 0, '#c9a547'],
  tomato_seed: ['Семена помидора', 0, 0, '#e09368'],
  wheat: ['Пшеница', 0, 0, '#eab742'],
  carrot: ['Морковь', 3, 2, '#eb7b23'],
  potato: ['Картофель', 2, 1, '#b78141'],
  tomato: ['Помидор', 3, 1, '#e74a30'],
  baked_potato: ['Печёный картофель', 6, 5, '#f6c572'],
  bread: ['Хлеб', 5, 6, '#d89342'],
  berries: ['Ягоды', 2, 1, '#9c275d'],
  mutton: ['Сырая баранина', 2, 1, '#d75a6c'],
  beef: ['Сырая говядина', 3, 1, '#a63748'],
  chicken: ['Сырая курица', 2, 1, '#f4b39a'],
  roast_mutton: ['Жареная баранина', 6, 6, '#a7502b'],
  roast_beef: ['Жареная говядина', 8, 7, '#813522'],
  roast_chicken: ['Жареная курица', 6, 5, '#ce6b24'],
  egg: ['Яйцо', 0, 0, '#fff4d5'],
  fried_egg: ['Жареное яйцо', 4, 3, '#fffcef'],
  milk: ['Молоко', 3, 3, '#fff9db'],
  soup: ['Овощной суп', 8, 7, '#ef8936'],
  salad: ['Салат', 5, 3, '#86c740'],
  apple: ['Яблоко', 4, 2, '#cb2730'],
  pie: ['Яблочный пирог', 8, 8, '#f3ac48'],
  bucket: ['Деревянное ведро', 0, 0, '#694223'],
  iron_bucket:['Железное ведро',0,0,'#585962'],lava_bucket:['Ведро лавы',0,0,'#ff7822'],
  water_bucket: ['Ведро воды', 0, 0, '#4da6ef'],
  leather: ['Кожа', 0, 0, '#ae6237'],
  feather: ['Перо', 0, 0, '#deddd6'],
  fertilizer: ['Удобрение', 0, 0, '#846040'],
};
export const cook = {
  iron_ore: 'iron_ingot',
  copper_ore: 'copper_ingot',
  gold_ore: 'gold_ingot',
  potato: 'baked_potato',
  beef: 'roast_beef',
  mutton: 'roast_mutton',
  chicken: 'roast_chicken',
  egg: 'fried_egg',
  sand: 'glass',
  red_sand: 'glass',
};
export const fuels = { coal: 80, planks: 16, stick: 5, log: 30, birch_log: 30, spruce_log: 30, acacia_log: 30, hay: 20 };
export const titles = {
  hay: 'Тюк сена',
  barrel: 'Бочка',
  composter: 'Компостер',
  trough: 'Кормушка',
  pot: 'Цветочный горшок',
  scarecrow: 'Чучело',
  wood_hoe: 'Деревянная мотыга',
  stone_hoe: 'Каменная мотыга',
};
export const recipes = Object.entries({
  wood_hoe: { stick: 2, planks: 2 },
  stone_hoe: { stick: 2, cobblestone: 2 },
  iron_bucket:{iron_ingot:3},
  bucket: { planks: 3, stick: 1 },
  hay: { wheat: 9 },
  wheat: { hay: 1 },
  barrel: { planks: 6, stick: 2 },
  composter: { planks: 5 },
  trough: { wood_slab: 3, stick: 2 },
  pot: { cobblestone: 3 },
  scarecrow: { hay: 2, stick: 3 },
  bread: { wheat: 3 },
  salad: { tomato: 2, carrot: 1 },
  soup: { carrot: 1, baked_potato: 1, tomato: 1 },
  pie: { apple: 2, milk: 1, wheat: 2, egg: 1 },
  tomato_seed: { tomato: 1 },
}).map(([id, needs]) => ({
  id,
  station: 'workbench',
  title: titles[id] || goods[id][0],
  out: { id, n: id === 'wheat' ? 9 : id === 'tomato_seed' ? 2 : 1 },
  needs: Object.entries(needs),
}));
export function installFarm(blocks, tile, models, def) {
  function reg(item, title, parts, props = {}, place = false) {
    const id = blocks.length,
      state = (IDs[item] ??= []).length;
    if (id >= 255) throw Error('Палитра региона заполнена');
    IDs[item].push(id);
    if (place) base.push(id);
    F[id] = { item, state, ...props };
    const face = (t) => (Array.isArray(t) ? t : [t, t, t]);
    const [side, top, bottom = top] = face(parts[0][6]);
    def(id, state ? item + '_' + state : item, title, 'cutout', top, side, bottom);
    models[id] = parts.map(([x, y, z, X, Y, Z, t]) => {
      const [s, u, d = u] = face(t);
      return { box: [x, y, z, X, Y, Z], tiles: [s, s, d, u, s, s].map((k) => tile[k]), farmUV: true };
    });
  }
  for (let wet = 0; wet < 2; wet++)
    reg(
      'soil',
      'Грядка',
      [[0, 0, 0, 16, 15, 16, [wet ? 'wetWall' : 'soilWall', wet ? 'moist' : 'loam', wet ? 'wetWall' : 'soilWall']]],
      { soil: true, wet },
    );
  for (const [crop, [count, seed, title]] of Object.entries(crops))
    for (let i = 0; i < count; i++) {
      const t = i / (count - 1),
        y = 2 + t * (crop === 'wheat' ? 12 : crop === 'tomato' ? 11 : 7),
        ripe = i === count - 1,
        parts = [];
      if (crop === 'wheat') {
        for (const [x, z, dy] of [
          [4, 4, 0],
          [10, 3, 1],
          [7, 10, 2],
          [12, 11, 0],
        ]) {
          parts.push([x, -1, z, x + 1, y - dy * t, z + 1, ripe ? 'grain' : 'stem']);
          if (t > 0.45)
            parts.push([
              x - 0.5,
              y - dy * t - 2,
              z - 0.5,
              x + 1.5,
              y - dy * t + 1,
              z + 1.5,
              t > 0.75 ? 'grain' : 'sprout',
            ]);
        }
      } else {
        const h = y * 0.55,
          r = 1 + t * 5;
        parts.push(
          [7, -1, 7, 9, y, 9, 'stem'],
          [8 - r, h, 6, 8, h + 1.4, 9, 'sprout'],
          [8, h + 1, 7, 8 + r, h + 2, 10, 'stem'],
          [6, y - 1, 8, 9, y, 8 + r, 'sprout'],
        );
        if (t >= 0.5)
          for (const [x, z, k] of [
            [4, 6, 0],
            [9, 9, 2],
          ]) {
            const b = crop === 'tomato' ? h - 1 + k : -1;
            parts.push([
              x,
              b,
              z,
              x + 3,
              b + 3 * t + 1,
              z + 3,
              crop === 'tomato' ? (ripe ? 'berry' : t > 0.7 ? 'root' : 'sprout') : crop === 'carrot' ? 'root' : 'tuber',
            ]);
          }
      }
      reg('crop_' + crop, title, parts, { crop, seed, ripe, plant: true });
    }
  const bloom = (name, h = 10) => [
    [7, 0, 7, 9, h, 9, 'stem'],
    [4, h * 0.45, 7, 8, h * 0.45 + 1, 9, 'sprout'],
    [5, h, 5, 11, h + 2, 11, { daisy: 'petal', cornflower: 'bluepetal', poppy: 'poppyRed', sunflower: 'sun' }[name]],
    [7, h + 2, 7, 9, h + 3, 9, name === 'sunflower' ? 'disk' : 'grain'],
  ];
  for (const [name, title] of Object.entries(flowers))
    reg(name, title, bloom(name, name === 'sunflower' ? 13 : 8), { plant: true, flower: true }, true);
  for (const [name, title, h] of [
    ['tall_grass', 'Высокая трава', 12],
    ['fern', 'Папоротник', 7],
    ['bush', 'Ягодный куст', 9],
  ]) {
    const p = [
      [4, 0, 6, 5, h - 2, 8, 'stem'],
      [8, 0, 8, 9, h, 10, 'sprout'],
      [11, 0, 5, 12, h - 3, 7, 'stem'],
    ];
    if (name !== 'tall_grass') p.push([2, 3, 5, 14, 6, 9, 'stem'], [6, 4, 2, 10, 7, 14, 'sprout']);
    if (name === 'bush') p.push([4, 5, 4, 6, 7, 6, 'berry'], [9, 6, 10, 11, 8, 12, 'berry']);
    for (const part of p)
      part[6] = part[6] === 'berry' ? 'fruit' : name === 'fern' ? 'frond' : name === 'bush' ? 'shrub' : 'wild';
    reg(name, title, p, { plant: true }, true);
  }
  const bind = (y, t) => [0.8, y, 0.8, 15.2, y + 1, 15.2, t];
  reg('hay', titles.hay, [[1, 0, 1, 15, 16, 15, ['haySide', 'hayEnd']], bind(3, 'twine'), bind(12, 'twine')], {}, true);
  reg(
    'barrel',
    titles.barrel,
    [
      [1, 0, 1, 15, 16, 15, ['cask', 'lid']],
      bind(2, 'band'),
      bind(12, 'band'),
      [3, 16, 3, 13, 16.1, 13, 'lid'],
      [7, 8, 15, 9, 10, 16, 'tap'],
    ],
    {},
    true,
  );
  for (const item of ['composter', 'trough'])
    for (let n = 0; n <= 4; n++) {
      const h = item === 'trough' ? 7 : 15,
        z = h === 7 ? 4 : 1;
      const board = h === 7 ? 'cedar' : 'slats';
      const p = [
        [1, 0, z, 15, 2, 16 - z, board],
        [1, 2, z, 15, h, z + 1, board],
        [1, 2, 15 - z, 15, h, 16 - z, board],
        [1, 2, z + 1, 2, h, 15 - z, board],
        [14, 2, z + 1, 15, h, 15 - z, board],
      ];
      if (n) p.push([2, 2, z + 1, 14, 2 + ((h - 2) * n) / 4, 15 - z, h === 7 ? 'feed' : 'compost']);
      reg(item, titles[item], p, {}, !n);
    }
  for (const flower of [null, ...Object.keys(flowers)]) {
    const p = [
      [5, 0, 5, 11, 5, 11, 'terracotta'],
      [4, 4, 4, 12, 6, 12, 'glaze'],
      [5, 6, 5, 11, 6.2, 11, 'humus'],
    ];
    if (flower) p.push(...bloom(flower, 6).map(([x, y, z, X, Y, Z, t]) => [x, y + 6, z, X, Y + 6, Z, t]));
    reg('pot', titles.pot, p, { potted: flower }, !flower);
  }
  reg(
    'scarecrow',
    titles.scarecrow,
    [
      [7, 0, 7, 9, 16, 9, 'pole'],
      [3, 9, 4, 13, 16, 12, 'smock'],
      [3, 12, 3.8, 13, 13, 12.2, 'twine'],
    ],
    {},
    true,
  );
  for (let n = 0; n < 3; n++)
    reg(
      'scarecrow',
      titles.scarecrow,
      [
        [0, 1, 7, 16, 3, 9, 'pole'],
        [4, 0, 4, 12, 4, 12, 'scarf'],
        [4, 4, 4, 12, 12, 12, 'sacking'],
        [1, 12, 2, 15, 13, 14, 'brim'],
        [4, 13, 4, 12, 16, 12, 'crown'],
        [5, 8, 12, 6, 10, 13, 'stitch'],
        [10, 8, 12, 11, 10 - n * 0.5, 13, 'stitch'],
        [6, 5 + n, 12, 10, 6 + n, 13, 'stitch'],
        [7, 7, 12, 9, 8, 14, 'root'],
      ],
      { top: true },
    );
}
