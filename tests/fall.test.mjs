// Урон от падения и край блока после Shift
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { Player } from '../game/js/player.js';
import { fallDamage } from '../game/js/survival.js';
import { STONE, AIR, WATER } from '../game/js/blocks.js';

const input = (o = {}) => ({ forward: 0, strafe: 0, jump: false, sneak: false, sprint: false, ...o });
const run = (p, inp, seconds, fps = 60) => { for (let t = 0; t < seconds; t += 1 / fps) p.update(1 / fps, inp); };
const floor = { getBlock: (x, y) => (y <= 10 ? STONE : AIR) };
function drop(world, height, fps = 60, before) {
  const p = new Player(world);
  p.pos.set(0.5, 11 + height, 0.5);
  before?.(p);
  run(p, input(), 4, fps);
  return p.fell;
}

test('урон: до 4 блоков нет, с 4 — полсердца и дальше по одному за блок', () => {
  assert.deepEqual([0, 1.3, 3, 3.9, 4, 4.9, 5, 10, 23].map((h) => fallDamage(h)), [0, 0, 0, 0, 1, 1, 2, 7, 20]);
});

test('высота падения меряется точно при любом FPS', () => {
  for (const fps of [20, 60, 144]) for (const h of [3, 4, 9, 30]) {
    assert.ok(Math.abs(drop(floor, h, fps) - h) < 0.01, `${h} блоков при ${fps} FPS: ${drop(floor, h, fps)}`);
    assert.equal(fallDamage(drop(floor, h, fps)), Math.max(0, h - 3));
  }
});

test('прыжок на месте не ранит', () => {
  const p = new Player(floor);
  p.pos.set(0.5, 11, 0.5);
  run(p, input(), 0.2);
  run(p, input({ jump: true }), 3);
  assert.ok(p.fell > 1 && p.fell < 1.5, `${p.fell}`);
  assert.equal(fallDamage(p.fell), 0);
});

test('вода глубиной в один блок спасает, полёт и перенос сервером — не падение', () => {
  const pool = { getBlock: (x, y) => (y <= 10 ? STONE : y === 11 ? WATER : AIR) };
  for (const fps of [20, 60, 144]) assert.equal(fallDamage(drop(pool, 30, fps)), 0, `${fps} FPS`);
  assert.equal(fallDamage(drop(floor, 20, 60, (p) => { p.flyAllowed = p.fly = true; run(p, input({ sneak: true }), 4); })), 0);
  const p = new Player(floor);
  p.pos.set(0.5, 60, 0.5);
  run(p, input(), 0.5);
  p.pos.set(0.5, 11, 0.5); // возрождение внизу
  p.vel.set(0, 0, 0);
  run(p, input(), 1);
  assert.equal(fallDamage(p.fell), 0);
});

// Камень до высоты 10 при x <= 0, дальше обрыв. Вправо — +x
const ledge = { getBlock: (x, y) => (y < 0 || (y <= 10 && x <= 0) ? STONE : AIR) };
function atEdge(seconds = 2, inp = { strafe: 1, sneak: true }) {
  const p = new Player(ledge);
  p.pos.set(0.5, 11, 0.5);
  run(p, input(), 0.2);
  run(p, input(inp), seconds);
  return p;
}
const stands = (p) => Math.abs(p.pos.y - 11) < 0.01;

test('край: отпустил Shift — стоишь, даже если клавиша движения ещё нажата', () => {
  for (const seconds of [0.45, 0.5, 0.55, 0.6, 2]) {
    let p = atEdge(seconds);
    run(p, input(), 2); // отпустил всё сразу
    assert.ok(stands(p), `Shift ${seconds} с, отпустил всё: y ${p.pos.y}`);
    p = atEdge(seconds);
    run(p, input({ sneak: true }), 0.05); // сначала движение, потом Shift
    run(p, input(), 2);
    assert.ok(stands(p));
  }
  const p = atEdge();
  run(p, input({ strafe: 1 }), 1); // Shift отпустил раньше, чем D
  assert.ok(stands(p), `y ${p.pos.y}`);
  assert.equal(p.crouch, false);
  run(p, input(), 0.1);
  assert.ok(stands(p));
  run(p, input({ strafe: 1 }), 0.5); // нажал D заново — сам пошёл вниз
  assert.ok(p.pos.y < 10.5, `после нового шага y ${p.pos.y}`);
});

test('край: отпустил Shift — назад идёшь сразу, прыжок и толчок край не держит', () => {
  let p = atEdge();
  const x = p.pos.x;
  run(p, input({ strafe: -1 }), 0.3);
  assert.ok(p.pos.x < x - 0.4 && stands(p));
  p = atEdge();
  run(p, input({ strafe: 1, jump: true }), 0.8);
  assert.ok(p.pos.y < 11, 'прыгнул с края');
  p = atEdge();
  run(p, input(), 0.3);
  p.vel.x += 4; // удар
  p.vel.y = 3.5;
  run(p, input(), 1);
  assert.ok(p.pos.y < 10.5, 'столкнули');
});
