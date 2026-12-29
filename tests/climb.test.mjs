// Подъём на уступ в два блока: когда игрок хватается за край, сколько это длится и где это невозможно
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { Player } from '../game/js/player.js';
import { CLIMB, climbCurve, climbPose, isPose, handSpots } from '../game/js/climb.js';
import { STONE, AIR, WATER, CACTUS } from '../game/js/blocks.js';
import { HOME } from '../game/js/home-models.js';
import { SPEED } from '../game/js/config.js';
import { fallDamage } from '../game/js/survival.js';
import { sanitize } from '../game/js/net.js';
import { MOVE_LIMITS } from '../server/server.mjs';
import { startServer, sleep } from './helpers.mjs';

const FPS = [20, 30, 60, 144];
const input = (o = {}) => ({ forward: 1, strafe: 0, jump: true, sneak: false, sprint: false, ...o });
const still = input({ forward: 0, jump: false });
const run = (p, inp, seconds, fps = 60, each) => { for (let t = 0; t < seconds; t += 1 / fps) { p.update(1 / fps, inp); each?.(p, t); } };
// Пол — до высоты 11; block(x, y, z) — что стоит выше. Игрок смотрит вдоль +X (yaw), если не сказано иначе
function player(block, { x = 0.5, y = 11, z = 0.5, yaw = -Math.PI / 2 } = {}) {
  const p = new Player({ getBlock: (a, b, c) => (b <= 10 ? STONE : block(a, b, c) || AIR) });
  p.pos.set(x, y, z);
  p.yaw = yaw;
  p.update(1 / 60, still);
  return p;
}
const wall = (height, id = STONE) => (x, y) => (x >= 2 && y <= 10 + height ? id : AIR);

test('на стену в два блока: «вперёд» и пробел — и через полсекунды стоит наверху', () => {
  for (const fps of FPS) {
    const p = player(wall(2), { x: 1.7 });
    let at = null, up = 0;
    run(p, input(), 1, fps, (q, t) => {
      up = Math.max(up, q.vel.y);
      if (at === null && q.pos.x > 2 && q.pos.y >= 13) at = t;
      if (at !== null) q.update(0, still);
    });
    assert.ok(at > 0.35 && at < 0.75, `${fps} FPS: влез за ${at} с`);
    assert.ok(up < MOVE_LIMITS.up, `вверх ${up} — сервер сочтёт это слишком быстрым`);
    assert.equal(fallDamage(p.fell), 0);
  }
});

test('во все стороны и наискосок: стена спереди, справа по ходу, угол из двух стен', () => {
  for (const [dx, dz] of [[1, 0], [-1, 0], [0, 1], [0, -1]]) for (const turn of [-0.7, 0, 0.7]) {
    const p = player((x, y, z) => ((dx ? (x - 0.5) * dx : (z - 0.5) * dz) >= 1 && y <= 12 ? STONE : AIR), { yaw: Math.atan2(-dx, -dz) + turn });
    run(p, input(), 1.1);
    const far = dx ? (p.pos.x - 0.5) * dx : (p.pos.z - 0.5) * dz;
    assert.ok(far > 0.6 && p.pos.y >= 13, `сторона ${dx},${dz}, поворот ${turn}: дошёл ${far}, ноги ${p.pos.y}`);
  }
  const corner = player((x, y, z) => (x >= 2 || z >= 2) && y <= 12 ? STONE : AIR, { x: 1.6, z: 1.6, yaw: -Math.PI * 0.75 });
  run(corner, input(), 1);
  assert.ok(corner.pos.y >= 13);
});

test('на три блока не залезть, а со ступеньки рядом — можно', () => {
  for (const fps of FPS) {
    const p = player(wall(3), { x: 1.5 });
    run(p, input({ sprint: true }), 3, fps, () => assert.equal(p.climb, null));
    assert.ok(p.pos.y < 12.4 && p.pos.x < 2);
    const step = player((x, y) => (x >= 2 && y <= 13) || (x === 1 && y === 11) ? STONE : AIR);
    run(step, input(), 2, fps);
    assert.ok(step.pos.y >= 14 && step.pos.x > 2, `${fps} FPS: ноги ${step.pos.y}`);
  }
});

test('без пробела, без «вперёд», в приседе и спиной вперёд не лезет', () => {
  for (const o of [{ jump: false }, { forward: 0 }, { sneak: true }, { forward: -1 }]) {
    const p = player(wall(2), { x: 1.7, yaw: o.forward === -1 ? Math.PI / 2 : -Math.PI / 2 });
    run(p, input(o), 1.5, 60, () => assert.equal(p.climb, null));
    assert.ok(p.pos.x < 2);
  }
  const along = player((x, y, z) => (z >= 2 && y <= 12 ? STONE : AIR), { x: 0.5, z: 1.7, yaw: -Math.PI / 2 - 0.25 });
  run(along, input({ sprint: true }), 1, 60, () => assert.equal(along.climb, null)); // бежит прыжками вдоль стены
});

test('ступенька в один блок — обычный прыжок, забор (1.5) — подъём', () => {
  const p = player(wall(1), { x: 1.7 });
  run(p, input(), 0.6, 60, () => assert.equal(p.climb, null));
  assert.ok(p.pos.y >= 12 && p.pos.x > 2);
  const fence = HOME.findIndex((h) => h?.item === 'fence');
  assert.ok(fence > 0);
  const f = player((x, y) => (x === 2 && y === 11 ? fence : AIR), { x: 1.5 });
  let climbed = false;
  run(f, input(), 1.6, 60, () => { climbed ||= !!f.climb; });
  assert.ok(climbed && f.pos.x > 2.8, `за забором: x ${f.pos.x}`);
});

test('нет места: низкий проём наверху или потолок над головой', () => {
  const gap = player((x, y) => x >= 2 && y !== 13 ? STONE : AIR, { x: 1.7 }); // над краем свободен один блок
  run(gap, input(), 1.5, 60, () => assert.equal(gap.climb, null));
  const roof = player((x, y) => (x >= 2 && y <= 12) || (x < 2 && y === 14) ? STONE : AIR, { x: 1.7 });
  run(roof, input(), 1.5, 60, () => assert.equal(roof.climb, null));
  assert.ok(gap.pos.x < 2 && roof.pos.x < 2);
});

test('прыжок через пропасть в четыре блока: не долетел — ухватился за край; без пробела — упал', () => {
  const ravine = (x, y) => (y <= 14 && (x <= 1 || x >= 6) ? STONE : AIR);
  for (const fps of FPS) for (const hold of [true, false]) {
    const p = player(ravine, { x: -1.5, y: 15 });
    let jumped = false, caught = false;
    for (let t = 0; t < 2.5 && p.pos.x < 7; t += 1 / fps) {
      jumped ||= p.pos.x + p.vel.x / fps > 2.2; // отталкивается от самого края
      p.update(1 / fps, input({ sprint: true, jump: jumped && (hold || p.onGround) }));
      caught ||= !!p.climb;
    }
    assert.equal(caught, hold, `${fps} FPS, пробел ${hold}`);
    assert.equal(p.pos.y > 14.9, hold, `${fps} FPS, пробел ${hold}: ноги ${p.pos.y}`);
  }
});

test('с большой высоты за край не ухватиться, с небольшой — можно и без урона', () => {
  const cliff = (x, y) => (x >= 2 && y <= 24 ? STONE : AIR); // верх стены — 25
  const fall = (from) => {
    const p = player(cliff, { x: 1.7, y: from });
    let caught = false;
    run(p, input(), 3, 60, () => { caught ||= !!p.climb; });
    return { p, caught };
  };
  const low = fall(26.2), high = fall(34);
  assert.ok(low.p.pos.y >= 25 && fallDamage(low.p.fell) === 0);
  assert.ok(!high.caught || high.p.pos.y >= 25);
  const fast = player(cliff, { x: 1.7, y: 24.5 });
  fast.vel.y = -CLIMB.fall - 1;
  fast.onGround = false;
  fast.update(1 / 60, input());
  assert.equal(fast.climb, null);
});

test('за кактус не хватается; из воды — прежний выход на берег', () => {
  const p = player(wall(2, CACTUS), { x: 1.7 });
  run(p, input(), 1, 60, () => assert.equal(p.climb, null));
  const pool = player((x, y) => (x >= 2 && y <= 15 ? STONE : y <= 12 ? WATER : AIR), { x: 1.5, y: 11.5 });
  run(pool, input(), 2, 60, () => assert.equal(pool.climb, null));
});

test('подъём прерывают Shift, «назад» и чужой перенос; начатый без пробела — доводится', () => {
  const start = () => {
    const p = player(wall(2), { x: 1.7 });
    run(p, input(), 0.15);
    assert.ok(p.climb);
    return p;
  };
  for (const o of [{ sneak: true }, { forward: -1 }]) {
    const p = start();
    p.update(1 / 60, input(o));
    assert.equal(p.climb, null);
  }
  const moved = start();
  moved.pos.set(-3.5, 11, 0.5);
  moved.update(1 / 60, still);
  assert.equal(moved.climb, null);
  const free = start();
  free.update(0, still); // два кадра с одной отметкой времени — ноги не теряются
  assert.ok(Number.isFinite(free.pos.y) && free.climb);
  run(free, still, 0.8);
  assert.ok(free.pos.y >= 13 && free.pos.x >= 2 && free.pos.x < 2.6, `стоит у края: ${free.pos.x}, ${free.pos.y}`);
});

test('после подъёма на бегу скорость — беговая, и бег двойным нажатием не сбивается', () => {
  const p = player(wall(2), { x: 1.2 });
  let cancelled = 0;
  const inp = input({ sprint: true, cancelSprint: () => { cancelled++; } });
  run(p, inp, 1.2, 60, (q) => { if (q.mounted) q.after ??= Math.hypot(q.vel.x, q.vel.z); });
  assert.ok(p.pos.y >= 13 && p.after > SPEED.walk, `скорость ${p.after}`);
  assert.equal(cancelled, 0);
});

test('сервер принимает весь подъём, а другим игрокам приходит поза «лезет»', async () => {
  const s = await startServer();
  try {
    const a = await s.join('Паркурщик'), b = await s.join('Зритель'), w = s.server.world;
    const feet = Math.floor(a.welcome.pos.y + 0.01), X = Math.floor(a.welcome.pos.x), Z = Math.floor(a.welcome.pos.z);
    for (let i = -1; i <= 4; i++) for (let j = -1; j <= 1; j++) for (let k = -1; k <= 4; k++)
      w.set(X + i, feet + k, Z + j, k < 0 || (i >= 1 && k < 2) ? STONE : AIR);
    const p = new Player({ getBlock: (x, y, z) => w.get(x, y, z) });
    p.pos.set(X + 0.5, feet, Z + 0.5);
    p.yaw = -Math.PI / 2;
    p.update(1 / 60, still);
    const tell = () => a.send({ type: 'move', x: p.pos.x, y: p.pos.y, z: p.pos.z, yaw: 0, pitch: 0, sn: p.climb ? climbPose(p.climb, p.pos.y) : 0 });
    tell();
    for (let i = 0; i < 16; i++) {
      run(p, input({ jump: p.pos.y < feet + 2 }), 0.045);
      tell();
      await sleep(50);
    }
    await a.expectNone('correct', () => true, 100);
    assert.ok(s.session(a).y >= feet + 2, `на сервере ноги ${s.session(a).y - feet} над полом`);
    const poses = b.inbox.filter((m) => m.type === 'pos').flatMap((m) => sanitize(m).list.filter((e) => e[0] === a.id)).map((e) => e[6]).filter((v) => v >= 2);
    assert.ok(poses.length >= 5 && poses[0] > 2.8 && poses.at(-1) < 2.2 && poses.every((v, i) => !i || v <= poses[i - 1]), `край над ногами: ${poses.map((v) => (v - 2).toFixed(1))}`);
    await b.waitFor('pos', (m) => m.list.some((e) => e[0] === a.id && e[6] === 0 && e[2] >= feet + 2)); // влез — поза обычная
    assert.deepEqual([0, 1, 2, 3.5, 4].map(isPose), [true, true, true, true, true]);
    assert.deepEqual([4.1, 1.5, -1, '2', null, undefined, NaN].map(isPose), [false, false, false, false, false, false, false]);
    assert.equal(sanitize({ type: 'pos', list: [[1, 0, 20, 0, 0, 0, 9]] }).list[0][6], 0);
  } finally {
    await s.stop();
  }
});

test('пробел держат и после подъёма: наверху не подпрыгивает, но следующий уступ и ступеньку берёт', () => {
  const p = player(wall(2), { x: 1.7 });
  let top = 0;
  run(p, input(), 1.5, 60, () => { top = Math.max(top, p.pos.y); });
  assert.ok(top < 13.1 && p.onGround, `подскочил до ${top}`);
  p.update(1 / 60, input({ jump: false }));
  p.update(1 / 60, input());
  assert.ok(p.vel.y > 5, 'нажал пробел заново — прыжок');
  // два уступа по два блока и ступенька в один — всё на одном нажатии
  const stairs = player((x, y) => (y <= 10 + (x >= 8 ? 5 : x >= 5 ? 4 : x >= 2 ? 2 : 0) ? STONE : AIR));
  run(stairs, input(), 4);
  assert.ok(stairs.pos.x > 9 && stairs.pos.y >= 16, `дошёл до ${stairs.pos.x}, ноги ${stairs.pos.y}`);
});

test('кривая подъёма и место ладоней', () => {
  let last = 0;
  for (let t = 0; t <= 1.001; t += 0.05) {
    const v = climbCurve(t);
    assert.ok(v >= last && v <= 1);
    last = v;
  }
  assert.equal(climbCurve(1), 1);
  const spots = (solid) => handSpots(solid, { x: 1.7, y: 11, z: 0.5 }, { dx: 1, dz: 0, face: 2, top: 13 });
  const [left, right] = spots(() => true);
  assert.ok(Math.abs(left.z - 0.24) < 1e-9 && Math.abs(right.z - 0.76) < 1e-9 && left.y === 13); // смотрим вдоль +X: правая рука — к +Z
  const narrow = spots((x, y, z, box) => z === 0 && box[5] <= 0.65); // справа блок уже кончился
  assert.ok(narrow[1].z < right.z);
});
