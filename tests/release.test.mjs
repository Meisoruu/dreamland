// Этап 9: сборка exe — версия, настройки electron-builder, иконка, состав файлов (импорты не ведут мимо exe).
import { test } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { VERSION } from '../game/js/config.js';
import { renderIcon, encodeIco, encodePng } from '../tools/make-icon.mjs';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const pkg = JSON.parse(fs.readFileSync(path.join(ROOT, 'package.json'), 'utf8'));

test('версия: в меню (config.js) та же, что в package.json', () => {
  assert.equal(pkg.version, '1.23.1');
  assert.equal(VERSION, pkg.version);
});

test('package.json: скрипты start и dist, electron-builder 25.1.8, portable x64, asar выключен, имя exe, иконка', () => {
  assert.equal(pkg.scripts.start, 'electron .');
  assert.match(pkg.scripts.dist, /electron-builder --win portable --x64/);
  assert.equal(pkg.devDependencies['electron-builder'], '25.1.8');
  const b = pkg.build;
  assert.equal(b.asar, false);
  assert.equal(b.win.signAndEditExecutable, false);
  assert.deepEqual(b.win.target, [{ target: 'portable', arch: ['x64'] }]);
  assert.equal(b.portable.artifactName, 'dreamland-${version}-portable.exe');
  assert.ok(fs.existsSync(path.join(ROOT, b.win.icon)), 'файл иконки есть');
  for (const f of ['main.js', 'preload.js', 'package.json', 'game/**/*', 'server/**/*']) assert.ok(b.files.includes(f), f);
  // Из three в exe попадает только build/three.module.js
  for (const f of ['!node_modules/three/examples/**', '!node_modules/three/src/**', '!node_modules/three/build/three.cjs',
    '!node_modules/three/build/three.module.min.js', '!node_modules/three/build/three.js', '!node_modules/three/build/three.min.js']) {
    assert.ok(b.files.includes(f), f);
  }
});

test('иконка: рисуется одинаково, ICO с размерами 16–256, PNG с верной подписью; блок по центру, углы прозрачные', () => {
  const a = renderIcon(32), b = renderIcon(32);
  assert.deepEqual(a, b);
  assert.equal(a[3], 0, 'левый верхний угол прозрачный');
  assert.equal(a[(16 * 32 + 16) * 4 + 3], 255, 'центр непрозрачный');
  const ico = encodeIco([16, 32, 256]);
  assert.equal(ico.readUInt16LE(2), 1);
  assert.equal(ico.readUInt16LE(4), 3);
  assert.deepEqual([ico[6], ico[6 + 16], ico[6 + 32]], [16, 32, 0]); // 0 — это 256
  const png = encodePng(renderIcon(16), 16);
  assert.deepEqual([...png.subarray(0, 8)], [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]);
});

// Все относительные импорты из game/ и server/ ведут в файлы, которые попадут в exe (game/**, server/**)
test('состав exe: все импорты игры и сервера ведут в game/ или server/ и файлы существуют', () => {
  const included = (f) => ['game', 'server'].some((d) => !path.relative(path.join(ROOT, d), f).startsWith('..'));
  const files = [];
  for (const d of ['game', 'server']) {
    for (const f of fs.readdirSync(path.join(ROOT, d), { recursive: true })) {
      if (/\.(m?js|cjs)$/.test(f)) files.push(path.join(ROOT, d, f));
    }
  }
  let checked = 0;
  for (const f of files) {
    const src = fs.readFileSync(f, 'utf8');
    for (const m of src.matchAll(/(?:import\s[^'"]*?from\s*|import\(\s*|require\(\s*|new URL\(\s*|new Worker\(\s*new URL\(\s*)['"](\.{1,2}\/[^'"]+)['"]/g)) {
      const target = path.resolve(path.dirname(f), m[1]);
      assert.ok(fs.existsSync(target), `${path.relative(ROOT, f)} → ${m[1]}: файла нет`);
      assert.ok(included(target), `${path.relative(ROOT, f)} → ${m[1]}: вне game/ и server/ — в exe не попадёт`);
      checked++;
    }
  }
  assert.ok(checked > 40, `проверено импортов: ${checked}`);
  // Новые файлы этапов 8, 10, 11 — на месте
  for (const f of ['sounds.js', 'sound-logic.js', 'cloud-field.js', 'cloud-grid.js', 'clouds.js', 'graphics.js', 'sky-model.js']) {
    assert.ok(fs.existsSync(path.join(ROOT, 'game', 'js', f)), f);
  }
  assert.ok(fs.existsSync(path.join(ROOT, 'server', 'obstacles.mjs')));
  assert.ok(fs.existsSync(path.join(ROOT, 'game', 'icon.png')));
});
