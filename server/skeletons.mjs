// Скелеты заброшенных шахт: где лежат груды костей и какие уже разбиты.
// Места случайные, но от seed мира, поэтому при каждом запуске одни и те же. Разбитые груды запоминаются
// в level.json (поле bones) и больше не появляются. Сколько их и где не лежат — skeletons в enemy-config.js.

import { skeletons as S } from '../game/js/enemy-config.js';
import { FEATURES } from '../game/js/config.js';
import { AIR, SOLID, STONE } from '../game/js/blocks.js';
import { blockIndex, chunkKey } from '../game/js/worldgen.js';
import { hash2, mulberry32 } from '../game/js/noise.js';
import { distance } from './enemy-terrain.mjs';

const CELL = FEATURES.mine.cell;
const MAX_SAVED = 4000;
const LOOK = 6; // на сколько клеток вперёд проверять, что череп смотрит не в стену
const SIDES = [
  [0, 1],
  [1, 0],
  [0, -1],
  [-1, 0],
];
const { floor, hypot } = Math;
const cell = (x, z) => x + ',' + z;

// Пол шахты по её плану: 'x,z' → { x, y, z, free }, где y — первая клетка над полом.
// free — клетка пустая; с рельсами или факелом она проходима и просматривается, но кости туда не кладём
function ground(mine) {
  const { walk, floor: base } = mine.info,
    chunks = new Map(),
    out = new Map();
  for (let i = 0; i < walk.length; i += 2) {
    const x = walk[i],
      z = walk[i + 1],
      key = chunkKey(x >> 4, z >> 4);
    if (!chunks.has(key))
      chunks.set(key, new Map(Array.from(mine.chunks.get(key)?.list ?? [], (v) => [v >>> 12, v & 511])));
    const at = (y) => chunks.get(key).get(blockIndex(x & 15, y, z & 15)) ?? STONE;
    // Боковой штрек может спускаться под главный, поэтому пол ищем снизу
    for (let y = base - 6; y <= base + 1; y++)
      if (!SOLID[at(y)] && !SOLID[at(y + 1)] && SOLID[at(y - 1)]) {
        out.set(cell(x, z), { x, y, z, free: at(y) === AIR && at(y + 1) === AIR });
        break;
      }
  }
  return out;
}

// Груды костей одной шахты: [{ key, x, y, z, yaw }, …]
export function piles(seed, mine) {
  const random = mulberry32(floor(hash2(mine.x, mine.z, seed ^ 0xb0e5) * 4294967296)),
    plan = ground(mine),
    list = [];
  const cells = [...plan.values()].filter((c) => c.free && hypot(c.x - mine.x, c.z - mine.z) >= S.entrance);
  for (let i = cells.length - 1; i > 0; i--) {
    const j = floor(random() * (i + 1));
    [cells[i], cells[j]] = [cells[j], cells[i]];
  }
  const [min, max] = S.count,
    count = min + floor(random() * (max - min + 1));
  for (const { x, y, z } of cells) {
    if (list.length >= count) break;
    if (list.some((q) => hypot(q.x - x - 0.5, q.z - z - 0.5) < S.apart)) continue;
    // Череп смотрит туда, где впереди есть место; если таких сторон несколько — в случайную
    const views = SIDES.map(([dx, dz]) => {
      let n = 0;
      while (n < LOOK && Math.abs((plan.get(cell(x + dx * (n + 1), z + dz * (n + 1)))?.y ?? 1e9) - y) <= n + 1) n++;
      return { dx, dz, n };
    });
    const best = Math.max(...views.map((v) => v.n)),
      open = views.filter((v) => v.n >= Math.min(best, LOOK - 1)),
      { dx, dz } = open[floor(random() * open.length)];
    if (best < 3) continue; // тесный угол: оттуда груда никого не увидит
    const yaw = Math.atan2(dx, dz) + (random() - 0.5) * 0.7;
    list.push({ key: [x, y, z].join(), x: x + 0.5, y, z: z + 0.5, yaw });
  }
  return list;
}

export class Skeletons {
  constructor(world) {
    this.world = world;
    this.slain = new Set(); // ключи разбитых груд
    this.mines = new Map();
  }
  // Целые груды не дальше r от точки p
  near(p, r) {
    const { gen, seed } = this.world,
      out = [];
    if (!gen.planAt) return out;
    for (let i = floor((p.x - r) / CELL); i <= floor((p.x + r) / CELL); i++)
      for (let j = floor((p.z - r) / CELL); j <= floor((p.z + r) / CELL); j++) {
        const mine = gen.planAt('mine', i * CELL, j * CELL);
        if (!mine) continue;
        const id = cell(mine.x, mine.z);
        if (!this.mines.has(id)) this.mines.set(id, piles(seed, mine));
        for (const q of this.mines.get(id)) if (!this.slain.has(q.key) && distance(p, q) < r) out.push(q);
      }
    return out;
  }
  kill(key) {
    this.slain.add(key);
    this.world.levelDirty = true;
  }
  save() {
    return [...this.slain].slice(-MAX_SAVED);
  }
  load(saved) {
    if (!Array.isArray(saved)) return; // мир сохранён до появления скелетов
    for (const key of saved.slice(-MAX_SAVED))
      if (typeof key === 'string' && /^-?\d{1,5},\d{1,3},-?\d{1,5}$/.test(key)) this.slain.add(key);
  }
}
