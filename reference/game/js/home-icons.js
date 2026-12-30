import {F,IDs} from './farm-data.js';
import { HOME, variant } from './home-models.js';
import { BOX_MODELS, ROOTS, isCampfire } from './blocks.js';
import { ATLAS_COLS, TILE_PX } from './atlas.js';

// Миниатюра из тех же деталей и текстур, что и в мире. Видны обе половины.
export function homeIcon(id, size, atlas) {
  const { item } = HOME[id]??F[id]??{};
  const parts = [];
  function append(b, dy = 0, dz = 0) {
    for (const { box, tiles, blockUV } of BOX_MODELS[b]) {
      const [x, y, z, X, Y, Z] = box;
      parts.push({
        x,
        y: y + dy,
        z: z + dz,
        X,
        Y: Y + dy,
        Z: Z + dz,
        right: blockUV ? tiles[1] : tiles[0], front: blockUV ? tiles[5] : tiles[0], top: tiles[3], blockUV,
        order: x + X + (z + Z) * 1.4 + y + Y + (isCampfire(id) ? y * 99 : 0), // верхние брёвна костра — после всех нижних
      });
    }
  }
  if(item==='scarecrow')append(IDs.scarecrow[1],16);
  append(item === 'fence' ? variant(item, 0, 10) : id);
  if (item === 'bed') append(variant(item, 0, 1), 0, -16);
  if (item === 'door') append(variant(item, 0, 1), 16);
  const canvas = document.createElement('canvas');
  canvas.width = canvas.height = size;
  const ctx = canvas.getContext('2d');
  ctx.imageSmoothingEnabled = false;
  const points = [];
  function project(x, y, z) {
    return [x * 0.89 - z * 0.54, (x * 0.54 + z * 0.89) * 0.45 - y * 0.9];
  }
  for (const p of parts)
    for (const x of [p.x, p.X]) for (const z of [p.z, p.Z]) for (const y of [p.y, p.Y]) points.push(project(x, y, z));
  const min = [0, 1].map((i) => Math.min(...points.map((q) => q[i]))),
    max = [0, 1].map((i) => Math.max(...points.map((q) => q[i])));
  const scale = (size * 0.91) / Math.max(max[0] - min[0], max[1] - min[1]);
  // crop — место на плитке [x, y, ширина, высота]; без него плитка ложится на грань целиком
  function face(t, A, B, C, k, crop) {
    const a = project(...A),
      b = project(...B),
      c = project(...C);
    ctx.setTransform(
      ((b[0] - a[0]) * scale) / 16,
      ((b[1] - a[1]) * scale) / 16,
      ((c[0] - a[0]) * scale) / 16,
      ((c[1] - a[1]) * scale) / 16,
      size / 2 + (a[0] - (max[0] + min[0]) / 2) * scale,
      size / 2 + (a[1] - (max[1] + min[1]) / 2) * scale,
    );
    const span = (p) => F[id] || ROOTS.includes(id) ? Math.max(1, Math.round(Math.hypot(...p.map((v,i)=>v-A[i])))) : 16;
    const width = crop ? crop[2] : span(B), height = crop ? crop[3] : span(C);
    const [sx, sy] = crop || [Math.floor((16-width)/2), Math.floor((16-height)/2)];
    const px = TILE_PX / 16; // координаты деталей заданы в шестнадцатых блока
    ctx.drawImage(atlas, (t % ATLAS_COLS) * TILE_PX + sx * px, Math.floor(t / ATLAS_COLS) * TILE_PX + sy * px,
      width * px, height * px, 0, 0, 16, 16);
    ctx.fillStyle = 'rgba(15,8,3,' + k + ')';
    ctx.fillRect(0, 0, 16, 16);
  }
  for (const { x, y, z, X, Y, Z, right, front, top, blockUV } of parts.sort((a, b) => a.order - b.order)) {
    face(right, [X, Y, Z], [X, Y, z], [X, y, Z], 0.32, blockUV && [16 - Z - blockUV[2], 16 - Y - blockUV[1], Z - z, Y - y]);
    face(front, [x, Y, Z], [X, Y, Z], [x, y, Z], 0.11, blockUV && [x + blockUV[0], 16 - Y - blockUV[1], X - x, Y - y]);
    face(top, [x, Y, z], [X, Y, z], [x, Y, Z], 0, blockUV && [x + blockUV[0], z + blockUV[2], X - x, Z - z]);
  }
  return canvas;
}
