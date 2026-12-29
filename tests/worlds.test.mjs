// Список миров: создание, порядок, переименование, удаление в корзину, старые миры single / server.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import * as W from '../server/worlds.mjs';
import { GameServer } from '../server/server.mjs';
import { sleep, GAME_DIR, THREE_PATH } from './helpers.mjs';

const tmp = () => fs.mkdtempSync(path.join(os.tmpdir(), 'kubomir-worlds-'));

test('создать несколько миров: у каждого своя папка, название, режим и зерно; список — сначала недавние', async () => {
  const root = tmp();
  assert.deepEqual(W.listWorlds(root), []);
  const a = W.createWorld(root, { name: '  Первый  ', mode: 'survival', seed: '12345' });
  await sleep(5);
  const b = W.createWorld(root, { name: 'Стройка', mode: 'creative', seed: 'горы' });
  await sleep(5);
  const c = W.createWorld(root, { name: '' });
  assert.equal(a.name, 'Первый');
  assert.equal(a.seed, 12345);
  assert.equal(b.mode, 'creative');
  assert.equal(b.seed, W.seedFrom('горы'));
  assert.equal(c.name, 'Новый мир');
  assert.equal(new Set([a.id, b.id, c.id]).size, 3);
  for (const w of [a, b, c]) assert.ok(fs.existsSync(path.join(root, w.id, 'level.json')));
  assert.deepEqual(W.listWorlds(root).map((w) => w.id), [c.id, b.id, a.id]);
  await sleep(5);
  W.touchWorld(root, a.id);
  assert.equal(W.listWorlds(root)[0].id, a.id);
});

test('переименование, пустое название — ошибка; удаление уносит папку в .trash и убирает из списка', () => {
  const root = tmp();
  const a = W.createWorld(root, { name: 'Старое' });
  assert.equal(W.renameWorld(root, a.id, 'Новое имя').name, 'Новое имя');
  assert.throws(() => W.renameWorld(root, a.id, '   '), /пустым/);
  assert.equal(W.cleanName('x'.repeat(100)).length, W.NAME_MAX);
  W.deleteWorld(root, a.id);
  assert.deepEqual(W.listWorlds(root), []);
  const bin = fs.readdirSync(path.join(root, '.trash'));
  assert.equal(bin.length, 1);
  assert.ok(bin[0].startsWith(a.id));
  assert.throws(() => W.deleteWorld(root, a.id), /нет/);
  const b = W.createWorld(root, { name: 'Насовсем' });
  W.deleteWorld(root, b.id, { trash: false });
  assert.ok(!fs.existsSync(path.join(root, b.id)));
});

test('старые миры: папка single и файл server.json видны как «Мой мир» и «Мир сервера»; чужие id отвергаются', () => {
  const root = tmp();
  fs.mkdirSync(path.join(root, 'single'));
  fs.writeFileSync(path.join(root, 'single', 'level.json'), JSON.stringify({ format: 2, seed: 7, mode: 'survival', day: 3, players: {} }));
  fs.writeFileSync(path.join(root, 'server.json'), '{}');
  fs.mkdirSync(path.join(root, 'пустая папка'));
  fs.mkdirSync(path.join(root, 'junk'));
  const list = W.listWorlds(root);
  assert.deepEqual(list.map((w) => w.name).sort(), ['Мир сервера', 'Мой мир']);
  assert.equal(list.find((w) => w.id === 'single').day, 3);
  assert.equal(W.worldPaths(root, 'server').legacyFile, path.join(root, 'server.json'));
  assert.equal(W.worldPaths(root, 'w123').legacyFile, null);
  for (const bad of ['../x', '..', '.trash', 'a/b', '']) assert.throws(() => W.worldPaths(root, bad));
  W.renameWorld(root, 'single', 'Деревня');
  assert.equal(W.worldInfo(root, 'single').name, 'Деревня');
});

test('сервер открывает созданный мир с его зерном и режимом, а другой мир — со своим', async () => {
  const root = tmp();
  const a = W.createWorld(root, { name: 'А', mode: 'creative', seed: '111' });
  const b = W.createWorld(root, { name: 'Б', mode: 'survival', seed: '222' });
  for (const [w, mode, seed] of [[a, 'creative', 111], [b, 'survival', 222]]) {
    const s = new GameServer({ port: 0, host: '127.0.0.1', ...W.worldPaths(root, w.id), gameDir: GAME_DIR, threePath: THREE_PATH, animals: false, log: () => {} });
    await s.start();
    try {
      assert.equal(s.world.seed, seed);
      assert.equal(s.world.mode, mode);
    } finally {
      await s.stop();
    }
  }
  assert.equal(W.listWorlds(root).length, 2);
});
