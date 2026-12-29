// Костёр: сруб из четырёх брёвен 4×4, между ними угли, у горящего — ещё и пламя (campfire-fx.js ставит его отдельно).
// Точка рисунка — 1/16 блока (blockUV в mesh-core.js). Плитка коры — четыре полосы по 4 строки: 0 и 2 — верх
// бревна, 1 и 3 — его бока; плитка торцов — шестнадцать срезов 4×4. Сдвиги ниже ведут каждое бревно на свою полосу.

// wet, lit — какие плитки брать; порядок граней: −X, +X, −Y, +Y, −Z, +Z
export function campfireParts(state) {
  const wet = state === 'wet' ? 'campfire_wet_' : 'campfire_';
  const bark = `${wet}side`, turned = `${wet}log`, end = `${wet}end`;
  const inner = state === 'lit' ? 'campfire_lit_side' : bark; // к огню повёрнута тлеющая сторона
  const bed = state === 'lit' ? 'campfire_lit_top' : `${wet}top`;
  const along = (z, shift, near) => ({ box: [0, 0, z, 16, 4, z + 4], tiles: [end, end, bark, bark, near ? bark : inner, near ? inner : bark], blockUV: [0, 0, shift] });
  const across = (x, shift, near) => ({ box: [x, 3, 0, x + 4, 7, 16], tiles: [near ? bark : inner, near ? inner : bark, turned, turned, end, end], blockUV: [shift, 5, 0] });
  return [
    { box: [0, 0, 5, 16, 1, 11], tiles: Array(6).fill(bed), blockUV: [0, 0, 0] },
    along(1, -1, true), along(11, -3, false),
    across(1, -1, true), across(11, -3, false),
  ];
}

const BARK = [[92, 63, 36], [122, 87, 49], [150, 111, 64], [176, 136, 82]]; // от щелей к свету
const WOOD = [[205, 164, 103], [170, 128, 74]];
const COAL = [[27, 29, 38], [41, 45, 58], [58, 64, 80], [84, 90, 104]];
const EMBER = [[150, 42, 18], [222, 88, 24], [250, 152, 38], [255, 214, 96]];
const HOT = 204; // светится само (GLOW_ALPHA в textures.js)
const hot = (c) => [...c, HOT];
const px = (c, k = 1) => [...c.map((v) => Math.max(0, Math.min(255, Math.round(v * k)))), 255];

// Кора: длинные штрихи вдоль бревна; у верха полосы светлее, внизу и между брёвнами темнее
function barkMap(rand) {
  const map = [];
  for (let y = 0; y < 16; y++) {
    const row = [];
    while (row.length < 16) {
      const r = rand(), tone = r < 0.2 ? 0 : r < 0.52 ? 1 : r < 0.86 ? 2 : 3;
      for (let n = 2 + Math.floor(rand() * 4); n > 0; n--) row.push(tone);
    }
    map.push(row);
  }
  const lift = (y) => ((y >> 2) % 2 ? [1, 0, 0, -1] : [0, 1, 0, 0])[y % 4]; // бок: свет сверху, тень снизу; верх: спинка
  return (x, y) => BARK[Math.max(0, Math.min(3, map[y][x] + lift(y)))];
}

const side = (rand) => {
  const bark = barkMap(rand);
  return (x, y) => px(bark(x, y));
};
const log = (rand) => {
  const bark = barkMap(rand);
  return (x, y) => px(bark(y, x >> 2 === 1 || x >> 2 === 3 ? x - 4 : x)); // видны только «верхние» полосы
};
// Срез: кора по кругу, внутри светлая древесина с сердцевиной
const end = (rand) => {
  const k = Array.from({ length: 256 }, () => 0.93 + rand() * 0.12);
  return (x, y) => {
    const i = x % 4, j = y % 4, edge = i === 0 || j === 0 || i === 3 || j === 3;
    return px(edge ? BARK[j === 0 ? 2 : 1] : WOOD[i === 2 && j === 2 ? 1 : 0], k[y * 16 + x]);
  };
};
// Угли: комки 2–3 точки, у горящего самые жаркие — в середине
function coals(rand, lit) {
  const lumps = Array.from({ length: 34 }, () => [rand() * 16, rand() * 16, rand()]);
  return (x, y) => {
    let best = 9, next = 9, hue = 0;
    for (const [a, b, c] of lumps) {
      const d = Math.hypot(x - a, (y - b) * 1.2);
      if (d < best) [next, best, hue] = [best, d, c];
      else if (d < next) next = d;
    }
    const gap = next - best < 0.55; // щель между комками
    if (!lit) return px(COAL[gap ? 0 : hue < 0.45 ? 1 : hue < 0.85 ? 2 : 3]);
    const heat = 1.15 - Math.hypot((x - 7.5) / 9, (y - 7.5) / 7);
    if (gap) return hot(EMBER[heat > 0.75 ? 3 : heat > 0.35 ? 2 : 1]);
    if (hue < heat * 0.55) return hot(EMBER[heat > 0.7 ? 2 : 1]);
    return hue < heat ? hot(EMBER[0]) : px(COAL[hue < 0.7 ? 1 : 2]);
  };
}
const damp = (paint) => (rand) => {
  const pixel = paint(rand);
  return (x, y) => {
    const [r, g, b, a] = pixel(x, y);
    return [Math.round(r * 0.6), Math.round(g * 0.66), Math.round(b * 0.78 + 5), a];
  };
};

export const campfirePainters = {
  campfire_top: (rand) => coals(rand, false),
  campfire_side: side,
  campfire_lit_top: (rand) => coals(rand, true),
  // Сторона к огню: обуглена, снизу и в трещинах жар
  campfire_lit_side: (rand) => {
    const bark = barkMap(rand), crack = Array.from({ length: 256 }, () => rand());
    return (x, y) => {
      const low = y % 4, c = crack[y * 16 + (x >> 1)] * 0.6 + crack[y * 16 + x] * 0.4;
      if (c < [0.12, 0.2, 0.34, 0.5][low]) return hot(EMBER[c < 0.16 ? 2 : c < 0.3 ? 1 : 0]);
      return px(bark(x, y), [0.8, 0.62, 0.5, 0.42][low]);
    };
  },
  campfire_wet_top: damp((rand) => coals(rand, false)),
  campfire_wet_side: damp(side),
  campfire_log: log,
  campfire_end: end,
  campfire_wet_log: damp(log),
  campfire_wet_end: damp(end),
};

// Пламя: кадры по кругу. Языки растут снизу, волна бежит по ним вверх. Возвращает номер цвета или −1 (пусто)
export const FLAME = { w: 16, h: 20, frames: 8 };
export const FLAME_COLORS = [[196, 70, 8], [232, 118, 14], [248, 172, 34], [255, 216, 84], [255, 246, 190]];
const TONGUES = [ // место, полуширина, высота, фаза, сколько раз качнётся за круг
  [7.6, 5.2, 18.5, 0, 1], [4.2, 3.4, 11.5, 2.1, 2], [11.4, 3.3, 13, 4.2, 1], [8.8, 3.2, 14.5, 5.3, 2],
];
export function flamePixel(frame, x, y) { // y — от земли
  const turn = (frame / FLAME.frames) * Math.PI * 2;
  let heat = -1;
  for (const [at, half, tall, phase, beat] of TONGUES) {
    const h = tall * (1 + 0.1 * Math.sin(turn * beat + phase)), q = (y + 0.5) / h;
    if (q >= 1) continue;
    const mid = at + Math.sin(y * 0.55 - turn * beat + phase) * 1.9 * q;
    const wide = half * Math.sqrt(1 - q) * (0.72 + 1.1 * q * (1 - q));
    const v = 1 - Math.abs(x - mid) / (wide + 0.35);
    if (v > 0) heat = Math.max(heat, v * 0.8 + (1 - q) * 0.45);
  }
  if (heat < 0) return -1;
  return heat < 0.27 ? 0 : heat < 0.5 ? 1 : heat < 0.78 ? 2 : heat < 1.1 ? 3 : 4;
}
