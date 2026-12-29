// Плитки биомов: земля с корнями, снег, лёд, сухой и болотный дёрн, красные глины, стволы, листва и растения.
// Всё нарисовано кодом, в том же масштабе (16×16), что и остальной мир. Порядок ключей = порядок плиток: новые — в конец.

import { shade, tileNoise, paintSoil, turfTop, turfSide, paintRows } from './paint-kit.js';

// --- Земля с корнями: та же земля, что и везде, по ней — светлые корни (L — свет, M — середина, d — тень) ---
const ROOT = { L: [186, 145, 94], M: [147, 108, 66], d: [70, 47, 28] };
const rooted = (rows, tone) => (rand) => {
  const soil = paintSoil(rand);
  return (x, y) => {
    const c = ROOT[rows[y][x]];
    return c ? shade(c, 0.92 + rand() * 0.14) : soil(x, y, tone);
  };
};
const ROOTS_SIDE = [
  '..LM.....LMd..LM',
  '..LMd....LMd..LM',
  '...LM....LM...LM',
  '...LMd..LMd..LMd',
  '..LMMd..LM...LM.',
  '..LMdLM.LMd.LMd.',
  '.LMd.dLMMd..LM..',
  '.LM....LMd..LMLM',
  'LMd....LM...LMdd',
  'Md.....LMd...LM.',
  'd.....LMLM...dLM',
  '......LMdLM....d',
  '.......Md.dM....',
  '.......d........',
  '................',
  '................',
];
// Сверху: пара корней бежит по земле и продолжается на соседнем блоке
const ROOTS_TOP = [
  '..........LM....',
  '.........LMd....',
  '.........LM.....',
  '........LMd.....',
  '.LM.....LM......',
  'MMdLM..LMd..LMMM',
  'dd.dLMMMd.LMMddd',
  '.....ddLMMMdd...',
  '........dLMd....',
  '..LM.....dLM....',
  '.LMd......LMd...',
  'LMd.......LM..LM',
  'Md.......LMMLMMd',
  'd........LMddd..',
  '........LMd.....',
  '.........LM.....',
];

// --- Стволы ---
const rings = (bark, wood, wood2) => (rand) => (x, y) => {
  const d = Math.hypot(x - 7.5, y - 7.5);
  if (d > 6.8) return shade(bark, 0.9 + rand() * 0.2);
  return shade(Math.floor(d * 0.9) % 2 ? wood2 : wood, 0.93 + rand() * 0.1);
};
// Береста: светлая, с тёмными чёрточками и парой «глазков»
const BIRCH_MARKS = [
  '................',
  '.kkk.......g....',
  'gkkkkg..........',
  '..........gkkk..',
  '...........gkkkg',
  '.....gg.........',
  '..............g.',
  '....gkkkkg......',
  '.....kkkkkg.....',
  '......gg....g...',
  'g..............g',
  'kkg.........gkkk',
  '.........g....gk',
  '...gkkg.........',
  '..gkkkkkg..gg...',
  '................',
];
const birchSide = (rand) => {
  const stain = tileNoise(rand, 4);
  return (x, y) => {
    const m = BIRCH_MARKS[y][x];
    if (m === 'k') return shade([54, 50, 47], 0.85 + rand() * 0.3);
    if (m === 'g') return shade([148, 143, 132], 0.92 + rand() * 0.12);
    return shade(stain(x, y) > 0.66 ? [209, 203, 188] : [231, 227, 215], 0.95 + rand() * 0.07);
  };
};
// Кора: k — трещина, h — светлый край чешуйки, остальное — продольные волокна
const SPRUCE_BARK = [
  '.k...h.k....hk..',
  '.k..h..kh....k..',
  'hk.....k.....kh.',
  '..k...hk..h.k...',
  '..kh...kk...k..h',
  '..k.....k..hk...',
  'h.k..k..k...k.k.',
  '.k...kh.k....kk.',
  '.k..hk..kh...k..',
  '.kh..k.k....hk..',
  'k....k.k.k...k..',
  'k..h.kk..k...kh.',
  '.k....k..kh..k..',
  '.kh...k..k..k...',
  '.k..h.kh.k..kh..',
  '.k....k.k...k...',
];
const ACACIA_BARK = [
  '..k....h.k...h..',
  '..kh.....kh.....',
  '...k...h..k....h',
  'h..kh.....k..k..',
  '....k..k..k..kh.',
  '.h..k..kh.k...k.',
  '....k...k..k..k.',
  'k..h.k..k..kh.k.',
  'kh...k..kh.k...k',
  '.k...kh..k..k..k',
  '.k.h..k..k..kh..',
  '.kh...k.hk...k..',
  '..k...kh..k..k.h',
  '..k.h..k..k...k.',
  '..kh...k..kh..k.',
  '..k....k.k....h.',
];
const bark = (rows, crack, wood, edge) => (rand) => {
  const fibre = Array.from({ length: 16 }, () => 0.9 + rand() * 0.17), tone = tileNoise(rand, 4);
  return (x, y) => {
    const m = rows[y][x];
    if (m === 'k') return shade(crack, 0.88 + rand() * 0.24);
    return shade(m === 'h' ? edge : wood, fibre[x] * (0.88 + tone(x, y) * 0.18 + rand() * 0.08));
  };
};

// --- Листва: пятна трёх оттенков и просветы между ними. hole — доля просветов ---
const crown = ([dark, mid, light], cells = 6, hole = 0.26) => (rand) => {
  const clusters = tileNoise(rand, cells);
  return (x, y) => {
    const n = clusters(x, y) * 0.6 + rand() * 0.4;
    if (n < hole) return [0, 0, 0, 0];
    return shade(n > 0.68 ? light : n < 0.44 ? dark : mid, 0.88 + rand() * 0.24);
  };
};
// Хвоя: короткие косые иголки, между ними темно
const needles = (rand) => (x, y) => {
  const k = (x + y * 3 + (y >> 2) * 5) % 7, n = rand();
  if (n < 0.13) return [0, 0, 0, 0];
  return shade(k < 2 ? [84, 131, 86] : k < 5 ? [49, 93, 62] : [32, 66, 48], 0.86 + rand() * 0.26);
};
// Свисающие ветви ивы: длинные светлые нити
const willow = (rand) => {
  const strand = Array.from({ length: 16 }, () => [rand(), rand() * 6]);
  return (x, y) => {
    const [a, b] = strand[x];
    if (a < 0.16 || (y + b) % 9 < 1.1) return [0, 0, 0, 0];
    return shade(a > 0.7 ? [146, 170, 78] : a > 0.42 ? [108, 143, 62] : [71, 106, 50], 0.88 + ((y + b) % 5) * 0.05 + rand() * 0.1);
  };
};

// --- Снег, лёд, болото, пески и глины ---
const snowPixel = (rand) => {
  const drift = tileNoise(rand, 4);
  return (x, y) => {
    const v = drift(x, y) * 0.75 + rand() * 0.25;
    return shade(v > 0.72 ? [253, 254, 255] : v < 0.3 ? [219, 230, 243] : [238, 244, 250], 0.985 + rand() * 0.02);
  };
};
const SNOW_TONES = [[142, 165, 194], [173, 194, 217], [200, 216, 234], [224, 235, 246], [240, 246, 251], [252, 254, 255]];
const SNOW_FRINGE = [
  '5555555555555555',
  '4455544455544455',
  '3444433344433344',
  '2333322234322233',
  '122212.12321..12',
  '0110.0..0110...0',
  '.0.......0......',
];
// Снег лежит на верхних ветках, снизу — хвоя
const snowCap = (rand) => {
  const base = needles(rand), snow = snowPixel(rand), rim = [5, 4, 5, 6, 4, 3, 4, 5, 6, 5, 4, 4, 6, 5, 3, 4];
  return (x, y) => (y < rim[x] ? snow(x, y) : y === rim[x] ? shade([150, 176, 196], 1) : base(x, y));
};
const snowBranches = (rand) => {
  const base = needles(rand), snow = snowPixel(rand), clump = tileNoise(rand, 5);
  return (x, y) => (clump(x, y) > 0.33 ? snow(x, y) : base(x, y));
};
// Лёд: голубые разводы, пара тонких трещин
const ICE_LINES = [
  '................',
  '..........w.....',
  '.........w......',
  '........ww......',
  '.......w........',
  '......w.........',
  '.....w..........',
  '................',
  '................',
  '.............w..',
  '............w...',
  '.w..........w...',
  '..w........w....',
  '..ww............',
  '....w...........',
  '................',
];
const ice = (rand) => {
  const depth = tileNoise(rand, 4), frost = tileNoise(rand, 8);
  return (x, y) => {
    if (ICE_LINES[y][x] === 'w') return shade([190, 220, 242], 0.98 + rand() * 0.03);
    const v = depth(x, y) * 0.7 + frost(x, y) * 0.3;
    return shade(v > 0.62 ? [163, 203, 234] : v < 0.36 ? [138, 183, 223] : [150, 194, 229], 0.98 + rand() * 0.03);
  };
};
const mud = (rand) => {
  const wet = tileNoise(rand, 4), lump = tileNoise(rand, 8);
  return (x, y) => {
    const w = wet(x, y);
    if (w > 0.74) return shade([87, 73, 57], 0.94 + rand() * 0.1); // подсохшие кочки
    return shade([76, 61, 47], 0.8 + lump(x, y) * 0.34 + rand() * 0.07);
  };
};
const RED_SAND = [193, 104, 55];
// Обожжённая солнцем глина: тонкие волнистые прослойки
const clay = (rgb) => (rand) => {
  const vein = Array.from({ length: 16 }, () => 0.93 + rand() * 0.13), blot = tileNoise(rand, 4);
  return (x, y) => {
    const row = (y + Math.round(Math.sin(((x + 0.5) / 16) * Math.PI * 2) * 1.2) + 16) % 16;
    return shade(rgb, vein[row] * (0.95 + blot(x, y) * 0.09) * (0.97 + rand() * 0.06));
  };
};

const PODZOL_FRINGE = [
  '4354435443544354',
  '3243324332433243',
  '2132213221322132',
  '101.10021.0211.0',
  '.0...0.0...0....',
];

// --- Растения: по строкам, от верхушки к земле ---
const DRY = { l: 0xdcc071, s: 0xc5a14d, g: 0xa27e36, G: 0x755827, w: 0xe8cf88 };
const SEDGE = { l: 0x8fa055, s: 0x6d8443, g: 0x4b6535, G: 0x304626, b: 0x6f4527, B: 0x4a2c19, c: 0xa3703f };
const FROST = { l: 0xffffff, s: 0xdcebf4, g: 0x9fb8b4, G: 0x6d8b84 };
const WOOD = { a: 0x53381f, b: 0x7d5630, c: 0xa87a47 };
const GREEN = { l: 0xc0e65a, s: 0x94cd38, g: 0x61a52d, G: 0x36772a };

const sprites = {
  bloom_steppe_grass: [[
    '.....w......w...',
    '..w..wl....wl...',
    '..wl.ll.w..ll.w.',
    '...l..l.wl.l.wl.',
    '...ll.s..l.l.l..',
    'w...l.s..l.s.l..',
    'wl..s..s.s.s.s.w',
    '.l..s..s.s.s.swl',
    '.ls..s.s.sg.gs.l',
    '..s..s.gsg..g.l.',
    '..gs.g.gsg.gs.s.',
    's..g.gsggg.g.gs.',
    '.s.ggsgggggggg.s',
    '.gsggGggGggGg.g.',
    '..gGGgGGGgGGggg.',
    '...GGGGGGGGGGg..',
  ], DRY],
  dry_tuft: [[
    '..........l.....',
    '...l..l...s..l..',
    '...s..s..gs.s...',
    '.l..s.sg.g.gs.l.',
    '..sgs.ggsg.g.s..',
    '..gggGgGggGggg..',
    '...GGGGGGGGGG...',
  ], DRY],
  frost_tuft: [[
    '......l.....l...',
    '..l...s..l..s...',
    '..s.l.s..s.gs.l.',
    '...gs.gg.g.g.s..',
    '..sgggGgggGggs..',
    '...GgGGGGGgGG...',
  ], FROST],
  sedge: [[
    '....l......l....',
    '....s..l...s..l.',
    '.l..s..s..s...s.',
    '.s..gs.s..s..s..',
    '..s.g.sg.sg..g..',
    '..sg.gsg.g.gg.s.',
    '...gggGgGgGg.g..',
    '..gGGGGGGGGGGg..',
  ], SEDGE],
  bloom_dead_bush: [[
    '.c...........c..',
    '..b...c.....b...',
    '..ab..b..c..b.c.',
    '...a.b...b.a.b..',
    'c..ab.c...ab.a..',
    '.b..a.b..b.aa...',
    '..ab.ab.a..a..c.',
    '....aab.a.aa.b..',
    '......aba.a.a...',
    '...cb..aaaaa....',
    '.....ab.aa......',
    '.......aaa......',
    '........a.......',
    '........a.......',
  ], WOOD],
  bloom_reeds: [[
    '...b.......b....',
    '...bB......bB...',
    '...bB..b...bB..l',
    '...bB..bB..bB..s',
    'l..bB..bB...c.s.',
    '.s..c..bB...s.s.',
    '.s..s..bB...ss..',
    '..s.s...c.l.s...',
    '..s.g...s.s.g.l.',
    '...sg.l.s.sg.s..',
    '...gg.s.g..g.s..',
    '....g.g.gs.gs...',
    '..s.gg..gg.g....',
    '...ggG.gG.gg.s..',
    '...gGGgGGgGGg...',
    '....GGGGGGGG....',
  ], SEDGE],
  bloom_lavender: [[
    '......p.........',
    '..p..pvp....p...',
    '.pvp..v..p.pvp..',
    '..v..pvp.v..v...',
    '.pvp..v.pvp.vV..',
    '..V..pV..v.pV...',
    '.pVp..V.pVp.V...',
    '..G...G..V..g...',
    '..G.l.g..G..g.l.',
    '...Gg.g..g.gg...',
    '.l.gg.gg.g.g.s..',
    '..sgg.Gg.ggg.g..',
    '...gGgGGgGGgg...',
    '....GGGGGGGG....',
  ], { ...GREEN, p: 0xdba6ff, v: 0xa568e2, V: 0x7443b4 }],
  bloom_tulip: [[
    '......l.l.l.....',
    '.....rlrprlr....',
    '.....rlrprlr....',
    '.....rrrprrd....',
    '......rrprd.....',
    '.......ddd......',
    '........g.......',
    '.....s..g..s....',
    '.....gs.g.sg....',
    '.....Gg.g.gG....',
    '......GggGg.....',
    '.......GgG......',
  ], { ...GREEN, r: 0xf0569a, p: 0xffc1d8, l: 0xff8fbd, d: 0xb52f6c }],
  bloom_fly_agaric: [[
    '.......rrr......',
    '.....rrRwwrr....',
    '....rwwrrwrrr...',
    '...rrwwrrrrrwr..',
    '...drrrrwwrrrd..',
    '....ddddwwddd...',
    '.......tT.......',
    '......ttTt......',
    '..rr...tT.......',
    '.rwrr..tT...s...',
    '.drrd..tT..sg...',
    '..tT..ttTT.g....',
    '.sttTgtttTgGg...',
  ], { ...GREEN, r: 0xe23b2f, R: 0xff6a53, d: 0x9c1f1f, w: 0xfffaf0, t: 0xf4ead2, T: 0xc9b894 }],
  // Кувшинка: лист с вырезом — вид сверху; цветок стоит на нём
  bloom_lily_pad: [[
    '................',
    '.....ssssss.....',
    '...ssggglggss...',
    '..sggggglgggGs..',
    '..sglgggggglgG..',
    '.sgggllgglllggG.',
    '.sgggggglgggggG.',
    '.sggggglGlggggG.',
    '.sglllgG..gggllG',
    '.sggggG....GgggG',
    '.sggllG.....Ggs.',
    '..sggG.......s..',
    '..sggG..........',
    '...sgG..........',
    '....GG..........',
    '................',
  ], { l: 0x8dc45b, s: 0x6fae49, g: 0x4d8f3c, G: 0x336a30 }],
  lily_bloom: [[
    '.......w........',
    '..w...wpw...w...',
    '..pw..wpw..wp...',
    '...pw.wpw.wp....',
    '....ppwywpp.....',
    '.....dpydd......',
  ], { w: 0xfff3f8, p: 0xffbad4, d: 0xdc7ea6, y: 0xffd34f }],
  pot_lavender: [[
    '......p..p......',
    '....p.v.pvp.....',
    '...pvpv..v.p....',
    '....v.Vp.vpvp...',
    '....V.V.pV.v....',
    '....G.G..V.V....',
    '....gGg.gG.G....',
    '.....ggGg.gg....',
    '......gGgGg.....',
    '.......GGG......',
  ], { ...GREEN, p: 0xdba6ff, v: 0xa568e2, V: 0x7443b4 }],
  pot_tulip: [[
    '......rlrlr.....',
    '......rlplr.....',
    '......rrprd.....',
    '.......rpd......',
    '.......dgd......',
    '....s...g..s....',
    '....gs..g.sg....',
    '.....Gg.g.gG....',
    '......GggGg.....',
    '.......GgG......',
  ], { ...GREEN, r: 0xf0569a, p: 0xffc1d8, l: 0xff8fbd, d: 0xb52f6c }],
};

export const landPainters = {
  rooted_dirt: rooted(ROOTS_SIDE, 0.94),
  rooted_top: rooted(ROOTS_TOP, 0.9),
  snow: snowPixel,
  snow_side: turfSide(SNOW_TONES, SNOW_FRINGE),
  ice,
  podzol_top: turfTop([[78, 52, 28], [96, 65, 34], [113, 78, 39], [94, 86, 41], [143, 101, 52]]),
  podzol_side: turfSide([[54, 36, 20], [74, 50, 27], [94, 64, 34], [113, 79, 40], [134, 95, 49], [150, 110, 58]], PODZOL_FRINGE),
  dry_top: turfTop([[150, 124, 50], [168, 141, 57], [184, 156, 65], [199, 172, 77], [214, 190, 97]]),
  dry_side: turfSide([[94, 73, 28], [116, 92, 35], [139, 113, 44], [162, 134, 54], [186, 158, 67], [206, 181, 86]]),
  bog_top: turfTop([[50, 69, 36], [60, 81, 40], [71, 93, 44], [83, 104, 48], [98, 116, 55]]),
  bog_side: turfSide([[27, 39, 21], [37, 51, 26], [47, 64, 31], [59, 79, 37], [72, 94, 44], [88, 108, 50]]),
  mud,
  red_sand: (rand) => () => shade(RED_SAND, rand() < 0.08 ? 0.83 : 0.92 + rand() * 0.11),
  clay_red: clay([157, 73, 50]),
  clay_orange: clay([187, 108, 60]),
  clay_pale: clay([211, 176, 137]),
  birch_side: birchSide,
  birch_top: rings([222, 217, 203], [214, 190, 138], [192, 166, 114]),
  birch_leaves: crown([[88, 131, 47], [121, 160, 55], [161, 189, 71]]),
  spruce_side: bark(SPRUCE_BARK, [53, 35, 24], [97, 66, 44], [128, 91, 61]),
  spruce_top: rings([72, 47, 31], [152, 113, 70], [126, 91, 55]),
  spruce_leaves: needles,
  snow_leaves_top: snowBranches,
  snow_leaves_side: snowCap,
  acacia_side: bark(ACACIA_BARK, [88, 69, 57], [139, 117, 99], [168, 145, 122]),
  acacia_top: rings([110, 92, 78], [203, 119, 63], [177, 98, 50]),
  acacia_leaves: crown([[86, 108, 35], [121, 142, 46], [160, 174, 66]], 8, 0.24),
  willow_leaves: willow,
  ...Object.fromEntries(Object.entries(sprites).map(([name, [rows, ink]]) => [name, paintRows(rows, ink)])),
};
