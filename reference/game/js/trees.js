// Деревья мира: каждое — набор блоков вокруг основания (dx, dy, dz) и целиком зависит от seed и своих координат,
// поэтому соседние чанки рисуют одно и то же дерево, а лишнее просто обрезают по своему краю.
// Крона не шире MARGIN от ствола, и от любого листа до бревна не больше трёх клеток: на этом держится листопад.

import { mulberry32, hash2 } from './noise.js';
import { LOG, LEAVES, LAND } from './blocks.js';
import { BIOME } from './biomes.js';

export const MARGIN = 3; // кроны деревьев соседних чанков залезают на 3 блока

const limbs = [[1, 0], [0, 1], [-1, 0], [0, -1]];

// Круглый слой листвы радиуса radius с неровным краем
const layer = (rnd, leaf) => (cx, y, cz, radius) => {
  const r = Math.ceil(radius);
  for (let i = -r; i <= r; i++) for (let j = -r; j <= r; j++) {
    if (Math.abs(cx + i) > MARGIN || Math.abs(cz + j) > MARGIN) continue;
    if (i * i + j * j <= (radius + 0.42 * (rnd() - 0.5)) ** 2) leaf(cx + i, y, cz + j);
  }
};
const treeRandom = (x, z, seed) => mulberry32(Math.floor(hash2(x, z, seed ^ 0x71a4d) * 2 ** 32));

// Обыкновенное дерево и «ёлка» из той же листвы. pine — доля ёлок (нет — по биому). Возвращает высоту верхнего листа
export function growTree(x, z, seed, biome, put, share) {
  const rnd = treeRandom(x, z, seed);
  const pine = rnd() < (share ?? (biome === BIOME.HILLS ? 0.84 : biome === BIOME.FOREST ? 0.26 : 0.04));
  const spreading = !pine && rnd() < (biome === BIOME.PLAINS ? 0.76 : 0.38);
  const h = (pine ? 7 : spreading ? 4 : 5) + Math.floor(rnd() * 3);
  const turn = Math.floor(rnd() * 4);
  let highest = h;
  const leaf = (dx, y, dz) => {
    highest = Math.max(highest, y);
    put(dx, y, dz, LEAVES);
  };
  const disk = layer(rnd, leaf);
  for (let y = 0; y <= h; y++) put(0, y, 0, LOG);
  if (pine) {
    // Три мутовки, между ними узкие просветы, над стволом острая вершина.
    for (let tier = 0; tier < 3; tier++) {
      const y = h - 5 + tier * 2;
      if (tier < 2) for (const [dx, dz] of limbs) put(dx, y, dz, LOG);
      disk(0, y, 0, 2.8 - tier * 0.55);
      disk(0, y + 1, 0, 1.72 - tier * 0.21);
    }
    disk(0, h + 1, 0, 1.24);
    leaf(0, h + 2, 0);
  } else {
    // Ветви соединены гранями, у каждой своя шапка листьев.
    for (let k = 0; k < 4; k++) {
      const [dx, dz] = limbs[(turn + k) % 4];
      const y = h - 2 + (k % 2);
      const length = spreading || k === 0 ? 2 : 1;
      put(dx, y, dz, LOG);
      put(dx, y + 1, dz, LOG);
      if (length === 2) put(dx * 2, y + 1, dz * 2, LOG);
      const bend = rnd() < 0.5 ? 0 : 1;
      const a = dx * length - dz * bend, b = dz * length + dx * bend;
      disk(a, y + 1, b, 1.4);
      disk(a, y + 2, b, spreading ? 1.8 : 1.5);
      disk(a, y + 3, b, 1.12);
    }
    disk(0, h, 0, 2.45);
    disk(0, h + 1, 0, spreading ? 1.8 : 2.5);
    disk(0, h + 2, 0, spreading ? 1.03 : 1.84);
    if (!spreading) disk(0, h + 3, 0, 1.04);
  }
  return highest;
}

// --- Породы новых миров: trunk(rnd, log, disk, leaf) рисует дерево ---

const WOOD = {
  // Стройная берёза: высокий белый ствол, крона узкая и прозрачная
  birch: { log: LAND.birch_log, leaf: LAND.birch_leaves, grow(rnd, log, disk, leaf) {
    const h = 6 + Math.floor(rnd() * 3);
    for (let y = 0; y <= h; y++) log(0, y, 0);
    disk(0, h - 3, 0, 1.5);
    disk(0, h - 2, 0, 2.3);
    disk(0, h - 1, 0, 2.2);
    disk(0, h, 0, 1.7);
    disk(0, h + 1, 0, 1.2);
    if (rnd() < 0.5) leaf(0, h + 2, 0);
  } },
  // Ель: ярусы сверху вниз всё шире, под каждым просвет
  spruce: { log: LAND.spruce_log, leaf: LAND.spruce_leaves, grow(rnd, log, disk, leaf) {
    const h = 8 + Math.floor(rnd() * 5), bare = 1 + Math.floor(rnd() * 2);
    for (let y = 0; y <= h; y++) log(0, y, 0);
    leaf(0, h + 2, 0);
    disk(0, h + 1, 0, 1.05);
    let wide = 1.6, r = wide;
    for (let y = h; y > bare; y--) {
      disk(0, y, 0, r);
      if (r === wide) { r = Math.max(1.25, wide - 1); } else { wide = Math.min(3, wide + 0.55); r = wide; }
    }
  } },
  // Акация: ствол с изломом и две плоские кроны-зонта на разной высоте
  acacia: { log: LAND.acacia_log, leaf: LAND.acacia_leaves, grow(rnd, log, disk) {
    const h = 4 + Math.floor(rnd() * 2), [dx, dz] = limbs[Math.floor(rnd() * 4)];
    for (let y = 0; y < h; y++) log(0, y, 0);
    for (let y = h - 1; y <= h + 1; y++) log(dx, y, dz);
    disk(dx, h + 2, dz, 2.95);
    disk(dx, h + 3, dz, 1.7);
    log(-dx, h - 2, -dz);
    log(-dx, h - 1, -dz);
    log(-dx * 2, h - 1, -dz * 2);
    disk(-dx * 2, h, -dz * 2, 1.75);
  } },
  // Ива: широкий купол, с краёв до самой земли свисают ветви
  willow: { log: LOG, leaf: LAND.willow_leaves, grow(rnd, log, disk, leaf) {
    const h = 5 + Math.floor(rnd() * 2);
    for (let y = 0; y <= h; y++) log(0, y, 0);
    for (const [dx, dz] of limbs) log(dx, h - 1, dz);
    disk(0, h - 1, 0, 2.5);
    disk(0, h, 0, 3.3);
    disk(0, h + 1, 0, 2.6);
    disk(0, h + 2, 0, 1.4);
    for (let i = -3; i <= 3; i++) for (let j = -3; j <= 3; j++) {
      const d = i * i + j * j;
      if (d < 5 || d > 11 || rnd() > 0.62) continue;
      const end = h - 2 - Math.floor(rnd() * 3.6);
      for (let y = h - 1; y >= Math.max(1, end); y--) leaf(i, y, j);
    }
  } },
};
WOOD.snowy = { ...WOOD.spruce, cap: LAND.snowy_leaves };

// Дерево породы name ('oak' и все из WOOD). put(dx, dy, dz, id) → высота верхнего блока
export function growWood(name, x, z, seed, put) {
  if (name === 'oak') return growTree(x, z, seed, hash2(x, z, seed ^ 0x19f) < 0.5 ? BIOME.PLAINS : BIOME.FOREST, put, 0);
  const { log, leaf, cap, grow } = WOOD[name], rnd = treeRandom(x, z, seed);
  const leaves = new Map(), at = (dx, y, dz) => (y * 8 + dz + 3) * 8 + dx + 3; // −3…3 по сторонам
  let highest = 0;
  const addLeaf = (dx, y, dz) => leaves.set(at(dx, y, dz), [dx, y, dz]);
  const addLog = (dx, y, dz) => {
    highest = Math.max(highest, y);
    put(dx, y, dz, log);
  };
  grow(rnd, addLog, layer(rnd, addLeaf), addLeaf);
  for (const [dx, y, dz] of leaves.values()) {
    highest = Math.max(highest, y);
    put(dx, y, dz, cap && !leaves.has(at(dx, y + 1, dz)) ? cap : leaf); // снег — там, где над веткой открыто
  }
  return highest;
}

// Бревно и листва породы — для деревьев у родника
export const woodOf = (name) => [WOOD[name]?.log ?? LOG, WOOD[name]?.cap ?? WOOD[name]?.leaf ?? LEAVES];
