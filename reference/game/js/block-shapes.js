// Геометрия столкновений и луча для блоков с несколькими коробками.
import { HOME } from './home-models.js';
import { BOX_MODELS, SOLID } from './blocks.js';

const intersects = (a0, a1, b0, b1) => a0 < b1 - 1e-8 && a1 > b0 + 1e-8;

export function blockIntersectsAabb(id, bx, by, bz, aabb = null) {
  const model = BOX_MODELS[id];
  if (!SOLID[id]) return false;
  if (!model)
    return (
      !aabb ||
      (intersects(aabb[0], aabb[3], bx, bx + 1) &&
        intersects(aabb[1], aabb[4], by, by + 1) &&
        intersects(aabb[2], aabb[5], bz, bz + 1))
    );
  if (aabb && (HOME[id]?.barrier || HOME[id]?.item === 'door' || HOME[id]?.item === 'bed'))
    return blockCollisionBoxes(id, bx, by, bz).some((b) =>
      [0, 1, 2].every((i) => intersects(aabb[i], aabb[i + 3], b[i], b[i + 3])),
    );
  if (!aabb) return true;
  for (const entry of model) {
    const b = entry.box;
    if (
      intersects(aabb[0], aabb[3], bx + b[0] / 16, bx + b[3] / 16) &&
      intersects(aabb[1], aabb[4], by + b[1] / 16, by + b[4] / 16) &&
      intersects(aabb[2], aabb[5], bz + b[2] / 16, bz + b[5] / 16)
    )
      return true;
  }
  return false;
}

export function blockCollisionBoxes(id, bx, by, bz) {
  const model = BOX_MODELS[id];
  if (!SOLID[id]) return [];
  // Только полотно и матрас. Ручка, ножки и швы не цепляют игрока.
  if (HOME[id]?.item === 'bed') return [[bx, by, bz, bx + 1, by + 9 / 16, bz + 1]];
  if (HOME[id]?.item === 'door') {
    const a = model[0].box, b = model[1].box;
    return [[bx + Math.min(a[0], b[0]) / 16, by, bz + Math.min(a[2], b[2]) / 16,
      bx + Math.max(a[3], b[3]) / 16, by + 1, bz + Math.max(a[5], b[5]) / 16]];
  }
  if (HOME[id]?.barrier)
    return model.map(({ box: b }) => [bx + b[0] / 16, by, bz + b[2] / 16, bx + b[3] / 16, by + 1.5, bz + b[5] / 16]);
  if (model)
    return model.map(({ box }) => [
      bx + box[0] / 16,
      by + box[1] / 16,
      bz + box[2] / 16,
      bx + box[3] / 16,
      by + box[4] / 16,
      bz + box[5] / 16,
    ]);
  return SOLID[id] ? [[bx, by, bz, bx + 1, by + 1, bz + 1]] : [];
}

// Луч (eye + dir·t) и коробка [x0…x1]×[y0…y1]×[z0…z1]: расстояние до входа или Infinity; начало внутри — 0
export function rayBox(eye, dir, x0, y0, z0, x1, y1, z1) {
  let tmin = 0,
    tmax = Infinity;
  for (const [o, d, a, b] of [
    [eye.x, dir.x, x0, x1],
    [eye.y, dir.y, y0, y1],
    [eye.z, dir.z, z0, z1],
  ]) {
    if (Math.abs(d) < 1e-9) {
      if (o < a || o > b) return Infinity;
      continue;
    }
    let t1 = (a - o) / d,
      t2 = (b - o) / d;
    if (t1 > t2) [t1, t2] = [t2, t1];
    tmin = Math.max(tmin, t1);
    tmax = Math.min(tmax, t2);
    if (tmin > tmax) return Infinity;
  }
  return tmin;
}

export function blockContainsPoint(id, bx, by, bz, x, y, z) {
  const model = BOX_MODELS[id];
  if (!SOLID[id]) return false;
  if (!model) return true;
  const px = (x - bx) * 16,
    py = (y - by) * 16,
    pz = (z - bz) * 16;
  return model.some(({ box: b }) => px >= b[0] && px < b[3] && py >= b[1] && py < b[4] && pz >= b[2] && pz < b[5]);
}

export function modelHit(id, bx, by, bz, origin, direction, maxDistance) {
  const model = BOX_MODELS[id];
  if (!model) return null;
  let best = null;
  for (const entry of model) {
    const b = entry.box;
    let near = 0,
      far = maxDistance,
      normal = [0, 0, 0];
    for (let axis = 0; axis < 3; axis++) {
      const o = origin[axis === 0 ? 'x' : axis === 1 ? 'y' : 'z'];
      const d = direction[axis === 0 ? 'x' : axis === 1 ? 'y' : 'z'];
      const lo = [bx + b[0] / 16, by + b[1] / 16, bz + b[2] / 16][axis];
      const hi = [bx + b[3] / 16, by + b[4] / 16, bz + b[5] / 16][axis];
      if (Math.abs(d) < 1e-9) {
        if (o < lo || o > hi) {
          near = Infinity;
          break;
        }
        continue;
      }
      let a = (lo - o) / d,
        c = (hi - o) / d;
      if (a > c) [a, c] = [c, a];
      if (a > near) {
        near = a;
        normal = [0, 0, 0];
        normal[axis] = -Math.sign(d);
      }
      far = Math.min(far, c);
      if (near > far) {
        near = Infinity;
        break;
      }
    }
    if (near <= far && far >= 0 && near <= maxDistance && (!best || best.distance > near))
      best = { nx: normal[0], ny: normal[1], nz: normal[2], distance: near };
  }
  return best;
}
export function rayHitsBlockModel(id, ...args) {
  return !BOX_MODELS[id] || !!modelHit(id, ...args);
}
