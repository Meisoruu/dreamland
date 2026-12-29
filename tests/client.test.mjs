// Этап 7: клиентская логика без браузера — падающие блоки, полёт и подкрадывание игрока.

import { test } from 'node:test';
import assert from 'node:assert/strict';
import * as THREE from 'three';
import { FallingBlocks } from '../game/js/falling.js';
import { AIR, SAND, STONE } from '../game/js/blocks.js';
import { Player } from '../game/js/player.js';
import { SPEED } from '../game/js/config.js';

// Мир-заглушка: блоки в Map, всё остальное воздух
function stubWorld(blocks = {}) {
  const map = new Map(Object.entries(blocks));
  return {
    map,
    getBlock: (x, y, z) => map.get(`${x},${y},${z}`) ?? AIR,
    setBlock: (x, y, z, id) => { map.set(`${x},${y},${z}`, id); return true; },
  };
}

function runFalling(f, seconds = 3) {
  for (let t = 0; t < seconds; t += 1 / 60) f.update(1 / 60);
}

test('падающий блок: долетел — стал обычным блоком', () => {
  const world = stubWorld({ '0,10,0': SAND });
  const f = new FallingBlocks({ world, scene: new THREE.Scene(), texture: null });
  f.add({ x: 0, y: 10, z: 0, to: 2, id: SAND, origin: AIR });
  assert.equal(world.getBlock(0, 10, 0), AIR);
  runFalling(f);
  assert.equal(world.getBlock(0, 2, 0), SAND);
  assert.equal(f.list.length, 0);
});

test('падающий блок: сервер за время полёта изменил клетку приземления — последнее слово за сервером', () => {
  const world = stubWorld({ '0,10,0': SAND });
  const f = new FallingBlocks({ world, scene: new THREE.Scene(), texture: null });
  f.add({ x: 0, y: 10, z: 0, to: 2, id: SAND, origin: AIR });
  // Пока куб летит, кто-то поставил в клетку приземления камень (так пришло от сервера)
  f.serverSet(0, 2, 0);
  world.setBlock(0, 2, 0, STONE);
  runFalling(f);
  assert.equal(world.getBlock(0, 2, 0), STONE);
});

test('падающий блок: две анимации в одну клетку — ставит последняя, без конфликта', () => {
  const world = stubWorld({ '0,10,0': SAND });
  const f = new FallingBlocks({ world, scene: new THREE.Scene(), texture: null });
  f.add({ x: 0, y: 10, z: 0, to: 2, id: SAND, origin: AIR });
  // Сервер: клетку приземления освободили (block air), и в неё упал другой блок
  f.serverSet(0, 2, 0);
  world.setBlock(0, 2, 0, AIR);
  world.setBlock(0, 20, 0, STONE);
  f.add({ x: 0, y: 20, z: 0, to: 2, id: STONE, origin: AIR });
  runFalling(f);
  assert.equal(world.getBlock(0, 2, 0), STONE);
});

test('падающий блок: из клетки приземления, пока он летел, упал другой — клетка остаётся пустой', () => {
  const world = stubWorld({ '0,10,0': SAND });
  const f = new FallingBlocks({ world, scene: new THREE.Scene(), texture: null });
  f.add({ x: 0, y: 10, z: 0, to: 5, id: SAND, origin: AIR });
  // Сервер считает, что песок уже лежит в (0,5,0), и тот упал ниже — в (0,1,0)
  f.add({ x: 0, y: 5, z: 0, to: 1, id: SAND, origin: AIR });
  runFalling(f);
  assert.equal(world.getBlock(0, 5, 0), AIR);
  assert.equal(world.getBlock(0, 1, 0), SAND);
});

// --- Игрок: полёт ---

// Ровный пол из камня на высоте floorY (всё ниже — камень)
function flatWorld(floorY = 10, extra = {}) {
  return {
    getBlock: (x, y, z) => extra[`${x},${y},${z}`] ?? (y <= floorY ? STONE : AIR),
  };
}

const input = (o = {}) => ({ forward: 0, strafe: 0, jump: false, sneak: false, sprint: false, ...o });
function simulate(p, inp, seconds) {
  for (let t = 0; t < seconds; t += 1 / 60) p.update(1 / 60, inp);
}

test('полёт: без разрешения хоста не включается', () => {
  const p = new Player(flatWorld());
  p.pos.set(0.5, 11, 0.5);
  assert.equal(p.toggleFly(), false);
  assert.equal(p.fly, false);
});

test('полёт: взлёт, скорость полёта, посадка вниз до земли', () => {
  const p = new Player(flatWorld());
  p.pos.set(0.5, 11, 0.5);
  p.flyAllowed = true;
  assert.equal(p.toggleFly(), true);
  simulate(p, input({ jump: true }), 1);
  assert.ok(p.pos.y > 15, `высота ${p.pos.y}`);
  simulate(p, input({ forward: 1 }), 1);
  assert.ok(Math.abs(p.vel.z) > SPEED.fly * 0.9, `скорость ${p.vel.z}`);
  simulate(p, input({ sneak: true }), 3);
  assert.equal(p.fly, false); // долетел до земли с «вниз» — посадка
  assert.ok(Math.abs(p.pos.y - 11) < 0.01);
});

test('полёт: хост запретил — игрок падает', () => {
  const p = new Player(flatWorld());
  p.pos.set(0.5, 20, 0.5);
  p.flyAllowed = true;
  p.toggleFly();
  p.flyAllowed = false;
  simulate(p, input(), 2);
  assert.equal(p.fly, false);
  assert.ok(Math.abs(p.pos.y - 11) < 0.01);
});

// --- Игрок: подкрадывание ---

// Площадка: камень до высоты 10 только при x <= 0 — край по x = 1
const ledge = { getBlock: (x, y) => (y <= 10 && x <= 0 ? STONE : y < 0 ? STONE : AIR) };

test('подкрадывание: медленный шаг ≈1.3 блока/с', () => {
  const p = new Player(flatWorld());
  p.pos.set(0.5, 11, 0.5);
  simulate(p, input(), 0.2); // встал на землю
  simulate(p, input({ forward: 1, sneak: true }), 2);
  assert.ok(Math.abs(Math.abs(p.vel.z) - SPEED.sneak) < 0.05, `скорость ${p.vel.z}`);
});

test('подкрадывание: с края блока не упасть, а без Shift — падаешь', () => {
  const a = new Player(ledge);
  a.pos.set(0.5, 11, 0.5);
  simulate(a, input(), 0.2);
  simulate(a, input({ strafe: 1, sneak: true }), 3); // вправо, к краю (+x)
  assert.ok(Math.abs(a.pos.y - 11) < 0.01, `высота ${a.pos.y}`);
  assert.ok(a.pos.x < 1.3 && a.pos.x > 1, `x ${a.pos.x}`); // остановился, свесившись над краем

  const b = new Player(ledge);
  b.pos.set(0.5, 11, 0.5);
  simulate(b, input(), 0.2);
  simulate(b, input({ strafe: 1 }), 2);
  assert.ok(b.pos.y < 10, `высота ${b.pos.y}`);
});
