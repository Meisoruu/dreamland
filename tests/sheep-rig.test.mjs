// Модель овцы данными (game/js/sheep-rig.js): иерархия и пивоты, развёртка текстуры, хитбокс, поза и анимация.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import {
  PARTS, PART, ATLAS, FACE, boxFaces, createPose, resetPose, solvePose, poseBounds, woolTint, HITBOX, PX,
  toSheepLocal, dirToSheepLocal,
} from '../game/js/sheep-rig.js';
import { SHEEP } from '../game/js/sheep-logic.js';

const near = (a, b, eps = 1e-6) => Math.abs(a - b) < eps;

test('иерархия: имена уникальны, родитель раньше ребёнка; все нужные части на месте; общая геометрия одинаковая', () => {
  const names = PARTS.map((p) => p.name);
  assert.equal(new Set(names).size, names.length);
  PARTS.forEach((p, i) => {
    if (p.parent) assert.ok(names.indexOf(p.parent) >= 0 && names.indexOf(p.parent) < i, `${p.name}: родитель ${p.parent}`);
  });
  for (const n of ['body', 'wool', 'head', 'tuft', 'tuftTop', 'earL', 'earR', 'face', 'tail', 'legFL', 'legFR', 'legBL', 'legBR']) assert.ok(PART[n], n);
  assert.equal(PART.wool.parent, 'body');
  assert.equal(PART.head.parent, 'body');
  for (const n of ['tuft', 'earL', 'earR', 'face']) assert.equal(PART[n].parent === 'head' || PART[n].parent === 'tuft', true, n);
  const byMesh = new Map();
  for (const p of PARTS.filter((x) => x.mesh)) {
    const key = JSON.stringify(p.box);
    if (byMesh.has(p.mesh)) assert.equal(byMesh.get(p.mesh), key, `${p.name}: геометрия ${p.mesh}`);
    byMesh.set(p.mesh, key);
  }
});

test('развёртка: все грани внутри текстуры, у разных частей не пересекаются', () => {
  const rects = [];
  const seen = new Set();
  for (const p of PARTS) {
    if (!p.box || seen.has(p.box.uv.join())) continue;
    seen.add(p.box.uv.join());
    for (const [face, [x, y, w, h]] of Object.entries(boxFaces(p.box))) {
      assert.ok(x >= 0 && y >= 0 && x + w <= ATLAS.w && y + h <= ATLAS.h, `${p.name}.${face} вне текстуры`);
      rects.push([p.name, face, x, y, w, h]);
    }
  }
  for (let i = 0; i < rects.length; i++) for (let j = i + 1; j < rects.length; j++) {
    const [, , ax, ay, aw, ah] = rects[i], [, , bx, by, bw, bh] = rects[j];
    const overlap = ax < bx + bw && bx < ax + aw && ay < by + bh && by < ay + ah;
    assert.ok(!overlap, `${rects[i].slice(0, 2).join('.')} и ${rects[j].slice(0, 2).join('.')} пересекаются`);
  }
});

test('пропорции по концепту: «чибби»-голова почти шириной с туловище, впереди и выше; ноги короткие; шерсть крупнее тела', () => {
  const W = solvePose(createPose());
  const body = PART.body.box.size, wool = PART.wool.box.size, head = PART.head.box.size, leg = PART.legFL.box.size;
  assert.ok(head[0] >= 0.8 * wool[0] && head[0] <= wool[0], `голова ${head[0]} при шерсти ${wool[0]}`);
  for (let k = 0; k < 3; k++) assert.equal(wool[k], body[k] + 2, 'второй слой шерсти на 1 пиксель крупнее с каждой стороны');
  assert.ok(leg[1] <= 0.35 * (body[1] + leg[1] + head[1]), 'ноги короткие');
  // Голова — спереди (−Z) и её верх выше туловища
  const headFront = W.head.t[2] + PART.head.box.from[2], woolFront = W.wool.t[2] + PART.wool.box.from[2];
  assert.ok(headFront < woolFront, 'голова выдаётся вперёд');
  assert.ok(W.head.t[1] + PART.head.box.from[1] + head[1] > W.wool.t[1] + PART.wool.box.from[1] + wool[1], 'макушка выше спины');
  // Ноги стоят на земле, копыта внизу
  for (const n of ['legFL', 'legFR', 'legBL', 'legBR']) assert.ok(near(W[n].t[1] + PART[n].box.from[1], 0), n);
  // Лицо — на передней грани головы, во всю грань
  assert.ok(near(W.face.t[2], headFront));
  assert.deepEqual(PART.face.plane.size, [head[0], head[1]]);
});

test('хитбокс — по модели: охватывает все части (кроме тонких ушей), стоит на земле; размеры в логике те же', () => {
  const { lo, hi } = poseBounds(createPose(), ['earL', 'earR']);
  assert.ok(HITBOX.x0 <= lo[0] * PX && HITBOX.x1 >= hi[0] * PX);
  assert.ok(HITBOX.z0 <= lo[2] * PX && HITBOX.z1 >= hi[2] * PX);
  assert.ok(HITBOX.y1 >= hi[1] * PX && HITBOX.y0 === 0 && near(lo[1], 0));
  assert.ok(HITBOX.z0 < -0.6 && HITBOX.z1 > 0.5, 'нос впереди, хвост сзади');
  assert.ok(HITBOX.y1 > 1.2 && HITBOX.y1 < 1.5, `высота ${HITBOX.y1}`);
  assert.equal(SHEEP.W, HITBOX.x1 - HITBOX.x0);
  assert.equal(SHEEP.H, HITBOX.y1);
  // Перевод в систему овцы: точка перед носом (овца смотрит на −Z при yaw 0) — отрицательная z; поворот сохраняет длину
  const yaw = 0.9;
  const [lx, , lz] = toSheepLocal(-Math.sin(yaw) * 2, 0, -Math.cos(yaw) * 2, 0, 0, 0, yaw);
  assert.ok(near(lx, 0) && near(lz, -2));
  const d = dirToSheepLocal(0.6, 0, 0.8, 2.1);
  assert.ok(near(Math.hypot(...d), 1));
});

test('поза управляет частями: голова тянет за собой лицо, уши и пучки, но не ноги; масштаб туловища не плющит голову', () => {
  const pose = createPose();
  const rest = solvePose(pose);
  pose.parts.head.rot[0] = -0.8; // наклон к траве
  const bent = solvePose(pose);
  for (const n of ['face', 'earL', 'earR', 'tuft', 'tuftTop']) assert.ok(Math.hypot(...bent[n].t.map((v, k) => v - rest[n].t[k])) > 0.5, `${n} двинулась с головой`);
  for (const n of ['legFL', 'tail', 'wool']) assert.deepEqual(bent[n].t, rest[n].t, `${n} на месте`);
  resetPose(pose);
  pose.parts.body.scl[1] = 1.2;
  const tall = solvePose(pose);
  assert.ok(tall.head.t[1] > rest.head.t[1] + 1, 'шея поднялась вместе с растянутым туловищем');
  assert.deepEqual(tall.head.scl, [1, 1, 1], 'сама голова не растянута');
  pose.parts.earL.pos[1] = 1;
  assert.ok(near(solvePose(pose).earL.t[1] - tall.earL.t[1], 1), 'позиция части — сдвиг от её пивота');
});

test('оттенок шерсти: у разных овец чуть разный, у одной и той же — всегда одинаковый', () => {
  const all = Array.from({ length: 200 }, (_, i) => woolTint(i + 1));
  for (const t of all) for (const c of t) assert.ok(c > 0.93 && c < 1.04, `множитель ${c}`);
  assert.deepEqual(woolTint(42), woolTint(42));
  assert.ok(new Set(all.map((t) => t.map((c) => c.toFixed(3)).join())).size > 150, 'оттенки различаются');
});
