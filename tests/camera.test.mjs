// Камера: три вида по кругу, не проходит сквозь стены, а прицел со спины показывает ровно то, что достанет игрок.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import * as THREE from 'three';
import { CameraView, FIRST, BACK, FRONT, freeDistance } from '../game/js/camera-view.js';
import { blockCollisionBoxes } from '../game/js/block-shapes.js';
import { World } from '../game/js/world.js';
import { AIR, STONE, GLASS, WATER, C, SOLID } from '../game/js/blocks.js';
import { HOME } from '../game/js/home-models.js';

const V = (x, y, z) => new THREE.Vector3(x, y, z);
const camera = () => Object.assign(new THREE.PerspectiveCamera(75, 16 / 9, 0.1, 200), { name: 'cam' });
const near = (a, b, eps = 1e-6) => assert.ok(Math.abs(a - b) < eps, `${a} ≈ ${b}`);
const empty = () => AIR;
// Мир-функция: блоки из списка «x,y,z» → номер
const grid = (cells, floor = false) => (x, y, z) => cells[`${x},${y},${z}`] ?? (floor && y < 0 ? STONE : AIR);
const forward = (cam) => cam.getWorldDirection(V(0, 0, 0));

test('F5: первое лицо → со спины → спереди → снова первое лицо', () => {
  const cam = camera();
  cam.rotation.order = 'YXZ';
  const v = new CameraView(cam, empty);
  const eye = V(10, 60, -5), yaw = 0.7, pitch = -0.3;
  const place = () => { v.place(0.016, eye, yaw, pitch); cam.updateMatrixWorld(); };
  place();
  assert.deepEqual([v.mode, v.third, v.body], [FIRST, false, false]);
  assert.ok(cam.position.distanceTo(eye) < 1e-9);
  assert.ok(forward(cam).distanceTo(v.look) < 1e-6);

  v.next();
  place();
  assert.deepEqual([v.mode, v.third, v.body], [BACK, true, true]);
  const behind = eye.clone().sub(cam.position);
  assert.ok(behind.dot(v.look) > 3.9 && behind.length() < 4.2, 'камера за спиной');
  assert.ok(forward(cam).distanceTo(v.look) < 1e-6, 'смотрит туда же, куда игрок');

  v.next();
  place();
  assert.deepEqual([v.mode, v.third, v.body], [FRONT, true, true]);
  near(cam.position.distanceTo(eye), 4);
  assert.ok(cam.position.clone().sub(eye).normalize().distanceTo(v.look) < 1e-6, 'камера перед лицом');
  assert.ok(forward(cam).distanceTo(v.look.clone().negate()) < 1e-6, 'смотрит на лицо');

  v.next();
  place();
  assert.deepEqual([v.mode, v.third], [FIRST, false]);
  near(cam.near, 0.1);
});

test('в кровати вид всегда из глаз, выбранный вид возвращается потом', () => {
  const cam = camera(), v = new CameraView(cam, empty), eye = V(0, 60, 0);
  v.next();
  v.place(0.016, eye, 0, 0, FIRST);
  assert.equal(v.third, false);
  assert.ok(cam.position.distanceTo(eye) < 1e-9);
  v.place(0.016, eye, 0, 0);
  assert.equal(v.third, true);
});

test('стена за спиной: камера встаёт перед ней сразу, а отъезжает плавно', () => {
  const cells = {};
  for (let x = -3; x <= 3; x++) for (let y = 58; y <= 64; y++) cells[`${x},${y},2`] = STONE; // стена z = 2…3
  const cam = camera(), v = new CameraView(cam, grid(cells)), eye = V(0.5, 61.6, 0.5);
  v.next();
  v.place(0.016, eye, 0, 0); // смотрит в −Z, камера уходит в +Z
  near(cam.position.z, 2 - 0.17, 1e-3);
  for (const k of Object.keys(cells)) delete cells[k];
  const seen = [];
  for (let i = 0; i < 60; i++) { v.place(1 / 60, eye, 0, 0); seen.push(cam.position.z); }
  assert.ok(seen[0] < 2.4, 'не прыжком');
  assert.ok(seen.every((z, i) => !i || z >= seen[i - 1]) && seen.at(-1) > 4.4);
});

test('камера не бывает внутри блоков и за стеной: случайные пещеры, любые взгляды', () => {
  let s = 7;
  const rnd = () => (s = (s * 16807) % 2147483647) / 2147483647;
  const slab = HOME.findIndex((h) => h?.slab), fence = HOME.findIndex((h) => h?.barrier);
  assert.ok(slab > 0 && fence > 0);
  const kinds = [STONE, STONE, GLASS, slab, fence];
  let checked = 0, short = 0;
  for (let round = 0; round < 40; round++) {
    const cells = {};
    for (let x = -6; x <= 6; x++) for (let y = -6; y <= 7; y++) for (let z = -6; z <= 6; z++) {
      if (rnd() < 0.22) cells[`${x},${y},${z}`] = kinds[Math.floor(rnd() * kinds.length)];
    }
    // Место игрока: ноги в 0,0,0, рост 1.8 — свободно
    for (const y of [0, 1]) for (const x of [-1, 0]) for (const z of [-1, 0]) delete cells[`${x},${y},${z}`];
    for (const x of [-1, 0]) for (const z of [-1, 0]) if (cells[`${x},-1,${z}`] === fence) delete cells[`${x},-1,${z}`];
    const at = grid(cells);
    const inside = (p, r) => {
      for (let x = Math.floor(p.x - r); x <= Math.floor(p.x + r); x++) for (let y = Math.floor(p.y - r) - 1; y <= Math.floor(p.y + r); y++) for (let z = Math.floor(p.z - r); z <= Math.floor(p.z + r); z++) {
        for (const b of blockCollisionBoxes(at(x, y, z), x, y, z)) {
          if (p.x + r > b[0] && p.x - r < b[3] && p.y + r > b[1] && p.y - r < b[4] && p.z + r > b[2] && p.z - r < b[5]) return true;
        }
      }
      return false;
    };
    const cam = camera(), v = new CameraView(cam, at), eye = V(0, 1.62, 0);
    for (let i = 0; i < 25; i++) {
      const yaw = rnd() * 6.28, pitch = (rnd() - 0.5) * 3.1;
      v.mode = 1 + (i & 1);
      v.fresh = true;
      v.place(0.016, eye, yaw, pitch);
      assert.ok(!inside(cam.position, 0.125), `раунд ${round}, взгляд ${i}: камера в блоке`);
      // Путь из глаз до камеры свободен
      for (const [a, b] of [[eye, v.from], [v.from, cam.position]]) {
        for (let t = 0; t <= 1; t += 0.05) assert.ok(!inside(a.clone().lerp(b, t), 0.1), 'камера за стеной');
      }
      checked++;
      if (v.dist < 3.9) short++;
    }
  }
  assert.ok(checked === 1000 && short > 200, `проверено ${checked}, приближено ${short}`);
});

test('вода и трава камеру не держат, стекло и незагруженный чанк — держат; голова у потолка не мешает', () => {
  const from = V(0.5, 0.5, 0.5), dir = V(0, 0, 1);
  const plant = SOLID.findIndex((solid, id) => !solid && id > 0 && C.web === id);
  assert.equal(freeDistance(grid({ '0,0,2': WATER, '0,0,3': plant }), from, dir, 4), 4);
  near(freeDistance(grid({ '0,0,2': GLASS }), from, dir, 4), 1.5 - 0.17);
  near(freeDistance((x, y, z) => (z >= 3 ? -1 : AIR), from, dir, 4), 2.5 - 0.17);
  // Потолок в 0.1 над глазами: вдоль него — свободно, в него — нельзя
  const low = V(0.5, 0.9, 0.5);
  const roof = {};
  for (let z = -1; z < 6; z++) roof[`0,1,${z}`] = STONE;
  assert.equal(freeDistance(grid(roof), low, dir, 4), 4);
  assert.ok(freeDistance(grid(roof), low, V(0, 1, 0), 4) < 0.1);
  assert.equal(freeDistance(grid({ '0,0,0': STONE }), from, dir, 4), 0, 'глаза в блоке');
  // Туннель в два блока: со спины камера упирается в потолок над головой, но назад отъезжает полностью
  const tunnel = (x, y, z) => (y >= 0 && y < 2 && x === 0 ? AIR : STONE);
  for (const mode of [BACK, FRONT]) {
    const cam = camera(), v = new CameraView(cam, tunnel);
    v.mode = mode;
    v.place(0.016, V(0.5, 1.62, 0.5), 0, 0);
    near(v.dist, 4);
    assert.ok(cam.position.y > 1.6 && cam.position.y < 1.84, `высота ${cam.position.y}`);
  }
});

test('вид со спины: под прицелом тот же блок и та же грань, что достанет луч из глаз', () => {
  const at = grid({ '0,0,-3': STONE, '0,1,-3': STONE, '2,0,-2': STONE, '-2,2,-3': STONE }, true);
  const cast = (from, dir, max) => World.prototype.raycast.call({ getBlock: at }, from, dir, max);
  const cam = camera(), v = new CameraView(cam, at), eye = V(0.5, 1.62, 0.5), dir = V(0, 0, 0);
  v.next();
  let same = 0, hits = 0;
  for (let yaw = -1.2; yaw <= 1.2; yaw += 0.05) for (let pitch = -1.45; pitch <= 0.5; pitch += 0.05) {
    v.place(0.016, eye, yaw, pitch);
    const seen = cast(v.from, v.look, 6);
    if (!seen) continue;
    v.aimThrough(seen.distance, dir);
    const got = cast(eye, dir, 5);
    if (!got) { assert.ok(seen.distance > 4.4, 'видно, но далеко'); continue; }
    hits++;
    if (['x', 'y', 'z', 'nx', 'ny', 'nz'].every((k) => got[k] === seen[k])) same++;
    else assert.ok(got.distance < v.from.clone().addScaledVector(v.look, seen.distance).distanceTo(eye) + 0.02, 'мешает блок ближе');
  }
  assert.ok(hits > 900 && same / hits > 0.95, `совпало ${same} из ${hits}`);
});
