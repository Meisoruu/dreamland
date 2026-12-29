// Физика блоков на сервере (сервер главный, клиенты только показывают):
//  - песок и гравий без опоры падают (в воде тонут) — клиентам уходит «fall»;
//  - кактус без опоры (под ним не песок и не кактус) ломается, по цепочке вверх;
//  - корешки без блока, за который держатся, отваливаются;
//  - кактус на песке растёт до 3 блоков.
// Проверки идут очередью, не больше BUDGET за тик.

import { AIR, CACTUS, FALLS, SAND_KIND, isLiquid } from '../game/js/blocks.js';
import { isRoots, rootsHeld } from '../game/js/roots.js';
import { HEIGHT, CHUNK } from '../game/js/config.js';

const BUDGET = 64;
const GROW_MIN = 40_000, GROW_MAX = 120_000; // мс до следующего роста кактуса
const MAX_CACTUS = 3;
const AROUND = [[0, -1, 0], [1, 0, 0], [-1, 0, 0], [0, 0, 1], [0, 0, -1]];
const key = (x, y, z) => `${x},${y},${z}`;

export class BlockPhysics {
  constructor(world, { onBlock, onFall }) {
    this.world = world;
    this.onBlock = onBlock; // (x, y, z, id, before?) — before передаётся, когда блок сломан физикой
    this.onFall = onFall;   // (x, y, z, to, id, origin)
    this.queue = [];
    this.queued = new Set();
    this.growth = new Map();  // верхушка кактуса "x,y,z" → когда вырасти (мс)
    this.scanned = new Set(); // чанки, где уже искали кактусы
  }

  // Блок (x, y, z) изменился: проверить его, соседа сверху и корешки вокруг
  notify(x, y, z) {
    this.#enqueue(x, y, z);
    this.#enqueue(x, y + 1, z);
    for (const [dx, dy, dz] of AROUND) {
      if (y + dy > 0 && isRoots(this.world.get(x + dx, y + dy, z + dz))) this.#enqueue(x + dx, y + dy, z + dz);
    }
  }

  #enqueue(x, y, z) {
    if (y < 1 || y >= HEIGHT) return;
    const k = key(x, y, z);
    if (this.queued.has(k)) return;
    this.queued.add(k);
    this.queue.push([x, y, z]);
  }

  tick(now) {
    for (let n = 0; n < BUDGET && this.queue.length; n++) {
      const [x, y, z] = this.queue.shift();
      this.queued.delete(key(x, y, z));
      this.#check(x, y, z, now);
    }
    let grown = 0;
    for (const [k, due] of this.growth) {
      if (due > now) continue;
      this.growth.delete(k);
      const [x, y, z] = k.split(',').map(Number);
      this.#grow(x, y, z, now);
      if (++grown >= 16) break;
    }
  }

  #check(x, y, z, now) {
    const w = this.world;
    const id = w.get(x, y, z);
    const below = w.get(x, y - 1, z);

    if (FALLS.has(id) && (below === AIR || isLiquid(below))) {
      // Ищем, куда упадёт: первая клетка снизу, которая не воздух и не вода
      let to = y - 1;
      while (to > 0 && (w.get(x, to - 1, z) === AIR || isLiquid(w.get(x, to - 1, z)))) to--;
      const above = w.get(x, y + 1, z);
      const origin = isLiquid(above) ? above : AIR; // падающий блок проходит сквозь жидкость
      // Обе клетки или ни одной: иначе блок пропадёт или удвоится (предел изменений мира)
      if (!w.setMany([[x, y, z, origin], [x, to, z, id]])) return;
      this.onFall(x, y, z, to, id, origin);
      this.notify(x, y, z); // блок выше потерял опору — по цепочке
      return;
    }

    if (isRoots(id)) {
      if (rootsHeld(id, (...p) => w.get(...p), x, y, z) || !w.set(x, y, z, AIR)) return;
      this.onBlock(x, y, z, AIR, id);
      this.notify(x, y, z);
      return;
    }

    if (id === CACTUS) {
      if (!SAND_KIND[below] && below !== CACTUS) {
        if (!w.set(x, y, z, AIR)) return; // без опоры кактус ломается
        this.onBlock(x, y, z, AIR, CACTUS); // 5-й аргумент — что было (сервер выронит кактус)
        this.#enqueue(x, y + 1, z);
        return;
      }
      this.#registerTop(x, y, z, now);
    }
  }

  // Высота кактуса, если (x, y, z) — его верхушка на песке; иначе 0
  #cactusHeight(x, y, z) {
    let h = 0;
    while (this.world.get(x, y - h, z) === CACTUS) h++;
    return SAND_KIND[this.world.get(x, y - h, z)] ? h : 0;
  }

  #registerTop(x, y, z, now) {
    if (this.world.get(x, y + 1, z) !== AIR) return;
    const h = this.#cactusHeight(x, y, z);
    if (h > 0 && h < MAX_CACTUS && y + 1 < HEIGHT) {
      const k = key(x, y, z);
      if (!this.growth.has(k)) this.growth.set(k, now + GROW_MIN + Math.random() * (GROW_MAX - GROW_MIN));
    }
  }

  #grow(x, y, z, now) {
    const w = this.world;
    if (w.get(x, y, z) !== CACTUS || w.get(x, y + 1, z) !== AIR) return;
    const h = this.#cactusHeight(x, y, z);
    if (h === 0 || h >= MAX_CACTUS) return;
    if (!w.set(x, y + 1, z, CACTUS)) return;
    this.onBlock(x, y + 1, z, CACTUS);
    this.#registerTop(x, y + 1, z, now);
  }

  // Находит кактусы в сгенерированном чанке (вызывается для чанков рядом с игроками)
  scanChunk(cx, cz, now) {
    const k = `${cx},${cz}`;
    if (this.scanned.has(k)) return;
    if (this.scanned.size > 20000) this.scanned.clear();
    this.scanned.add(k);
    const data = this.world.chunk(cx, cz);
    for (let i = 0; i < data.length; i++) {
      if (data[i] !== CACTUS) continue;
      const x = cx * CHUNK + (i & 15), y = i >> 8, z = cz * CHUNK + ((i >> 4) & 15);
      this.#registerTop(x, y, z, now);
    }
  }
}
