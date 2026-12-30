// Stable order after water_falling. Models use sixteenths of a voxel.
export const rocks = {
  limestone: ['Известняк', 0xbdb59e],
  granite: ['Гранит', 0x966e61],
  slate: ['Глубинный сланец', 0x414956],
  basalt: ['Базальт', 0x38323b],
  clay: ['Глина', 0x88959f],
  copper_ore: ['Медная руда', 0x62ad91, 0x99847a],
  iron_ore: ['Железная руда', 0xe9b699, 0x807b79],
  gold_ore: ['Золотая руда', 0xffca42, 0x454854],
  abyss_ore: ['Ночная руда', 0xca85ff, 0x322c40],
  magma: ['Магматическая порода', 0xf25a17, 0x3f323a],
  lava: ['Лава', 0xff7212],
  lava_run: ['Поток лавы', 0xff7212],
  lava_thin: ['Край лавы', 0xff7212],
};
export const shapes = {
  crystal: [
    'Лазурный кристалл',
    0x62daff,
    [
      [1, 0, 3, 5, 8, 8],
      [5, 0, 5, 11, 15, 11],
      [7, 15, 7, 10, 16, 10],
      [10, 0, 9, 15, 10, 14],
    ],
  ],
  amethyst: [
    'Аметист',
    0xb496ff,
    [
      [3, 6, 4, 8, 16, 9],
      [8, 1, 7, 13, 16, 12],
    ],
  ],
  roots: [
    'Корешки',
    0x628447,
    [
      [3, 2, 2, 5, 16, 4],
      [6, 9, 4, 9, 16, 8],
      [10, 5, 9, 12, 16, 11],
    ],
  ],
  rail: [
    'Старые рельсы',
    0x766663,
    [
      [0, 0, 2, 16, 1, 5, 'planks'],
      [0, 0, 11, 16, 1, 14, 'planks'],
      [3, 1, 0, 5, 2, 16],
      [11, 1, 0, 13, 2, 16],
    ],
  ],
  lantern: [
    'Погасший фонарь',
    0xb29760,
    [
      [7, 10, 7, 9, 16, 9],
      [4, 8, 4, 12, 11, 12],
      [5, 3, 5, 11, 8, 11, 'basalt'],
      [4, 1, 4, 12, 3, 12],
    ],
  ],
};
shapes.rail_x = [
  'Старые рельсы поперёк',
  0x766663,
  shapes.rail[2].map(([x, y, z, a, b, c, t]) => [z, y, x, c, b, a, t]),
];
shapes.web = [
  'Паутина',
  0xa4a6af,
  Array.from({ length: 8 }, (_, i) => [i * 2, i * 2, 7, i * 2 + 2, i * 2 + 2, 8]).concat([
    [0, 7, 7, 16, 8, 8],
    [7, 0, 7, 8, 16, 8],
  ]),
];
shapes.pick = [
  'Старая кирка',
  0x635c55,
  [
    [7, 0, 7, 9, 12, 9, 'log_side'],
    [1, 11, 6, 15, 14, 10],
    [0, 9, 6, 3, 11, 10],
    [13, 9, 6, 16, 11, 10],
  ],
];
// Append only: existing block IDs are persisted in region files.
export const palette = { ...rocks, ...shapes,
  lava_edge: ['Тонкий край лавы', 0xff7212],
  lava_falling: ['Падающая лава', 0xff7212],
  obsidian: ['Обсидиан', 0x302238],
  cobblestone: ['Булыжник', 0x77797c],
};
// Булыжник: округлые камни разного тона, между ними тёмные щели; сверху-слева светлее. Края плитки сходятся
function cobbles(r) {
  const stones = [];
  for (let row = 0; row < 4; row++)
    for (let i = 0; i < 3; i++)
      stones.push([(i + (row % 2) * 0.5 + 0.25 + (r() - 0.5) * 0.35) * 5.33, (row + 0.5 + (r() - 0.5) * 0.4) * 4, 0.8 + r() * 0.34]);
  const near = (d) => d - Math.round(d / 16) * 16;
  return (x, y) => {
    let a = 99, b = 99, best = null;
    for (const s of stones) {
      const dx = near(x + 0.5 - s[0]), dy = near(y + 0.5 - s[1]), d = Math.hypot(dx * 0.82, dy);
      if (d < a) {
        b = a;
        a = d;
        best = [dx, dy, s[2]];
      } else if (d < b) b = d;
    }
    const gap = b - a < 0.75;
    const k = gap ? 0.5 + r() * 0.08 : best[2] * (1 - (best[0] + best[1]) * 0.035) + (r() - 0.5) * 0.07;
    return [122 * k, 124 * k, 127 * k, 255];
  };
}
export const painters = Object.fromEntries(
  Object.entries(palette).map(([name, [, color, host]]) => [
    name,
    name === 'cobblestone' ? cobbles : (r) => {
      const seeds = Array.from({ length: 7 }, () => [r() * 16, r() * 16]);
      return (x, y) => {
        let c = color,
          k = 0.79 + r() * 0.33 + 0.06 * Math.sin(y * 1.45 + x * 0.3);
        if (typeof host === 'number') {
          if (!seeds.some(([a, b]) => (a - x) ** 2 + 1.5 * (b - y) ** 2 < 1 + r() * 4)) c = host;
          else if (name === 'copper_ore' && r() < 0.55) c = 0xdf8353;
        }
        if (name.startsWith('lava'))
          c = Math.sin(x * 0.8 + Math.cos(y * 0.83) * 2) + Math.cos(y * 0.6 + x * 0.24) > 0.42 ? 0xffcf39 : 0xf4540b;
        if (name === 'crystal' || name === 'amethyst') k += x % 5 === 1 ? 0.42 : -0.1;
        return [(c >> 16) * k, ((c >> 8) & 255) * k, (c & 255) * k, 255];
      };
    },
  ]),
);
