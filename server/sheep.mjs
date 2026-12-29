// Овцы на сервере: появление стадами, поведение (game/js/sheep-logic.js), испуг стада, удары, сохранение.
// Думают только овцы рядом с игроками (ACTIVE_R) — остальные стоят как были. Клиентам — состояние пачками.

import {F} from '../game/js/farm-data.js';
import { createSheep, sheepStep, herdCenters, scare, hurtSheep, forceState, updateSegment, SHEEP, EXPRESSIONS, STATE_INDEX } from '../game/js/sheep-logic.js';
import { CLIP_INDEX } from '../game/js/sheep-clips.js';
import { GRASS, DIRT, AIR, SOLID, TUFT, LEAF_KIND } from '../game/js/blocks.js';
import { CHUNK, HEIGHT } from '../game/js/config.js';
import { mulberry32 } from '../game/js/noise.js';

export const MAX_SHEEP = 240;      // во всём мире
const ACTIVE_R = 64;               // овцы дальше от всех игроков не думают
const SPAWN_CHANCE = 0.06;         // доля чанков с травой, где появляется стадо
const HERD_MIN_DIST = 40;          // стада не ближе друг к другу (при появлении)
export const REGROW_MIN = 60, REGROW_MAX = 120; // съеденная трава зарастает снова через столько секунд
const REGROW_LIMIT = 4000;         // столько мест ждут травы (больше — самое старое зарастает сразу)
const r2 = (v) => Math.round(v * 100) / 100;

export class SheepManager {
  // world — WorldStore (get, set, seed); random — генератор для поведения
  // natural — стада появляются сами при загрузке чанков (в проверках можно выключить)
  constructor(world, { random = Math.random, natural = true, simNow = () => 0 } = {}) {
    this.world = world;
    this.natural = natural;
    this.random = random;
    this.simNow = simNow;
    this.list = new Map();       // id → овца
    this.nextId = 1;
    this.nextHerd = 1;
    this.spawned = new Set();    // ключи чанков, где появление уже решено (решается один раз)
    this.sent = new Map();       // id → последнее разосланное состояние (строка)
    this.events = [];
    this.clock = 0;              // общее игровое время последнего шага (начала клипов — по нему)
    this.regrow = [];            // [x, y, z, через сколько секунд] — съеденная трава, которая зарастёт
  }

  // --- Сохранение (в level.json): { s: [[id, x, y, z, yaw, hp, herd, sheared, sleeping], …], c: [ключи чанков], n, h }
  load(raw) {
    if (!raw || typeof raw !== 'object') return;
    for (const e of Array.isArray(raw.s) ? raw.s : []) {
      if (!Array.isArray(e) || !e.slice(0, 7).every(Number.isFinite)) continue;
      const [id, x, y, z, yaw, hp, herd, sheared, sleeping] = e;
      if (this.list.size >= MAX_SHEEP || hp <= 0) continue;
      this.list.set(id, Object.assign(createSheep({ id, x, y, z, yaw, hp: Math.min(hp, SHEEP.HP), herd, sheared: !!sheared, sleeping: !!sleeping }),{growth:e[9]===1?1:0,kind:e[10]||0,coat:e[11]??id%255,adult:e[12],parents:e[13],milk:e[14],cool:e[15],lay:e[16],love:e[17],young:e[18]||0,full:e[19]}));
    }
    for (const k of Array.isArray(raw.c) ? raw.c : []) if (Number.isInteger(k)) this.spawned.add(k);
    for (const g of Array.isArray(raw.g) ? raw.g.slice(0, REGROW_LIMIT) : []) {
      if (Array.isArray(g) && g.length === 4 && g.slice(0, 3).every(Number.isInteger) && Number.isFinite(g[3])) this.regrow.push(g.slice(0, 4));
    }
    this.nextId = Math.max(Number.isInteger(raw.n) ? raw.n : 1, ...[...this.list.keys()].map((k) => k + 1), 1);
    this.nextHerd = Math.max(Number.isInteger(raw.h) ? raw.h : 1, ...[...this.list.values()].map((s) => s.herd + 1), 1);
  }

  save() {
    return {
      s: [...this.list.values()].map((s) => [s.id, r2(s.x), r2(s.y), r2(s.z), r2(s.yaw), s.hp, s.herd, s.sheared ? 1 : 0, s.state === 'sleep' ? 1 : 0,s.growth??0,s.kind||0,s.coat??s.id%255,s.adult,s.parents,s.milk,s.cool,s.lay,s.love,s.young||0,s.full]),
      c: [...this.spawned],
      g: this.regrow.map(([x, y, z, t]) => [x, y, z, r2(t)]),
      n: this.nextId,
      h: this.nextHerd,
    };
  }

  // Верх столбца: высота, на которой можно стоять, и блок под ногами
  #surface(x, z) {
    for (let y = HEIGHT - 2; y > 0; y--) {
      const b = this.world.get(x, y, z);
      if(F[b]?.plant)continue;
      if (b !== AIR) return SOLID[b] ? { y: y + 1, block: b } : null; // вода, листва сверху — не годится
    }
    return null;
  }

  // Стадо из n овец у (x, z); возвращает овец (пусто, если места нет или предел)
  spawnHerd(x, z, n) {
    const out = [];
    const herd = this.nextHerd++;
    const rnd = mulberry32((this.world.seed ^ (x * 73856093) ^ (z * 19349663)) >>> 0);
    for (let i = 0; i < n * 4 && out.length < n && this.list.size < MAX_SHEEP; i++) {
      const sx = Math.floor(x + (rnd() - 0.5) * 6), sz = Math.floor(z + (rnd() - 0.5) * 6);
      const s = this.#surface(sx, sz);
      if (!s || LEAF_KIND[s.block] || SOLID[this.world.get(sx, s.y, sz)] || SOLID[this.world.get(sx, s.y + 1, sz)]) continue;
      if (out.some((o) => Math.hypot(o.x - sx - 0.5, o.z - sz - 0.5) < 1.1)) continue;
      const sh = createSheep({ id: this.nextId++, x: sx + 0.5, y: s.y, z: sz + 0.5, herd, yaw: rnd() * Math.PI * 2 });
      this.list.set(sh.id, sh);
      out.push(sh);
    }
    return out;
  }

  // Чанк впервые понадобился игроку — решить, появится ли тут стадо (один раз на чанк, по seed)
  onChunk(cx, cz) {
    const key = ((cx + 2048) << 12) | (cz + 2048);
    if (!this.natural || this.spawned.has(key)) return [];
    this.spawned.add(key);
    const rnd = mulberry32((this.world.seed * 31 + cx * 92821 + cz * 68917) >>> 0);
    if (rnd() > SPAWN_CHANCE || this.list.size >= MAX_SHEEP) return [];
    const x = cx * CHUNK + 4 + Math.floor(rnd() * 8), z = cz * CHUNK + 4 + Math.floor(rnd() * 8);
    const s = this.#surface(x, z);
    if (!s || !TUFT[s.block]) return []; // только там, где растёт трава
    for (const o of this.list.values()) if (Math.hypot(o.x - x, o.z - z) < HERD_MIN_DIST) return [];
    const kind=Math.floor(rnd()*3);
    const herd=this.list.size>=MAX_SHEEP-40?[]:this.spawnHerd(x+.5,z+.5,2+Math.floor(rnd()*3));
    for(const a of herd){a.kind=kind;a.coat=Math.floor(rnd()*255)}
    return herd;
  }

  // Шаг: players — [{ id, x, y, z, sneak }], phase — доля суток.
  // Возвращает { eaten: [[x, y, z]] — трава стала землёй, grown: [[x, y, z]] — земля снова заросла }
  step(dt, players, phase, clock = this.clock + dt) {
    this.clock = clock;
    const grown = this.#regrowStep(dt);
    const active = [];
    for (const sh of this.list.values()) {
      if (players.some((p) => Math.hypot(p.x - sh.x, p.z - sh.z) < ACTIVE_R)) active.push(sh);
    }
    if (!active.length) return { eaten: [], grown, fallen: [] };
    const centers = herdCenters(active);
    const events = [];
    const ctx = { world: this.world, dt, phase, players, herd: null, rng: this.random, events, clock };
    for (const sh of active) {
      ctx.herd = centers.get(sh.herd) ?? null;
      sheepStep(sh, ctx);
      updateSegment(sh, clock);
    }
    const eaten = [], fallen = [];
    for (const e of events) {
      if (e.type === 'fall') fallen.push(e);
      if (e.type === 'scare') this.#spread(e, players, false);
      const turf = e.type === 'eat' ? this.world.get(e.x, e.y, e.z) : AIR;
      if (TUFT[turf]) {
        const sh=this.list.get(e.id);
        if(sh?.sheared){if(sh.growth){sh.sheared=false;sh.growth=0}else sh.growth=1}
        if (turf !== GRASS) continue; // степной и снежный дёрн овца щиплет, но не выедает до земли
        eaten.push([e.x, e.y, e.z]);
        if (this.regrow.length >= REGROW_LIMIT) grown.push(...this.#grow(this.regrow.shift()));
        this.regrow.push([e.x, e.y, e.z, REGROW_MIN + this.random() * (REGROW_MAX - REGROW_MIN)]);
      }
    }
    return { eaten, grown, fallen };
  }

  // Съеденная трава зарастает: земля под открытым воздухом снова становится травой (если её не убрали)
  #regrowStep(dt) {
    const grown = [];
    let keep = 0;
    for (const g of this.regrow) {
      g[3] -= dt;
      if (g[3] > 0) this.regrow[keep++] = g;
      else grown.push(...this.#grow(g));
    }
    this.regrow.length = keep;
    return grown;
  }

  #grow([x, y, z]) {
    if (this.world.get(x, y, z) !== DIRT || SOLID[this.world.get(x, y + 1, z)]) return [];
    return [[x, y, z]];
  }

  // Испуг передаётся соседям в SPREAD_R (кроме тех, к кому крадутся, — если это не удар)
  #spread(e, players, hit) {
    for (const o of this.list.values()) {
      if (o.state === 'flee' || Math.hypot(o.x - e.x, o.z - e.z) > SHEEP.SPREAD_R) continue;
      if (!hit) {
        let near = null, nd = Infinity;
        for (const p of players) {
          const d = Math.hypot(p.x - o.x, p.z - o.z);
          if (d < nd) { nd = d; near = p; }
        }
        if (near?.sneak && nd < SHEEP.ALERT_R) continue;
      }
      scare(o, e.fx, e.fz, SHEEP.FLEE_TIME, this.clock);
    }
  }

  // Удар игрока по овце: урон dmg из точки (fx, fz). Возвращает { dead, sheep }
  // clock — общее время сейчас (начало клипа удара); по умолчанию — время последнего шага
  hit(id, dmg, fx, fz, clock = this.clock) {
    const sh = this.list.get(id);
    if (!sh) return null;
    this.clock = Math.max(this.clock, clock);
    const dead = hurtSheep(sh, dmg, fx, fz, clock);
    this.#spread({ x: sh.x, z: sh.z, fx, fz }, [], true);
    if (dead) this.list.delete(id);
    return { dead, sheep: sh };
  }

  // Для сети: [id, состояние, клип, начало клипа, x, y, z, yaw, цель x, цель z, начало пути, скорость, лицо, флаги, взгляд].
  // Состояние — номер в STATE_NAMES, клип — в CLIP_NAMES, лицо — в FACE_NAMES; «начало» — общее игровое время.
  // Путь — отрезок: с точки (x, y, z) в момент «начало пути» к цели со скоростью; клиенты сами ведут овцу и
  // сами играют анимацию (кости по сети не ходят). Взгляд — id игрока, на которого смотрит (0 — ни на кого):
  // поворот головы клиенты считают сами. Уходит только когда что-то из этого меняется
  static pack(sh, now = 0) {
    const face = sh.forceFace && now < sh.forceUntil ? sh.forceFace : sh.expr;
    const g = sh.seg ?? { x: sh.x, y: sh.y, z: sh.z, yaw: sh.yaw, tx: sh.x, tz: sh.z, t0: sh.now ?? 0, speed: 0 };
    return [sh.id, STATE_INDEX[sh.state] ?? 0, CLIP_INDEX[sh.clip] ?? 0, r2(sh.clipStart), r2(g.x), r2(g.y), r2(g.z), r2(g.yaw),
      r2(g.tx), r2(g.tz), r2(g.t0), r2(g.speed), Math.max(0, EXPRESSIONS.indexOf(face)), (sh.sheared ? (sh.growth?3:1) : 0)|((sh.kind||0)<<2)|((sh.young||0)<<4)|((sh.coat??sh.id%255)<<8), sh.lookId | 0];
  }

  // Отладка (команда хоста): включить овце состояние; from — игрок (для испуга и взгляда)
  setState(id, name, from = null) {
    const sh = this.list.get(id);
    if (!sh || !forceState(sh, name, this.clock, from)) return false;
    updateSegment(sh, this.clock);
    return true;
  }

  // Лицо по команде (/face): name — имя из FACE_NAMES или null (снова по состоянию); на secs секунд
  setFace(id, name, secs = 15) {
    const sh = this.list.get(id);
    if (!sh) return false;
    if (name === null) sh.forceFace = null;
    else if (EXPRESSIONS.includes(name)) {
      sh.forceFace = name;
      sh.forceUntil = this.simNow() + secs * 1000;
    } else return false;
    return true;
  }

  // Ближайшая к точке овца (не дальше maxD) или null
  nearest(x, y, z, maxD = 16) {
    let best = null, bd = maxD;
    for (const sh of this.list.values()) {
      const d = Math.hypot(sh.x - x, sh.y - y, sh.z - z);
      if (d < bd) { bd = d; best = sh; }
    }
    return best;
  }

  // Изменившиеся с прошлой рассылки (только думающие)
  changed() {
    const out = [];
    for (const sh of this.list.values()) {
      const p = SheepManager.pack(sh, this.simNow());
      const key = p.slice(1).join(',');
      if (this.sent.get(sh.id) !== key) {
        this.sent.set(sh.id, key);
        out.push(p);
      }
    }
    return out;
  }

  inChunk(cx, cz) {
    const out = [];
    for (const sh of this.list.values()) if (Math.floor(sh.x / CHUNK) === cx && Math.floor(sh.z / CHUNK) === cz) out.push(SheepManager.pack(sh, this.simNow()));
    return out;
  }
}

