// Лица овцы: набор и картинки (sheep-faces.js), моргание и ручная подмена, подмигивание крадущемуся,
// синхронизация по сети номером имени и команда /face.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { FACE_NAMES, FACE_INDEX, FACE_TEX, FACE_COLORS, FACE_ATLAS, FACES, BLINK, faceGrid, faceCell, faceToShow } from '../game/js/sheep-faces.js';
import { createSheep, sheepStep, herdCenters, EXPRESSIONS, FACE_HOLD } from '../game/js/sheep-logic.js';
import { GRASS, STONE } from '../game/js/blocks.js';
import { mulberry32 } from '../game/js/noise.js';
import { sanitize } from '../game/js/net.js';
import { startServer, sleep } from './helpers.mjs';

test('набор лиц: все нужные имена; первые шесть — на прежних номерах; у каждого картинка 24×20 из известных цветов', () => {
  for (const n of ['base', 'happy', 'wink', 'sleepy', 'surprised', 'knocked', 'yawn', 'scared', 'blink']) assert.ok(FACE_NAMES.includes(n), n);
  assert.equal(new Set(FACE_NAMES).size, FACE_NAMES.length);
  assert.deepEqual(FACE_NAMES.slice(0, 6), ['base', 'happy', 'surprised', 'sleepy', 'scared', 'knocked']);
  assert.equal(EXPRESSIONS, FACE_NAMES, 'логика и сеть — тот же список');
  assert.ok(FACE_NAMES.length <= FACE_ATLAS.cols * FACE_ATLAS.cols, 'все лица помещаются в текстуру');
  const grids = {};
  for (const n of FACE_NAMES) {
    assert.ok(FACES[n], `${n}: описано`);
    const g = (grids[n] = faceGrid(n));
    assert.equal(g.length, FACE_TEX.h);
    for (const row of g) {
      assert.equal(row.length, FACE_TEX.w);
      for (const ch of row) assert.ok(FACE_COLORS[ch], `${n}: цвет «${ch}»`);
    }
  }
  assert.equal(new Set(Object.values(grids).map((g) => g.join('\n'))).size, FACE_NAMES.length, 'все лица разные');
  // Моргание — то же обычное лицо, отличаются только глаза (строки 5–9): без скачка рта
  grids.base.forEach((row, y) => { if (y < 5 || y > 9) assert.equal(grids.blink[y], row, `строка ${y}`); });
  // Глаза симметричны (кроме подмигивания)
  for (const n of FACE_NAMES.filter((x) => x !== 'wink')) {
    for (let y = 3; y < 10; y++) {
      const row = grids[n][y];
      assert.equal(row.slice(0, 9), [...row.slice(15)].reverse().join(''), `${n}: строка ${y}`);
    }
  }
  // Ячейки лиц не налезают друг на друга и на края текстуры
  for (let i = 0; i < FACE_NAMES.length; i++) {
    const [x, y] = faceCell(i);
    assert.ok(x + FACE_ATLAS.x + FACE_TEX.w <= x + FACE_ATLAS.cell && y + FACE_ATLAS.y + FACE_TEX.h <= y + FACE_ATLAS.cell);
    assert.ok(x + FACE_ATLAS.cell <= FACE_ATLAS.size && y + FACE_ATLAS.cell <= FACE_ATLAS.size);
  }
});

test('моргание: в покое раз в 3–6 с примерно на 120 мс; во сне, при другом лице и при подмене — нет', () => {
  const st = { shownBy: FACE_INDEX.base, sleep: 0 };
  const rnd = mulberry32(3);
  const starts = [];
  let blinkFor = 0, prev = false;
  const dt = 1 / 60;
  for (let t = 0; t < 60; t += dt) {
    const b = faceToShow(st, dt, rnd) === FACE_INDEX.blink;
    if (b) blinkFor += dt;
    if (b && !prev) starts.push(t);
    prev = b;
  }
  assert.ok(starts.length >= 60 / BLINK.max - 1 && starts.length <= 60 / BLINK.min + 1, `морганий за минуту: ${starts.length}`);
  for (let i = 1; i < starts.length; i++) {
    const gap = starts[i] - starts[i - 1];
    assert.ok(gap > BLINK.min - 0.05 && gap < BLINK.max + 0.3, `между морганиями ${gap.toFixed(2)} с`);
  }
  const each = blinkFor / starts.length;
  assert.ok(each > 0.1 && each < 0.16, `моргает ${(each * 1000).toFixed(0)} мс`);
  // Спит или лицо другое — не моргает
  for (const s2 of [{ shownBy: FACE_INDEX.base, sleep: 1 }, { shownBy: FACE_INDEX.scared, sleep: 0 }]) {
    for (let t = 0; t < 20; t += dt) assert.notEqual(faceToShow(s2, dt, rnd), FACE_INDEX.blink);
  }
  // Подмена (setFace) на 2 с, потом — снова лицо от сервера
  const s3 = { shownBy: FACE_INDEX.happy, override: FACE_INDEX.wink, overrideT: 2 };
  assert.equal(faceToShow(s3, 1), FACE_INDEX.wink);
  assert.equal(faceToShow(s3, 1.1), FACE_INDEX.happy);
  assert.equal(s3.override, null);
});

// Луг для поведения: трава на y = 9
const meadow = { get: (x, y) => (y < 9 ? STONE : y === 9 ? GRASS : 0) };
function run(sheep, secs, players) {
  const rng = mulberry32(7);
  const seen = [];
  for (let t = 0; t < secs; t += 0.1) {
    const centers = herdCenters(sheep);
    for (const sh of sheep) sheepStep(sh, { world: meadow, dt: 0.1, phase: 0.25, players: players(t), herd: centers.get(sh.herd), rng, events: [] });
    seen.push(sheep[0].expr);
  }
  return seen;
}

test('подкрался на Shift — овца разок подмигивает и снова обычная; отошёл и вернулся — подмигнёт опять', () => {
  const sh = createSheep({ id: 1, x: 0.5, y: 10, z: 0.5 });
  sh.state = 'idle';
  sh.timer = 99; // стоит на месте
  const near = [{ id: 1, x: 4.5, y: 10, z: 0.5, sneak: true }];
  const seen = run([sh], 3, () => near);
  const winks = seen.filter((f) => f === 'wink').length;
  assert.ok(winks > 0 && winks * 0.1 <= FACE_HOLD.wink + 0.15, `подмигнула ${(winks * 0.1).toFixed(1)} с`);
  assert.equal(seen.at(-1), 'base');
  run([sh], 1, () => [{ id: 1, x: 30.5, y: 10, z: 0.5, sneak: true }]);
  assert.ok(run([sh], 0.5, () => near).includes('wink'), 'снова подмигнула');
  // Подошёл не крадучись — удивилась, не подмигивает
  const sh2 = createSheep({ id: 2, x: 0.5, y: 10, z: 0.5 });
  const seen2 = run([sh2], 1, () => [{ id: 1, x: 4.5, y: 10, z: 0.5, sneak: false }]);
  assert.ok(!seen2.includes('wink') && seen2.at(-1) === 'surprised');
});

test('сеть: лицо — один номер имени в состоянии овцы; номер вне списка отбрасывается', () => {
  const entry = (face) => [1, 0, 0, 100, 0.5, 30, 0.5, 0, 0.5, 0.5, 100, 0, face, 0, 0];
  assert.equal(sanitize({ type: 'sheep', list: [entry(FACE_INDEX.blink)] }).list.length, 1);
  assert.equal(sanitize({ type: 'sheep', list: [entry(FACE_NAMES.length)] }).list.length, 0);
  assert.equal(sanitize({ type: 'sheep', list: [entry(-1)] }).list.length, 0);
});

test('сервер: /face имя — лицо ближайшей овцы у всех (номером в обычном обновлении); /face авто — как было; только хост', async (t) => {
  const s = await startServer({ mode: 'creative' });
  t.after(() => s.stop());
  const host = await s.join('Пастух', { token: s.server.hostToken });
  const guest = await s.join('Гость');
  const p = host.welcome.pos;
  // В 5 блоках: насторожится, но не убежит (ближе 3 — убежала бы дальше, чем ищет /face)
  const [sh] = s.server.sheep.spawnHerd(p.x + 5, p.z, 1);
  assert.ok(sh, 'овца появилась');
  await host.waitFor('sheep', (m) => m.list.some((e) => e[0] === sh.id), 3000);
  guest.send({ type: 'chat', text: '/face wink' });
  assert.match((await guest.waitFor('chat', (m) => m.system && /хост/.test(m.text))).text, /только хост/);
  host.send({ type: 'chat', text: '/face wink 30' });
  assert.match((await host.waitFor('chat', (m) => m.system && /лицо/.test(m.text))).text, /«wink» на 30 с/);
  for (const c of [host, guest]) {
    await c.waitFor('sheep', (m) => m.list.some((e) => e[0] === sh.id && e[12] === FACE_INDEX.wink), 3000);
  }
  await sleep(1100); // чат — не чаще раза в секунду
  host.send({ type: 'chat', text: '/face нетакого' });
  assert.match((await host.waitFor('chat', (m) => m.system && /Нет лица/.test(m.text))).text, /base, happy/);
  await sleep(1100);
  host.send({ type: 'chat', text: '/face авто' });
  await host.waitFor('sheep', (m) => m.list.some((e) => e[0] === sh.id && e[12] !== FACE_INDEX.wink), 3000);
});
