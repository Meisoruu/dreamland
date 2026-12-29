import {
  AIR,FURNACE,
  WATER,
  SPRING_WATER,
  CACTUS,
  PLANKS,
  STONE,
  OPAQUE,
  GLASS,
  BLOCKS,
  isLiquid,
  WATER_FLOW_1,
} from '../game/js/blocks.js';
import {F,cook,fuels} from '../game/js/farm-data.js';
import { HOME, DIR, variant } from '../game/js/home-models.js';
import {
  HEIGHT,
  WORLD_LIMIT,
  REACH,
  DAY_LENGTH,
  eyeHeight,
  bodyHeight,
  PLAYER_HALF_W as W,
} from '../game/js/config.js';
import { blockIntersectsAabb } from '../game/js/block-shapes.js';
import { addItem, cleanStack, click, gearOf, isPocket, POCKET_START, CHEST_POCKETS } from '../game/js/inventory.js';

const key = (p) => p.join(',');
const valid = ([x, y, z]) =>
  [x, y, z].every(Number.isSafeInteger) &&
  Math.abs(x) <= WORLD_LIMIT &&
  Math.abs(z) <= WORLD_LIMIT &&
  y >= 1 &&
  y < HEIGHT;
const near = (s, [x, y, z]) =>
  Math.hypot(x + 0.5 - s.x, y + 0.5 - s.y - eyeHeight(s.crouch), z + 0.5 - s.z) <= REACH + 1;
const shift = ([x, y, z], d, k = 1) => [x + DIR[d][0] * k, y, z + DIR[d][1] * k];
const lift = ([x, y, z], n = 1) => [x, y + n, z];
const opposite = (p, h) => (h.item === 'door' ? lift(p, h.upper ? -1 : 1) : shift(p, h.d, h.head ? -1 : 1));
const support = (id) => id !== CACTUS && (OPAQUE[id] || id === GLASS || HOME[id]?.up);
const indices = Array.from({ length: 27 }, (_, i) => i);
const facing = (yaw) => (Math.round(-yaw / (Math.PI / 2)) + 8) % 4;
const airOrWater = (b) => b === AIR || isLiquid(b);

const container=id=>HOME[id]?.item==='chest'?27:F[id]?.item==='barrel'?18:id===FURNACE?3:0;
// Ячейки в окне сундука: 0–35 — панель и рюкзак, с 36 — сам сундук, с CHEST_POCKETS — карманы
export function chestMove(inv, slots, { slot, op, button }) {
  const pocket = slot - CHEST_POCKETS + POCKET_START, own = isPocket(pocket);
  if (!Number.isInteger(slot) || slot < 0 || (own ? !gearOf(inv).pockets : slot >= 36+slots.length)) return false;
  const chest = slot >= 36 && !own,
    i = own ? pocket : chest ? slot - 36 : slot;
  const box = { slots, cursor: inv.cursor };
  const stove=slots.length===3;
  const accepts=(i,id)=>i===0?Object.hasOwn(cook,id):i===1&&Object.hasOwn(fuels,id);
  if (op === 'click') {
    if(stove&&chest&&inv.cursor&&!accepts(i,inv.cursor.id))return false;
    if (!chest) return click(inv, i, button);
    const ok = click(box, i, button);
    inv.cursor = box.cursor;
    return ok;
  }
  if (op !== 'shift') return false;
  const src = chest ? slots : inv.slots,
    st = src[i];
  if (!st) return false;
  const rest = chest ? addItem(inv, st) : addItem(box,st,stove?[0,1].filter(j=>accepts(j,st.id)):indices.slice(0,slots.length));
  if (rest === st.n) return false;
  src[i] = rest ? { ...st, n: rest } : null;
  return true;
}

export class Homes {
  constructor(world, sessions, io) {
    this.w = world;
    this.sessions = sessions;
    this.io = io;
    this.looted=new Set(world.homeSaved?.looted??[]);this.boxes = new Map();
    this.dirty = new Set();
    this.serial = 0;
    for (const [k, list] of Object.entries(world.homeSaved?.boxes ?? {})) {
      const p = k.split(',').map(Number);
      if (p.length === 3 && valid(p) && Array.isArray(list) && container(this.w.get(...p)))
        this.boxes.set(
          k,
          indices.slice(0,container(this.w.get(...p))).map((i) => cleanStack(list[i])),
        );
    }
  }
  at(p) {
    return HOME[this.w.get(...p)];
  }
  save() {
    return { looted:[...this.looted],boxes: Object.fromEntries([...this.boxes].filter(([, a]) => a.some(Boolean))) };
  }
  active() {
    return [...this.sessions.values()].filter((s) => s.joined);
  }
  send(s, msg) {
    this.io.send(s, msg);
  }
  tell(s, text) {
    this.send(s, { type: 'chat', system: true, text });
  }
  effect(p, name) {
    this.io.around(p, { type: 'homeFx', p, name });
  }
  change(p, before, after) {
    const old = HOME[before],
      h = HOME[after];
    if (container(before)&&before!==after) {
      const k = key(p);
      for (const s of this.active()) if (s.box?.key === k) this.close(s);
      this.treasure(p,k);const stacks = this.boxes.get(k)?.filter(Boolean) ?? [];
      this.boxes.delete(k);
      if (stacks.length) this.io.drop(p, stacks);
      this.w.levelDirty = true;
    }
    if (old?.item === 'bed' && h?.item !== 'bed') {
      const k = key(old.head ? p : opposite(p, old));
      for (const s of [...this.active(), ...this.w.players.values()])
        if (s.bed && key(s.bed) === k) {
          s.bed = null;
          if (s.asleep) this.wake(s);
        }
      this.w.levelDirty = true;
    }
    if (old?.torch && isLiquid(after)) this.io.drop(p, [{ id: 'torch', n: 1 }]);
    if (h?.stairs || h?.item === 'fence') this.dirty.add(key(p));
    if (!old && !h && !!support(before) === !!support(after)) return;
    for (const n of [...DIR.map((_, d) => shift(p, d)), lift(p)]) this.dirty.add(key(n));
  }
  publish(p, id) {
    this.io.block(...p, id);
  }
  flush() {
    const batch = this.dirty;
    this.dirty = new Set();
    for (const k of batch) {
      const p = k.split(',').map(Number);
      if (!valid(p)) continue;
      const b = this.w.get(...p),
        h = HOME[b];
      if (!h) continue;
      let id = b;
      if (h.item === 'fence') {
        let mask = 0;
        for (let d = 0; d < 4; d++) {
          const nb = this.w.get(...shift(p, d));
          if (support(nb) || ['fence', 'gate'].includes(HOME[nb]?.item)) mask |= 1 << d;
        }
        id = variant('fence', 0, mask);
      } else if (h.stairs) {
        let corner = 0;
        for (const side of [1, -1]) {
          const n = this.at(shift(p, h.d, side));
          if (!n?.stairs || n.up !== h.up || n.d % 2 === h.d % 2) continue;
          const guard = this.at(shift(p, n.d, -side));
          if (guard?.stairs && guard.d === h.d && guard.up === h.up) continue;
          corner = (side > 0 ? 1 : 3) + Number(n.d === (h.d + 1) % 4);
          break;
        }
        id = variant(h.item, h.d, h.up + 2 * corner);
      } else if (h.torch && !support(this.w.get(...(h.wall ? shift(p, h.d) : lift(p, -1))))) id = AIR;
      else if ((h.item === 'door' || h.item === 'bed') && !support(this.w.get(...lift(p, -1))) && !h.upper) {
        if (this.break(p, b, AIR)) this.io.drop(p, [{ id: h.item, n: 1 }]);
        continue;
      }
      if (id !== b && this.w.set(...p, id)) {
        this.publish(p, id);
        if (!id) this.io.drop(p, [{ id: h.item, n: 1 }]);
      }
    }
  }
  break(p, b, result) {
    const h = HOME[b],
      list = [[...p, result]];
    if (h.item === 'door' || h.item === 'bed') {
      const n = opposite(p, h),
        other = this.at(n);
      if (other?.item === h.item && other.d === h.d && key(opposite(n, other)) === key(p))
        list.push([...n, isLiquid(this.w.get(...lift(n))) ? WATER_FLOW_1 : AIR]);
    }
    if (h.wet) list[0][3] = h.wet === 2 ? SPRING_WATER : WATER;
    if (!this.w.setMany(list)) return false;
    for (const [x, y, z, id] of list) this.publish([x, y, z], id);
    return true;
  }
  blocked(p, id) {
    return this.active().some((s) =>
      blockIntersectsAabb(id, ...p, [s.x - W, s.y, s.z - W, s.x + W, s.y + bodyHeight(s.crouch), s.z + W]),
    );
  }
  place(s, p, id, m) {
    const h = HOME[id],
      item = h.item,
      cur = this.w.get(...p),
      old = HOME[cur];
    let d = facing(s.yaw),
      state = 0;
    const extra = [];
    if (!airOrWater(cur)) {
      if (!h.slab || old?.item !== item) return false;
      id = item === 'wood_slab' ? PLANKS : STONE;
    } else {
      if ((item === 'door' || item === 'bed') && !support(this.w.get(...lift(p, -1)))) return false;
      if (item === 'door') {
        const r = (d + 1) % 4,
          left = this.at(shift(p, r, -1)),
          right = this.at(shift(p, r));
        const hinge =
          left?.item === 'door' && left.d === d
            ? !left.right
            : right?.item === 'door' && right.d === d
              ? !right.right
              : !!support(this.w.get(...shift(p, r))) && !support(this.w.get(...shift(p, r, -1)));
        state = hinge ? 2 : 0;
        extra.push([...lift(p), variant(item, d, state + 1)]);
      } else if (item === 'bed') {
        const head = shift(p, d);
        if (!support(this.w.get(...lift(head, -1)))) return false;
        extra.push([...head, variant(item, d, 1)]);
      } else if (h.torch) {
        if (isLiquid(cur)) return false;
        if (Number.isInteger(m.wall) && m.wall >= 0 && m.wall < 4) {
          d = m.wall;
          state = 1;
          if (!support(this.w.get(...shift(p, d)))) return false;
        } else {
          d = 0;
          if (!support(this.w.get(...lift(p, -1)))) return false;
        }
      } else if (h.stairs || h.slab) {
        state = m.up === true ? 1 : 0;
        if (h.slab) {
          d = 0;
          state += cur === WATER ? 2 : cur === SPRING_WATER ? 4 : 0;
        }
      } else if (item === 'fence') d = 0;
      id = variant(item, d, state);
    }
    for (const [x, y, z, b] of extra) {
      const q = [x, y, z];
      if (!valid(q) || !near(s, q) || !airOrWater(this.w.get(...q)) || this.blocked(q, b)) return false;
    }
    if (id === undefined || this.blocked(p, id) || !this.w.setMany([[...p, id], ...extra])) return false;
    this.publish(p, id);
    for (const [x, y, z, b] of extra) this.publish([x, y, z], b);
    this.flush();
    return true;
  }
  use(s, m, now) {
    const p = [m.x, m.y, m.z];
    if (!valid(p) || !near(s, p) || s.respawnTimer || s.asleep || s.box || now - (s.lastHome ?? -Infinity) < 150)
      return;
    s.lastHome = now;
    const h = this.at(p);
    const size=container(this.w.get(...p));
    if (!h&&!size) return;
    if (size) {
      if (!this.clear(p)) return this.tell(s, 'Крышке что-то мешает');
      const k = key(p);
      if (!this.viewers(k).length) this.effect(p, size===27?'open':size===18?'barrel':'transfer');
      this.treasure(p,k);if (!this.boxes.has(k)) this.boxes.set(k, Array(size).fill(null));
      s.box = { key: k, p, token: ++this.serial, seq: 0 };
      this.sync(s);
    } else if (h.item === 'bed') {
      const head = h.head ? p : opposite(p, h);
      if (this.at(head)?.item !== 'bed') return;
      if (this.active().some((a) => a.asleep && key(a.bed) === key(head))) return this.tell(s, 'Кровать занята');
      s.bed = head;
      this.io.remember(s);
      this.tell(s, 'Точка возрождения сохранена');
      if (this.w.time >= DAY_LENGTH / 2) {
        s.asleep = true;
        this.sleepInfo();
      } else this.tell(s, 'Спать можно ночью');
    } else if (h.item === 'door' || h.item === 'gate') {
      const door = h.item === 'door',
        n = door ? opposite(p, h) : null;
      const delta = (s.x - p[0] - 0.5) * DIR[h.d][0] + (s.z - p[2] - 0.5) * DIR[h.d][1];
      const state = door ? h.state ^ 4 : h.open ? 0 : delta > 0 ? 2 : 1;
      const list = [[...p, variant(h.item, h.d, state)]];
      if (door) {
        const other = this.at(n);
        if (other?.item !== 'door' || other.d !== h.d || other.state !== (h.state ^ 1)) return;
        list.push([...n, variant('door', h.d, state ^ 1)]);
      }
      if (list.some(([x, y, z, b]) => this.blocked([x, y, z], b)) || !this.w.setMany(list)) return;
      for (const [x, y, z, b] of list) this.publish([x, y, z], b);
      this.effect(p, h.item);
    }
  }
  treasure([x,y,z],k){
    if(this.w.caves<2||this.looted.has(k)||this.boxes.has(k))return
    const b=this.w.chunk(x>>4,z>>4)[y*256+(z&15)*16+(x&15)]
    if(HOME[b]?.item!=='chest')return
    this.looted.add(k);this.w.levelDirty=true
    const slots=Array(27).fill(null)
    slots[1]={id:'coal',n:5};slots[8]={id:'torch',n:4};slots[13]={id:'iron_ore',n:2}
    slots[19]={id:'stone_pickaxe',n:1,d:30}
    this.boxes.set(k,slots)
  }
  clear(p) {
    if(container(this.w.get(...p))!==27)return true;
    const id = this.w.get(...lift(p));
    return airOrWater(id) || (HOME[id]?.slab && HOME[id].up === 1);
  }
  viewers(k) {
    return this.active().filter((a) => a.box?.key === k);
  }
  sync(s) {
    this.send(s, { type: 'chest', token: s.box.token, heat:this.cook?.kitchens.get(s.box.key)?.heat||0,progress:this.cook?.kitchens.get(s.box.key)?.t||0, slots: this.boxes.get(s.box.key) });
  }
  close(s) {
    if (!s.box) return;
    const { p, key: k } = s.box;
    s.box = null;
    this.send(s, { type: 'chestClose' });
    if (!this.viewers(k).length) this.effect(p, this.boxes.get(k)?.length===27?'close':'transfer');
    if (this.boxes.get(k)?.every((st) => !st) && !this.viewers(k).length) this.boxes.delete(k);
  }
  transfer(s, m) {
    const b = s.box;
    if (!b || m.token !== b.token || !Number.isSafeInteger(m.seq) || m.seq <= b.seq) return;
    if (!near(s, b.p) || !this.clear(b.p) || !container(this.w.get(...b.p))) return this.close(s);
    b.seq = m.seq;
    if (chestMove(s.inv, this.boxes.get(b.key), m)) {
      this.w.levelDirty = true;
      this.io.remember(s);
      for (const a of this.viewers(b.key)) this.sync(a);
    }
    this.io.inv(s);
  }
  respawn(s) {
    if (!Array.isArray(s.bed) || !valid(s.bed) || !this.at(s.bed)?.head) return this.w.spawn;
    for (let dy of [0, 1, -1])
      for (let d = 0; d < 4; d++) {
        const [x, y, z] = lift(shift(s.bed, d), dy);
        if (!valid([x, y, z]) || y + 1 >= HEIGHT || !support(this.w.get(x, y - 1, z))) continue;
        if (this.w.get(x, y, z) === AIR && this.w.get(x, y + 1, z) === AIR) return { x: x + 0.5, y, z: z + 0.5 };
      }
    return this.w.spawn;
  }
  sleepInfo() {
    const all = this.active(),
      list = all.filter((s) => s.asleep).map((s) => [s.id, ...s.bed, this.at(s.bed)?.d ?? 0]);
    this.io.all({ type: 'sleep', list, total: all.length });
  }
  wake(s) {
    if (s.asleep) {
      s.asleep = false;
      this.sleepInfo();
    }
  }
  leave(s) {
    this.close(s);
    s.asleep = false;
    this.sleepInfo();
  }
  tick(dt) {
    if (this.dirty.size) this.flush();
    const all = this.active();
    for (const s of all) if (s.box && (!near(s, s.box.p) || !this.clear(s.box.p))) this.close(s);
    const sleeping = all.filter((s) => s.asleep);
    if (!sleeping.length) {
      this.fast = 0;
      return;
    }
    if (sleeping.length === all.length && this.w.time >= DAY_LENGTH / 2) {
      this.fast ||= (DAY_LENGTH - this.w.time) / 5;
      this.w.advanceTime(dt * this.fast);
      this.io.all({ type: 'time', t: this.w.time, day: this.w.day });
    } else this.fast = 0;
    if (this.w.time < DAY_LENGTH / 2) {
      for (const s of sleeping) s.asleep = false;
      this.fast = 0;
      this.sleepInfo();
      this.io.all({ type: 'time', t: this.w.time, day: this.w.day });
    }
  }
}
