// Рисунки природных блоков. Все размеры здесь в пикселях плитки 32×32.
import { mulberry32 } from './noise.js';
import { shade, tileNoise } from './paint-kit.js';
import { TILE_PX as N, EDGE_TILES } from './atlas.js';

const clear = [0, 0, 0, 0];
const field = (rand, cells) => tileNoise(rand, cells, N);
const wave = x => Math.sin(x * 2 * Math.PI / N);
const ramp = (a, b, t) => {
  t = Math.max(0, Math.min(1, t));
  return [0, 1, 2].map(i => a[i] + (b[i] - a[i]) * t);
};

// У старых рисунков сетка 16×16. Размер хранится у кисти, чтобы не менять порядок плиток.
export const detailed = brush => Object.assign(brush, { size: N });

function meadow(rand) {
  const patch = field(rand, 6), strokes = field(rand, 14);
  return (x, y) => {
    const light = patch(x, y) * 0.44 + strokes(x, y) * 0.56;
    const tone = Math.round(light * 7) / 7;
    return shade(ramp([66, 123, 12], [126, 183, 23], tone), 0.975 + rand() * 0.05);
  };
}

// Длина свисающих пучков в пикселях. По краям плитки высота совпадает.
const sodDepth = [
  18, 18, 19, 22, 23, 23, 21, 20, 21, 22, 22, 23, 21, 17, 17, 20,
  21, 23, 24, 24, 23, 22, 19, 18, 22, 23, 23, 24, 23, 20, 19, 18,
];

function bank(rand) {
  const moss = field(rand, 6), blades = field(rand, 13);
  const clay = field(rand, 5), grit = field(rand, 16);
  return (x, y) => {
    const depth = y - sodDepth[x];
    if (depth >= 0) {
      const tone = 0.7 * clay(x, y) + 0.3 * grit(x, y);
      const shadow = depth === 0 ? 0.56 : depth === 1 ? 0.73 : depth === 2 ? 0.88 : 1;
      return shade(ramp([96, 64, 34], [139, 98, 52], tone), shadow * (0.96 + rand() * 0.08));
    }
    const texture = 0.55 * moss(x, y) + 0.45 * blades(x, y >> 1);
    const light = texture + 0.13 - y * 0.011 + (y === 0 ? 0.22 : 0);
    const edge = depth === -1 || y >= sodDepth[(x + 31) % N];
    return shade(ramp([36, 74, 10], [95, 148, 22], light), edge ? 0.78 : 0.96 + rand() * 0.08);
  };
}

function sand(rand) {
  const drift = field(rand, 4), dust = field(rand, 14);
  return (x, y) => {
    const ripple = wave(2 * y + x + 2.5 * wave(x) + 1.6 * wave(y * 2));
    const t = 0.25 * ripple + 0.18 * drift(x, y) + 0.09 * dust(x, y) + 0.37;
    return shade(ramp([199, 147, 60], [236, 199, 85], Math.round(t * 12) / 12), 0.987 + rand() * 0.026);
  };
}

// Каменистый берег, скальная порода и комья грунта. Светлая грань на верхней кромке каждого скола.
function rock(base, columns, rows, relief) {
  return rand => {
    const chip = field(rand, 12);
    const stones = Array.from({ length: rows * columns }, (_, i) => ({
      x: (i % columns + rand() * 0.82) * N / columns,
      y: (Math.floor(i / columns) + rand() * 0.82) * N / rows,
      value: (rand() - 0.5) * relief,
    }));
    const wrap = d => d - Math.round(d / N) * N;
    return (x, y) => {
      let nearest = Infinity, next = Infinity, tone, dy;
      for (const s of stones) {
        const u = Math.abs(wrap(x - s.x)) * columns / N, v = wrap(y - s.y) * rows / N;
        const d = Math.max(u, Math.abs(v)) + 0.48 * Math.min(u, Math.abs(v));
        if (d < nearest) {
          next = nearest;
          nearest = d;
          tone = s.value;
          dy = v;
        } else if (d < next) next = d;
      }
      const gap = next - nearest;
      const rim = gap < 0.065 ? -0.17 : gap < 0.24 && dy < -0.1 ? 0.085 : 0;
      return shade(base, 1 + tone + rim - dy * 0.1 + (chip(x, y) - 0.5) * 0.13 + (rand() - 0.5) * 0.055);
    };
  };
}

function oak(rand) {
  const fibre = field(rand, 13), stain = field(rand, 4);
  return (x, y) => {
    const bend = 0.83 * wave(y + x * 2) + 0.43 * wave(2 * y - x);
    const u = x + Math.round(bend);
    const groove = wave(u * 5 + 1.8 * wave(x * 2) + 0.65 * wave(y));
    const tone = 0.19 + 0.52 * stain(x, y) + 0.23 * groove + 0.35 * (fibre(u + N, y >> 2) - 0.5);
    return shade(ramp([51, 29, 21], [115, 75, 43], tone), 0.95 + rand() * 0.1);
  };
}

function endGrain(rand) {
  const grain = field(rand, 6);
  return (x, y) => {
    const dx = x - 15, dy = y - 16;
    const d = Math.hypot(dx, dy) + (grain(x, y) - 0.5) * 2;
    if (d > 14) return shade([81, 48, 28], 0.79 + grain(x, y) * 0.4 + rand() * 0.12);
    const line = d % 3.5;
    return shade([183, 133, 74], (line < 0.93 ? 0.78 : line < 1.6 ? 1.07 : 1) * (0.96 + rand() * 0.08));
  };
}

// Отдельные листья с прожилкой и двумя разными по яркости половинами.
export const oakLeaf = [[36, 84, 17], [135, 190, 35]];
export const birchLeaf = [[147, 72, 10], [255, 203, 39]];
export const acaciaLeaf = [[60, 87, 23], [179, 193, 53]];
export const canopy = ([dark, light], spray = false) => detailed(rand => {
  const pixels = Array(N * N).fill(clear);
  function leaf(cx, cy, angle) {
    const c = Math.cos(angle), s = Math.sin(angle), tone = rand() * 0.37;
    const length = 4.7 + rand() * 1.6, width = 3.2 + rand() * 1.35;
    for (let y = 0; y < N; y++) for (let x = 0; x < N; x++) {
      const u = (x - cx) * c - (y - cy) * s;
      const v = ((y - cy) * c + (x - cx) * s) / length;
      const dist = Math.abs(u) / width + Math.abs(v) ** 1.55;
      if (dist > 1 + rand() * 0.11) continue;
      const shine = Math.abs(u) < 0.52 ? 0.27 : u < 0 ? 0.15 : 0;
      const value = 0.33 + tone - 0.28 * dist - 0.17 * v + shine - (dist > 0.84 ? 0.16 : 0);
      pixels[y * N + x] = shade(ramp(dark, light, value), 0.94 + rand() * 0.12);
    }
  }
  if (spray) {
    // Кончики направлены наружу. Неровный силуэт скрывает прямые края грани.
    for (const [radius, count] of [[10.2, 14], [6, 9], [2, 4]]) {
      for (let i = 0; i < count; i++) {
        const angle = (i + rand() * 0.45) * 2 * Math.PI / count, d = radius + rand() * 2 - 1;
        leaf(15.5 - d * Math.sin(angle), 15.5 - d * Math.cos(angle), angle + rand() * 0.8 - 0.4);
      }
    }
  } else {
    for (let row = 0; row < 5; row++) for (let col = 0; col < 5; col++) {
      leaf((col + 0.5) * 6.4 + (rand() - 0.5) * 3, (row + 0.5) * 6.4 + (rand() - 0.5) * 3, (rand() - 0.5) * 2.7);
    }
  }
  return (x, y) => pixels[y * N + x];
});

// Несколько вееров с общей тенью у земли. Дальние травинки рисуются первыми.
export const tuft = height => detailed(rand => {
  const pixels = Array(N * N).fill(clear);
  for (let blade = 0; blade < 19; blade++) {
    const root = 5 + rand() * 22;
    const span = Math.round(height * (0.45 + 0.54 * rand()) * (1 - Math.abs(root - 16) / 40));
    const lean = (root - 16) * 0.36 + (rand() - 0.5) * 7;
    const tone = rand() * 0.34, width = 0.85 + rand() * 0.95;
    for (let h = 0; h < span; h++) {
      const t = h / span, center = root + lean * t * t;
      const radius = Math.max(0.51, width * (1 - t * 0.7) * (h < 2 ? 0.62 : 1));
      for (let x = Math.ceil(center - radius); x <= center + radius; x++) {
        if (x < 0 || x >= N) continue;
        const value = 0.55 * t + tone + (x < center ? 0.1 : 0);
        pixels[(N - h - 1) * N + x] = shade(ramp([79, 135, 28], [152, 199, 45], value), 0.97 + rand() * 0.06);
      }
    }
  }
  return (x, y) => pixels[y * N + x];
});

// Вайи папоротника расходятся из одной точки. Свет падает на верхние края листочков.
export const fern = detailed(rand => {
  const leaves = [[-14, 15], [14, 17], [-9, 23], [8, 25], [-2, 29], [3, 19]];
  return (x, y) => {
    let pixel = clear;
    for (const [dx, height] of leaves) {
      const t = (31 - y) / height;
      if (t > 1) continue;
      const u = x - 15.5 - dx * t ** 1.55;
      const vein = Math.abs(u) < 0.85;
      const notch = ((31 - y + height - Math.abs(u) * 0.65) % 4) / 4;
      const width = Math.min(1, (1 - t) * 5) * (2.8 + 2.4 * notch);
      if (!vein && (Math.abs(u) > width || t < 0.13)) continue;
      const tone = vein ? t * 0.36 : 0.12 + t * 0.55 + notch * 0.28;
      pixel = shade(ramp([28, 83, 21], [137, 184, 37], tone), 0.93 + rand() * 0.14);
    }
    return pixel;
  };
});

export const berryBush = detailed(rand => {
  const leaves = canopy(oakLeaf, true)(rand);
  const berries = [[8, 16], [11, 18], [23, 15], [20, 16], [18, 23], [9, 24]];
  return (x, y) => {
    if (y < 4) return clear;
    const leaf = leaves(x, y - 4);
    if (leaf[3]) {
      for (const [cx, cy] of berries) {
        const dx = x - cx, dy = y - cy;
        if (dx * dx + dy * dy <= 3) return shade([229, 50, 37], dy > 0 ? 0.58 : dx + dy < 0 ? 1.25 : 0.93);
      }
      return shade(leaf, 1.15 - y * 0.012);
    }
    return y >= 24 && Math.abs(x - 16) < 2 ? [86, 58, 33, 255] : clear;
  };
});

// Один образец материала для всех стыков. Маска не меняет ни фазу волн, ни положение камешков.
function surface(brush, seed) {
  let pixels;
  return detailed(() => {
    if (!pixels) {
      const paint = brush(mulberry32(seed));
      pixels = Array.from({ length: N * N }, (_, i) => paint(i % N, Math.floor(i / N)));
    }
    return (x, y) => pixels[y * N + x];
  });
}

export const terrainPainters = {
  grass_top: surface(meadow, 1000),
  grass_side: detailed(bank),
  dirt: surface(rock([131, 87, 51], 6, 8, 0.31), 16838),
  stone: detailed(rock([130, 132, 135], 3, 5, 0.19)),
  gravel: surface(rock([183, 174, 149], 8, 11, 0.29), 40595),
  sand: surface(sand, 32676),
  log_side: detailed(oak),
  log_top: detailed(endGrain),
  leaves: canopy(oakLeaf),
  oak_spray: canopy(oakLeaf, true),
  birch_spray: canopy(birchLeaf, true),
  acacia_spray: canopy(acaciaLeaf, true),
};

// Кромка запекается в верхнюю грань. В мире нет второй поверхности и мерцания на расстоянии.
const distance = (mask, x, y) => Math.min(mask & 1 ? y : N, mask & 2 ? N - 1 - x : N,
  mask & 4 ? N - 1 - y : N, mask & 8 ? x : N);
// Плавный переход с неровной пиксельной границей. На самом стыке остаётся чистый цвет соседа.
function blend(a, b, t) {
  if (t <= 0) return a;
  if (t >= 1) return b;
  const w = t * t * (3 - 2 * t);
  return [...ramp(a, b, w), 255];
}
function grassDistance(mask, corners, x, y) {
  let d = distance(mask, x, y);
  if (!corners) return d;
  const right = N - 1 - x, bottom = N - 1 - y;
  if (corners & 1) d = Math.min(d, Math.hypot(right, y));
  if (corners & 2) d = Math.min(d, Math.hypot(right, bottom));
  if (corners & 4) d = Math.min(d, Math.hypot(x, bottom));
  if (corners & 8) d = Math.min(d, Math.hypot(x, y));
  return d;
}
for (const { name, base, grass, sand: beach, corners } of EDGE_TILES) {
  terrainPainters[name] = detailed(rand => {
    const floor = terrainPainters[base](), green = terrainPainters.grass_top(), gold = terrainPainters.sand();
    const fray = field(rand, 6);
    return (x, y) => {
      const taper = Math.min(1, distance(15, x, y) / 4);
      const jitter = ((fray(x, y) - 0.5) * 4 + (rand() - 0.5) * 2) * taper;
      const sandWeight = 1 - distance(beach, x, y) / (10 + jitter);
      const grassWeight = 1 - grassDistance(grass, corners, x, y) / (8 + jitter);
      const ground = blend(floor(x, y), gold(x, y), sandWeight);
      return blend(ground, green(x, y), grassWeight);
    };
  });
}
