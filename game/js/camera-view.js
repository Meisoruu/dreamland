// Три вида камеры по кругу: первое лицо → со спины → спереди на лицо.
//
// Камера не проходит сквозь стены: кубик вокруг неё «едет» из глаз игрока на своё место и встаёт перед первым
// блоком. Препятствие приближает её сразу, а отъезжает она плавно.
//
// Со спины камера стоит чуть выше глаз, чтобы голова не закрывала прицел. Поэтому под прицелом не совсем то, куда
// смотрят глаза: aimThrough() даёт направление из глаз в ту точку, которая видна под прицелом.

import * as THREE from 'three';
import { blockCollisionBoxes, rayBox } from './block-shapes.js';

export const FIRST = 0, BACK = 1, FRONT = 2;

const DISTANCE = 4;    // блоков от игрока до камеры
const LIFT = 0.55;     // со спины — на столько выше глаз
const RADIUS = 0.17;   // полуразмер кубика вокруг камеры (от глаз до потолка бывает 0.18)
const NEAR = 0.1;      // ближняя плоскость в первом лице; в третьем она вдвое ближе и помещается в кубик
const RETURN = 9;      // 1/с: препятствие кончилось — камера отъезжает на место за ≈0.3 с
const IN_HEAD = 0.45;  // камера ближе к глазам — она внутри головы, модель не рисуем
const BLOCKED = 0.8;   // то же вплотную за затылком (низкий туннель, спиной к стене): голова закрыла бы весь экран

// Сколько из dist пройдёт кубик с полуразмером radius из точки from по направлению dir, не задев блоков.
// Уже стоим к блоку ближе radius (голова у потолка) — кубик меньше: вдоль потолка он едет, внутрь не лезет.
// blockAt(x, y, z) — номер блока; чанк ещё не загружен (−1) — это стена
export function freeDistance(blockAt, from, dir, dist, radius = RADIUS) {
  const range = (a) => {
    const to = from[a] + dir[a] * dist;
    return [Math.floor(Math.min(from[a], to) - radius), Math.floor(Math.max(from[a], to) + radius)];
  };
  const [x0, x1] = range('x'), [y0, y1] = range('y'), [z0, z1] = range('z');
  const boxes = [];
  let r = radius;
  for (let y = y0 - 1; y <= y1; y++) { // ограда выше своей клетки на полблока
    for (let z = z0; z <= z1; z++) {
      for (let x = x0; x <= x1; x++) {
        const id = blockAt(x, y, z);
        if (!id) continue;
        for (const b of id < 0 ? [[x, y, z, x + 1, y + 1, z + 1]] : blockCollisionBoxes(id, x, y, z)) {
          const gap = Math.max(b[0] - from.x, from.x - b[3], b[1] - from.y, from.y - b[4], b[2] - from.z, from.z - b[5]);
          if (gap <= 0) return 0;
          r = Math.min(r, gap * 0.98);
          boxes.push(b);
        }
      }
    }
  }
  let free = dist;
  for (const b of boxes) free = Math.min(free, rayBox(from, dir, b[0] - r, b[1] - r, b[2] - r, b[3] + r, b[4] + r, b[5] + r));
  return free;
}

export class CameraView {
  constructor(camera, blockAt) {
    this.camera = camera;
    this.blockAt = blockAt;
    this.mode = FIRST;             // выбранный вид
    this.shown = FIRST;            // вид сейчас: в кровати — всегда из глаз
    this.eye = new THREE.Vector3();  // глаза игрока
    this.look = new THREE.Vector3(); // куда он смотрит
    this.up = new THREE.Vector3();   // «вверх» для этого взгляда
    this.from = new THREE.Vector3(); // начало луча прицела: точка на оси камеры рядом с глазами
    this.dist = this.lift = 0;
    this.fresh = true;             // вид только что сменился — камера сразу на месте
  }

  dispose() {
    this.place(0, this.eye, 0, 0, FIRST); // камера общая для всех миров — вернуть ей обычную ближнюю плоскость
    document.body.classList.remove('third-person');
  }

  next() {
    this.mode = (this.mode + 1) % 3;
    this.fresh = true;
  }

  get third() {
    return this.shown !== FIRST;
  }

  // Видна ли в кадре модель своего игрока
  get body() {
    const min = this.shown === BACK && this.lift < LIFT / 2 ? BLOCKED : IN_HEAD;
    return this.third && this.camera.position.distanceTo(this.eye) > min;
  }

  // Каждый кадр после движения игрока: глаза, поворот и наклон взгляда
  place(dt, eye, yaw, pitch, mode = this.mode) {
    const cam = this.camera;
    if ((mode === FIRST) !== (this.shown === FIRST)) {
      cam.near = mode === FIRST ? NEAR : NEAR / 2;
      cam.updateProjectionMatrix();
    }
    if (mode !== this.shown) this.fresh = true;
    this.shown = mode;
    const sy = Math.sin(yaw), cy = Math.cos(yaw), sp = Math.sin(pitch), cp = Math.cos(pitch);
    this.look.set(-sy * cp, sp, -cy * cp);
    this.up.set(sy * sp, cp, cy * sp);
    this.eye.copy(eye);
    this.from.copy(eye);
    if (mode === FIRST) {
      cam.position.copy(eye);
      cam.rotation.set(pitch, yaw, 0);
      return;
    }
    const k = this.fresh ? 1 : 1 - Math.exp(-dt * RETURN);
    const ease = (now, free) => (free < now ? free : now + (free - now) * k);
    this.lift = ease(this.lift, mode === BACK ? freeDistance(this.blockAt, eye, this.up, LIFT) : 0);
    this.from.addScaledVector(this.up, this.lift);
    const away = cam.position.copy(this.look).multiplyScalar(mode === BACK ? -1 : 1);
    this.dist = ease(this.dist, freeDistance(this.blockAt, this.from, away, DISTANCE));
    this.fresh = false;
    cam.position.multiplyScalar(this.dist).add(this.from);
    if (mode === BACK) cam.rotation.set(pitch, yaw, 0);
    else cam.rotation.set(-pitch, yaw + Math.PI, 0);
  }

  // Направление из глаз в точку под прицелом на расстоянии d от начала луча (this.from)
  aimThrough(d, out) {
    return out.copy(this.from).addScaledVector(this.look, d + 1e-3).sub(this.eye).normalize(); // чуть внутрь блока
  }
}
