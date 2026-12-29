// Корешки держатся за блок: свисают с потолка, торчат из пола или из стены. Общее для клиента и сервера
import { CACTUS, SOLID, BOX_MODELS, ROOTS } from './blocks.js';
import { HOME, DIR } from './home-models.js';

// Где у каждого вида опора: сверху, снизу, по четырём сторонам
const ANCHORS = [[0, 1, 0], [0, -1, 0], ...DIR.map(([x, z]) => [x, 0, z])];

export const isRoots = (id) => ROOTS.includes(id);
export const rootsAnchor = (id) => ANCHORS[ROOTS.indexOf(id)];

// Вид корешков, поставленных на грань с нормалью (nx, ny, nz)
export const rootsFor = (nx, ny, nz) => ROOTS[ANCHORS.findIndex(([x, y, z]) => x === -nx && y === -ny && z === -nz)];

// Есть ли опора: целый блок, а сверху и снизу — ещё плита или ступени, прилегающие к корешкам
export function rootsHeld(id, getBlock, x, y, z) {
  const a = rootsAnchor(id);
  const b = getBlock(x + a[0], y + a[1], z + a[2]);
  const h = HOME[b];
  if (a[1] && (h?.slab || h?.stairs)) return h.up === (a[1] < 0 ? 1 : 0);
  return !!SOLID[b] && b !== CACTUS && !BOX_MODELS[b];
}
