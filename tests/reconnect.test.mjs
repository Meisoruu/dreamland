// Этап 2: живость подключений, «призраки», ключ возвращения, переподключение клиента,
// откат неподтверждённых блоков.

import { test } from 'node:test';
import assert from 'node:assert/strict';
import * as THREE from 'three';
import { startServer, makeTempDir, removeDir, sleep, TEST_SEED } from './helpers.mjs';
import { NetClient } from '../game/js/net.js';
import { World } from '../game/js/world.js';
import { PendingBlocks } from '../game/js/pending.js';
import { AIR, STONE, PLANKS, GLASS } from '../game/js/blocks.js';

async function setup(t, opts) {
  const s = await startServer(opts);
  t.after(() => s.stop());
  return s;
}

// Подождать, пока условие станет истинным
async function until(cond, timeout, what) {
  const end = Date.now() + timeout;
  while (!cond()) {
    if (Date.now() > end) throw new Error(`Не дождались: ${what}`);
    await sleep(50);
  }
}

test('замолчавший игрок отключается, остальные видят «вышел (нет связи)»', async (t) => {
  const s = await setup(t, { timing: { idle: 1000, ping: 300 } });
  const a = await s.join('Алиса');
  const b = await s.join('Боб');
  a.ws.pause(); // перестал читать и отвечать на ping — как телефон без связи

  const leave = await b.waitFor('leave', (m) => m.id === a.id, 4000);
  assert.ok(leave);
  await b.waitFor('chat', (m) => m.system && m.text === 'Алиса вышел (нет связи)', 1000);
  assert.equal([...s.server.sessions.values()].filter((x) => x.joined).length, 1);
});

test('живой игрок, отвечающий на ping, не отключается', async (t) => {
  const s = await setup(t, { timing: { idle: 800, ping: 200 } });
  const a = await s.join('Алиса');
  const b = await s.join('Боб');
  // Сообщений не шлёт, но клиент ws сам отвечает на протокольный ping (как браузер в фоне)
  await b.expectNone('leave', (m) => m.id === a.id, 2000);
});

test('ключ возвращения: тот же ник с верным ключом занимает место старого подключения', async (t) => {
  const s = await setup(t);
  const a = await s.join('Алиса');
  const b = await s.join('Боб');
  assert.match(a.welcome.resume, /^[0-9a-f]{32}$/);
  assert.notEqual(a.welcome.resume, b.welcome.resume);

  const x = Math.round((s.spawn.x + 0.3) * 100) / 100;
  a.send({ type: 'move', x, y: s.spawn.y, z: s.spawn.z, yaw: 1, pitch: 0 });
  await b.waitFor('pos', (m) => m.list.some((e) => e[0] === a.id && e[1] === x));
  a.ws.pause(); // «призрак»: сервер ещё считает его живым
  b.clearInbox();

  const a2 = await s.connect();
  const w = await a2.hello({ nick: 'алиса', resume: a.welcome.resume });
  assert.equal(w.type, 'welcome');
  assert.equal(w.id, a.id);       // то же место — у остальных ничего не меняется
  assert.equal(w.nick, 'Алиса');  // ник как был
  assert.deepEqual(w.pos, { x, y: s.spawn.y, z: s.spawn.z });
  assert.equal(w.resume, a.welcome.resume);
  assert.deepEqual(w.players.map((p) => p.nick), ['Боб']);

  // Ни «вышел/зашёл», ни leave/join — Боб просто продолжает видеть Алису
  await b.expectNone('leave', () => true, 1500);
  for (const type of ['join', 'chat']) assert.equal(b.inbox.filter((m) => m.type === type).length, 0, type);

  // Новое подключение работает: движение доходит до Боба
  a2.send({ type: 'move', x: x + 0.1, y: s.spawn.y, z: s.spawn.z, yaw: 0, pitch: 0 });
  await b.waitFor('pos', (m) => m.list.some((e) => e[0] === a.id && Math.abs(e[1] - (x + 0.1)) < 0.011));
  assert.equal([...s.server.sessions.values()].filter((o) => o.joined).length, 2);
});

test('неверный ключ или его нет, а старое подключение живо — «ник занят»', async (t) => {
  const s = await setup(t);
  const a = await s.join('Алиса');
  for (const resume of ['0'.repeat(32), undefined, 'мусор']) {
    const bot = await s.connect();
    const m = await bot.hello({ nick: 'Алиса', resume });
    assert.equal(m.code, 'nick', `resume ${resume}`);
  }
  // Старое подключение не тронуто
  a.send({ type: 'chat', text: 'я здесь' });
  await a.waitFor('chat', (m) => m.text === 'я здесь');
});

test('старое подключение давно молчит — вытесняется и без ключа', async (t) => {
  const s = await setup(t, { timing: { takeover: 300 } });
  const a = await s.join('Алиса');
  a.ws.pause();
  await sleep(1500); // «молчит» дольше takeover; протокольные ping сервера без ответа
  const a2 = await s.connect();
  const w = await a2.hello({ nick: 'Алиса' });
  assert.equal(w.type, 'welcome');
  assert.equal(w.id, a.id);
});

test('клиент: нет ответа на ping — сам переподключается и возвращается на своё место', async (t) => {
  // Сервер не выкидывает молчащих долго — «призрак» остаётся, клиента пускает ключ возвращения
  const s = await setup(t, { timing: { idle: 60_000 } });
  const client = new NetClient({ address: { host: '127.0.0.1', port: s.port, label: 'тест' }, nick: 'Алиса' });
  t.after(() => client.close());
  const statuses = [];
  const messages = [];
  client.onStatus = (st) => statuses.push(st);
  client.handler = (m) => messages.push(m);
  const welcome = await client.connect();
  assert.match(client.resume, /^[0-9a-f]{32}$/);

  // Сервер перестаёт читать это подключение: pong больше не придут
  s.server.sessions.get(welcome.id).ws.pause();
  await until(() => messages.some((m) => m.type === 'welcome' && m.reconnect), 20_000, 'переподключение');
  const again = messages.find((m) => m.type === 'welcome' && m.reconnect);
  assert.equal(again.id, welcome.id);
  assert.ok(statuses.some((st) => st.state === 'reconnecting' && st.reason === 'timeout'));
  assert.ok(statuses.some((st) => st.state === 'online'));
  assert.ok(!statuses.some((st) => st.state === 'lost'));
});

test('клиент: сервер перезапущен на том же порту — переподключение само', async (t) => {
  const dir = makeTempDir();
  let s1 = null, s2 = null, client = null;
  t.after(async () => {
    client?.close();
    await s1?.stop();
    await s2?.stop();
    removeDir(dir);
  });
  s1 = await startServer({ dir, seed: TEST_SEED });
  const port = s1.port;
  client = new NetClient({ address: { host: '127.0.0.1', port, label: 'тест' }, nick: 'Алиса' });
  const statuses = [], messages = [];
  client.onStatus = (st) => statuses.push(st);
  client.handler = (m) => messages.push(m);
  await client.connect();

  await s1.stop();
  await until(() => statuses.some((st) => st.state === 'reconnecting'), 3000, 'начало переподключения');
  s2 = await startServer({ dir, seed: null, port });
  await until(() => messages.some((m) => m.type === 'welcome' && m.reconnect), 15_000, 'переподключение');
  assert.ok(statuses.some((st) => st.state === 'online'));
  assert.equal(messages.find((m) => m.reconnect).seed, TEST_SEED);
});

test('неподтверждённый блок после переподключения откатывается, мир — как на сервере', () => {
  const world = new World(new THREE.Scene(), TEST_SEED, null, 3);
  world.update(8, 8, 10_000); // сгенерировать чанки вокруг (0, 0)
  const top = (x, z) => { let y = 63; while (world.getBlock(x, y, z) === AIR) y--; return y; };
  const cell = (x, z) => [x, top(x, z) + 1, z];
  const p1 = cell(2, 2), p2 = cell(4, 4), p3 = cell(6, 6), p4 = cell(8, 8);
  const generated = (p) => world.gen.generateChunk(Math.floor(p[0] / 16), Math.floor(p[2] / 16)).data[(p[1] << 8) | ((p[2] & 15) << 4) | (p[0] & 15)];
  const pending = new PendingBlocks();

  world.setBlock(...p1, STONE);  // пришло от сервера раньше
  world.setBlock(...p4, GLASS);  // пришло от сервера, но пока нас не было, блок убрали (на сервере правки нет)
  pending.mark(world, ...p2);    // своё изменение, ответа не было — связь оборвалась
  world.setBlock(...p2, PLANKS);
  pending.mark(world, ...p3);    // своё изменение, сервер подтвердил
  world.setBlock(...p3, PLANKS);
  pending.confirm(...p3);
  assert.equal(pending.size, 1);

  // Переподключение: откат своих неподтверждённых, потом ответ сервера по чанку целиком заменяет его изменения
  const index = (p) => (p[1] << 8) | ((p[2] & 15) << 4) | (p[0] & 15);
  pending.revert(world);
  assert.equal(world.applyChunk(0, 0, [index(p1), STONE, index(p3), PLANKS]), true);

  assert.equal(world.getBlock(...p1), STONE);
  assert.equal(world.getBlock(...p2), generated(p2));
  assert.equal(world.getBlock(...p3), PLANKS);
  assert.equal(world.getBlock(...p4), generated(p4));
  assert.equal(pending.size, 0);
  world.dispose();
});
