// Предметы, лежащие в мире (выпали из блока или выброшены игроком). Считает сервер: падение, земля,
// вода, стены; одинаковые лежащие рядом сливаются; через DESPAWN исчезают. Клиенты только рисуют.

import { SOLID, isLiquid, liquidHeight } from '../game/js/blocks.js';
import { maxStack } from '../game/js/items.js';

const GRAVITY = 18;
const R = 0.125;            // полуразмер предмета
const DESPAWN = 300;        // с
const MAX_ITEMS = 500;      // больше — исчезают самые старые
const MERGE_DIST = 0.7;

export class ItemEntities {
  // world — get(x, y, z); clock() — секунды
  constructor(world, { clock = () => 0 } = {}) {
    this.world = world;
    this.clock = clock;
    this.list = new Map(); // eid → предмет
    this.nextId = 1;
    this.mergeT = 0;
  }

  // st — стопка { id, n, d? }; delay — через сколько секунд можно подобрать; owner — кто выбросил
  spawn(st, x, y, z, vx = 0, vy = 0, vz = 0, { delay = 0.5 } = {}) {
    if (this.list.size >= MAX_ITEMS) {
      for (const old of this.list.values()) if (!old.grave) { this.list.delete(old.eid); break; } // вещи погибших не трогаем
    }
    const e = { eid: this.nextId++, st: { ...st }, x, y, z, vx, vy, vz, born: this.clock(), pickAt: this.clock() + delay, rest: false };
    this.list.set(e.eid, e);
    return e;
  }

  remove(eid) {
    return this.list.delete(eid);
  }

  #solid(x, y, z) {
    return SOLID[this.world.get(Math.floor(x), Math.floor(y), Math.floor(z))] === 1;
  }

  // near(e) — есть ли рядом игрок: вещи погибшего, которые уже улеглись (или плавают), без игроков не считаем
  // (иначе сервер держал бы в памяти далёкие чанки). Возвращает { moved: [предметы], gone: [eid] } — что разослать клиентам
  step(dt, near = () => true) {
    const moved = [], gone = [];
    const now = this.clock();
    for (const e of this.list.values()) {
      if (e.grave && (e.rest || now - e.born > 15) && !near(e)) continue;
      if (!e.grave && now - e.born > DESPAWN) {
        this.list.delete(e.eid);
        gone.push(e.eid);
        continue;
      }
      if (e.rest) {
        // Лежит: проверяем, не убрали ли опору и не замуровали ли его
        if (this.#solid(e.x, e.y - R - 0.05, e.z) && !this.#solid(e.x, e.y, e.z)) continue;
        e.rest = false;
      }
      const blockY = Math.floor(e.y), waterId = this.world.get(Math.floor(e.x), blockY, Math.floor(e.z));
      const surface = blockY + liquidHeight(waterId, this.world.get(Math.floor(e.x), blockY + 1, Math.floor(e.z)));
      const inWater = isLiquid(waterId) && e.y - R < surface;
      // Замурован блоком — выталкиваем наверх
      if (this.#solid(e.x, e.y, e.z)) {
        e.y = Math.floor(e.y) + 1 + R;
        e.vy = 0;
      }
      e.vy -= (inWater ? 0 : GRAVITY) * dt;
      if (inWater) {
        if (e.y <= surface + R && e.vy <= 0) {
          e.y = surface + R;
          e.vy = 0;
        } else e.vy = Math.min(2, e.vy + 22 * dt);
        e.vx *= 0.9;
        e.vz *= 0.9;
      }
      // По осям, как у игрока: упёрся — скорость по оси в ноль
      const nx = e.x + e.vx * dt;
      if (this.#solid(nx + Math.sign(e.vx) * R, e.y, e.z)) e.vx = 0;
      else e.x = nx;
      const nz = e.z + e.vz * dt;
      if (this.#solid(e.x, e.y, nz + Math.sign(e.vz) * R)) e.vz = 0;
      else e.z = nz;
      const ny = e.y + e.vy * dt;
      let ground = false;
      if (e.vy < 0 && this.#solid(e.x, ny - R, e.z)) {
        e.y = Math.floor(ny - R) + 1 + R;
        e.vy = 0;
        ground = true;
      } else if (e.vy > 0 && this.#solid(e.x, ny + R, e.z)) {
        e.vy = 0;
      } else e.y = ny;
      if (e.y < -10) {
        this.list.delete(e.eid);
        gone.push(e.eid);
        continue;
      }
      if (ground) {
        e.vx *= 0.6;
        e.vz *= 0.6;
        if (Math.abs(e.vx) < 0.05 && Math.abs(e.vz) < 0.05) {
          e.vx = e.vz = 0;
          e.rest = true;
        }
      }
      moved.push(e);
    }
    // Слияние раз в секунду: одинаковые лежащие рядом → одна стопка
    this.mergeT += dt;
    if (this.mergeT >= 1) {
      this.mergeT = 0;
      const rest = [...this.list.values()].filter((e) => e.rest);
      for (const a of rest) {
        if (!this.list.has(a.eid)) continue;
        for (const b of rest) {
          if (a === b || !this.list.has(b.eid) || a.st.id !== b.st.id || a.grave !== b.grave || a.st.d || b.st.d) continue;
          if (Math.hypot(a.x - b.x, a.y - b.y, a.z - b.z) > MERGE_DIST || a.st.n + b.st.n > maxStack(a.st.id)) continue;
          a.st.n += b.st.n;
          a.born = Math.max(a.born, b.born);
          this.list.delete(b.eid);
          gone.push(b.eid);
          moved.push(a);
        }
      }
    }
    return { moved, gone };
  }

  // Для сети: [eid, id, n, x, y, z]
  static pack(e) {
    const r = (v) => Math.round(v * 100) / 100;
    return [e.eid, e.st.id, e.st.n, r(e.x), r(e.y), r(e.z)];
  }
}
