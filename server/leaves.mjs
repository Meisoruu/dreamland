// Опадающая листва: срубили дерево — листья, рядом с которыми больше нет ни одного бревна, по одному осыпаются.
// Лист держится, пока в REACH клетках от него (по каждой оси) есть бревно: у всех деревьев игры так, поэтому
// соседние деревья целы, даже если кроны срослись. Листья, поставленные игроком, не опадают.

import { AIR, LOG_KIND, LEAF_KIND } from '../game/js/blocks.js';
import { HEIGHT } from '../game/js/config.js';

export const REACH = 3;
export const FALL_TIME = [0.4, 5]; // с: через сколько после последнего удара топора падает лист
const EVERY = 0.2;                 // с между порциями: чанк перестраивается один раз на порцию

export class LeafFall {
  // onFall([[x, y, z, AIR, был], …]) — эти листья только что упали; random — 0…1
  constructor(world, onFall, random = Math.random) {
    this.world = world;
    this.onFall = onFall;
    this.random = random;
    this.time = 0;
    this.next = 0;
    this.due = new Map(); // "x,y,z" → { at: [x, y, z], t }
  }

  // Бревно (x, y, z) исчезло: листья, которые держались только на нём, скоро упадут
  logGone(x, y, z) {
    const R = REACH, S = R * 2, W = S * 2 + 1;
    // Все брёвна, до которых дотягивается хоть один лист рядом: иначе для каждого листа смотреть 343 клетки
    const logs = [];
    for (let i = 0; i < W * W * W; i++) {
      const X = x - S + (i % W), Y = y - S + Math.floor(i / (W * W)), Z = z - S + (Math.floor(i / W) % W);
      if (LOG_KIND[this.world.get(X, Y, Z)]) logs.push([X, Y, Z]);
    }
    for (let Y = Math.max(1, y - R); Y <= Math.min(HEIGHT - 1, y + R); Y++) {
      for (let Z = z - R; Z <= z + R; Z++) {
        for (let X = x - R; X <= x + R; X++) {
          const key = `${X},${Y},${Z}`;
          if (this.due.has(key) || !LEAF_KIND[this.world.get(X, Y, Z)] || this.world.changed(X, Y, Z)) continue;
          if (logs.some(([a, b, c]) => Math.abs(a - X) <= R && Math.abs(b - Y) <= R && Math.abs(c - Z) <= R)) continue;
          this.due.set(key, { at: [X, Y, Z], t: this.time + FALL_TIME[0] + this.random() * (FALL_TIME[1] - FALL_TIME[0]) });
        }
      }
    }
  }

  // Рядом с листом снова есть бревно (поставили, пока листва опадала)
  #held([x, y, z]) {
    for (let Y = y - REACH; Y <= y + REACH; Y++) for (let Z = z - REACH; Z <= z + REACH; Z++) for (let X = x - REACH; X <= x + REACH; X++) {
      if (LOG_KIND[this.world.get(X, Y, Z)]) return true;
    }
    return false;
  }

  tick(dt) {
    this.time += dt;
    if (!this.due.size || this.time < this.next) return;
    this.next = this.time + EVERY;
    this.#drop((d) => d.t <= this.time);
  }

  // Мир закрывается: то, что ещё не упало, падает сразу — иначе висело бы в воздухе после загрузки
  finish() {
    this.#drop(() => true);
  }

  #drop(ready) {
    const fallen = [];
    for (const [key, d] of this.due) {
      if (!ready(d)) continue;
      this.due.delete(key);
      const [x, y, z] = d.at, leaf = this.world.get(x, y, z);
      if (!LEAF_KIND[leaf] || this.world.changed(x, y, z) || this.#held(d.at)) continue;
      if (this.world.set(x, y, z, AIR)) fallen.push([x, y, z, AIR, leaf]); // предел изменений мира — лист остаётся
    }
    if (fallen.length) this.onFall(fallen);
  }
}
