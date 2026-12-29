// Кирка в руке: анимация доставания при выборе ячейки.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import * as THREE from 'three';
import { ToolView } from '../game/js/tool-view.js';
import { TOSS_SECONDS, tossPose } from '../game/js/axe-toss.js';
import { carveWood, likeStone, woodTwin } from '../game/js/wood-tools.js';
import { ITEMS } from '../game/js/items.js';

function view() {
  const v = Object.create(ToolView.prototype);
  return Object.assign(v, {
    models: new Map([['stone_pickaxe', {}], ['stone_axe', {}], ['stone_shovel', {}], ['stone_hoe', {}]]),
    grip: new THREE.Group(), drawProgress: 1, strike: 1, mineWind: 0, mineHit: 0, both: 0, digHold: 0,
    hoe: { t: 1, pose: [0, 0, 0], from: [0, 0, 0], again: false },
  });
}

function framesToDraw(v, mining = false) {
  let n = 0;
  while (v.drawProgress < 1 && n < 200) {
    if (mining) v.minePose(0.5, true);
    v.update(1 / 60, 'stone_pickaxe', 0);
    n++;
  }
  return n;
}

test('кирка достаётся за полсекунды, а при добыче — вдвое быстрее', () => {
  const v = view();
  v.update(1 / 60, 'stone_pickaxe', 0);
  assert.equal(v.drawProgress, 0);
  assert.ok(Math.abs(framesToDraw(v) - 30) <= 1);
  v.update(1 / 60, 'stone_pickaxe', 0);
  assert.equal(v.drawProgress, 1, 'без смены предмета анимация не повторяется');
  v.update(1 / 60, 'planks', 1);
  assert.equal(v.drawProgress, 1, 'у блоков её нет');
  v.update(1 / 60, 'stone_pickaxe', 0);
  assert.equal(v.drawProgress, 0, 'вернулись к кирке — достаём снова');
  assert.ok(Math.abs(framesToDraw(v, true) - 15) <= 1);
});

test('движение начинается за краем экрана и без рывка приходит в обычную позу', () => {
  const v = view();
  const at = (t) => {
    v.grip.position.set(0, 0, 0);
    const mesh = new THREE.Object3D();
    v.drawPick(mesh, t);
    return { y: v.grip.position.y, angle: mesh.quaternion.angleTo(new THREE.Quaternion()), roll: Math.abs(v.grip.rotation.z) };
  };
  assert.ok(at(0).y < -0.9);
  const end = at(0.999);
  assert.ok(Math.abs(end.y) < 1e-3 && end.angle < 1e-3 && end.roll < 1e-3);
});

test('топор: достаётся, бьёт по нажатию, удар не обрывает доставание', () => {
  const v = view();
  v.update(1 / 60, 'stone_axe', 0);
  assert.equal(v.drawProgress, 0);
  for (let i = 0; i < 6; i++) v.update(1 / 60, 'stone_axe', 0);
  const before = v.drawProgress;
  v.attack('stone_axe', 0);
  assert.equal(v.strike, 0);
  assert.equal(v.drawProgress, before, 'без рывка в готовую позу');
  v.minePose(0.5, true);
  assert.equal(v.mineWind, 0, 'во время удара рубка не накладывается');
  let n = 0;
  while (v.strike < 1 && n < 200) { v.update(1 / 60, 'stone_axe', 0); n++; }
  assert.ok(Math.abs(n - 27) <= 1, `удар: ${n} кадров`);
  assert.equal(v.drawProgress, 1);
  v.minePose(0.5, true);
  assert.ok(v.mineWind > 0.9, 'замах при добыче');
  v.minePose(1, true);
  assert.ok(v.mineHit > 0.9 && v.mineWind < 0.01, 'в конце шага — удар');
  v.minePose(0, false);
  assert.ok(v.mineHit > 0.9, 'следующий взмах начинается из прошлого удара, без рывка');
});

test('выбрали топор и ударили в одном кадре: доставание не пропадает; киркой отдельного удара нет', () => {
  const v = view();
  v.attack('stone_axe', 3);
  assert.equal(v.drawProgress, 0);
  v.update(1 / 60, 'stone_axe', 3);
  assert.ok(v.drawProgress > 0 && v.strike > 0);
  const p = view();
  p.attack('stone_pickaxe', 0);
  assert.equal(p.strike, 1);
});

test('лопата: достаётся за 0,45 с, копает в такт, отдельного удара нет', () => {
  const v = view();
  v.update(1 / 60, 'stone_shovel', 0);
  assert.equal(v.drawProgress, 0);
  let n = 0;
  while (v.drawProgress < 1 && n < 200) { v.update(1 / 60, 'stone_shovel', 0); n++; }
  assert.ok(Math.abs(n - 27) <= 1, `${n} кадров`);
  v.minePose(0.5, true);
  assert.ok(v.mineWind > 0.9);
  v.minePose(1, true);
  assert.ok(v.mineHit > 0.9 && v.mineWind < 0.01);
  for (let i = 0; i < 9; i++) v.update(1 / 60, 'stone_shovel', 0);
  assert.equal(v.both, 1, 'копает двумя руками и между блоками вторую не убирает');
  for (let i = 0; i < 40; i++) v.update(1 / 60, 'stone_shovel', 0);
  assert.equal(v.both, 0, 'закончил — снова одной');
  v.attack('stone_shovel', 0);
  assert.equal(v.strike, 1);
});

test('мотыга: достаётся, по ПКМ бьёт и возвращается', () => {
  const v = view();
  v.update(1 / 60, 'stone_hoe', 0);
  assert.equal(v.drawProgress, 0);
  for (let i = 0; i < 31; i++) v.update(1 / 60, 'stone_hoe', 0);
  assert.equal(v.drawProgress, 1);
  v.till('stone_hoe', 0);
  let hit = 0, n = 0;
  while (v.hoe.t < 1 && n < 200) { v.update(1 / 60, 'stone_hoe', 0); hit = Math.max(hit, v.hoe.pose[1]); n++; }
  assert.ok(Math.abs(n - 33) <= 1, `${n} кадров`);
  assert.ok(hit > 0.99);
  assert.deepEqual(v.hoe.pose, [0, 0, 0]);
  v.till('stone_axe', 0);
  assert.equal(v.hoe.t, 1, 'топором землю не вспахать');
});

test('мотыга: частые ПКМ с любым интервалом — удары идут подряд, без скачков', () => {
  for (const every of [2, 4, 7, 11, 16, 21, 24, 28]) {
    const v = view();
    for (let i = 0; i < 40; i++) v.update(1 / 60, 'stone_hoe', 0);
    let prev = [0, 0, 0], hits = 0, down = false;
    for (let i = 0; i < 180; i++) {
      if (i % every === 0) v.till('stone_hoe', 0);
      v.update(1 / 60, 'stone_hoe', 0);
      const pose = v.hoe.pose;
      pose.forEach((p, k) => assert.ok(Math.abs(p - prev[k]) < 0.3, `нажатие раз в ${every} кадров, кадр ${i}`));
      if (pose[1] > 0.9 && !down) { hits++; down = true; }
      if (pose[1] < 0.5) down = false;
      prev = pose;
    }
    assert.ok(hits >= 5, `нажатие раз в ${every} кадров: ударов ${hits}`);
  }
});

test('подкидывание топора: шанс 20%, ровно секунда, добыча и удар прерывают его', (t) => {
  let roll = 0.19;
  t.mock.method(Math, 'random', () => roll);
  const v = view();
  v.update(1 / 60, 'stone_axe', 0);
  assert.equal(v.toss, 0);
  let n = 0;
  while (v.toss !== null && n < 1000) { v.update(1 / 60, 'stone_axe', 0); n++; }
  assert.ok(Math.abs(n - 60) <= 1, `${n} кадров`);
  roll = 0.2;
  v.update(1 / 60, null, 1);
  v.update(1 / 60, 'stone_axe', 0);
  assert.equal(v.toss, null, 'в остальных 80% — обычное доставание');

  roll = 0;
  for (const stop of [() => v.attack('stone_axe', 0), () => v.minePose(0.5, true)]) {
    v.update(1 / 60, null, 1);
    v.update(1 / 60, 'stone_axe', 0);
    for (let i = 0; i < 30; i++) v.update(1 / 60, 'stone_axe', 0);
    assert.ok(v.toss > 0.45);
    stop();
    for (let i = 0; i < 9; i++) v.update(1 / 60, 'stone_axe', 0);
    assert.equal(v.toss, null);
  }
  v.update(1 / 60, 'stone_pickaxe', 1);
  assert.equal(v.toss, null, 'только у топора');
});

test('траектория: топор отлетает от ладони и возвращается в неё без скачков', () => {
  let prev = tossPose(0), top = 0;
  for (let t = 0; t <= TOSS_SECONDS; t += 0.001) {
    const p = tossPose(t);
    assert.ok(Math.abs(p.palm - prev.palm) < 0.01, `ладонь, ${t.toFixed(3)} с`);
    assert.ok(Math.abs(p.lift - prev.lift) < 0.012, `полёт, ${t.toFixed(3)} с`);
    assert.ok(p.lift >= -1e-9, `топор не ниже ладони, ${t.toFixed(3)} с`);
    if (!p.air) assert.equal(p.lift, 0);
    top = Math.max(top, p.lift);
    prev = p;
  }
  assert.ok(top > 0.25, 'топор заметно взлетает');
  assert.ok(Math.abs(prev.palm) < 1e-3 && Math.abs(prev.angle) < 1e-3);
});

test('деревянные инструменты двигаются точно как каменные', (t) => {
  t.mock.method(Math, 'random', () => 0.1); // топор — с подкидыванием
  const trace = (id) => {
    const v = view();
    v.models = new Map([[id, {}]]);
    const log = [];
    const step = (n, mine) => {
      for (let i = 0; i < n; i++) {
        if (mine) v.minePose((i % 15) / 15, i < 15);
        v.update(1 / 60, id, 0);
        log.push([v.drawProgress, v.toss, v.strike, v.mineWind, v.mineHit, v.both, ...v.hoe.pose]);
      }
    };
    step(70);
    v.till(id, 0);
    step(40);
    v.attack(id, 0);
    step(40);
    step(45, true);
    return log;
  };
  for (const kind of ['axe', 'pickaxe', 'shovel', 'hoe']) {
    const wood = `wood_${kind}`, stone = `stone_${kind}`;
    assert.ok(ITEMS[wood] && ITEMS[stone]);
    assert.equal(likeStone(wood), stone);
    assert.equal(woodTwin(stone), wood);
    const log = trace(wood);
    assert.deepEqual(log, trace(stone), kind);
    assert.equal(log[0][0], 0, `${wood}: достаётся с анимацией`);
  }
  assert.equal(likeStone('wood_stairs'), 'wood_stairs');
  assert.equal(woodTwin('stone_sword'), null);
});

test('деревянная головка: каменное перекрашено в дерево, рукоять, кожа и верёвка — прежние', () => {
  for (const kind of ['stone_axe', 'stone_shovel']) {
    const data = new Uint8ClampedArray(128 * 128 * 4).fill(100);
    carveWood(data, 128, kind);
    for (let v = 0; v < 128; v++) for (let u = 0; u < 128; u++) {
      const i = (v * 128 + u) * 4, [r, g, b, a] = data.subarray(i, i + 4);
      if (u < 70 && v >= 39) assert.ok(r > g && g > b && a === 100, `${kind} ${u},${v}: ${r},${g},${b}`);
      else assert.ok(r === 100 && g === 100 && b === 100, `${kind} ${u},${v} не трогаем`);
    }
  }
});
