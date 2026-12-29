// Грубая карта построек в полосе облаков: сетка клеток OBST_CELL×OBST_CELL блоков, в клетке — сколько твёрдых
// блоков в полосе высот OBST_Y0…OBST_Y1. По ней клиенты раздвигают облака вокруг построек (сами клиенты
// далёкие чанки не знают). Строится лениво по чанкам при первом обращении (старт мира не блокируется) и
// всегда выводится из блоков мира — отдельно не хранится, после перезапуска та же.

import { CHUNK } from '../game/js/config.js';
import { SOLID } from '../game/js/blocks.js';
import { OBST_CELL, OBST_Y0, OBST_Y1 } from '../game/js/cloud-field.js';

const PER = CHUNK / OBST_CELL; // клеток по стороне чанка
const cellKey = (ox, oz) => (ox + 16384) * 32768 + (oz + 16384);
const chunkKey = (cx, cz) => ((cx + 2048) << 12) | (cz + 2048);

export class ObstacleMap {
  constructor(world) {
    this.world = world;
    this.offset = world.gen?.offset ?? 0;
    this.cells = new Map(); // ключ клетки → число твёрдых блоков (только ненулевые)
    this.ready = new Set(); // чанки, клетки которых уже посчитаны
    this.dirty = new Set(); // изменившиеся клетки — для рассылки
  }

  #count(ox, oz) {
    let n = 0;
    for (let y = OBST_Y0; y <= OBST_Y1; y++) {
      for (let z = oz * OBST_CELL; z < (oz + 1) * OBST_CELL; z++) {
        for (let x = ox * OBST_CELL; x < (ox + 1) * OBST_CELL; x++) n += SOLID[this.world.get(x, y + this.offset, z)];
      }
    }
    return n;
  }

  #ensure(cx, cz) {
    const ck = chunkKey(cx, cz);
    if (this.ready.has(ck)) return;
    this.ready.add(ck);
    for (let i = 0; i < PER; i++) {
      for (let j = 0; j < PER; j++) {
        const ox = cx * PER + i, oz = cz * PER + j;
        const n = this.#count(ox, oz);
        if (n) this.cells.set(cellKey(ox, oz), n);
      }
    }
  }

  // Клетки чанка для клиента: плоский [ox, oz, число, …] (только ненулевые)
  chunkCells(cx, cz) {
    this.#ensure(cx, cz);
    const out = [];
    for (let i = 0; i < PER; i++) {
      for (let j = 0; j < PER; j++) {
        const ox = cx * PER + i, oz = cz * PER + j;
        const n = this.cells.get(cellKey(ox, oz));
        if (n) out.push(ox, oz, n);
      }
    }
    return out;
  }

  get(ox, oz) {
    this.#ensure(Math.floor(ox / PER), Math.floor(oz / PER));
    return this.cells.get(cellKey(ox, oz)) ?? 0;
  }

  // Блок изменился (place, break, физика). Чанк ещё не считали — посчитаем потом уже с изменением.
  onBlockChange(x, y, z, before, after) {
    y -= this.offset;
    if (y < OBST_Y0 || y > OBST_Y1) return;
    const delta = SOLID[after] - SOLID[before];
    if (!delta) return;
    const ox = Math.floor(x / OBST_CELL), oz = Math.floor(z / OBST_CELL);
    if (!this.ready.has(chunkKey(Math.floor(ox / PER), Math.floor(oz / PER)))) return;
    const k = cellKey(ox, oz);
    const n = Math.max(0, (this.cells.get(k) ?? 0) + delta);
    if (n) this.cells.set(k, n);
    else this.cells.delete(k);
    this.dirty.add(k);
  }

  // Изменившиеся клетки с прошлого раза: [[ox, oz, число], …] (0 — препятствия больше нет)
  takeDirty() {
    const out = [];
    for (const k of this.dirty) {
      const ox = Math.floor(k / 32768) - 16384, oz = (k % 32768) - 16384;
      out.push([ox, oz, this.cells.get(k) ?? 0]);
    }
    this.dirty.clear();
    return out;
  }
}
