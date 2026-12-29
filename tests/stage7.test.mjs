// Этап 7 (сервер): полёт по команде хоста, лимит скорости с отбрасыванием кактусом, возрождение, остановка.

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { startServer, sleep } from './helpers.mjs';
import { MOVE_LIMITS } from '../server/server.mjs';
import { SPEED, CACTUS_KNOCKBACK } from '../game/js/config.js';

const isSystem = (re) => (m) => m.system === true && re.test(m.text);

// Шаги движения в реальном времени (сервер считает скорость по часам)
async function moveSteps(bot, from, { dx = 0, dy = 0, steps, every = 50 }) {
  const p = { ...from };
  for (let i = 0; i < steps; i++) {
    p.x = Math.round((p.x + dx) * 100) / 100;
    p.y = Math.round((p.y + dy) * 100) / 100;
    bot.send({ type: 'move', x: p.x, y: p.y, z: p.z, yaw: 0, pitch: 0 });
    await sleep(every);
  }
  return p;
}

test('/fly: только хост; разрешённый летает быстро, после запрета — откат', async (t) => {
  const s = await startServer();
  t.after(() => s.stop());
  const host = await s.join('Хост', { token: s.server.hostToken });
  const bob = await s.join('Боб');
  assert.equal(bob.welcome.fly, false);

  bob.send({ type: 'chat', text: '/fly' });
  await bob.waitFor('chat', isSystem(/только хост/));

  host.send({ type: 'chat', text: '/fly Боб' });
  assert.deepEqual(await bob.waitFor('fly'), { type: 'fly', allowed: true });
  await host.waitFor('chat', isSystem(/Полёт для Боб: разрешён/));

  // Взлёт 14 блоков/с вверх и полёт 20 блоков/с вбок — без отката
  let p = await moveSteps(bob, s.spawn, { dy: 0.7, steps: 40 });
  p = await moveSteps(bob, p, { dx: 1.0, steps: 20 });
  await bob.expectNone('correct', () => true, 200);

  await sleep(1100); // не чаще одного сообщения чата в секунду
  host.send({ type: 'chat', text: '/fly Боб' });
  assert.deepEqual(await bob.waitFor('fly'), { type: 'fly', allowed: false });
  // 20 блоков/с без полёта: запас сервера (≈8.5 блока после паузы) кончается — откат
  await moveSteps(bob, p, { dx: 1.0, steps: 40 });
  await bob.waitFor('correct', () => true, 1000);
});

test('/fly без ника — себе; разрешение действует и после переподключения', async (t) => {
  const s = await startServer();
  t.after(() => s.stop());
  const host = await s.join('Хост', { token: s.server.hostToken });
  host.send({ type: 'chat', text: '/fly' });
  assert.deepEqual(await host.waitFor('fly'), { type: 'fly', allowed: true });
  await host.close();
  await sleep(100);
  const again = await s.join('Хост', { token: s.server.hostToken });
  assert.equal(again.welcome.fly, true);
  // Разрешить заранее игроку не в сети
  await sleep(1100);
  again.send({ type: 'chat', text: '/fly Кира' });
  await again.waitFor('chat', isSystem(/Кира: разрешён \(игрок не в сети/));
  const kira = await s.join('Кира');
  assert.equal(kira.welcome.fly, true);
});

test('бег с толчком кактуса (9.6 блока/с) сервер пропускает без отката', async (t) => {
  assert.ok(MOVE_LIMITS.h >= (SPEED.sprint + CACTUS_KNOCKBACK) * 1.1, `предел ${MOVE_LIMITS.h}`);
  const s = await startServer();
  t.after(() => s.stop());
  const host = await s.join('Хост', { token: s.server.hostToken });
  // Поднимаемся над землёй (полётом), чтобы не упереться в рельеф, затем полёт запрещаем
  host.send({ type: 'chat', text: '/fly' });
  await host.waitFor('fly');
  const up = await moveSteps(host, s.spawn, { dy: 0.7, steps: 40 });
  await sleep(1100);
  host.send({ type: 'chat', text: '/fly' });
  await host.waitFor('fly', (m) => m.allowed === false);
  await sleep(300);
  await moveSteps(host, up, { dx: 0.48, steps: 50 }); // 9.6 блока/с, 2.5 с
  await host.expectNone('correct', () => true, 200);
});

test('возрождение: сервер всегда отвечает respawned; слишком ранний запрос откладывается, а не теряется', async (t) => {
  const s = await startServer();
  t.after(() => s.stop());
  const a = await s.join('Алиса');
  const spawn = { x: s.spawn.x, y: s.spawn.y, z: s.spawn.z };
  a.send({ type: 'respawn' });
  assert.deepEqual(await a.waitFor('respawned'), { type: 'respawned', ...spawn });
  const t0 = Date.now();
  a.send({ type: 'respawn' }); // через мгновение — сервер не молчит, а переносит через ≈2 с
  a.send({ type: 'respawn' }); // повторный запрос, пока ждём, лишнего ответа не даёт
  assert.deepEqual(await a.waitFor('respawned', () => true, 3000), { type: 'respawned', ...spawn });
  assert.ok(Date.now() - t0 >= 1800, `через ${Date.now() - t0} мс`);
  await a.expectNone('respawned', () => true, 500);
  // После возрождения движение от точки появления принимается
  a.send({ type: 'move', x: spawn.x + 0.2, y: spawn.y, z: spawn.z, yaw: 0, pitch: 0 });
  await a.expectNone('correct', () => true, 300);
});

test('остановка: игрок запоминается один раз; зависшее подключение не задерживает её дольше ~2 с', async (t) => {
  const s = await startServer();
  t.after(() => s.stop());
  const a = await s.join('Алиса');
  const b = await s.join('Боб');
  const remembered = [];
  const orig = s.world.rememberPlayer.bind(s.world);
  s.world.rememberPlayer = (nick, pos) => { remembered.push(nick); return orig(nick, pos); };
  b.ws.pause(); // «зависший» клиент: на закрытие не ответит
  const t0 = Date.now();
  await s.server.stop();
  const ms = Date.now() - t0;
  await a.closed;
  await sleep(100);
  assert.deepEqual(remembered.sort(), ['Алиса', 'Боб']);
  assert.ok(ms < 4000, `остановка ${ms} мс`);
});
