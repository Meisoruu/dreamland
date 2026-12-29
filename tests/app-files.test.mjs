// Этап 7: выбор файла для app:// (main.js) — битый адрес не ломает обработчик

import { test } from 'node:test';
import assert from 'node:assert/strict';
import path from 'node:path';
import appFiles from '../server/app-files.cjs';
import { GAME_DIR, THREE_PATH } from './helpers.mjs';

const { resolveAppFile } = appFiles;

test('app://: обычные файлы игры и three.js', () => {
  assert.equal(resolveAppFile('/index.html', GAME_DIR, THREE_PATH), path.join(GAME_DIR, 'index.html'));
  assert.equal(resolveAppFile('/js/main.js', GAME_DIR, THREE_PATH), path.join(GAME_DIR, 'js', 'main.js'));
  assert.equal(resolveAppFile('/vendor/three.module.js', GAME_DIR, THREE_PATH), THREE_PATH);
  assert.equal(resolveAppFile('/%D0%BF%D1%80%D0%BE%D0%B2%D0%B5%D1%80%D0%BA%D0%B0.txt', GAME_DIR, THREE_PATH), path.join(GAME_DIR, 'проверка.txt'));
});

test('app://: битый адрес и выход за папку игры — null (404), без исключения', () => {
  for (const bad of ['/%E0%A4%A', '/%', '/js/%zz.js', '/..%5c..%5cmain.js', '/%2e%2e/%2e%2e/package.json', '/a%00b']) {
    assert.doesNotThrow(() => resolveAppFile(bad, GAME_DIR, THREE_PATH));
    assert.equal(resolveAppFile(bad, GAME_DIR, THREE_PATH), null, bad);
  }
});
