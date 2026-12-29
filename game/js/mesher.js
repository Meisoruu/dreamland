// Сборка 3D-модели чанка в основном потоке: тонкая обёртка над mesh-core.js.
// Сама сборка — чистая функция на типизированных массивах (её же выполняет воркер),
// здесь массивы превращаются в BufferGeometry для three.js.

import * as THREE from 'three';
import { CHUNK, HEIGHT } from './config.js';
import { BIG_SIZE, fillBig, buildChunk } from './mesh-core.js';

const CENTER = new THREE.Vector3(CHUNK / 2, HEIGHT / 2, CHUNK / 2), RADIUS = CENTER.length();
const big = new Uint16Array(BIG_SIZE); // буфер для синхронной сборки (основной поток)

// Верхний слой, который надо собрать, и верхний слой, который надо скопировать в pad (на 1 выше — для граней сверху)
export const meshTop = (c) => Math.min(HEIGHT - 1, c.maxY);

// Чанк и восемь соседей для воркера (блоки — для модели, соседи — для света). Массивы копирует сам postMessage,
// а объём 3×3 из них собирает воркер: в основном потоке это стоило до миллисекунды на чанк.
export function chunkArea(world, c) {
  const area = [];
  for (let dz = -1; dz <= 1; dz++) for (let dx = -1; dx <= 1; dx++) {
    const n = world.getChunk(c.cx + dx, c.cz + dz);
    area.push(n ? { data: n.data, maxY: n.maxY } : null);
  }
  return area;
}

// { position, uv, color, index } → BufferGeometry (без копирования массивов)
function toGeometry(g) {
  if (!g) return null;
  const geo = new THREE.BufferGeometry();
  geo.userData.rows = g.rows;
  geo.boundingSphere = new THREE.Sphere(CENTER, RADIUS); // нужна three.js только для порядка отрисовки
  geo.setAttribute('position', new THREE.BufferAttribute(g.position, 3));
  geo.setAttribute('uv', new THREE.BufferAttribute(g.uv, 2));
  geo.setAttribute('color', new THREE.BufferAttribute(g.color, 3));
  if (g.aux) geo.setAttribute('aux', new THREE.BufferAttribute(g.aux, 2)); // листва: покачивание; вода: глубина и берег
  if (g.submerged) geo.setAttribute('submerged', new THREE.BufferAttribute(g.submerged, 1));
  if (g.light) geo.setAttribute('light', new THREE.BufferAttribute(g.light, 1)); // небесный свет вершины 0…1
  // Свет блоков (костёр): байт 0…255 → 0…1 в шейдере. Есть всегда (без костров — нули), иначе шейдер прочтёт мусор
  geo.setAttribute('blight', new THREE.BufferAttribute(g.blight ?? new Uint8Array(g.position.length / 3), 1, true));
  if(g.motion)geo.userData.motion=g.motion.map(([x,y,z,id,part,a,b])=>({x,y,z,id,part,a:a*3,base:g.position.slice(a*3,b*3)}));
  geo.setIndex(new THREE.BufferAttribute(g.index, 1));
  return geo;
}

// Результат сборки → геометрии { solid, cutout, water } (null, если граней нет)
export function toGeometries(out) {
  return { solid: toGeometry(out.solid), cutout: toGeometry(out.cutout), water: toGeometry(out.water), light: out.light ?? null, blockLight: out.blockLight ?? null, links: out.links ?? null, litLow: out.litLow ?? 0 };
}

// Синхронная сборка (без воркера или срочно — свой блок игрока)
export function buildChunkGeometry(world, c) {
  const maxY = fillBig(big, (cx, cz) => world.getChunk(cx, cz), c);
  return toGeometries(buildChunk(big, meshTop(c), maxY, c.cx, c.cz));
}
