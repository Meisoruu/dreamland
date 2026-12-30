import { hash2, mulberry32 } from './noise.js';
import {
  BLOCK_BY_NAME,
  C,
  STONE,
  GRAVEL,
  MOSSY_STONE,
  AIR,
  WATER,
  BEDROCK,
  COAL_ORE,
  SOLID,
} from './blocks.js';


// min/max altitude, cell size, probability, length
export const veins = [
  [COAL_ORE, 4, 48, 9, 0.68, 16],
  [C.copper_ore, 12, 32, 8, 0.46, 10],
  [C.iron_ore, 6, 22, 8, 0.4, 8],
  [C.gold_ore, 2, 10, 8, 0.16, 6],
  [C.abyss_ore, 2, 5, 8, 0.045, 4],
];
const deepVeins = [
  [COAL_ORE, 38, 104, 10, 0.68, 15],
  [C.copper_ore, 46, 84, 9, 0.48, 10],
  [C.iron_ore, 12, 78, 8, 0.54, 9],
  [C.gold_ore, 4, 38, 9, 0.21, 6],
  [C.abyss_ore, 2, 17, 8, 0.09, 4],
];
const S = 96;
const sq = (x) => x * x;
const clamp = (x) => Math.max(0, Math.min(1, x));
export const biomes = ['Мшистые', 'Глинистые', 'Каменные', 'Известняковые', 'Вулканические', 'Глубинные'];
export class Caves {
  constructor(g) {
    this.g = g;
    this.cache = new Map();
    this.nodes = new Map();
  }
  node(i, j) {
    const key = i * 8192 + j;
    if (this.nodes.has(key)) return this.nodes.get(key);
    const r = mulberry32(hash2(i, j, this.g.seed ^ 732) * 4294967296);
    const x = Math.floor((i + 0.23 + r() * 0.54) * S),
      z = Math.floor((j + 0.23 + r() * 0.54) * S);
    const y = this.g.offset ? 55 + r() * 16 : 7 + r() * 9,
      giant = r() < 0.035,
      R = giant ? 52 + r() * 20 : 9 + r() * 18;
    const node = { x, z, y, R, giant, angle: r() * 6.28, kind: r(), lake: r(), height: this.g.column(x, z).h };
    if (this.nodes.size >= 256) this.nodes.delete(this.nodes.keys().next().value);
    this.nodes.set(key, node);
    return node;
  }
  // Each outgoing edge belongs to its first node. Cull with a conservative
  // world-space bounding box before evaluating distances within the chunk.
  plans(x, z) {
    const a = x >> 4,
      b = z >> 4,
      key = a * 8192 + b;
    if (this.cache.has(key)) return this.cache.get(key);
    const list = [],
      X = a * 16 + 7.5,
      Z = b * 16 + 7.5;
    const line = (n, u, v, w, type) => {
      const dx = u.x - n.x,
        dz = u.z - n.z;
      if (
        Math.abs(X - (n.x + u.x) / 2) > Math.abs(dx) / 2 + 19 ||
        Math.abs(Z - (n.z + u.z) / 2) > Math.abs(dz) / 2 + 19
      )
        return;
      list.push({ n, dx, dz, len: dx * dx + dz * dz, end: u.y, v, w, type });
    };
    const I = Math.floor(x / S),
      J = Math.floor(z / S);
    for (let i = I - 2; i <= I + 1; i++)
      for (let j = J - 2; j <= J + 1; j++) {
        const n = this.node(i, j);
        if (Math.abs(X - n.x) < n.R + 18 && Math.abs(Z - n.z) < n.R + 18) list.push({ n, type: 'hall' });
        for (const k of [0, 1]) {
          if (k && n.lake < 0.25 && !this.g.offset) continue;
          const e = this.node(i + k, j + 1 - k);
          const mid = {
            x: (e.x + n.x) / 2 + 16 * Math.cos(n.angle + k),
            z: (e.z + n.z) / 2 + 16 * Math.sin(n.angle + k),
            y: this.g.offset ? (n.y + e.y) / 2 + 5 * (n.kind - 0.5) : 5 + 12 * n.kind,
          };
          line(n, mid, 2.7, 2.5, 'path');
          line(mid, e, 2.7, 2.5, 'path');
          if (this.g.offset) {
            // Пологие спуски связывают соседние ярусы, нижние галереи сходятся под залами.
            const lower = (p, depth) => ({ ...p, y: p.y - depth });
            const deep = lower(n, 44);
            if (!k && Math.abs(X - n.x) < 26 && Math.abs(Z - n.z) < 26)
              list.push({ n: { ...deep, R: Math.min(n.R, 17), lake: 0.5, giant: false }, type: 'hall' });
            line(lower(n, k ? 22 : 0), lower(e, k ? 44 : 22), 3.1, 2.8, 'path');
            line(deep, lower(e, 44), 2.4, 2.3, 'path');
          }
        }
        const dx = Math.cos(n.angle),
          dz = Math.sin(n.angle);
        const end = (d, y) => ({ x: n.x + d * dx, z: n.z + d * dz, y });
        if (n.kind < 0.12) line(end(-42, this.g.offset ? n.y - 4 : 3), end(42, this.g.offset ? n.y : 5), 4, 0, 'canyon');
        else if (n.kind < 0.5) {
          const e = end(46, 0);
          e.y = this.g.column(Math.round(e.x), Math.round(e.z)).h + 1;
          line(n, e, 3.2, 3, 'mouth');
        } else if (n.kind < 0.68) line(n, end(2, n.height), 2.4, 0, 'shaft');
        else line(n, end(32, n.y + 7), 2, 2, 'path');
      }
    if (this.cache.size >= 128) this.cache.delete(this.cache.keys().next().value);
    this.cache.set(key, list);
    return list;
  }
  climate(x, y, z) {
    if (this.g.offset) y *= 0.3;
    const g = this.g,
      t = g.nTemp(x / 104 + 8, z / 104) + 0.014 * (12 - y),
      m = g.nMoist(x / 86, z / 86 + 3),
      q = g.nMount(x / 69 + 33, z / 69);
    const id = y < 8 && t > 0.13 ? 4 : q > 0.27 && y < 19 ? 2 : y < 8 ? 5 : m > 0.17 && t < 0.05 ? 1 : m > 0.02 ? 0 : 3;
    return { id, t, m, name: biomes[id] };
  }
  field(x, z, h) {
    const g = this.g,
      a = g.nHill(x / 27, z / 27),
      b = g.nRidge(x / 31, z / 31);
    const X = x + a * 7,
      Z = z + b * 7;
    let ruin = null,
      opening = false,
      type = '',
      lake = 0,
      dryFrom = Infinity,
      shaft = false;
    const dryLand = h >= g.sea + 2;
    const bands = [];
    for (const p of this.plans(x, z)) {
      const { n, dx, dz, len } = p;
      const u = X - n.x,
        v = Z - n.z;
      if (p.type === 'hall') {
        const d = (sq(u) + sq(v * 1.18)) / sq(n.R);
        if (d > 1.32) continue;
        const f = 1 - d + 0.36 * g.nCont(x / 22, z / 22);
        if (f <= 0) continue;
        const r = Math.sqrt(f) * Math.min(n.R * 0.46, 17);
        bands.push(n.y - r, n.y + r, 1);
        type = n.giant ? 'Гигантский зал' : 'Зал';
        if (n.lake < 0.36) lake = Math.max(lake, Math.round(n.y - 2 - Math.max(0, d - 0.36) * 17));
        if (n.lake > 0.94 && n.height > 21 && Math.abs(x - n.x) <= 3 && Math.abs(z - n.z) <= 3) ruin = n;
        continue;
      }
      const t = clamp((u * dx + v * dz) / len),
        d = sq(u - t * dx) + sq(v - t * dz);
      const w = p.v * (1 + 0.46 * b + 0.15 * Math.sin(t * 13));
      if (d > w * w) continue;
      const y = n.y + (p.end - n.y) * t + 1.35 * Math.sin(t * 6.28);
      const r = p.w * Math.sqrt(1 - d / (w * w)) * (1 + 0.32 * a);
      if (!p.w) {
        shaft = true;
        opening = dryLand;
        type = p.type === 'shaft' ? 'Провал' : 'Каньон';
        // Под водой сохраняем ту же кровлю, что и у обычных тоннелей.
        bands.push(n.y - 1, h + 1, dryLand ? 2 : 0);
        if (dryLand) dryFrom = Math.min(dryFrom, n.y - 2, h - 8);
      } else {
        const approach = p.type === 'mouth' && dryLand;
        const mouth = approach && t > 0.58;
        // Сухим остаётся весь спуск, даже если он пересекает зал с озером.
        if (approach) dryFrom = Math.min(dryFrom, y - r - 1, h - 8);
        if (mouth && y + r >= h) opening = true;
        bands.push(y - r, y + r, mouth ? 2 : 0);
        type ||= 'Тоннель';
      }
    }
    return { a, b, bands, ruin, type, lake, dryFrom, shaft, opening };
  }
  opening(x, z) {
    return this.field(x, z, this.g.column(x, z).h).opening;
  }
  carve(data, k, x, z, h) {
    const g = this.g,
      { a, b, bands, ruin, lake, dryFrom, opening, shaft } = this.field(x, z, h);
    const rand = hash2(x, z, g.seed ^ 791);
    const bottom = rand < 0.32 ? 2 : 1;
    const pillar = g.nMount(x / 13 + 7, z / 13);
    const water = Math.floor(4 + g.nMoist(x / 55, z / 55) * 9);
    const climate = (g.offset ? [12, 36, 68] : [4, 11, 21]).map((y) => this.climate(x, y, z).id);
    for (let y = 1; y <= h; y++) {
      const i = k + y * 256;
      if (y <= bottom) {
        data[i] = BEDROCK;
        continue;
      }
      const depth = h - y,
        zone = climate[y < (g.offset ? 26 : 8) ? 0 : y < (g.offset ? 54 : 17) ? 1 : 2];
      const stratum = y * (g.offset ? 0.3 : 1) + 4 * a + 2 * b + 0.8 * Math.sin(x * 0.19 + y * 0.36);
      if (data[i] === STONE && depth > 3)
        data[i] =
          zone === 4
            ? C.basalt
            : stratum < 8
              ? C.slate
              : zone === 3
                ? C.limestone
                : stratum < 17
                  ? C.granite
                  : b > 0.37
                    ? C.clay
                    : STONE;
      let voidHere = false;
      for (let j = 0; j < bands.length; j += 3) {
        const mode = bands[j + 2];
        if (y < bands[j] - 0.65 || y > bands[j + 1] + 0.65 || depth < (mode === 2 ? 0 : mode ? 5 : 4)) continue;
        const rough = g.nCaveA(x / 8, y / 6, z / 8);
        if (y < bands[j] + rough || y > bands[j + 1] - rough) continue;
        if (mode === 1 && (pillar > 0.39 + 0.13 * rough || (Math.abs(y - 11 - a * 5) < 1 && Math.abs(b) < 0.045)))
          continue;
        if (shaft && depth > 1 && Math.sin(y * 1.4 + a * 5) > 0.83 && b > 0.23) continue;
        voidHere = true;
        break;
      }
      if (!voidHere && depth > 5 && y < 27) {
        const u = g.nCaveA(x / 29 + a * 0.24, y / 16, z / 29 + b * 0.24);
        if (Math.abs(u) < 0.125) {
          const v = g.nCaveB(x / 29 + a * 0.24, y / 16, z / 29 + b * 0.24);
          voidHere = u * u + v * v < (y < 14 ? 0.014 : 0.008);
        }
      }
      if (voidHere) {
        const wet = y < dryFrom && y <= (g.offset && y < 48 ? water : Math.max(water, lake));
        const hot = climate[0] === 4;
        data[i] = hot && y <= 4 ? C.lava : hot && wet ? C.basalt : wet ? WATER : AIR;
        if (y === bottom + 1 && hot && rand < 0.04) data[i] = C.magma;
      } else if (depth < 4 && opening) data[i] = rand < 0.3 ? GRAVEL : MOSSY_STONE;
    }
    // Decorate vertical spans, keeping low paths passable.
    for (let y = bottom + 1; y < h;) {
      if (data[k + y * 256] !== AIR) {
        y++;
        continue;
      }
      const lo = y;
      while (y <= h && !data[k + y * 256]) y++;
      const size = y - lo,
        i = k + lo * 256,
        j = k + (y - 1) * 256;
      if (y > h || size < 2) continue;
      const id = climate[lo < (g.offset ? 26 : 8) ? 0 : lo < (g.offset ? 54 : 17) ? 1 : 2];
      if (SOLID[data[i - 256]]) {
        if (id === 0 && rand < 0.57) data[i - 256] = MOSSY_STONE;
        if (id === 1 && rand < 0.65) data[i - 256] = C.clay;
        if (id === 4 && rand < 0.18) data[i - 256] = C.magma;
      }
      if (!SOLID[data[j + 256]]) continue;

      if ((id === 0 || h - y < 4) && rand > 0.84) data[j] = C.roots;
    }
    if (ruin) {
      const u = x - ruin.x,
        v = z - ruin.z,
        floor = Math.round(ruin.y) - 1;
      if (h > floor + 6) {
        for (let y = floor; y >= 3; y--) {
          if (y < floor && SOLID[data[k + y * 256]]) break;
          data[k + y * 256] = rand < 0.37 ? MOSSY_STONE : C.granite;
        }
        for (let y = 1; y <= 5; y++) {
          const pillar = Math.abs(u) === 2 && Math.abs(v) === 2 && y <= 4;
          const lintel = Math.abs(v) === 2 && Math.abs(u) <= 2 && y === 5;
          data[k + (floor + y) * 256] = pillar || lintel ? (rand > 0.6 ? C.limestone : MOSSY_STONE) : AIR;
        }
        if (!u && !v) data[k + (floor + 1) * 256] = BLOCK_BY_NAME.get('chest');
      }
    }
  }
  ores(data, X, Z) {
    for (const [id, min, max, s, chance, length] of this.g.offset ? deepVeins : veins) {
      const margin = Math.ceil(length / 2);
      for (let a = Math.floor((X - margin) / s); a <= Math.floor((X + 15 + margin) / s); a++)
        for (let b = Math.floor((Z - margin) / s); b <= Math.floor((Z + 15 + margin) / s); b++)
          for (let y0 = min; y0 <= max; y0 += s) {
            const r = mulberry32(hash2(a, b, this.g.seed ^ (id * 713) ^ (y0 * 911)) * 4294967296);
            if (r() > chance) continue;
            const x = a * s + Math.floor(s * r()),
              z = b * s + Math.floor(s * r()),
              y = y0 + Math.floor(r() * Math.min(s, max - y0 + 1));
            let u = x,
              v = z,
              w = y;
            for (let j = 0; j < length; j++) {
              if (j === length >> 1) {
                u = x;
                v = z;
                w = y;
              }
              if (u >= X && u < X + 16 && v >= Z && v < Z + 16 && w >= min && w <= max) {
                const i = w * 256 + (v - Z) * 16 + u - X,
                  t = data[i];
                if (t === STONE || t === C.granite || t === C.slate || t === C.basalt || t === C.limestone)
                  data[i] = id;
              }
              u += Math.floor(r() * 3) - 1;
              v += Math.floor(r() * 3) - 1;
              w += Math.round(r() * 1.5 - 0.75);
            }
          }
    }
  }
}
