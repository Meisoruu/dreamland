// Тесты текущего поведения сервера: вход, движение, блоки, чат, физика песка, сохранение мира.
// Запуск: npm test

import { test } from 'node:test';
import assert from 'node:assert/strict';
import http from 'node:http';
import path from 'node:path';
import fs from 'node:fs';
import { startServer, groundNearSpawn, makeTempDir, removeDir, sleep, TEST_SEED } from './helpers.mjs';
import { PROTOCOL, CHAT_MAX } from '../game/js/config.js';
import { AIR, STONE, SAND, BEDROCK, BLOCKS, PLANKS } from '../game/js/blocks.js';

const at = (x, y, z) => (m) => m.x === x && m.y === y && m.z === z;

// Сервер для одного теста: останавливается и убирает за собой сам
async function setup(t, opts) {
  const s = await startServer(opts);
  t.after(() => s.stop());
  return s;
}

test('welcome: seed, позиция, время, права хоста', async (t) => {
  const s = await setup(t);
  const a = await s.join('Алиса');
  const w = a.welcome;
  assert.equal(w.v, PROTOCOL);
  assert.equal(w.seed, TEST_SEED);
  assert.equal(w.nick, 'Алиса');
  assert.ok(Number.isInteger(w.id));
  assert.ok(Number.isFinite(w.time));
  assert.ok(Number.isFinite(w.dayLength) && w.dayLength > 0);
  assert.deepEqual(w.pos, { x: s.spawn.x, y: s.spawn.y, z: s.spawn.z });
  assert.equal(w.host, false);
  assert.equal(w.mods, undefined); // изменения мира — по запросу чанков
  assert.deepEqual(w.players, []);

  // С токеном хоста — хост
  const h = await s.join('Хост', { token: s.server.hostToken });
  assert.equal(h.welcome.host, true);
  // С чужим токеном — обычный игрок
  const n = await s.join('Гость', { token: 'не тот токен' });
  assert.equal(n.welcome.host, false);
});

test('второй игрок видит первого: join, список в welcome, позиции', async (t) => {
  const s = await setup(t);
  const a = await s.join('Алиса');
  const b = await s.join('Боб');

  const join = await a.waitFor('join', (m) => m.id === b.id);
  assert.equal(join.nick, 'Боб');
  assert.deepEqual(b.welcome.players.map((p) => p.nick), ['Алиса']);
  assert.equal(b.welcome.players[0].id, a.id);

  const x = Math.round((s.spawn.x + 0.1) * 100) / 100;
  a.send({ type: 'move', x, y: s.spawn.y, z: s.spawn.z, yaw: 0.5, pitch: 0.1 });
  const pos = await b.waitFor('pos', (m) => m.list.some((e) => e[0] === a.id));
  const [, px, py, pz, yaw, pitch] = pos.list.find((e) => e[0] === a.id);
  assert.equal(px, x);
  assert.equal(py, s.spawn.y);
  assert.equal(pz, s.spawn.z);
  assert.equal(yaw, 0.5);
  assert.equal(pitch, 0.1);
  await a.expectNone('correct');
});

test('set: блок ставится, ломается и рассылается всем', async (t) => {
  const s = await setup(t);
  const a = await s.join('Алиса');
  const b = await s.join('Боб');
  const g = groundNearSpawn(s.world);
  const groundId = s.world.get(g.x, g.y, g.z);

  // Поставить камень на землю
  a.send({ type: 'set', x: g.x, y: g.y + 1, z: g.z, b: 'stone' });
  for (const bot of [a, b]) assert.equal((await bot.waitFor('block', at(g.x, g.y + 1, g.z))).b, 'stone');
  assert.equal(s.world.get(g.x, g.y + 1, g.z), STONE);

  // Сломать его
  b.send({ type: 'set', x: g.x, y: g.y + 1, z: g.z, b: 'air' });
  for (const bot of [a, b]) assert.equal((await bot.waitFor('block', at(g.x, g.y + 1, g.z))).b, 'air');
  assert.equal(s.world.get(g.x, g.y + 1, g.z), AIR);

  // Сломать сгенерированный блок земли
  a.send({ type: 'set', x: g.x, y: g.y, z: g.z, b: 'air' });
  for (const bot of [a, b]) assert.equal((await bot.waitFor('block', at(g.x, g.y, g.z))).b, 'air');
  assert.notEqual(groundId, AIR);
  assert.equal(s.world.get(g.x, g.y, g.z), AIR);
});

test('недопустимый set откатывается у автора', async (t) => {
  const s = await setup(t);
  const a = await s.join('Алиса');
  const b = await s.join('Боб');
  const g = groundNearSpawn(s.world);
  const groundName = BLOCKS[s.world.get(g.x, g.y, g.z)].name;

  // Ответ автору: block с тем, что на самом деле лежит в клетке; остальным — ничего
  const denied = async (x, y, z, b2, expected) => {
    a.send({ type: 'set', x, y, z, b: b2 });
    const m = await a.waitFor('block', at(x, y, z));
    assert.equal(m.b, expected, `set ${b2} в (${x}, ${y}, ${z})`);
    await b.expectNone('block', at(x, y, z), 100);
  };

  // Бедрок и несуществующие блоки ставить нельзя
  await denied(g.x, g.y + 1, g.z, 'bedrock', 'air');
  await denied(g.x, g.y + 1, g.z, 'diamond', 'air');
  await denied(g.x, g.y + 1, g.z, 'water', 'air');
  // В занятую клетку
  await denied(g.x, g.y, g.z, 'stone', groundName);
  // Дальше, чем дотягивается рука
  const far = { x: g.x + 20, y: 60, z: g.z };
  assert.equal(s.world.get(far.x, far.y, far.z), AIR);
  await denied(far.x, far.y, far.z, 'stone', 'air');
  // Внутрь игрока (клетка его ног)
  const feet = [Math.floor(s.spawn.x), Math.floor(s.spawn.y), Math.floor(s.spawn.z)];
  assert.equal(s.world.get(...feet), AIR);
  await denied(...feet, 'stone', 'air');
  // Кактус не на песке: ставим камень, на него — кактус
  a.send({ type: 'set', x: g.x, y: g.y + 1, z: g.z, b: 'stone' });
  await a.waitFor('block', at(g.x, g.y + 1, g.z));
  await denied(g.x, g.y + 2, g.z, 'cactus', 'air');

  // Бедрок на дне (y = 0) сломать нельзя: сервер молча игнорирует запрос, без ответа
  a.send({ type: 'set', x: g.x, y: 0, z: g.z, b: 'air' });
  await a.expectNone('block', at(g.x, 0, g.z));
  assert.equal(s.world.get(g.x, 0, g.z), BEDROCK);

  assert.equal(s.world.get(g.x, g.y + 2, g.z), AIR);
  assert.equal(s.world.get(...feet), AIR);
});

test('чат: доходит до всех, не чаще раза в секунду, длина обрезается', async (t) => {
  const s = await setup(t);
  const a = await s.join('Алиса');
  const b = await s.join('Боб');
  const isText = (text) => (m) => m.text === text;

  a.send({ type: 'chat', text: 'Привет' });
  for (const bot of [a, b]) {
    const m = await bot.waitFor('chat', isText('Привет'));
    assert.equal(m.nick, 'Алиса');
    assert.equal(m.id, a.id);
  }

  // Второе сообщение сразу — отказ только автору
  a.send({ type: 'chat', text: 'Ещё' });
  const refusal = await a.waitFor('chat', (m) => m.system === true && /Не чаще одного сообщения/.test(m.text));
  assert.ok(refusal);
  await b.expectNone('chat', isText('Ещё'));

  // Длинное сообщение: обрезается до CHAT_MAX; управляющие символы (перевод строки) вырезаются
  await sleep(1050);
  a.send({ type: 'chat', text: `строка\nвторая ${'я'.repeat(200)}` });
  const long = await b.waitFor('chat', (m) => m.id === a.id && m.text.startsWith('строка'));
  assert.equal(long.text.length, CHAT_MAX);
  assert.ok(long.text.startsWith('строкавторая '), long.text.slice(0, 20));
});

test('ошибки входа: версия, занятый ник, пустой ник', async (t) => {
  const s = await setup(t);
  await s.join('Алиса');

  const tryHello = async (opts) => {
    const bot = await s.connect();
    const m = await bot.hello(opts);
    const closed = await bot.closed;
    return { m, closed };
  };

  const version = await tryHello({ nick: 'Боб', v: PROTOCOL + 1 });
  assert.equal(version.m.type, 'error');
  assert.equal(version.m.code, 'version');
  assert.equal(version.closed.code, 4000);

  const busy = await tryHello({ nick: 'алиса' }); // регистр не важен
  assert.equal(busy.m.code, 'nick');
  assert.match(busy.m.message, /занят/);

  for (const nick of ['', '   ', '!!!', 42]) {
    const r = await tryHello({ nick });
    assert.equal(r.m.code, 'nick', `ник ${JSON.stringify(nick)}`);
  }
});

test('песок без опоры падает: приходит fall с правильным to', async (t) => {
  const s = await setup(t);
  const a = await s.join('Алиса');
  const g = groundNearSpawn(s.world);

  // Камень на земле, песок на камне, потом ломаем камень
  a.send({ type: 'set', x: g.x, y: g.y + 1, z: g.z, b: 'stone' });
  await a.waitFor('block', at(g.x, g.y + 1, g.z));
  a.send({ type: 'set', x: g.x, y: g.y + 2, z: g.z, b: 'sand' });
  await a.waitFor('block', at(g.x, g.y + 2, g.z));
  await a.expectNone('fall', () => true, 200); // на камне песок лежит
  a.send({ type: 'set', x: g.x, y: g.y + 1, z: g.z, b: 'air' });
  await a.waitFor('block', at(g.x, g.y + 1, g.z));

  const fall = await a.waitFor('fall');
  assert.deepEqual(fall, { type: 'fall', x: g.x, y: g.y + 2, z: g.z, to: g.y + 1, b: 'sand', o: 'air' });
  assert.equal(s.world.get(g.x, g.y + 1, g.z), SAND);
  assert.equal(s.world.get(g.x, g.y + 2, g.z), AIR);
});

test('мир сохраняется при остановке и загружается снова', async (t) => {
  const dir = makeTempDir();
  let s1 = null, s2 = null;
  // Сначала остановить серверы (при остановке они пишут мир), потом удалить папку
  t.after(async () => {
    await s1?.stop();
    await s2?.stop();
    removeDir(dir);
  });

  // Новый мир: seed выбирает сам сервер
  s1 = await startServer({ dir, seed: null });
  const seed = s1.world.seed;
  assert.equal(s1.world.loaded, false);
  const a = await s1.join('Алиса');
  const g = groundNearSpawn(s1.world);
  a.send({ type: 'set', x: g.x, y: g.y + 1, z: g.z, b: 'planks' });
  await a.waitFor('block', at(g.x, g.y + 1, g.z));
  a.send({ type: 'set', x: g.x, y: g.y, z: g.z, b: 'air' }); // ломаем землю под досками
  await a.waitFor('block', at(g.x, g.y, g.z));
  const x = Math.round((s1.spawn.x + 0.2) * 100) / 100;
  a.send({ type: 'move', x, y: s1.spawn.y, z: s1.spawn.z, yaw: 0, pitch: 0 });
  await a.waitFor('pos', (m) => m.list.some((e) => e[0] === a.id));
  await s1.stop();
  assert.ok(fs.existsSync(s1.levelFile));
  assert.deepEqual(fs.readdirSync(s1.worldDir).filter((f) => f.endsWith('.tmp')), []);

  s2 = await startServer({ dir, seed: null });
  assert.equal(s2.world.loaded, true);
  assert.equal(s2.world.seed, seed);
  assert.equal(BLOCKS[s2.world.get(g.x, g.y + 1, g.z)].name, 'planks');
  assert.equal(s2.world.get(g.x, g.y, g.z), AIR);

  // Новый клиент получает изменения с запросом чанка, вернувшийся игрок — свою позицию
  const b = await s2.join('Боб');
  assert.equal(b.welcome.mods, undefined); // в welcome изменений больше нет
  assert.equal(await b.modAt(g.x, g.y + 1, g.z), PLANKS);
  assert.equal(await b.modAt(g.x, g.y, g.z), AIR);
  const back = await s2.join('Алиса');
  assert.deepEqual(back.welcome.pos, { x, y: s2.spawn.y, z: s2.spawn.z });
});

test('движение быстрее лимита — correct на прежнее место', async (t) => {
  const s = await setup(t);
  const a = await s.join('Алиса');
  a.send({ type: 'move', x: s.spawn.x + 20, y: s.spawn.y, z: s.spawn.z, yaw: 0, pitch: 0 });
  const c = await a.waitFor('correct');
  assert.deepEqual(c, { type: 'correct', x: s.spawn.x, y: s.spawn.y, z: s.spawn.z });

  // Резкий взлёт тоже не принимается
  a.send({ type: 'move', x: s.spawn.x, y: s.spawn.y + 15, z: s.spawn.z, yaw: 0, pitch: 0 });
  await a.waitFor('correct');
});

test('HTTP: отдаёт страницу игры и three.js, но не файлы вне папки game', async (t) => {
  const s = await setup(t);
  const get = (p) => new Promise((resolve, reject) => {
    http.get({ host: '127.0.0.1', port: s.port, path: p, agent: false }, (res) => {
      res.resume();
      res.on('end', () => resolve(res));
    }).on('error', reject);
  });

  const index = await get('/');
  assert.equal(index.statusCode, 200);
  assert.match(index.headers['content-type'], /text\/html/);
  const three = await get('/vendor/three.module.js');
  assert.equal(three.statusCode, 200);
  assert.match(three.headers['content-type'], /javascript/);
  assert.equal((await get('/js/main.js')).statusCode, 200);
  // «..» в виде %2e%2e URL сворачивает сам (/%2e%2e/main.js → /main.js): ищется game/main.js, его нет
  assert.equal((await get('/%2e%2e/main.js')).statusCode, 404);
  // Обратный слеш URL не трогает, путь уходит из game — сервер обязан отказать
  assert.equal((await get('/..%5cmain.js')).statusCode, 404);
  assert.equal((await get('/js/..%5c..%5cmain.js')).statusCode, 404);
  assert.equal((await get('/nope.js')).statusCode, 404);
});
