// Этап 10 (сервер): состояние неба, номер суток, команды /clouds и /wind, карта препятствий.

import { test } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { startServer, makeTempDir, removeDir, writeWorld, sleep, TEST_SEED } from './helpers.mjs';
import { defaultSky, SkyModel, worldClock, COVER_PRESETS, OBST_Y0, OBST_Y1, CLOUD_Y } from '../game/js/cloud-field.js';
import { STONE, AIR } from '../game/js/blocks.js';
import { PROTOCOL, DAY_LENGTH } from '../game/js/config.js';

const isSystem = (re) => (m) => m.system === true && re.test(m.text);

test('PROTOCOL 5+: welcome несёт номер суток и состояние неба', async (t) => {
  assert.ok(PROTOCOL >= 5); // с этапа 10; 6 — инвентарь
  const s = await startServer();
  t.after(() => s.stop());
  const a = await s.join('Алиса');
  assert.equal(a.welcome.day, 0);
  assert.deepEqual(a.welcome.sky, defaultSky());
});

test('старое сохранение без неба и суток загружается; после перезапуска время мира продолжается', async (t) => {
  const dir = makeTempDir();
  let s1 = null, s2 = null;
  t.after(async () => { await s1?.stop(); await s2?.stop(); removeDir(dir); });
  writeWorld(path.join(dir, 'world'), { seed: TEST_SEED, time: 123 }); // как сохранение до этапа 10
  s1 = await startServer({ dir, seed: null });
  assert.equal(s1.world.day, 0);
  assert.deepEqual(s1.world.sky, defaultSky());
  s1.world.advanceTime(DAY_LENGTH * 2 + 10); // прошло двое суток
  const clock = worldClock(s1.world.day, s1.world.time);
  await s1.stop();
  const level = JSON.parse(fs.readFileSync(path.join(dir, 'world', 'level.json'), 'utf8'));
  assert.equal(level.day, 2);
  assert.deepEqual(level.sky, defaultSky());
  s2 = await startServer({ dir, seed: null });
  assert.ok(Math.abs(worldClock(s2.world.day, s2.world.time) - clock) < 0.11, 'время мира без скачка');
});

test('/clouds и /wind: только хост; неверные аргументы отвергаются; изменение рассылается и сохраняется', async (t) => {
  const dir = makeTempDir();
  let s = null, s2 = null;
  t.after(async () => { await s?.stop(); await s2?.stop(); removeDir(dir); });
  s = await startServer({ dir });
  const host = await s.join('Хост', { token: s.server.hostToken });
  const bob = await s.join('Боб');
  const wait = () => sleep(1050); // чат — не чаще раза в секунду

  bob.send({ type: 'chat', text: '/clouds пасмурно' });
  await bob.waitFor('chat', isSystem(/Менять облака может только хост/));
  await wait();
  bob.send({ type: 'chat', text: '/wind N 5' });
  await bob.waitFor('chat', isSystem(/Менять ветер может только хост/));
  await host.expectNone('sky', () => true, 200);

  for (const bad of ['/clouds туман', '/clouds пасмурно ещё', '/wind Q', '/wind N быстро', '/wind N 99', '/wind N -1', '/wind N 5 6']) {
    host.send({ type: 'chat', text: bad });
    await host.waitFor('chat', isSystem(/Не понял/));
    await wait();
  }
  await bob.expectNone('sky', () => true, 100);

  host.send({ type: 'chat', text: '/clouds пасмурно' });
  const m1 = await bob.waitFor('sky');
  assert.equal(m1.sky.cover.mode, 'fixed');
  assert.equal(m1.sky.cover.value, COVER_PRESETS['пасмурно']);
  await bob.waitFor('chat', isSystem(/облака — пасмурно/));
  await wait();
  host.send({ type: 'chat', text: '/wind с 7' }); // русская буква тоже понимается
  const m2 = await bob.waitFor('sky');
  assert.deepEqual([m2.sky.wind.mode, m2.sky.wind.vx, m2.sky.wind.vz], ['fixed', 0, 7]);
  await bob.waitFor('chat', isSystem(/ветер северный, 7 блока\/с/));
  // Положение облаков в момент команды не прыгнуло
  const model = new SkyModel(s.world.seed);
  const tc = m2.sky.wind.t0;
  const before = model.offset(m1.sky, tc), after = model.offset(m2.sky, tc);
  assert.ok(Math.hypot(before[0] - after[0], before[1] - after[1]) < 1e-6);
  await wait();
  host.send({ type: 'chat', text: '/wind' });
  await host.waitFor('chat', isSystem(/Сейчас: северный, 7\.0 блока\/с/));

  // Сохраняется в level.json и загружается
  await s.stop();
  const level = JSON.parse(fs.readFileSync(path.join(dir, 'world', 'level.json'), 'utf8'));
  assert.deepEqual(level.sky, m2.sky);
  s2 = await startServer({ dir });
  const c = await s2.join('Кира');
  assert.deepEqual(c.welcome.sky, m2.sky);
});

test('/time назад по часам — следующие сутки: время мира (и облака) только вперёд', async (t) => {
  const s = await startServer();
  t.after(() => s.stop());
  const host = await s.join('Хост', { token: s.server.hostToken });
  s.world.time = DAY_LENGTH * 0.5; // вечер
  const before = worldClock(s.world.day, s.world.time);
  host.send({ type: 'chat', text: '/time утро' });
  const tm = await host.waitFor('time', (m) => m.day === 1);
  assert.ok(worldClock(tm.day, tm.t) > before);
});

// --- Карта построек в полосе облаков ---

// Клетки из ответа или сообщения: Map "ox,oz" → число
const cellsOf = (list) => { const m = new Map(); for (let i = 0; i < list.length; i += 3) m.set(`${list[i]},${list[i + 1]}`, list[i + 2]); return m; };

test('карта построек: place и break в полосе облаков обновляют её; ответ на чанк несёт его клетки', async (t) => {
  const s = await startServer();
  t.after(() => s.stop());
  // Чанк далеко от точки появления, в воздухе над ним пусто (высоко над рельефом)
  const cx = Math.floor(s.spawn.x / 16) + 2, cz = Math.floor(s.spawn.z / 16);
  const bot = await s.join('Алиса', { load: 0 });
  bot.send({ type: 'chunks', list: [[cx, cz]] });
  const first = await bot.waitFor('chunk', (m) => m.cx === cx && m.cz === cz);
  const x0 = cx * 16 + 5, z0 = cz * 16 + 9, ox = Math.floor(x0 / 4), oz = Math.floor(z0 / 4);
  const before = cellsOf(first.o).get(`${ox},${oz}`) ?? 0;

  // Башня из 6 блоков в полосе облаков (сервер: так ставит игрок или падает песок — world.set)
  for (let y = CLOUD_Y - 2; y < CLOUD_Y + 4; y++) s.world.set(x0, y, z0, STONE);
  const m1 = await bot.waitFor('obst', () => true, 1000);
  assert.equal(cellsOf(m1.list).get(`${ox},${oz}`), before + 6);
  // Блок ниже полосы на карту не влияет
  s.world.set(x0, OBST_Y0 - 5, z0, STONE);
  await bot.expectNone('obst', () => true, 400);
  // Сломали два блока — число уменьшилось
  s.world.set(x0, CLOUD_Y + 3, z0, AIR);
  s.world.set(x0, CLOUD_Y + 2, z0, AIR);
  const m2 = await bot.waitFor('obst', () => true, 1000);
  assert.equal(cellsOf(m2.list).get(`${ox},${oz}`), before + 4);

  // Новый клиент получает это в ответе на чанк
  const bob = await s.join('Боб', { load: 0 });
  bob.send({ type: 'chunks', list: [[cx, cz]] });
  const c = await bob.waitFor('chunk', (m) => m.cx === cx && m.cz === cz);
  assert.equal(cellsOf(c.o).get(`${ox},${oz}`), before + 4);
  // Тому, у кого чанк не загружен, изменения не шлются
  s.world.set(x0 + 64, CLOUD_Y, z0, STONE);
  await bob.expectNone('obst', () => true, 400);
});

test('карта построек сохраняется вместе с миром: после перезапуска та же (выводится из блоков)', async (t) => {
  const dir = makeTempDir();
  let s1 = null, s2 = null;
  t.after(async () => { await s1?.stop(); await s2?.stop(); removeDir(dir); });
  s1 = await startServer({ dir });
  const cx = Math.floor(s1.spawn.x / 16) - 2, cz = Math.floor(s1.spawn.z / 16) + 1;
  const x0 = cx * 16 + 2, z0 = cz * 16 + 3;
  for (let y = OBST_Y0; y <= OBST_Y1; y++) s1.world.set(x0, y, z0, STONE);
  const want = s1.server.obstacles.chunkCells(cx, cz);
  await s1.stop();
  s2 = await startServer({ dir });
  assert.deepEqual(s2.server.obstacles.chunkCells(cx, cz), want);
  assert.ok(cellsOf(want).get(`${Math.floor(x0 / 4)},${Math.floor(z0 / 4)}`) >= OBST_Y1 - OBST_Y0 + 1);
});

test('1000 блоков в полосе облаков за секунду — не больше 5 сообщений obst игроку', async (t) => {
  const s = await startServer();
  t.after(() => s.stop());
  const pcx = Math.floor(s.spawn.x / 16), pcz = Math.floor(s.spawn.z / 16);
  const bot = await s.join('Алиса', { load: 0 });
  const list = [];
  for (let dz = -1; dz <= 1; dz++) for (let dx = -1; dx <= 1; dx++) list.push([pcx + dx, pcz + dz]);
  await bot.chunks(list);
  bot.clearInbox();
  // 1000 блоков за ≈1 с: по 100 каждые 100 мс
  for (let k = 0; k < 10; k++) {
    for (let i = 0; i < 100; i++) {
      const n = k * 100 + i;
      s.world.set(pcx * 16 - 16 + (n % 48), CLOUD_Y + Math.floor(n / 960), pcz * 16 - 16 + (Math.floor(n / 48) % 20), STONE);
    }
    await sleep(100);
  }
  await sleep(300);
  const msgs = bot.inbox.filter((m) => m.type === 'obst');
  assert.ok(msgs.length >= 1 && msgs.length <= 5, `сообщений: ${msgs.length}`);
  // Итоговая карта у клиента совпадает с сервером
  const last = new Map();
  for (const m of msgs) for (const [k, v] of cellsOf(m.list)) last.set(k, v);
  for (const [k, v] of last) {
    const [ox, oz] = k.split(',').map(Number);
    assert.equal(v, s.server.obstacles.get(ox, oz), k);
  }
});
