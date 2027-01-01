// Столкновения и луч для каждого блока → golden/shapes.bin.gz. Запросы строит одно и то же зерно с обеих сторон.
import { GONE, mulberry32, Numbers, use } from './lib.mjs';
const B = await use('blocks.js'), S = await use('block-shapes.js');
const r = mulberry32(77), out = new Numbers();
const near = () => r() * 3 - 1;
for (const { id, name } of B.BLOCKS) {
  if (GONE.includes(name)) continue;
  out.push(S.blockIntersectsAabb(id, 0, 0, 0), S.blockCollisionBoxes(id, 3, 4, 5).length);
  for (const b of S.blockCollisionBoxes(id, 3, 4, 5)) out.push(...b);
  for (let k = 0; k < 40; k++) {
    const x = near(), y = near(), z = near(), w = r(), h = r();
    out.push(S.blockIntersectsAabb(id, 0, 0, 0, [x, y, z, x + w, y + h, z + w]));
    out.push(S.blockContainsPoint(id, 0, 0, 0, x, y, z));
    const eye = { x: near(), y: near(), z: near() }, dir = { x: r() - 0.5, y: r() < 0.2 ? 0 : r() - 0.5, z: r() - 0.5 };
    const hit = S.modelHit(id, 0, 0, 0, eye, dir, 6);
    out.push(...(hit ? [hit.nx, hit.ny, hit.nz, hit.distance] : [9, 9, 9, 9]));
    const t = S.rayBox(eye, dir, 0.1, 0.2, 0.3, 0.7, 0.8, 0.9);
    out.push(t === Infinity ? -1 : t);
    const above = [B.AIR, B.WATER, id][Math.floor(r() * 3)];
    out.push(B.liquidContainsPoint((_, by) => (by === 0 ? id : by === 1 ? above : B.AIR), x, y, z));
  }
}
out.save('shapes.bin.gz');
