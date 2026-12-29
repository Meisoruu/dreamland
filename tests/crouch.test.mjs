// Присед: хитбокс 1.5 и глаза 1.27, «не встать под потолком», скольжение вдоль края, полёт и вода,
// флаг приседа по сети (протокол 14) и проверки сервера.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { Player } from '../game/js/player.js';
import { STONE, AIR, WATER, CAMPFIRE } from '../game/js/blocks.js';
import { PROTOCOL, PLAYER_HEIGHT, CROUCH_HEIGHT, PLAYER_EYE, CROUCH_EYE, bodyHeight, eyeHeight, boxFree, SPEED } from '../game/js/config.js';
import { sanitize } from '../game/js/net.js';
import { startServer, sleep } from './helpers.mjs';

const input = (o = {}) => ({ forward: 0, strafe: 0, jump: false, sneak: false, sprint: false, ...o });
function simulate(p, inp, seconds, each) {
  for (let t = 0; t < seconds; t += 1 / 60) {
    p.update(1 / 60, inp);
    each?.(p);
  }
}
// Мир: пол до floorY, плюс отдельные блоки extra["x,y,z"]
const world = (floorY = 10, extra = {}) => ({ getBlock: (x, y, z) => extra[`${x},${y},${z}`] ?? (y <= floorY ? STONE : AIR) });
const standing = (w, x = 0.5, z = 0.5) => {
  const p = new Player(w);
  p.pos.set(x, 11, z);
  simulate(p, input(), 0.2);
  return p;
};

test('размеры: стоя 0.6 × 1.8, глаза 1.62; в приседе 1.5 и 1.27; протокол не ниже 14 (присед в сети)', () => {
  assert.ok(PROTOCOL >= 14); // 15 — выживание: жажда, костёр, родники
  assert.deepEqual([bodyHeight(false), bodyHeight(true), eyeHeight(false), eyeHeight(true)], [PLAYER_HEIGHT, CROUCH_HEIGHT, PLAYER_EYE, CROUCH_EYE]);
  assert.deepEqual([PLAYER_HEIGHT, CROUCH_HEIGHT, PLAYER_EYE, CROUCH_EYE], [1.8, 1.5, 1.62, 1.27]);
  const solid = (x, y) => y === 12; // потолок — блок 12 (низ на высоте 12)
  assert.equal(boxFree(solid, 0.5, 10.4, 0.5, 1.5), true);  // голова на 11.9
  assert.equal(boxFree(solid, 0.5, 10.4, 0.5, 1.8), false); // голова на 12.2 — в потолке
});

test('Shift — присел (рост 1.5), отпустил — встал; скорость приседа 1.3', () => {
  const p = standing(world());
  simulate(p, input({ sneak: true, forward: 1 }), 1);
  assert.equal(p.crouch, true);
  assert.equal(p.height, 1.5);
  assert.ok(Math.abs(Math.abs(p.vel.z) - SPEED.sneak) < 0.05, `скорость ${p.vel.z}`);
  simulate(p, input(), 0.1);
  assert.equal(p.crouch, false);
  assert.equal(p.height, 1.8);
});

test('в приседе коллизии считаются по росту 1.5: под потолком на высоте 2 прыжок выше, чем стоя', () => {
  const roof = {};
  for (let x = -3; x <= 3; x++) for (let z = -3; z <= 3; z++) roof[`${x},13,${z}`] = STONE; // проход высотой 2 (11…13)
  const peak = (sneak) => {
    const p = standing(world(10, roof));
    simulate(p, input({ sneak }), 0.1);
    let top = 0;
    simulate(p, input({ sneak, jump: true }), 0.4, (q) => { top = Math.max(top, q.pos.y); });
    return top;
  };
  const stand = peak(false), crouch = peak(true);
  assert.ok(Math.abs(stand - (13 - 1.8)) < 0.01, `стоя: ноги до ${stand}`);
  assert.ok(Math.abs(crouch - (13 - 1.5)) < 0.01, `в приседе: ноги до ${crouch}`);
});

test('нет места встать — остаётся в приседе без Shift и встаёт сам, когда место есть', () => {
  const roof = {};
  for (let x = -3; x <= 3; x++) for (let z = -3; z <= 3; z++) roof[`${x},13,${z}`] = STONE;
  const p = standing(world(10, roof));
  simulate(p, input({ sneak: true }), 0.1);
  simulate(p, input({ sneak: true, jump: true }), 0.12); // в прыжке под самым потолком
  assert.ok(p.pos.y + 1.8 > 13, `ноги ${p.pos.y}`);
  p.update(1 / 60, input()); // Shift отпущен, но голова упёрлась бы в потолок
  assert.equal(p.crouch, true);
  simulate(p, input(), 1); // приземлился — место есть
  assert.equal(p.crouch, false);
  assert.ok(Math.abs(p.pos.y - 11) < 0.01);
});

test('в полёте и в воде Shift не приседает', () => {
  const f = standing(world());
  f.flyAllowed = true;
  f.toggleFly();
  simulate(f, input({ jump: true }), 0.5);
  simulate(f, input({ sneak: true }), 0.1);
  assert.equal(f.fly, true);
  assert.equal(f.crouch, false);

  const pool = {};
  for (let x = -3; x <= 3; x++) for (let z = -3; z <= 3; z++) for (let y = 11; y <= 13; y++) pool[`${x},${y},${z}`] = WATER;
  const w = new Player(world(10, pool));
  w.pos.set(0.5, 11.5, 0.5);
  simulate(w, input({ sneak: true }), 0.5);
  assert.equal(w.inWater, true);
  assert.equal(w.crouch, false);
});

test('касание низкой модели у стены не выталкивает игрока вверх', () => {
  const fireWorld = {
    getBlock: (x, y, z) => (x === 0 && y === 11 && z === 0 ? CAMPFIRE : y <= 10 ? STONE : AIR),
  };
  const p = new Player(fireWorld);
  p.pos.set(0.5, 11.44, 0.5); // хитбокс уже выше костра, хотя он занимает ту же клетку
  const y = p.pos.y;
  assert.equal(p.unstuck(), false);
  assert.equal(p.pos.y, y);
});

// Площадка: камень до высоты 10 при x <= 0, дальше ниже — обрыв
const ledge = { getBlock: (x, y) => (y <= 10 && x <= 0 ? STONE : y < 0 ? STONE : AIR) };

test('край: в приседе вдоль края скользишь (не залипаешь), за край не выходишь', () => {
  const p = new Player(ledge);
  p.pos.set(0.5, 11, 0.5);
  simulate(p, input(), 0.2);
  p.yaw = Math.PI / 4; // взгляд по диагонали: вперёд — это −x и −z; вправо — +x −z
  simulate(p, input({ strafe: 1, forward: 0.2, sneak: true }), 3);
  assert.ok(Math.abs(p.pos.y - 11) < 0.01, `высота ${p.pos.y}`);
  assert.ok(p.pos.x > 1.2 && p.pos.x < 1.3, `x ${p.pos.x}`); // свесился над краем не больше, чем на хитбокс
  assert.ok(p.pos.z < -2, `вдоль края проехал до z ${p.pos.z}`);
});

test('край: со ступеньки в целый блок в приседе не сойти; прыжок — край уже не держит', () => {
  const step = { getBlock: (x, y) => (y <= 10 && x <= 0 ? STONE : y <= 9 ? STONE : AIR) };
  const p = new Player(step);
  p.pos.set(0.5, 11, 0.5);
  simulate(p, input(), 0.2);
  simulate(p, input({ strafe: 1, sneak: true }), 2);
  assert.ok(Math.abs(p.pos.y - 11) < 0.01 && p.pos.x < 1.3, `x ${p.pos.x}, y ${p.pos.y}`);
  simulate(p, input({ strafe: 1, sneak: true, jump: true }), 0.05); // один прыжок
  simulate(p, input({ strafe: 1, sneak: true }), 1);
  assert.ok(p.pos.x > 1.5 && Math.abs(p.pos.y - 10) < 0.01, `после прыжка x ${p.pos.x}, y ${p.pos.y}`);
});

test('сеть: сервер рассылает присед в положении игрока, новичок видит присед в списке', async () => {
  const s = await startServer();
  try {
    const a = await s.join('Тихоня');
    const b = await s.join('Наблюдатель');
    const p = a.welcome.pos;
    a.send({ type: 'move', x: p.x, y: p.y, z: p.z, yaw: 0, pitch: 0, sn: 1 });
    const m = await b.waitFor('pos', (x) => x.list.some((e) => e[0] === a.id));
    const e = m.list.find((x) => x[0] === a.id);
    assert.equal(e.length, 7);
    assert.equal(e[6], 1);
    assert.equal(sanitize(m).list.find((x) => x[0] === a.id)[6], 1);
    await sleep(100);
    const c = await s.join('Новичок');
    assert.equal(c.welcome.players.find((x) => x.id === a.id).crouch, true);
    assert.equal(sanitize(c.welcome).players.find((x) => x.id === a.id).crouch, true);
    a.send({ type: 'move', x: p.x, y: p.y, z: p.z, yaw: 0, pitch: 0, sn: 0 });
    const up = await b.waitFor('pos', (x) => x.list.some((q) => q[0] === a.id && q[6] === 0));
    assert.ok(up);
  } finally {
    await s.stop();
  }
});

test('сервер: нет места встать — считает присевшим, даже если клиент прислал «стою»; присевшего не откатывает', async () => {
  const s = await startServer();
  try {
    const a = await s.join('Под крышей');
    const b = await s.join('Сосед');
    const p = a.welcome.pos;
    const bx = Math.floor(p.x), bz = Math.floor(p.z), feet = Math.floor(p.y + 0.01);
    s.server.world.set(bx, feet + 2, bz, STONE); // крыша на высоте 2 над ногами
    a.send({ type: 'move', x: p.x, y: feet + 0.4, z: p.z, yaw: 0, pitch: 0, sn: 0 }); // в прыжке: стоя голова была бы в крыше
    const m = await b.waitFor('pos', (x) => x.list.some((e) => e[0] === a.id));
    assert.equal(m.list.find((e) => e[0] === a.id)[6], 1);
    await a.expectNone('correct', () => true, 300);
  } finally {
    await s.stop();
  }
});

test('старые клиенты (протоколы 13–16) не входят и получают понятный отказ', async () => {
  const s = await startServer();
  try {
    for (const v of [13, 14, 15, 16]) {
      const bot = await s.connect();
      const m = await bot.hello({ nick: 'Старый', v });
      assert.equal(m.type, 'error', `протокол ${v}`);
      assert.equal(m.code, 'version');
      assert.match(m.message, /Версия игры не совпадает/);
    }
  } finally {
    await s.stop();
  }
});
