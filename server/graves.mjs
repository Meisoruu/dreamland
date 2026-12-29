// Места смерти: вещи погибшего лежат, пока их не заберут (обычные предметы исчезают через 5 минут),
// и сохраняются вместе с миром. Владелец видит метку на карте и в мире; нет вещей — нет метки.
// Сами вещи — обычные предметы мира (item-entities.mjs) с полем grave = номер места.

import { SLOTS, RESULT, cleanStack, updateResult } from '../game/js/inventory.js';
import { HEIGHT, WORLD_LIMIT } from '../game/js/config.js';
import { SOLID } from '../game/js/blocks.js';

export const PER_PLAYER = 5; // больше — вещи самого старого места становятся обычными и со временем исчезнут
const MAX_SAVED = 400;
const round = (v) => Math.round(v * 100) / 100;

// Всё, что было у игрока: ячейки (без результата создания) и стопка «в руке»; инвентарь остаётся пустым
export function takeAll(inv) {
  const out = [];
  for (let i = 0; i < SLOTS; i++) {
    if (i !== RESULT && inv.slots[i]) out.push(inv.slots[i]);
    inv.slots[i] = null;
  }
  if (inv.cursor) out.push(inv.cursor);
  inv.cursor = null;
  updateResult(inv);
  return out;
}

export class Graves {
  // onChange(nick, freshId) — у игрока изменился список мест
  constructor(world, items, onChange = () => {}) {
    this.world = world;
    this.items = items;
    this.onChange = onChange;
    this.list = new Map(); // номер → { id, nick, x, y, z }
    this.nextId = 1;
  }

  #things(id) {
    return [...this.items.list.values()].filter((e) => e.grave === id);
  }

  // Упал за край мира или в пустоту — вещи окажутся на поверхности
  #place({ x, y, z }) {
    const edge = WORLD_LIMIT - 1;
    const p = { x: Math.max(-edge, Math.min(edge, x)), y, z: Math.max(-edge, Math.min(edge, z)) };
    if (y < 1) {
      p.y = HEIGHT - 1;
      while (p.y > 1 && !SOLID[this.world.get(Math.floor(p.x), Math.floor(p.y) - 1, Math.floor(p.z))]) p.y--;
    }
    p.y = Math.min(HEIGHT - 1, p.y);
    return p;
  }

  // Рассыпать вещи; возвращает новые предметы (разослать клиентам)
  add(nick, at, stacks, random = Math.random) {
    if (!stacks.length) return [];
    const p = this.#place(at),
      id = this.nextId++;
    this.list.set(id, { id, nick, ...p });
    const made = stacks.map((st) => {
      const a = random() * Math.PI * 2,
        v = 0.4 + random() * 1.6;
      const e = this.items.spawn(st, p.x, p.y + 0.6, p.z, Math.sin(a) * v, 2 + random() * 1.5, Math.cos(a) * v, {
        delay: 1.5,
      });
      e.grave = id;
      return e;
    });
    const mine = this.of(nick);
    if (mine.length > PER_PLAYER) this.#forget(mine[0].id);
    this.onChange(nick, id);
    return made;
  }

  #forget(id) {
    for (const e of this.#things(id)) {
      e.grave = undefined;
      e.born = this.items.clock();
    }
    this.list.delete(id);
  }

  of(nick) {
    return [...this.list.values()].filter((g) => g.nick === nick);
  }

  // Для сети: [номер, x, y, z, сколько стопок]
  pack(nick) {
    return this.of(nick).map((g) => [g.id, round(g.x), round(g.y), round(g.z), this.#things(g.id).length]);
  }

  // Вещи сдвинулись, слились или их забрали — ids: какие места проверить
  refresh(ids) {
    for (const id of ids) {
      const g = this.list.get(id);
      if (!g) continue;
      const things = this.#things(id);
      if (!things.length) {
        this.list.delete(id);
        this.onChange(g.nick);
        continue;
      }
      // Упали с высоты, всплыли — метка идёт за вещами
      const mid = (k) => things.reduce((s, e) => s + e[k], 0) / things.length;
      const next = { x: mid('x'), y: mid('y'), z: mid('z') };
      if (Math.hypot(next.x - g.x, next.y - g.y, next.z - g.z) < 0.7) continue;
      Object.assign(g, next);
      this.onChange(g.nick);
    }
  }

  save() {
    return [...this.list.values()].slice(-MAX_SAVED).map((g) => ({
      nick: g.nick,
      x: round(g.x),
      y: round(g.y),
      z: round(g.z),
      items: this.#things(g.id).map((e) => [e.st.id, e.st.n, e.st.d ?? 0, round(e.x), round(e.y), round(e.z)]),
    }));
  }

  load(saved) {
    if (!Array.isArray(saved)) return;
    const inside = (x, y, z) =>
      [x, y, z].every(Number.isFinite) &&
      Math.abs(x) <= WORLD_LIMIT &&
      Math.abs(z) <= WORLD_LIMIT &&
      y >= 0 &&
      y <= HEIGHT;
    for (const g of saved.slice(-MAX_SAVED)) {
      if (typeof g?.nick !== 'string' || !inside(g.x, g.y, g.z) || !Array.isArray(g.items)) continue;
      const id = this.nextId++;
      let n = 0;
      for (const raw of g.items.slice(0, SLOTS + 1)) {
        const st = Array.isArray(raw) ? cleanStack(raw) : null;
        if (!st) continue;
        const [x, y, z] = inside(raw[3], raw[4], raw[5]) ? raw.slice(3) : [g.x, g.y + 0.2, g.z];
        this.items.spawn(st, x, y, z).grave = id;
        n++;
      }
      if (n) this.list.set(id, { id, nick: g.nick, x: g.x, y: g.y, z: g.z });
    }
  }
}
