// Анимация падающих блоков. Само падение считает сервер и присылает «fall»: откуда, куда и что.
// Клиент сразу убирает блок с места, рисует отдельный куб, а на месте приземления ставит блок
// только когда куб долетел (тогда и пересобирается чанк).

import * as THREE from 'three';
import { TILE_OF, BOX_MODELS, isLiquid, AIR } from './blocks.js';
import { HOME } from './home-models.js';
import { ATLAS_COLS, ATLAS_ROWS } from './textures.js';

const GRAVITY = 28, MAX_SPEED = 40, WATER_SPEED = 3, MAX_FALLING = 128;

export function blockGeometry(id) {
  const g = new THREE.BoxGeometry(1, 1, 1);
  const uv = g.attributes.uv;
  const TW = 1 / ATLAS_COLS, TH = 1 / ATLAS_ROWS;
  const faceTile = [1, 1, 0, 2, 1, 1];
  const shade = [0.72, 0.72, 1, 0.5, 0.86, 0.86];
  const col = [];
  for (let f = 0; f < 6; f++) {
    const tile = TILE_OF[id * 3 + faceTile[f]];
    const u0 = (tile % ATLAS_COLS) * TW, v0 = 1 - (Math.floor(tile / ATLAS_COLS) + 1) * TH;
    for (let k = 0; k < 4; k++) {
      const i = f * 4 + k;
      uv.setXY(i, u0 + uv.getX(i) * TW, v0 + uv.getY(i) * TH);
      col.push(shade[f], shade[f], shade[f]);
    }
  }
  g.setAttribute('color', new THREE.Float32BufferAttribute(col, 3));
  return g;
}

// Модель из коробок (как она стоит в мире), середина — в нуле
export function modelGeometry(id) {
  const parts = BOX_MODELS[id].map(({ box: b, tiles, blockUV }) => {
    const size = [0, 1, 2].map((a) => b[a + 3] - b[a]);
    const g = new THREE.BoxGeometry(...size.map((v) => v / 16));
    g.translate(...size.map((v, a) => (b[a] + v / 2 - 8) / 16));
    return { g, tiles, size, at: blockUV && b.map((v, i) => v + blockUV[i % 3]) };
  });
  const shade = [0.72, 0.72, 1, 0.5, 0.86, 0.86];
  const face = [1, 0, 3, 2, 5, 4]; // грани BoxGeometry (+X, −X, …) → порядок плиток модели
  const out = { position: [], uv: [], color: [] }, index = [];
  for (const { g, tiles, size, at } of parts) {
    const start = out.position.length / 3;
    for (let i = 0; i < 24; i++) {
      const f = i >> 2, tile = tiles[face[f]], uv = g.attributes.uv;
      // Кусок плитки по размеру грани: пиксели не растягиваются
      const full = !!HOME[id] && !at; // домашние вещи без своего рисунка — плитка на весь брусок, как в мире
      const w = full ? 16 : f < 2 ? size[2] : size[0], h = full ? 16 : f === 2 || f === 3 ? size[2] : size[1];
      let mu = 8, mv = 8; // середина куска; с blockUV — там, где брусок стоит в блоке
      if (at) {
        const z = (at[2] + at[5]) / 2;
        mu = f === 0 ? 16 - z : f === 1 ? z : f === 5 ? 16 - (at[0] + at[3]) / 2 : (at[0] + at[3]) / 2;
        mv = f === 2 ? 16 - z : f === 3 ? z : (at[1] + at[4]) / 2;
      }
      const u = (mu + (uv.getX(i) - 0.5) * w * 0.99) / 16, v = (mv + (uv.getY(i) - 0.5) * h * 0.99) / 16;
      out.uv.push(((tile % ATLAS_COLS) + u) / ATLAS_COLS, 1 - (Math.floor(tile / ATLAS_COLS) + 1 - v) / ATLAS_ROWS);
      out.color.push(shade[f], shade[f], shade[f]);
    }
    out.position.push(...g.attributes.position.array);
    index.push(...[...g.index.array].map((i) => i + start));
    g.dispose();
  }
  const geo = new THREE.BufferGeometry();
  geo.setAttribute('position', new THREE.Float32BufferAttribute(out.position, 3));
  geo.setAttribute('uv', new THREE.Float32BufferAttribute(out.uv, 2));
  geo.setAttribute('color', new THREE.Float32BufferAttribute(out.color, 3));
  geo.setIndex(index);
  geo.center();
  return geo;
}

export class FallingBlocks {
  // patch / unpatch — туман неба у материала (graphics, вид «предмет»); у каждого падающего блока свой материал:
  // его цвет — свет места (update, lightAt)
  constructor({ world, scene, texture, patch = () => {}, unpatch = () => {} }) {
    this.world = world;
    this.patch = patch;
    this.unpatch = unpatch;
    this.group = new THREE.Group();
    scene.add(this.group);
    this.material = new THREE.MeshBasicMaterial({ map: texture, vertexColors: true });
    this.geometries = new Map();
    this.list = [];
  }

  // Сервер сообщил, что лежит в клетке (block или начало нового падения из неё). Последнее слово за ним:
  // анимации, которые должны были приземлиться в эту клетку, по прилёту ничего не ставят.
  serverSet(x, y, z) {
    for (const e of this.list) if (e.x === x && e.to === y && e.z === z) e.overridden = true;
  }

  // Сервер: блок id упал из (x, y, z) в (x, to, z); на старом месте теперь origin (воздух или вода)
  add({ x, y, z, to, id, origin = AIR }) {
    this.serverSet(x, y, z);  // клетка, откуда упал, — решение сервера
    this.serverSet(x, to, z); // в ту же клетку летел более ранний блок — ставит только этот, последний
    this.world.setBlock(x, y, z, origin);
    if (this.list.length >= MAX_FALLING || to >= y) {
      this.world.setBlock(x, to, z, id); // слишком много — без анимации
      return;
    }
    if (!this.geometries.has(id)) this.geometries.set(id, blockGeometry(id));
    const mat = this.material.clone();
    this.patch(mat);
    const mesh = new THREE.Mesh(this.geometries.get(id), mat);
    mesh.position.set(x + 0.5, y + 0.5, z + 0.5);
    this.group.add(mesh);
    this.list.push({ x, z, y, to, id, vy: 0, mesh });
  }

  #forget(e) {
    e.mesh.removeFromParent();
    this.unpatch(e.mesh.material);
    e.mesh.material.dispose();
  }

  // lightAt(x, y, z) → THREE.Color — свет места; без него — общий свет из setLight
  update(dt, lightAt = null) {
    if (!this.list.length) return;
    for (const e of this.list) {
      const inWater = isLiquid(this.world.getBlock(e.x, Math.floor(e.y + 0.5), e.z));
      e.vy = Math.max(e.vy - GRAVITY * dt, inWater ? -WATER_SPEED : -MAX_SPEED);
      e.y += e.vy * dt;
      if (e.y <= e.to) {
        e.done = true;
        this.#forget(e);
        // Долетел — теперь это обычный блок (если сервер за время полёта не решил иначе)
        if (!e.overridden) this.world.setBlock(e.x, e.to, e.z, e.id);
      } else {
        e.mesh.position.y = e.y + 0.5;
        if (lightAt) e.mesh.material.color.copy(lightAt(e.x + 0.5, e.y + 0.5, e.z + 0.5));
      }
    }
    this.list = this.list.filter((e) => !e.done);
  }

  // Все долетели мгновенно (например, при переподключении мир приходит целиком)
  finishAll() {
    for (const e of this.list) {
      this.#forget(e);
      if (!e.overridden) this.world.setBlock(e.x, e.to, e.z, e.id);
    }
    this.list = [];
  }

  setLight(k) {
    for (const m of [this.material, ...this.list.map((e) => e.mesh.material)]) {
      if (typeof k === 'number') m.color.setScalar(k);
      else m.color.copy(k);
    }
  }

  dispose() {
    this.finishAll();
    this.group.removeFromParent();
    for (const g of this.geometries.values()) g.dispose();
    this.material.dispose();
  }
}
