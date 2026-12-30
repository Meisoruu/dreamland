// Мини-карта: расчёты без экрана (их проверяют тесты в Node).
// Карта — вид сверху, 1 блок = 1 точка. Чанк один раз превращается в плитку 16×16: цвет верхнего блока и высота;
// тени рельефа считаются по соседям с севера и запада. Плитки остаются и после выгрузки чанка: где был — видно.

import { AIR, BLOCKS, LEAF_KIND, TUFT, SOLID, WATER, isLiquid, isLava } from './blocks.js';
import { SEA_LEVEL } from './config.js';
import { tilePixels } from './textures.js';

export const CHUNK_SIZE = 16;
export const ZOOMS = [36, 60, 96]; // блоков от центра до края карты
export const MAX_TILES = 4096;
const clamp = (v, lo, hi) => Math.min(hi, Math.max(lo, v));

// Средний цвет верхней плитки каждого блока; зелень приглушена, иначе луг сплошным пятном режет глаз
const palette = [];
export function blockColor(id) {
  if (palette[id]) return palette[id];
  const px = tilePixels(BLOCKS[id].tiles[0]);
  let r = 0, g = 0, b = 0, n = 0;
  for (let i = 0; i < px.length; i += 4) {
    if (px[i + 3] < 128 && !isLiquid(id)) continue;
    r += px[i]; g += px[i + 1]; b += px[i + 2]; n++;
  }
  n ||= 1;
  const grey = (r + g + b) / 3 / n;
  const green = g > r && g > b, k = green ? 0.86 : 1.12;
  const rich = (v) => clamp((grey + (v / n - grey) * k) * (green ? 0.95 : 1), 0, 255);
  return (palette[id] = [rich(r), rich(g), rich(b)]);
}

// Видно ли блок сверху: трава, цветы, факелы и посевы пропускаем — под ними земля
const shows = (id) => id !== AIR && (SOLID[id] === 1 || isLiquid(id));

const grain = (x, z) => {
  const h = Math.imul(x * 374761393 + z * 668265263, 1274126177);
  return (((h ^ (h >>> 13)) >>> 0) % 1000) / 1000 - 0.5;
};

// Плитка карты: rgb (16×16×3) без теней и высоты h (16×16)
export function surveyChunk(chunk) {
  const rgb = new Uint8ClampedArray(768), h = new Uint8Array(256);
  const { data, cx, cz } = chunk;
  for (let i = 0; i < 256; i++) {
    let y = chunk.maxY;
    while (y > 0 && !shows(data[(y << 8) | i])) y--;
    const id = data[(y << 8) | i];
    let c = blockColor(id), k = 1 + grain(cx * 16 + (i & 15), cz * 16 + (i >> 4)) * (LEAF_KIND[id] ? 0.2 : TUFT[id] ? 0.07 : 0.05);
    if (isLiquid(id) && !isLava(id)) {
      // Сквозь мелкую воду просвечивает дно, глубокая темнее
      let bed = y;
      while (bed > 0 && isLiquid(data[(bed << 8) | i])) bed--;
      const depth = y - bed, clear = clamp(0.5 - depth * 0.11, 0, 1), under = blockColor(data[(bed << 8) | i]);
      const w = blockColor(WATER);
      c = w.map((v, j) => v * (1 - clear) + under[j] * clear);
      k = clamp(1.08 - depth * 0.045, 0.62, 1.1);
    }
    h[i] = y;
    rgb.set([c[0] * k, c[1] * k, c[2] * k], i * 3);
  }
  return { rgb, h };
}

// Тень рельефа: склон к северо-западу светлее, от него темнее; выше — светлее
export function shade(h, north, west) {
  const slope = clamp((h * 2 - north - west) * 0.085, -0.3, 0.26);
  return 1 + slope + clamp((h - SEA_LEVEL) * 0.006, -0.08, 0.14);
}

const keyOf = (cx, cz) => `${cx},${cz}`;

// Все увиденные плитки
export class MapStore {
  constructor() {
    this.tiles = new Map();
    this.revision = 0;
  }

  get(cx, cz) {
    return this.tiles.get(keyOf(cx, cz));
  }

  // Снять чанк, если его ещё нет на карте или он изменился; true — карта поменялась
  update(chunk) {
    const key = keyOf(chunk.cx, chunk.cz), old = this.tiles.get(key);
    if (old?.chunk === chunk.data && old.version === chunk.version) return false;
    const next = surveyChunk(chunk);
    // Версия растёт и от правок у соседа: если вид сверху тот же, перерисовывать нечего
    const same = old && next.h.every((v, i) => v === old.h[i]) && next.rgb.every((v, i) => v === old.rgb[i]);
    this.tiles.delete(key); // в конец очереди: вытесняются давно не виденные
    this.tiles.set(key, { ...next, chunk: chunk.data, version: chunk.version });
    if (this.tiles.size > MAX_TILES) this.tiles.delete(this.tiles.keys().next().value);
    if (!same) this.revision++;
    return !same;
  }

  // Мир выгрузил чанк: рисунок остаётся, а ссылку на сами блоки держать незачем
  release(isLoaded) {
    for (const [key, t] of this.tiles) if (t.chunk && !isLoaded(key)) t.chunk = null;
  }

  // Квадрат size×size точек с левым верхним углом (x0, z0) → RGBA; неизвестное прозрачно
  compose(x0, z0, size, out = new Uint8ClampedArray(size * size * 4)) {
    out.fill(0);
    for (let cz = Math.floor(z0 / 16); cz * 16 < z0 + size; cz++) {
      for (let cx = Math.floor(x0 / 16); cx * 16 < x0 + size; cx++) {
        const t = this.get(cx, cz);
        if (!t) continue;
        const north = this.get(cx, cz - 1), west = this.get(cx - 1, cz);
        for (let lz = Math.max(0, z0 - cz * 16); lz < 16 && cz * 16 + lz < z0 + size; lz++) {
          for (let lx = Math.max(0, x0 - cx * 16); lx < 16 && cx * 16 + lx < x0 + size; lx++) {
            const i = lz * 16 + lx, h = t.h[i];
            const n = lz ? t.h[i - 16] : north ? north.h[240 + lx] : h;
            const w = lx ? t.h[i - 1] : west ? west.h[i + 15] : h;
            const k = shade(h, n, w), o = ((cz * 16 + lz - z0) * size + cx * 16 + lx - x0) * 4;
            out[o] = t.rgb[i * 3] * k;
            out[o + 1] = t.rgb[i * 3 + 1] * k;
            out[o + 2] = t.rgb[i * 3 + 2] * k;
            out[o + 3] = 255;
          }
        }
      }
    }
    return out;
  }
}

// Пещера: проходы, до которых от игрока можно дойти (чужие пустоты за камнем не показываем).
// get(x, y, z) → блок, -1 — не загружен. Ответ — RGBA size×size, игрок в середине
export function composeCave(get, px, py, pz, size, out = new Uint8ClampedArray(size * size * 4)) {
  out.fill(0);
  const half = size >> 1, x0 = px - half, z0 = pz - half;
  const floors = new Int16Array(size * size).fill(-1);
  const open = (x, y, z) => { const b = get(x, y, z); return b >= 0 && !SOLID[b]; };
  // Пол под клеткой: шаг вверх на 1 или вниз до 4
  const floorAt = (x, y, z) => {
    let f = y;
    if (!open(x, f, z)) { f++; if (!open(x, f, z)) return -1; }
    for (let n = 0; n < 5 && f > 0; n++, f--) if (!open(x, f - 1, z) || isLiquid(get(x, f - 1, z))) return f;
    return f;
  };
  const start = floorAt(px, py, pz);
  if (start < 0) return out;
  const queue = [[half, half]];
  floors[half * size + half] = start;
  for (let q = 0; q < queue.length; q++) {
    const [i, j] = queue[q], y = floors[j * size + i];
    for (const [dx, dz] of [[1, 0], [-1, 0], [0, 1], [0, -1]]) {
      const a = i + dx, b = j + dz;
      if (a < 0 || b < 0 || a >= size || b >= size || floors[b * size + a] !== -1) continue;
      if (Math.hypot(a - half, b - half) > half) continue;
      const f = floorAt(x0 + a, y, z0 + b);
      floors[b * size + a] = f < 0 ? -2 : f; // -2 — стена у прохода
      if (f >= 0) queue.push([a, b]);
    }
  }
  for (let j = 0; j < size; j++) for (let i = 0; i < size; i++) {
    const f = floors[j * size + i], o = (j * size + i) * 4;
    if (f === -1) continue;
    const id = f < 0 ? -1 : get(x0 + i, f - 1, z0 + j);
    const c = id > 0 ? blockColor(id) : [54, 60, 62];
    const k = f < 0 ? 0.8 : clamp(1 + (f - py) * 0.09, 0.5, 1.35) * (1 + grain(x0 + i, z0 + j) * 0.08);
    out[o] = c[0] * k;
    out[o + 1] = c[1] * k;
    out[o + 2] = c[2] * k;
    out[o + 3] = 255;
  }
  return out;
}

// Метка на карте: смещение от центра в долях радиуса; за краем — прижата к ободу (edge)
export function project(dx, dz, range, turn = 0) {
  const c = Math.cos(turn), s = Math.sin(turn);
  let x = (dx * c - dz * s) / range, y = (dx * s + dz * c) / range;
  const d = Math.hypot(x, y), edge = d > 0.9;
  if (edge) { x *= 0.9 / d; y *= 0.9 / d; }
  return { x, y, edge };
}

export function clockText(time, dayLength) {
  const m = Math.floor((((time / dayLength) * 24 + 6) % 24) * 60);
  return `${String(Math.floor(m / 60)).padStart(2, '0')}:${String(m % 60).padStart(2, '0')}`;
}
