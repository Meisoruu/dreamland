import { F, IDs, flowers, crops, goods, cook, fuels } from '../game/js/farm-data.js';
import {
  C,AIR,
  DIRT,
  GRASS,
  GLASS,
  LEAF_KIND,
  SAND_KIND,
  SOIL_KIND,
  plantHolds,
  SOLID,
  OPAQUE,
  CAMPFIRE,
  CAMPFIRE_LIT,
  CAMPFIRE_WET,
  FURNACE,
  WATER,
  SPRING_WATER,
  isLiquid,
} from '../game/js/blocks.js';
import { HEIGHT, DAY_LENGTH, WORLD_LIMIT, REACH, eyeHeight } from '../game/js/config.js';
import { waterReplaceable } from './water.mjs';
import { HOME, variant } from '../game/js/home-models.js';
import { ITEMS, dropsFor } from '../game/js/items.js';
import { plants } from '../game/js/land-blocks.js';
import { take, wear, addItem } from '../game/js/inventory.js';
import { blockContainsPoint } from '../game/js/block-shapes.js';
import { hash2 } from '../game/js/noise.js';

const cell = (k) => k.split(',').map(Number),
  key = (p) => p.join(','),
  up = ([x, y, z], n = 1) => [x, y + n, z];
const valid = (p) =>
  p.length === 3 &&
  p.every(Number.isSafeInteger) &&
  Math.abs(p[0]) <= WORLD_LIMIT &&
  Math.abs(p[2]) <= WORLD_LIMIT &&
  p[1] >= 1 &&
  p[1] < HEIGHT;
const near = (s, [x, y, z]) =>
  Math.hypot(x + 0.5 - s.x, y + 0.5 - s.y - eyeHeight(s.crouch), z + 0.5 - s.z) <= REACH + 0.9;
export const weatherNames = ['ясно', 'облачно', 'пасмурно', 'морось', 'дождь', 'гроза'];
export function feedEnergy(food, id) {
  const g = goods[id];
  if (!g?.[1]) return false;
  food[0] = Math.min(20, food[0] + g[1]);
  food[1] = Math.min(12, food[1] + g[2]);
  return true;
}
export class Farm {
  constructor(server) {
    this.server = server;
    this.h = server.homes;
    this.io = this.h.io;
    this.w = server.world;
    const a = this.w.farmSaved ?? {};
    this.clock = a.clock || 0;
    this.weather = a.weather ?? 1;
    this.auto = a.auto !== false;
    this.hunger = a.hunger !== false;
    this.next = a.next || 180;
    this.pulse = 0;
    this.cover = new Map();
    this.lights = new Map();
    this.plots = new Map(a.plots || []);
    this.kitchens = new Map(a.kitchens || []);
    this.iter = this.plots.entries();
    this.troughs = new Set(a.troughs || []);
    this.campfires = new Map(a.campfires || []);
    this.h.cook = this;
  }
  save() {
    return {
      clock: this.clock,
      weather: this.weather,
      auto: this.auto,
      hunger: this.hunger,
      next: this.next,
      plots: [...this.plots],
      kitchens: [...this.kitchens],
      troughs: [...this.troughs],
      campfires: [...this.campfires],
    };
  }
  get(p) {
    return this.w.get(...p);
  }
  set(p, b) {
    if (!valid(p) || !Number.isInteger(b) || !this.w.set(...p, b)) return false;
    this.h.publish(p, b);
    return true;
  }
  fx(p, name) {
    this.io.around(p, { type: 'farmFx', p, name });
  }
  drop(p, st) {
    if (st.length) this.io.drop(p, st);
  }
  change(p, old, b) {
    const k = key(p),
      f = F[old],
      g = F[b];
    if (OPAQUE[old] !== OPAQUE[b] || HOME[old]?.torch || HOME[b]?.torch || old === CAMPFIRE_LIT || b === CAMPFIRE_LIT)
      this.lights.clear();
    if (OPAQUE[old] !== OPAQUE[b] || SOLID[old] !== SOLID[b]) this.cover.delete(p[0] + ',' + p[2]);
    if (g?.soil && !f?.soil) this.plots.set(k, [this.clock, 0, 0]);
    if (f?.soil && !g?.soil) this.plots.delete(k);
    if (g?.item === 'trough' && g.state) this.troughs.add(k);
    else if (f?.item === 'trough') this.troughs.delete(k);
    if (old === FURNACE && b !== old) this.kitchens.delete(k);
    if (old === CAMPFIRE_LIT && b !== old && this.campfires.has(k)) {
      const [id] = this.campfires.get(k);
      this.campfires.delete(k);
      this.drop(p, [{ id, n: 1 }]);
      this.fireMsg(p);
    }
    if (f?.plant && isLiquid(b)) this.drop(p,dropsFor(old,null));
    if (f?.crop !== g?.crop) {
      const q = this.plots.get(key(up(p, -1)));
      if (q) {
        q[1] = 0;
        q[0] = this.clock;
      }
    }
    if (f?.item === 'scarecrow' && g?.item !== 'scarecrow') {
      const other = up(p, f.top ? -1 : 1),
        o = F[this.get(other)];
      if (o?.item === 'scarecrow' && !!o.top !== !!f.top) this.set(other, AIR);
    }
    const above = up(p),
      id = this.get(above),
      a = F[id];
    // Опора пропала: у растения и горшка — твёрдый блок или грядка, у кувшинки — вода
    if (a?.on === 'water' ? !plantHolds(id, b) : (SOLID[old] && !SOLID[b]) || (f?.soil && !g?.soil)) {
      if ((a?.plant || a?.item === 'pot' || (a?.item === 'scarecrow' && !a.top)) && this.set(above, AIR))
        this.drop(above, dropsFor(id, null));
    }
  }
  roof(x, y, z, rain = false) {
    const k = x + ',' + z;
    let col = this.cover.get(k);
    if (!col) {
      let solid = 0,
        opaque = 0;
      for (let j = HEIGHT - 1; j > 0; j--) {
        const b = this.w.get(x, j, z);
        if (!solid && SOLID[b]) solid = j;
        if (OPAQUE[b] || LEAF_KIND[b]) {
          opaque = j;
          break;
        }
      }
      col = [opaque, Math.max(solid, opaque)];
      if (this.cover.size > 8192) this.cover.clear();
      this.cover.set(k, col);
    }
    return col[+rain] > y;
  }
  watered([x, y, z]) {
    if (this.weather >= 3 && !this.roof(x, y, z, true)) return true;
    for (let i = -4; i <= 4; i++)
      for (let j = -4; j <= 4; j++)
        if (i * i + j * j <= 16)
          for (let dy = 0; dy <= 1; dy++) {
            const b = this.w.get(x + i, y + dy, z + j);
            if (isLiquid(b) || HOME[b]?.wet) return true;
          }
    return false;
  }
  lit([x, y, z]) {
    if (this.w.time < DAY_LENGTH / 2 && !this.roof(x, y, z)) return 1;
    const cacheKey = key([x, y, z]);
    if (this.lights.has(cacheKey)) return this.lights.get(cacheKey);
    if (this.lights.size >= 8192) this.lights.clear();
    const result = (n) => {
      this.lights.set(cacheKey, n);
      return n;
    };
    // Ограниченный поиск по проходимым клеткам, свет не идёт через глухую стену.
    const queue = [[x, y + 1, z, 0]],
      seen = new Set([key([x, y + 1, z])]);
    for (let i = 0; i < queue.length; i++) {
      const [a, b, c, d] = queue[i];
      if (d >= 5) continue;
      for (const p of [
        [a - 1, b, c],
        [a + 1, b, c],
        [a, b - 1, c],
        [a, b + 1, c],
        [a, b, c - 1],
        [a, b, c + 1],
      ]) {
        const k = key(p);
        if (seen.has(k)) continue;
        seen.add(k);
        const id = this.get(p);
        if (HOME[id]?.torch || id === CAMPFIRE_LIT) return result(1);
        if (!OPAQUE[id] && !F[id]?.soil) queue.push([...p, d + 1]);
      }
    }
    return result(0);
  }
  grow(k, q, force = 0) {
    const p = cell(k),
      ground = F[this.get(p)];
    if (!ground?.soil) {
      this.plots.delete(k);
      return;
    }
    const dt = Math.max(0, this.clock - q[0]);
    if (dt < 8 && !force) return;
    q[0] = this.clock;
    const wet = this.watered(p);
    q[2] = wet ? 110 : Math.max(-400, q[2] - dt);
    if (!!ground.wet !== q[2] > 0) this.set(p, IDs.soil[+(q[2] > 0)]);
    const above = up(p),
      g = F[this.get(above)];
    if (!g?.crop) {
      if (q[2] < -240) this.set(p, DIRT);
      return;
    }
    if (g.ripe) return;
    const stages = IDs[g.item];
    q[1] += force + dt * (q[2] > 0 ? 1 : 0.55) * this.lit(p);
    const next = Math.min(
      stages.length - 1,
      Math.floor((q[1] * (stages.length - 1)) / (DAY_LENGTH * (g.crop === 'wheat' ? 1.55 : 1.25))),
    );
    if (next > g.state) this.set(above, stages[next]);
  }
  // Сеанс еды завершается подтверждением после удержания. Выход и смена стопки его отменяют.
  eat(s, m, now) {
    if (m.op === 'cancel') {
      s.meal = null;
      return;
    }
    const st = s.inv.slots[m.slot];
    if (!st || !goods[st.id]?.[1] || s.box || s.asleep || s.respawnTimer) return;
    if (m.op === 'eat') {
      s.meal = { slot: m.slot, st, now };
      return;
    }
    const a = s.meal;
    s.meal = null;
    if (!a || a.slot !== m.slot || st !== a.st || now - a.now < 1150 || now - a.now > 4500) return;
    feedEnergy(s.food, st.id);
    if (st.id === 'milk') {
      s.needs.poison = 0;
      s.needs.thirst = Math.min(20, s.needs.thirst + 3);
    } else if (['beef', 'chicken', 'mutton'].includes(st.id) && this.server.random() < 0.35) s.needs.poison = 15;
    this.spend(s, m.slot, st.id === 'milk' ? 'bucket' : null);
    this.sync(s, true);
  }
  spend(s, slot, out = null) {
    if (this.server.survival) take(s.inv, slot, 1);
    if (out && (this.server.survival || s.inv.slots[slot]?.id!=='water_bucket')) s.inv.slots[slot] = { id: out, n: 1 };
    this.io.inv(s);
    this.io.remember(s);
  }
  visible(s,p) {
    const eye=[s.x,s.y+eyeHeight(s.crouch),s.z],d=p.map((v,i)=>v+.5-eye[i]);
    const steps=Math.ceil(Math.hypot(...d)*20);
    for(let n=1;n<steps;n++){
      const q=eye.map((v,i)=>v+d[i]*n/steps),b=q.map(Math.floor);
      if(b.every((v,i)=>v===p[i]))return true;
      if(blockContainsPoint(this.get(b),...b,...q))return false;
    }
    return true;
  }
  action(s, m, now) {
    const i = m.slot;
    if (!Number.isInteger(i) || i < 0 || i > 8) return;
    if (['eat', 'finish', 'cancel'].includes(m.op)) return this.eat(s, m, now);
    if (s.box || s.asleep || s.respawnTimer || now - (s.lastFarm ?? -999) < 120) return;
    s.lastFarm = now;
    s.meal = null;
    const p = [m.x, m.y, m.z],
      item = s.inv.slots[i]?.id;
    if (m.op === 'animal' || m.op === 'throw') return this.server.stock.action(s, m, item);
    if (!valid(p) || !near(s, p)) return;
    if (['fill','pour'].includes(m.op) && !this.visible(s,p))return;
    const b = this.get(p),
      g = F[b],
      a = up(p),
      top = this.get(a);
    if (m.op === 'till' && ['stone_hoe', 'wood_hoe', 'iron_hoe'].includes(item) && SOIL_KIND[b] && top === AIR) {
      if (!this.set(p, IDs.soil[0])) return;
      if (this.server.survival) {
        wear(s.inv, i);
        if (b === GRASS && !this.w.flora)
          this.drop(a, [
            {
              id: ['seeds', 'seeds', 'carrot', 'potato', 'tomato_seed'][Math.floor(hash2(p[0], p[2], this.w.seed) * 5)],
              n: 1,
            },
          ]);
      }
      this.fx(p, 'hoe');
      this.io.inv(s);
      return;
    }
    if(m.op==='fill'&&item==='iron_bucket'&&b===C.lava&&this.set(p,AIR))return this.spend(s,i,'lava_bucket')
    if(m.op==='pour'&&item==='lava_bucket'&&b===AIR&&this.set(p,C.lava))return this.spend(s,i,'iron_bucket')
    if (m.op === 'fill' && item === 'bucket' && (b === WATER || b === SPRING_WATER || HOME[b]?.wet) && this.set(p, HOME[b]?.wet ? variant(HOME[b].item,HOME[b].d,HOME[b].up) : AIR)) {
      this.fx(p, 'water');
      return this.spend(s, i, 'water_bucket');
    }
    if (m.op === 'pour' && item === 'water_bucket') {
      if (g?.soil) {
        const q = this.plots.get(key(p));
        if (!q) return;
        q[2] = 200;
        if (!g.wet) this.set(p, IDs.soil[1]);
      } else if (b === CAMPFIRE || b === CAMPFIRE_LIT) {
        if (!this.set(p, CAMPFIRE_WET)) return;
        this.server.surv?.markWetPlacement(p[0], p[1], p[2], this.server.simClock.now());
      } else if (HOME[b]?.slab) {
        const h=HOME[b];if(h.wet||!this.set(p,variant(h.item,h.d,h.up+2)))return;
      } else {
        if(b===WATER||b===SPRING_WATER||!waterReplaceable(b)||!this.set(p,WATER))return;
      }
      this.fx(p, 'water');
      return this.spend(s, i, 'bucket');
    }
    if (g?.soil && top === AIR && valid(a)) {
      const crop = Object.keys(crops).find((k) => crops[k][1] === item);
      if (crop && this.set(a, IDs['crop_' + crop][0])) return this.spend(s, i);
    }
    if (g?.crop && item === 'fertilizer' && !g.ripe) {
      const k = key(up(p, -1)),
        q = this.plots.get(k);
      if (!q) return;
      this.grow(k, q, 400);
      this.fx(p, 'grow');
      return this.spend(s, i);
    }
    if (g?.crop && g.ripe) {
      if (g.crop === 'tomato') {
        if (!this.set(p, IDs[g.item][2])) return;
        const q = this.plots.get(key(up(p, -1)));
        if (q) {
          q[1] = 300;
          q[0] = this.clock;
        }
      } else if (!this.set(p, AIR)) return;
      this.drop(p, dropsFor(b, null));
      this.fx(p, 'grow');
      return;
    }
    if (g?.item === 'trough' && item === 'wheat' && g.state < 4 && this.set(p, IDs.trough[g.state + 1]))
      return this.spend(s, i);
    if (
      g?.item === 'pot' &&
      !g.potted &&
      Object.hasOwn(flowers, item) &&
      this.set(p, IDs.pot[1 + Object.keys(flowers).indexOf(item)])
    )
      return this.spend(s, i);
    if (g?.item === 'composter') {
      if (g.state === 4) {
        if (this.set(p, IDs.composter[0])) this.drop(a, [{ id: 'fertilizer', n: 1 }]);
        return;
      }
      if (
        [
          'wheat',
          'seeds',
          'tomato_seed',
          'tall_grass',
          'fern',
          'bush',
          'apple',
          'berries',
          'carrot',
          'potato',
          'tomato',
          ...Object.keys(flowers),
          ...Object.keys(plants),
        ].includes(item) &&
        this.set(p, IDs.composter[g.state + 1])
      )
        return this.spend(s, i);
    }
    if (
      b === CAMPFIRE_LIT &&
      Object.hasOwn(cook, item) && !item.endsWith('_ore') &&
      !SAND_KIND[ITEMS[item].block] &&
      item !== 'egg' &&
      !this.campfires.has(key(p))
    ) {
      this.campfires.set(key(p), [item, 0]);
      this.fireMsg(p);
      return this.spend(s, i);
    }
  }
  place(p, id) {
    const g = F[id],
      under = this.get(up(p, -1));
    if (this.get(p) !== AIR || this.h.blocked(p, id)) return false;
    if (g.plant ? !plantHolds(id, under) : !SOLID[under] && under !== GLASS) return false;
    if (g.item !== 'scarecrow') return this.set(p, id);
    const a = up(p),
      head = IDs.scarecrow[1 + Math.floor(hash2(p[0], p[2], this.w.seed) * 3)];
    if (
      !valid(a) ||
      this.get(a) !== AIR ||
      this.h.blocked(a, head) ||
      !this.w.setMany([
        [...p, id],
        [...a, head],
      ])
    )
      return false;
    this.h.publish(p, id);
    this.h.publish(a, head);
    return true;
  }
  move(s, x, y, z, dh, dy) {
    if (s.fly) return;
    if (s.food) s.cost = (s.cost || 0) + dh * (s.sprint ? 0.008 : 0.002) + Math.max(0, dy) * 0.018;
    if (dy < -0.01) s.fell = (s.fell || 0) - dy;
    else {
      if (s.fell > 3) {
        const p = [Math.floor(x), Math.floor(y - 0.2), Math.floor(z)];
        if (F[this.get(p)]?.soil) this.set(p, DIRT);
      }
      s.fell = 0;
    }
  }
  sync(s, force = false) {
    const on = this.hunger && this.server.survival,
      n = Math.ceil(s.food[0]);
    const state = [on, n, this.weather].join();
    if (force || s.lastFood !== state) {
      this.io.send(s, { type: 'season', on, n, weather: this.weather });
      s.lastFood = state;
    }
  }
  command(s, text) {
    const match = /^\/(weather|hunger)(?:\s+(.*))?$/i.exec(text);
    if (!match) return false;
    if (!s.host) {
      this.h.tell(s, 'Только для хоста');
      return true;
    }
    const arg = match[2]?.toLowerCase();
    if (match[1].toLowerCase() === 'weather') {
      if (arg === 'авто') {
        this.auto = true;
        this.next = 30;
      } else if (weatherNames.includes(arg)) {
        this.auto = false;
        this.weather = weatherNames.indexOf(arg);
      } else {
        this.h.tell(s, '/weather ясно, облачно, пасмурно, морось, дождь, гроза или авто');
        return true;
      }
      this.h.tell(s, 'Погода — ' + arg);
    } else {
      if (!['вкл', 'выкл'].includes(arg)) {
        this.h.tell(s, '/hunger вкл или выкл');
        return true;
      }
      this.hunger = arg === 'вкл';
      this.h.tell(s, 'Голод — ' + arg);
    }
    this.w.levelDirty = true;
    for (const a of this.h.active()) this.sync(a, true);
    return true;
  }
  fireMsg(p, s) {
    const [id, t] = this.campfires.get(key(p)) || [null, 0],
      m = { type: 'roast', p, id, t };
    if (s) this.io.send(s, m);
    else this.io.around(p, m);
  }
  kitchen(dt) {
    for (const [k, slots] of this.h.boxes) {
      if (slots.length !== 3) continue;
      const [raw, fuel, out] = slots,
        id = cook[raw?.id];
      let q = this.kitchens.get(k);
      if (!q && !id) continue;
      if (!q) {
        q = { heat: 0, t: 0 };
        this.kitchens.set(k, q);
      }
      if (q.id !== id) {
        q.id = id;
        q.t = 0;
      }
      if (id && (!out || (out.id === id && out.n < 64))) {
        if (q.heat <= 0 && fuels[fuel?.id]) {
          q.heat = fuels[fuel.id];
          if (!--fuel.n) slots[1] = null;
        }
        if (q.heat > 0 && (q.t += dt) >= 8) {
          if (!--raw.n) slots[0] = null;
          slots[2] = { id, n: (out?.n || 0) + 1 };
          q.t = 0;
        }
      }
      q.heat = Math.max(0, q.heat - dt);
      const stamp = [q.id, Math.floor(q.heat), Math.floor(q.t * 4), out?.n].join();
      if (stamp !== q.last) {
        q.last = stamp;
        this.w.levelDirty = true;
        for (const a of this.h.viewers(k)) this.h.sync(a);
      }
    }
    for (const [k, q] of this.campfires) {
      const p = cell(k);
      if (this.get(p) !== CAMPFIRE_LIT) {
        this.campfires.delete(k);
        this.drop(p, [{ id: q[0], n: 1 }]);
        this.fireMsg(p);
        continue;
      }
      q[1] += dt;
      if (q[1] >= 14) {
        this.campfires.delete(k);
        this.drop(up(p), [{ id: cook[q[0]], n: 1 }]);
      }
      this.fireMsg(p);
    }
  }
  tick(dt, elapsed) {
    this.clock += elapsed;
    this.pulse += dt;
    if (this.auto && (this.next -= elapsed) <= 0) {
      this.next = 140 + Math.random() * 240;
      this.weather = Math.floor(Math.random() * 6);
    }
    if (this.plots.size) {
      const count = Math.min(this.plots.size, Math.ceil((this.plots.size * dt) / 7) + 2);
      for (let j = 0; j < count; j++) {
        let a = this.iter.next();
        if (a.done) {
          this.iter = this.plots.entries();
          a = this.iter.next();
        }
        if (a.done) break;
        this.grow(...a.value);
      }
    }
    if (this.pulse < 0.5) return;
    const h = this.pulse;
    this.pulse = 0;
    if (this.weather >= 4)
      for (const fire of this.server.surv.fires.list.values())
        if (Math.random() < 0.08 && !this.roof(fire.x, fire.y, fire.z, true))
          this.set([fire.x, fire.y, fire.z], CAMPFIRE);
    this.kitchen(h);
    for (const s of this.h.active()) {
      if (!s.food) continue;
      if (this.hunger && this.server.survival && !s.respawnTimer) {
        let loss =
          h * (isLiquid(this.w.get(Math.floor(s.x), Math.floor(s.y), Math.floor(s.z))) ? 0.028 : 0.011) + (s.cost || 0);
        const sat = Math.min(loss, s.food[1]);
        s.food[1] -= sat;
        s.food[0] = Math.max(0, s.food[0] - loss + sat);
        if (s.food[0] < 0.0001) {
          s.starve = (s.starve || 0) + h;
          if (s.starve >= 5) {
            this.io.send(s, { type: 'harm', cause: 'hunger', amount: 1, floor: 0 });
            s.starve = 0;
          }
        } else s.starve = 0;
      }
      s.cost = 0;
      this.sync(s);
    }
  }
}
