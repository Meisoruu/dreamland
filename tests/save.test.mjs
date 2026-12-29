// Надёжность сохранений (этапы 1 и 3): загрузка с восстановлением, очередь записи, копии, предел изменений,
// сообщения об ошибках сохранения. Мир — папка: level.json + файлы регионов.

import { test } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { startServer, makeTempDir, removeDir, writeWorld, groundNearSpawn, TEST_SEED } from './helpers.mjs';
import { WorldStore } from '../server/world-store.mjs';
import { decodeRegion } from '../server/region.mjs';
import { AIR, STONE, PLANKS } from '../game/js/blocks.js';

const FAST_READ = { attempts: 2, delay: 20 };      // в тестах не ждём 5 × 300 мс
const FAST_SAFE = { renameDelays: [10, 20, 40] };  // и повторы rename покороче
const at = (x, y, z) => (m) => m.x === x && m.y === y && m.z === z;

// Папка для теста: удаляется после всех остановок
function tempDir(t, cleanups = []) {
  const dir = makeTempDir();
  t.after(async () => {
    for (const fn of cleanups) await fn();
    removeDir(dir);
  });
  return dir;
}

const files = (dir) => fs.readdirSync(dir).sort();
const json = (file) => JSON.parse(fs.readFileSync(file, 'utf8'));
// Мир с диска «как есть» — отдельной загрузкой (проверяем, что записано)
const reload = (worldDir) => new WorldStore(worldDir, { log: () => {} });

test('level.json не читается (папка вместо файла) — сервер не стартует, ничего не перезаписано', async (t) => {
  const dir = tempDir(t);
  const worldDir = path.join(dir, 'world');
  writeWorld(worldDir, { mods: [[3, 40, 3, 'stone']] });
  const level = path.join(worldDir, 'level.json');
  fs.rmSync(level);
  fs.mkdirSync(level);
  const before = files(worldDir);

  await assert.rejects(
    startServer({ dir, seed: null, storage: { read: FAST_READ } }),
    (err) => /Не удалось прочитать файл мира/.test(err.message) && /Мир не тронут/.test(err.message),
  );
  assert.deepEqual(files(worldDir), before);
  assert.ok(fs.statSync(level).isDirectory());
});

test('нет level.json, но есть регионы — сервер не стартует (иначе смешались бы миры)', async (t) => {
  const dir = tempDir(t);
  const worldDir = path.join(dir, 'world');
  writeWorld(worldDir, { mods: [[3, 40, 3, 'stone']] });
  fs.rmSync(path.join(worldDir, 'level.json'));
  const before = files(worldDir);
  await assert.rejects(startServer({ dir, seed: null }), /нет файла level\.json/);
  assert.deepEqual(files(worldDir), before);
});

test('битый level.json, целая копия — мир восстановлен из копии, хост предупреждён', async (t) => {
  const cleanups = [];
  const dir = tempDir(t, cleanups);
  const worldDir = path.join(dir, 'world');
  writeWorld(worldDir, { seed: TEST_SEED, mods: [[1, 40, 1, 'stone']], players: { Алиса: { x: 1, y: 40, z: 2 } } });
  const level = path.join(worldDir, 'level.json');
  fs.copyFileSync(level, `${level}.bak1`);
  fs.writeFileSync(level, '{"seed": 1, обрыв');

  const s = await startServer({ dir, seed: null, storage: { read: FAST_READ } });
  cleanups.push(() => s.stop());
  assert.equal(s.world.loaded, true);
  assert.equal(s.world.seed, TEST_SEED);
  assert.equal(s.world.get(1, 40, 1), STONE);
  assert.deepEqual(s.world.players.get('Алиса'), { x: 1, y: 40, z: 2 });
  assert.equal(s.server.warnings.length, 1);
  assert.match(s.server.warnings[0], /восстановлен из резервной копии level\.json\.bak1/);
  const broken = files(worldDir).filter((f) => f.startsWith('level.json.broken-'));
  assert.equal(broken.length, 1);
  assert.equal(fs.readFileSync(path.join(worldDir, broken[0]), 'utf8'), '{"seed": 1, обрыв');
  assert.equal(json(level).seed, TEST_SEED);
});

test('битый level.json и битые копии — весь мир отложен, начат новый, хост предупреждён', async (t) => {
  const cleanups = [];
  const dir = tempDir(t, cleanups);
  const worldDir = path.join(dir, 'world');
  writeWorld(worldDir, { mods: [[1, 40, 1, 'stone']] });
  const level = path.join(worldDir, 'level.json');
  fs.writeFileSync(level, 'мусор');
  for (const n of [1, 2, 3]) fs.writeFileSync(`${level}.bak${n}`, `{"нет seed": ${n}}`);

  const s = await startServer({ dir, seed: null, storage: { read: FAST_READ } });
  cleanups.push(() => s.stop());
  assert.equal(s.world.loaded, false);
  assert.equal(s.world.get(1, 40, 1) === STONE, false); // регионы старого мира не подмешаны
  assert.match(s.server.warnings[0], /целых резервных копий нет\. Начат новый мир/);
  const aside = files(dir).filter((f) => f.startsWith('world.broken-'));
  assert.equal(aside.length, 1);
  const kept = files(path.join(dir, aside[0]));
  assert.ok(kept.some((f) => f.startsWith('level.json.broken-')));
  assert.ok(kept.some((f) => /^r\.-?\d+\.-?\d+\.bin$/.test(f))); // регионы целы, лежат в отложенной папке

  await s.stop();
  assert.equal(json(level).seed, s.world.seed);
});

test('битый регион, целая копия — регион восстановлен, остальное не тронуто', async (t) => {
  const cleanups = [];
  const dir = tempDir(t, cleanups);
  const worldDir = path.join(dir, 'world');
  // Два региона: (0, 0) и (-1, 0)
  writeWorld(worldDir, { mods: [[1, 40, 1, 'stone'], [-600, 40, 5, 'planks']] });
  const region = path.join(worldDir, 'r.0.0.bin');
  fs.copyFileSync(region, `${region}.bak1`);
  const bytes = fs.readFileSync(region);
  bytes[bytes.length - 6] ^= 0xff; // испортили один байт
  fs.writeFileSync(region, bytes);

  const s = await startServer({ dir, seed: null, storage: { read: FAST_READ } });
  cleanups.push(() => s.stop());
  assert.equal(s.world.get(1, 40, 1), STONE);
  assert.equal(s.world.get(-600, 40, 5), PLANKS);
  assert.equal(s.server.warnings.length, 1);
  assert.match(s.server.warnings[0], /r\.0\.0\.bin.*восстановлена из резервной копии r\.0\.0\.bin\.bak1/);
  assert.equal(files(worldDir).filter((f) => f.startsWith('r.0.0.bin.broken-')).length, 1);
  assert.doesNotThrow(() => decodeRegion(fs.readFileSync(region)));
});

test('битый регион без копий — эта часть мира пропала, хост предупреждён, остальное работает', async (t) => {
  const cleanups = [];
  const dir = tempDir(t, cleanups);
  const worldDir = path.join(dir, 'world');
  writeWorld(worldDir, { mods: [[1, 40, 1, 'stone'], [-600, 40, 5, 'planks']] });
  fs.writeFileSync(path.join(worldDir, 'r.0.0.bin'), 'KBRG мусор');

  const s = await startServer({ dir, seed: null, storage: { read: FAST_READ } });
  cleanups.push(() => s.stop());
  assert.notEqual(s.world.get(1, 40, 1), STONE);
  assert.equal(s.world.get(-600, 40, 5), PLANKS);
  assert.match(s.server.warnings[0], /r\.0\.0\.bin\) испорчена, целых резервных копий нет/);
  assert.equal(files(worldDir).filter((f) => f.startsWith('r.0.0.bin.broken-')).length, 1);
});

test('save() во время stop(): на диске последние изменения, временных файлов не остаётся', async (t) => {
  const cleanups = [];
  const dir = tempDir(t, cleanups);
  const s = await startServer({ dir });
  cleanups.push(() => s.stop());
  const w = s.world;
  w.set(3, 50, 3, STONE);
  const pending = w.save(); // идёт фоновое сохранение
  w.set(4, 50, 4, STONE);   // а мир уже снова изменился
  w.set(-700, 50, 4, PLANKS); // и в другом регионе
  const saved = await s.server.stop();
  await pending;

  assert.equal(saved, true);
  const again = reload(s.worldDir);
  assert.equal(again.get(3, 50, 3), STONE);
  assert.equal(again.get(4, 50, 4), STONE);
  assert.equal(again.get(-700, 50, 4), PLANKS);
  assert.deepEqual(files(s.worldDir).filter((f) => f.endsWith('.tmp')), []);
});

test('200 сохранений подряд: файлы на диске всегда целые, в конце — всё', async (t) => {
  const cleanups = [];
  const dir = tempDir(t, cleanups);
  const s = await startServer({ dir });
  cleanups.push(() => s.stop());
  const w = s.world;
  const region = path.join(s.worldDir, 'r.0.0.bin');

  for (let i = 0; i < 200; i++) {
    w.set(i, 50, 7, STONE);
    const p = w.save();
    if (i % 10 === 5) w.saveSync(); // вклинивается синхронное сохранение (как при сбое)
    assert.equal(typeof json(s.levelFile).seed, 'number', `level.json во время сохранения ${i}`);
    if (fs.existsSync(region)) assert.doesNotThrow(() => decodeRegion(fs.readFileSync(region)), `регион во время сохранения ${i}`);
    assert.equal(await p, true);
    assert.equal(decodeRegion(fs.readFileSync(region)).length, i + 1, `регион после сохранения ${i}`);
  }
  assert.deepEqual(files(s.worldDir).filter((f) => f.endsWith('.tmp')), []);
  // Копии не сдвигаются на каждом сохранении (проверяем до повторной загрузки — она сама делает копию)
  assert.deepEqual(files(s.worldDir).filter((f) => f.includes('.bak2')), []);
  const again = reload(s.worldDir);
  for (let i = 0; i < 200; i++) assert.equal(again.get(i, 50, 7), STONE, `блок ${i}`);
});

test('резервные копии делаются при загрузке, но не на каждом сохранении', async (t) => {
  const cleanups = [];
  const dir = tempDir(t, cleanups);
  const worldDir = path.join(dir, 'world');
  writeWorld(worldDir, { mods: [[2, 40, 2, 'planks']] });
  const level = path.join(worldDir, 'level.json'), region = path.join(worldDir, 'r.0.0.bin');
  const levelBefore = fs.readFileSync(level), regionBefore = fs.readFileSync(region);

  const s = await startServer({ dir, seed: null });
  cleanups.push(() => s.stop());
  assert.deepEqual(fs.readFileSync(`${level}.bak1`), levelBefore);
  assert.deepEqual(fs.readFileSync(`${region}.bak1`), regionBefore);
  s.world.set(5, 50, 5, STONE);
  await s.world.save();
  s.world.set(6, 50, 6, STONE);
  await s.world.save();
  assert.ok(!fs.existsSync(`${level}.bak2`));
  assert.ok(!fs.existsSync(`${region}.bak2`));
  assert.deepEqual(fs.readFileSync(`${region}.bak1`), regionBefore);
});

test('сохраняются только изменённые регионы', async (t) => {
  const cleanups = [];
  const dir = tempDir(t, cleanups);
  const worldDir = path.join(dir, 'world');
  writeWorld(worldDir, { mods: [[2, 40, 2, 'planks'], [-600, 40, 2, 'planks']] });
  const s = await startServer({ dir, seed: null });
  cleanups.push(() => s.stop());
  const other = path.join(worldDir, 'r.-2.0.bin');
  const mtime = fs.statSync(other).mtimeMs;
  s.world.set(5, 50, 5, STONE); // меняем только регион (0, 0)
  await s.world.save();
  assert.equal(fs.statSync(other).mtimeMs, mtime);
  assert.equal(decodeRegion(fs.readFileSync(path.join(worldDir, 'r.0.0.bin'))).length, 2);
});

test('предел изменений: лишний блок откатывается у автора и не рассылается остальным', async (t) => {
  const s = await startServer({ maxMods: 2 });
  t.after(() => s.stop());
  const a = await s.join('Алиса');
  const b = await s.join('Боб');
  const g = groundNearSpawn(s.world);
  const cells = [[g.x, g.y + 1, g.z], [g.x, g.y + 2, g.z], [g.x, g.y + 3, g.z]];

  for (const c of cells.slice(0, 2)) {
    a.send({ type: 'set', x: c[0], y: c[1], z: c[2], b: 'stone' });
    assert.equal((await b.waitFor('block', at(...c))).b, 'stone');
  }
  a.send({ type: 'set', x: cells[2][0], y: cells[2][1], z: cells[2][2], b: 'stone' });
  assert.equal((await a.waitFor('block', at(...cells[2]))).b, 'air');
  await a.waitFor('chat', (m) => m.system && /слишком много изменений/.test(m.text));
  await b.expectNone('block', at(...cells[2]));
  assert.equal(s.world.get(...cells[2]), AIR);
  assert.equal(s.world.modCount, 2);

  // Блок вернулся к сгенерированному виду — запись удалена, место освободилось
  a.send({ type: 'set', x: cells[1][0], y: cells[1][1], z: cells[1][2], b: 'air' });
  await b.waitFor('block', at(...cells[1]));
  assert.equal(s.world.modCount, 1);
  a.send({ type: 'set', x: cells[1][0], y: cells[1][1], z: cells[1][2], b: 'glass' });
  assert.equal((await b.waitFor('block', at(...cells[1]))).b, 'glass');
});

test('setMany: несколько изменений — все или ни одного', async (t) => {
  const s = await startServer({ maxMods: 1 });
  t.after(() => s.stop());
  const w = s.world;
  assert.equal(w.setMany([[1, 60, 1, STONE], [2, 60, 2, STONE]]), false);
  assert.equal(w.get(1, 60, 1), AIR);
  assert.equal(w.modCount, 0);
  assert.equal(w.setMany([[1, 60, 1, STONE], [1, 60, 1, STONE]]), true); // одна и та же клетка — одна запись
  assert.equal(w.modCount, 1);
  assert.equal(w.setMany([[1, 60, 1, AIR], [2, 60, 2, STONE]]), true);   // одну освобождаем, одну занимаем
  assert.equal(w.get(2, 60, 2), STONE);
});

test('ошибка сохранения: событие для хоста один раз, потом «снова сохраняется»', async (t) => {
  const cleanups = [];
  const dir = tempDir(t, cleanups);
  const s = await startServer({ dir, storage: { safe: FAST_SAFE } });
  cleanups.push(() => s.stop());
  const level = s.levelFile;

  // level.json подменён папкой — rename на Windows падает (EPERM), на других системах — EISDIR
  fs.rmSync(level);
  fs.mkdirSync(level);
  s.world.set(8, 50, 8, STONE);
  assert.equal(await s.world.save(), false);
  s.world.set(9, 50, 9, STONE);
  assert.equal(await s.world.save(), false);
  const errors = s.events.filter((e) => e.type === 'save-error');
  assert.equal(errors.length, 1); // та же ошибка не повторяется каждые 30 с
  assert.match(errors[0].message, /^Мир не сохраняется: .+\. Что делать: /);
  assert.equal(s.world.dirty, true);

  fs.rmSync(level, { recursive: true });
  assert.equal(await s.world.save(), true);
  assert.deepEqual(s.events.map((e) => e.type), ['save-error', 'save-ok']);
  assert.equal(reload(s.worldDir).get(9, 50, 9), STONE);
});

test('остановка во время фонового сохранения многих регионов — на диске все изменения', async (t) => {
  const cleanups = [];
  const dir = tempDir(t, cleanups);
  const s = await startServer({ dir });
  cleanups.push(() => s.stop());
  const cells = [];
  for (let rx = -2; rx < 2; rx++) for (let rz = -2; rz < 2; rz++) cells.push([rx * 512 + 7, 63, rz * 512 + 7]);
  for (const c of cells) s.world.set(...c, STONE);
  assert.equal(s.world.dirtyRegions.size, 16);
  const pending = s.world.save();   // фоновое сохранение 16 регионов началось
  await s.server.stop();             // и сразу остановка (как закрытие окна)
  // Проверяем сразу: в процессе сервера после stopped следует выход, дописать «потом» будет некому
  const again = reload(s.worldDir);
  assert.deepEqual(cells.filter((c) => again.get(...c) !== STONE), []);
  await pending;
});
