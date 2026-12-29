import { createSheep, standAt } from '../game/js/sheep-logic.js';
import { F, IDs } from '../game/js/farm-data.js';
import { SOLID, isLiquid } from '../game/js/blocks.js';
import { eyeHeight } from '../game/js/config.js';
import { MAX_SHEEP } from './sheep.mjs';
const dist = (a, b) => Math.hypot(a.x - b.x, a.z - b.z, a.y - b.y);
const food = (a) => (a.kind === 2 ? 'seeds' : 'wheat');
const pos = (a) => [Math.floor(a.x), Math.floor(a.y), Math.floor(a.z)];
export class Stock {
  constructor(server) {
    this.s = server;
    this.m = server.sheep;
    this.f = server.farm;
    this.eggs = [];
    this.serial = 0;
    this.queue = 0;
  }
  spawn(a, b, kind = a.kind || 0) {
    if (this.m.list.size >= MAX_SHEEP) return;
    const id = this.m.nextId++,
      baby = createSheep({ id, x: a.x, y: a.y, z: a.z, yaw: a.yaw || 0, herd: a.herd || this.m.nextHerd++ });
    Object.assign(baby, {
      kind,
      parents: b ? [a.id, b.id] : [],
      adult: this.f.clock + 900,
      young: 15,
      coat: (((Math.random() < 0.5 ? a : b)?.coat || a.id || id) + (Math.random() < 0.1 ? 1 : 0)) % 255,
    });
    this.m.list.set(id, baby);
    this.f.fx(pos(baby), 'love');
    this.f.w.levelDirty = true;
    return baby;
  }
  action(s, m, item) {
    const now = this.f.clock;
    if (m.op === 'throw') {
      if (item !== 'egg' || this.eggs.length > 80) return;
      const cp = Math.cos(s.pitch);
      const ball = {
        id: ++this.serial,
        x: s.x,
        y: s.y + eyeHeight(s.crouch),
        z: s.z,
        vx: -Math.sin(s.yaw) * cp * 12,
        vz: -Math.cos(s.yaw) * cp * 12,
        vy: Math.sin(s.pitch) * 12,
        t: 0,
      };
      this.eggs.push(ball);
      this.f.io.around(pos(ball), { type: 'egg', ...ball });
      this.f.spend(s, m.slot);
      return;
    }
    const a = this.m.list.get(m.id);
    if (!a || dist(a, s) > 3.9) return;
    if (item === 'bucket' && a.kind === 1 && !a.young && !(a.milk > now)) {
      a.milk = now + 180;
      this.f.spend(s, m.slot, 'milk');
      this.f.fx(pos(a), 'water');
      return;
    }
    if (item !== food(a)) return;
    if (a.young) a.adult = Math.max(now, a.adult - 150);
    else if (a.love > now || a.cool > now) return;
    else a.love = now + 45;
    this.f.spend(s, m.slot);
    this.f.fx(pos(a), 'love');
    this.m.setFace(a.id, 'happy', 3);
    this.m.setState(a.id, 'joy_hop');
  }
  step(dt, players) {
    for (let i = this.eggs.length - 1; i >= 0; i--) {
      const a = this.eggs[i];
      a.t += dt;
      for (let j = 0; j < 4; j++) {
        const t = dt / 4;
        a.x += a.vx * t;
        a.z += a.vz * t;
        a.vy -= 16 * t;
        a.y += a.vy * t;
        const p = pos(a),
          id = this.f.get(p);
        if (a.t < 4 && a.y > 0 && !SOLID[id] && !isLiquid(id)) continue;
        this.eggs.splice(i, 1);
        this.f.fx(p, 'shell');
        if (SOLID[id] && Math.random() < 0.125) {
          a.x -= a.vx * t;
          a.z -= a.vz * t;
          const y = standAt(this.f.w, a.x, a.z, a.y + 0.6);
          if (y != null) {
            a.y = y;
            this.spawn(a, null, 2);
          }
        }
        break;
      }
    }
    this.queue -= dt;
    if (this.queue > 0) return;
    this.queue = 0.4;
    const now = this.f.clock,
      active = [],
      feeders = [];
    for (const k of this.f.troughs) {
      const [x, y, z] = k.split(',').map(Number);
      if (players.some((p) => Math.abs(p.x - x) < 48 && Math.abs(p.z - z) < 48))
        feeders.push({ x: x + 0.5, y, z: z + 0.5 });
    }
    for (const a of this.m.list.values()) {
      if (!players.some((p) => dist(a, p) < 46)) continue;
      a.young = Math.max(0, Math.min(15, Math.ceil(((a.adult || 0) - now) / 60)));
      a.lead = null;
      a.storm = this.f.weather >= 4;
      if (a.kind === 2 && !a.young) {
        a.lay ??= now + 90 + Math.random() * 180;
        if (a.lay <= now) {
          a.lay = now + 180 + Math.random() * 180;
          this.m.setState(a.id, 'crouch');
          this.f.drop(pos(a), [{ id: 'egg', n: 1 }]);
        }
      }
      active.push(a);
    }
    for (const a of active) {
      if (a.hurtT > 0) continue;
      const mate =
        a.love > now &&
        active.find((b) => a !== b && b.love > now && (a.kind || 0) === (b.kind || 0) && dist(a, b) < 10);
      if (mate) {
        if (dist(a, mate) < 1.6 && this.spawn(a, mate)) {
          a.cool = mate.cool = now + 300;
          a.love = mate.love = 0;
        } else a.lead = mate;
        continue;
      }
      const owner = players.find((p) => p.feed === food(a) && dist(p, a) < 9);
      if (owner) {
        a.lead = owner;
        continue;
      }
      if (a.young && a.parents?.length) {
        const mother = this.m.list.get(a.parents[0]) || this.m.list.get(a.parents[1]);
        if (mother && dist(a, mother) > 2) {
          a.lead = mother;
          continue;
        }
      }
      const trough = feeders.find((q) => dist(a, q) < 7 && F[this.f.get(pos(q))]?.state);
      if (trough && !(a.full > now)) {
        if (dist(trough, a) < 1.9) {
          const p = pos(trough),
            n = F[this.f.get(p)].state;
          if (this.f.set(p, IDs.trough[n - 1])) {
            a.full = now + 120;
            this.m.setFace(a.id, 'happy', 2);
            if (a.young) a.adult -= 60;
          }
        } else a.lead = trough;
      }
    }
  }
}
