import {
  C,
  isLava,
  isWater,
  lavaAmount,
  flowingLava,
  AIR,
  BEDROCK,
  LEAF_KIND,
  LOG_KIND,
  PLANKS,
  WOOL,
  STONE,
  ROOTS,
} from '../game/js/blocks.js';
import { HEIGHT, WORLD_LIMIT } from '../game/js/config.js';
import { HOME } from '../game/js/home-models.js';
import { F } from '../game/js/farm-data.js';

const SIDES = [
  [1, 0],
  [-1, 0],
  [0, 1],
  [0, -1],
];
const DIRS = [[0, -1, 0], ...SIDES.map(([x, z]) => [x, 0, z]), [0, 1, 0]];
const burns = (id) => id === PLANKS || id === WOOL || LOG_KIND[id] === 1 || LEAF_KIND[id] === 1;
const key = (x, y, z) => `${x},${y},${z}`;
export const LAVA_TICK_SECONDS = 1.5;
// Minecraft Java 1.16.5 overworld rules, recovered from the user's local JAR.
export class Lava {
  constructor(w, send, { random = Math.random, perTick = 48 } = {}) {
    this.w = w;
    this.send = send;
    this.random = random;
    this.perTick = perTick;
    this.queue = new Map();
    this.time = 0;
    this.embers = new Map();
  }
  get pending() {
    return this.queue.size;
  }
  loaded(x, z) {
    return !this.w.isChunkLoaded || this.w.isChunkLoaded(x >> 4, z >> 4);
  }
  get(x, y, z) {
    if (y < 1) return BEDROCK;
    if (y >= HEIGHT) return AIR;
    if (Math.abs(x) > WORLD_LIMIT || Math.abs(z) > WORLD_LIMIT || !this.loaded(x, z)) return undefined;
    return this.w.getLoaded(x, y, z);
  }
  add(x, y, z, delay = LAVA_TICK_SECONDS) {
    if (y < 1 || y >= HEIGHT || !isLava(this.get(x, y, z))) return;
    const k = key(x, y, z);
    if (!this.queue.has(k)) this.queue.set(k, { p: [x, y, z], due: this.time + delay });
  }
  change(x, y, z, before, after) {
    if (isLava(after)) this.add(x, y, z);
    else this.queue.delete(key(x, y, z));
    for (const [dx, dy, dz] of DIRS) this.add(x + dx, y + dy, z + dz);
    // Cooling is a block-neighbour reaction, not a delayed fluid-spread tick.
    for (const [X, Y, Z] of [[x, y, z], ...DIRS.map(([dx, dy, dz]) => [x + dx, y + dy, z + dz])]) {
      if (isLava(this.get(X, Y, Z)) && DIRS.slice(1).some(([dx, dy, dz]) => isWater(this.get(X + dx, Y + dy, Z + dz))))
        this.queue.set(key(X, Y, Z), { p: [X, Y, Z], due: this.time });
    }
    if (isLava(after) || burns(after)) {
      for (const [dx, dy, dz] of DIRS) {
        const flammable = isLava(after) ? [x + dx, y + dy, z + dz] : [x, y, z];
        const lava = isLava(after) ? [x, y, z] : [x + dx, y + dy, z + dz];
        const k = key(...flammable);
        if (
          this.embers.size < 128 &&
          !this.embers.has(k) &&
          isLava(this.get(...lava)) &&
          burns(this.get(...flammable))
        )
          this.embers.set(k, { flammable, lava, due: this.time + 5.2 });
      }
    }
  }
  load(cx, cz) {
    // Include generated pools, saved flows, and both sides of newly loaded borders.
    for (let y = 1; y < HEIGHT; y++) {
      for (let x = cx * 16 - 1; x <= cx * 16 + 16; x++) {
        for (let z = cz * 16 - 1; z <= cz * 16 + 16; z++) {
          const id = this.get(x, y, z);
          if (isLava(id)) this.change(x, y, z, AIR, id);
        }
      }
    }
  }
  set(x, y, z, id) {
    const old = this.get(x, y, z);
    if (old === undefined || old === id || y < 1 || y >= HEIGHT) return false;
    if (!this.w.set(x, y, z, id, { simulation: true })) return false;
    this.send(x, y, z, id);
    this.change(x, y, z, old, id);
    return true;
  }
  replaceable(id) {
    return (
      id === AIR ||
      !!F[id]?.plant ||
      !!HOME[id]?.torch ||
      [...ROOTS, C.rail, C.rail_x, C.web].includes(id)
    );
  }
  hole(x, y, z) {
    if (y <= 1) return false;
    const below = this.get(x, y - 1, z);
    return isLava(below) || isWater(below) || this.replaceable(below);
  }
  desired(x, y, z) {
    if (isLava(this.get(x, y + 1, z))) return C.lava_falling;
    let best = 0;
    for (const [dx, dz] of SIDES) best = Math.max(best, lavaAmount(this.get(x + dx, y, z + dz)));
    return flowingLava(best - 2);
  }
  distance(x, y, z, originX, originZ) {
    const todo = [[x, z, 0]],
      seen = new Set([`${originX},${originZ}`, `${x},${z}`]);
    for (let i = 0; i < todo.length; i++) {
      const [X, Z, d] = todo[i];
      if (this.hole(X, y, Z)) return d;
      if (d === 2) continue;
      for (const [dx, dz] of SIDES) {
        const a = X + dx,
          b = Z + dz,
          k = `${a},${b}`,
          id = this.get(a, y, b);
        if (seen.has(k) || id === C.lava || !(isLava(id) || isWater(id) || this.replaceable(id))) continue;
        seen.add(k);
        todo.push([a, b, d + 1]);
      }
    }
    return Infinity;
  }
  update(x, y, z) {
    let id = this.get(x, y, z);
    if (!isLava(id)) return;
    // LiquidBlock.shouldSpread excludes DOWN: lava falling into water makes stone below.
    if (DIRS.slice(1).some(([dx, dy, dz]) => isWater(this.get(x + dx, y + dy, z + dz)))) {
      this.set(x, y, z, id === C.lava ? C.obsidian : C.cobblestone);
      return;
    }
    if (id !== C.lava) {
      const desired = this.desired(x, y, z);
      // An unloaded neighbour may still feed this cell. Revisit when that chunk loads.
      const unknown = DIRS.slice(1).some(([dx, dy, dz]) => this.get(x + dx, y + dy, z + dz) === undefined);
      if (unknown && lavaAmount(desired) < lavaAmount(id)) return;
      if (desired !== id) {
        const slow =
          id !== C.lava_falling &&
          desired !== C.lava_falling &&
          lavaAmount(desired) > lavaAmount(id) &&
          this.random() >= 0.25;
        if (!this.set(x, y, z, desired)) return;
        id = desired;
        if (isLava(id))
          this.queue.set(key(x, y, z), { p: [x, y, z], due: this.time + LAVA_TICK_SECONDS * (slow ? 4 : 1) });
      }
      if (!isLava(id)) return;
    }
    const below = this.get(x, y - 1, z);
    if (y > 1 && (this.replaceable(below) || isWater(below))) {
      this.set(x, y - 1, z, isWater(below) ? STONE : C.lava_falling);
      if (SIDES.filter(([dx, dz]) => this.get(x + dx, y, z + dz) === C.lava).length < 3) return;
    } else if (id !== C.lava && this.hole(x, y, z)) return;
    if (lavaAmount(id) <= 2) return;
    let best = Infinity;
    const choices = [];
    for (const [dx, dz] of SIDES) {
      const X = x + dx,
        Z = z + dz,
        target = this.get(X, y, Z);
      // Existing lava participates in slope selection but cannot be replaced by lava.
      if (target === C.lava || !(this.replaceable(target) || isLava(target) || isWater(target))) continue;
      const distance = this.distance(X, y, Z, x, z);
      best = Math.min(best, distance);
      choices.push([X, Z, distance, this.desired(X, y, Z)]);
    }
    for (const [X, Z, d, next] of choices)
      if (d === best && isLava(next) && this.replaceable(this.get(X, y, Z))) this.set(X, y, Z, next);
  }
  tick(dt) {
    if (!Number.isFinite(dt) || dt < 0) return;
    this.time += dt;
    for (const [k, fire] of this.embers) {
      if (fire.due > this.time) continue;
      this.embers.delete(k);
      if (isLava(this.get(...fire.lava)) && burns(this.get(...fire.flammable)))
        this.set(...fire.flammable, AIR);
    }
    const tasks = [];
    for (const [k, task] of this.queue) {
      if (task.due > this.time + 1e-9) continue;
      this.queue.delete(k);
      tasks.push(task.p);
      if (tasks.length >= this.perTick) break;
    }
    for (const p of tasks) this.update(...p);
  }
}
