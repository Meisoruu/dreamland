import { SOLID, OPAQUE, LEAF_KIND, CACTUS, CAMPFIRE_LIT, LIQUID, LOW } from '../game/js/blocks.js';
import { HOME } from '../game/js/home-models.js';
import { modelHit, blockIntersectsAabb } from '../game/js/block-shapes.js';
import { BOX_MODELS } from '../game/js/blocks.js';
import { EMIT } from '../game/js/emission.js';
import { HEIGHT, LIGHT, WORLD_LIMIT } from '../game/js/config.js';
import { rules as R } from '../game/js/enemy-config.js';
// Avoid touching the world's LRU on every path node and light sample.
const read = (w, x, y, z) => w.getLoaded?.(x, y, z) ?? w.get(x, y, z);
const floor = Math.floor;
export const distance = (a, b) => Math.hypot(a.x - b.x, a.y - b.y, a.z - b.z);
const directions = [
  [1, 0],
  [-1, 0],
  [0, 1],
  [0, -1],
];
const corners = [
  [0, 2],
  [0, 3],
  [1, 2],
  [1, 3],
];
const point = ({ x, y, z }) => ({ x, y, z });
// Traverse every crossed voxel, including thin diagonal slices.
export function visible(w, a, b, ha, hb) {
  let x = floor(a.x),
    y = floor(a.y + ha),
    z = floor(a.z);
  const dx = b.x - a.x,
    dy = b.y + hb - a.y - ha,
    dz = b.z - a.z;
  const first = (p, d) => (d ? (floor(p) + (d > 0 ? 1 : 0) - p) / d : Infinity);
  let u = first(a.x, dx),
    v = first(a.y + ha, dy),
    t = first(a.z, dz);
  for (;;) {
    const id = read(w, x, y, z);
    if (
      SOLID[id] &&
      (!BOX_MODELS[id] || modelHit(id, x, y, z, { x: a.x, y: a.y + ha, z: a.z }, { x: dx, y: dy, z: dz }, 1))
    )
      return false;
    if (Math.min(u, v, t) >= 1) return true;
    if (u <= v && u <= t) {
      x += Math.sign(dx);
      u += Math.abs(1 / dx);
    } else if (v <= t) {
      y += Math.sign(dy);
      v += Math.abs(1 / dy);
    } else {
      z += Math.sign(dz);
      t += Math.abs(1 / dz);
    }
  }
}
const attenuation = (b) => (LEAF_KIND[b] ? 2 : LIQUID[b] || 0);
export function skyColumn(w, x, y, z) {
  let l = 14;
  for (let i = HEIGHT - 1; i >= floor(y); i--) {
    const b = read(w, floor(x), i, floor(z));
    if (OPAQUE[b]) return 0;
    l -= attenuation(b);
    if (l <= 0) return 0;
  }
  return l;
}
// Reverse flood, bucketed by loss. Stop once no source could exceed the threshold.
export function lit(w, p, sky, fires, threshold = R.darkness) {
  const fire = Array.from(fires).some((f) => distance(f, p) < LIGHT.campfire - threshold + 2);
  const max = Math.ceil(Math.max(fire ? LIGHT.campfire : 12, sky) - threshold);
  if (max <= 0) return false;
  const buckets = Array.from({ length: max }, () => []),
    seen = new Set();
  buckets[0].push([floor(p.x), floor(p.y), floor(p.z)]);
  for (let loss = 0; loss < max; loss++)
    for (const [x, y, z] of buckets[loss]) {
      const k = (x * 65536 + z) * 128 + y;
      if (seen.has(k) || y < 0 || y >= HEIGHT) continue;
      seen.add(k);
      const b = read(w, x, y, z);
      if (EMIT[b] - loss > threshold) return true;
      if (OPAQUE[b]) continue;
      if (sky - loss > threshold && skyColumn(w, x, y, z) - 14 + sky - loss > threshold) return true;
      const next = buckets[loss + 1 + attenuation(b)];
      if (next) next.push([x + 1, y, z], [x - 1, y, z], [x, y, z + 1], [x, y, z - 1], [x, y + 1, z], [x, y - 1, z]);
    }
  return false;
}
export function free(w, c, x, y, z, safe = false) {
  if (y < 0 || y + c.h > HEIGHT || Math.max(Math.abs(x), Math.abs(z)) + c.r > WORLD_LIMIT) return false;
  let box;
  for (let i = floor(x - c.r); i <= floor(x + c.r); i++)
    for (let j = floor(z - c.r); j <= floor(z + c.r); j++)
      for (let k = floor(y - 0.49999); k <= floor(y + c.h - 0.00001); k++) {
        const b = read(w, i, k, j);
        if (k < floor(y) && !HOME[b]?.barrier) continue;
        if (b === CAMPFIRE_LIT || (safe && LIQUID[b])) return false;
        if (
          SOLID[b] &&
          (!BOX_MODELS[b] ||
            blockIntersectsAabb(b, i, k, j, (box ??= [x - c.r, y, z - c.r, x + c.r, y + c.h, z + c.r])))
        )
          return false;
      }
  return true;
}
export function stand(w, c, x, y, z) {
  const b = read(w, floor(x), y - 1, floor(z));
  return (
    SOLID[b] &&
    !HOME[b]?.barrier &&
    !HOME[b]?.open &&
    !LOW[b] &&
    b !== CACTUS &&
    b !== CAMPFIRE_LIT &&
    free(w, c, x, y, z, true)
  );
}
// Ближайшая по высоте точка, где существо может стоять (игрок в прыжке, край уступа)
export function settle(w, c, p) {
  const y = floor(p.y + 0.01);
  for (const dy of [0, -1, 1, -2, 2, -3]) if (stand(w, c, p.x, y + dy, p.z)) return { x: p.x, y: y + dy, z: p.z };
  return null;
}
// Можно ли пройти от a до b по прямой, под любым углом, на одной высоте и всем телом
export function clear(w, c, a, b) {
  const y = Math.round(a.y);
  if (Math.abs(a.y - y) > 0.1 || Math.abs(b.y - y) > 0.1) return false;
  const dx = b.x - a.x,
    dz = b.z - a.z,
    n = Math.ceil(Math.hypot(dx, dz) / 0.24);
  for (let i = 1; i <= n; i++) if (!stand(w, c, a.x + (dx * i) / n, y, a.z + (dz * i) / n)) return false;
  return true;
}
function push(heap, n) {
  let i = heap.length;
  while (i) {
    const j = (i - 1) >> 1;
    if (heap[j].f <= n.f) break;
    heap[i] = heap[j];
    i = j;
  }
  heap[i] = n;
}
function pop(heap) {
  const top = heap[0],
    n = heap.pop();
  if (!heap.length) return top;
  let i = 0;
  for (;;) {
    let j = i * 2 + 1;
    if (j >= heap.length) break;
    if (heap[j + 1]?.f < heap[j].f) j++;
    if (heap[j].f >= n.f) break;
    heap[i] = heap[j];
    i = j;
  }
  heap[i] = n;
  return top;
}
// A* по восьми сторонам. Клетки нужны только для поиска: готовый путь спрямляется, и существо идёт
// по прямым под любым углом. У результата есть reached: дошёл ли поиск до цели.
export function path(w, m, goal) {
  const c = m.c,
    wide = c.r > 0.5,
    near = wide ? 1.7 : 1.05,
    start = { x: floor(m.x) + 0.5, y: Math.round(m.y), z: floor(m.z) + 0.5, g: 0 };
  const cost = (n) => {
    const x = Math.abs(n.x - goal.x),
      z = Math.abs(n.z - goal.z);
    return Math.max(x, z) + 0.414 * Math.min(x, z) + Math.abs(n.y - goal.y);
  };
  start.f = start.h = cost(start);
  const open = [start],
    best = new Map(),
    done = new Set(),
    spots = new Map();
  const key = (x, y, z) => (x * 65536 + z) * 128 + y;
  const ok = (x, y, z) => {
    const k = key(x, y, z);
    let v = spots.get(k);
    if (v === undefined) spots.set(k, (v = stand(w, c, x, y, z)));
    return v;
  };
  const add = (n, x, y, z, price) => {
    const k = key(x, y, z),
      g = n.g + price;
    if ((best.get(k) ?? Infinity) <= g) return;
    best.set(k, g);
    const a = { x, y, z, g, parent: n };
    a.h = cost(a);
    a.f = g + a.h * 1.1;
    push(open, a);
  };
  let end = start;
  for (let step = 0; open.length && step < R.nodes;) {
    const n = pop(open),
      k = key(n.x, n.y, n.z);
    if (done.has(k)) continue;
    done.add(k);
    step++;
    if (n.h < end.h) end = n;
    if (n.h < near) break;
    const flat = directions.map(([dx, dz]) => ok(n.x + dx, n.y, n.z + dz));
    directions.forEach(([dx, dz], i) => {
      if (flat[i]) add(n, n.x + dx, n.y, n.z + dz, 1);
      if (flat[i] && !wide) return;
      // Широкое тело не помещается вплотную к уступу, ему нужен разбег в две клетки
      const reach = wide ? 2 : 1,
        x = n.x + dx * reach,
        z = n.z + dz * reach;
      for (let dy = 1; dy >= -R.drop; dy--) {
        if (!dy || !ok(x, n.y + dy, z)) continue;
        if (dy > 0 ? !free(w, c, n.x, n.y + 1, n.z) : !free(w, c, x, n.y, z)) break;
        add(n, x, n.y + dy, z, reach + Math.abs(dy) * 0.4);
        break;
      }
    });
    // Наискосок, только если свободны обе соседние клетки: углы не срезаются
    for (const [a, b] of corners)
      if (flat[a] && flat[b]) {
        const x = n.x + directions[a][0],
          z = n.z + directions[b][1];
        if (ok(x, n.y, z)) add(n, x, n.y, z, 1.414);
      }
  }
  const cells = [];
  for (let n = end; n.parent; n = n.parent) cells.push({ x: n.x, y: n.y, z: n.z });
  cells.reverse();
  const out = [];
  let from = point(m);
  for (let i = 0; i < cells.length;) {
    let next = i;
    for (let k = i + 1; k < cells.length && k <= i + 12 && clear(w, c, from, cells[k]); k++) next = k;
    out.push((from = cells[next]));
    i = next + 1;
  }
  out.reached = end.h < near;
  if (out.reached && clear(w, c, from, goal)) out.push(point(goal));
  return out;
}
export function move(w, m, dt, vx, vz) {
  const c = m.c,
    water = LIQUID[read(w, floor(m.x), floor(m.y + 0.2), floor(m.z))];
  if (water) {
    vx *= 0.5;
    vz *= 0.5;
    m.vy = Math.min(3, m.vy + dt * 16);
  } else m.vy = Math.max(-18, m.vy - dt * R.gravity * 0.5);
  const count = Math.ceil(Math.max(1, (dt * Math.max(Math.abs(vx), Math.abs(vz), Math.abs(m.vy))) / 0.15));
  for (let i = 0; i < count; i++) {
    const t = dt / count;
    for (const axis of ['x', 'z']) {
      const x = m.x + (axis === 'x' ? vx * t : 0),
        z = m.z + (axis === 'z' ? vz * t : 0);
      if (!free(w, c, x, m.y, z)) continue;
      let supported = water || !m.ground;
      for (let d = 1; !supported && d <= R.drop + 1; d++) {
        const b = read(w, floor(x), floor(m.y + 0.01) - d, floor(z));
        if (b === CACTUS || b === CAMPFIRE_LIT || LIQUID[b]) break;
        supported = SOLID[b];
      }
      if (supported) m[axis] = axis === 'x' ? x : z;
    }
    if (m.vy === 0 && m.ground) {
      if (!free(w, c, m.x, m.y - 0.001, m.z)) continue;
      m.ground = false;
    }
    const y = m.y + m.vy * t;
    if (free(w, c, m.x, y, m.z)) {
      m.y = y;
      m.ground = false;
    } else {
      m.ground = m.vy <= 0;
      if (m.ground) {
        const snapped = Math.round(m.y);
        if (free(w, c, m.x, snapped, m.z) && !free(w, c, m.x, snapped - 0.001, m.z)) m.y = snapped;
        else {
          let bottom = y,
            top = m.y;
          for (let k = 0; k < 9; k++) {
            const mid = (bottom + top) / 2;
            if (free(w, c, m.x, mid, m.z)) top = mid;
            else bottom = mid;
          }
          m.y = top;
        }
      }
      m.vy = 0;
    }
  }
  if (!water && !m.ground) m.vy -= dt * R.gravity * 0.5;
}
