// Этап 3: изменения мира по чанкам, рассылка только тем, у кого чанк загружен, миграция старого формата,
// замеры на большом мире.

import { test } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { monitorEventLoopDelay } from 'node:perf_hooks';
import { startServer, makeTempDir, removeDir, writeWorld, writeLegacyWorld, groundNearSpawn, sleep, TEST_SEED } from './helpers.mjs';
import { WorldStore } from '../server/world-store.mjs';
import { STONE, PLANKS, BLOCK_BY_NAME, PLACEABLE, BLOCKS } from '../game/js/blocks.js';

const at = (x, y, z) => (m) => m.x === x && m.y === y && m.z === z;
const index = (x, y, z) => (y << 8) | ((z & 15) << 4) | (x & 15);

function tempDir(t, cleanups = []) {
  const dir = makeTempDir();
  t.after(async () => {
    for (const fn of cleanups) await fn();
    removeDir(dir);
  });
  return dir;
}

// Случайные, но повторяемые изменения: n штук в квадрате ±half, без повторов клеток
function syntheticMods(n, half, names = ['stone']) {
  let seed = 1;
  const rnd = () => ((seed = (Math.imul(seed, 1103515245) + 12345) >>> 0) / 2 ** 32);
  const seen = new Set(), out = [];
  while (out.length < n) {
    const x = Math.floor(rnd() * half * 2) - half, z = Math.floor(rnd() * half * 2) - half, y = 2 + Math.floor(rnd() * 60);
    const k = `${x},${y},${z}`;
    if (seen.has(k)) continue;
    seen.add(k);
    out.push([x, y, z, names[out.length % names.length]]);
  }
  return out;
}

test('миграция: старый файл переводится в папку, всё на месте, старый файл сохранён', async (t) => {
  const cleanups = [];
  const dir = tempDir(t, cleanups);
  const names = [...PLACEABLE].map((id) => BLOCKS[id].name);
  const list = syntheticMods(5000, 700, names); // несколько регионов, есть отрицательные координаты
  const mods = Object.fromEntries(list.map(([x, y, z, name]) => [`${x},${y},${z}`, name]));
  const players = { Алиса: { x: 1.5, y: 40, z: -2.25 }, Боб: { x: -300, y: 20, z: 400 } };
  const legacy = path.join(dir, 'world.json');
  writeLegacyWorld(legacy, { seed: 777, time: 123.4, mods, players });
  const original = fs.readFileSync(legacy, 'utf8');

  const s = await startServer({ dir, seed: null });
  cleanups.push(() => s.stop());
  const check = (w) => {
    assert.equal(w.loaded, true);
    assert.equal(w.seed, 777);
    assert.equal(w.time, 123.4);
    assert.equal(w.modCount, 5000);
    for (const [x, y, z, name] of list) assert.equal(w.get(x, y, z), BLOCK_BY_NAME.get(name), `${x},${y},${z}`);
    assert.deepEqual(Object.fromEntries(w.players), players);
  };
  check(s.world);
  assert.ok(!fs.existsSync(legacy));
  assert.equal(fs.readFileSync(path.join(dir, 'world.old-format.json'), 'utf8'), original);
  const regions = fs.readdirSync(s.worldDir).filter((f) => /^r\..*\.bin$/.test(f));
  assert.ok(regions.length >= 4, `регионов: ${regions.length}`);

  // Следующий запуск — уже из папки, без повторной миграции
  await s.stop();
  check(new WorldStore(s.worldDir, { log: () => {} }));
});

test('миграция битого старого файла — из его резервной копии', async (t) => {
  const cleanups = [];
  const dir = tempDir(t, cleanups);
  const legacy = path.join(dir, 'world.json');
  writeLegacyWorld(`${legacy}.bak1`, { seed: 555, mods: { '3,40,3': 'planks' } });
  fs.writeFileSync(legacy, '{"seed": 5, обрыв');
  const s = await startServer({ dir, seed: null, storage: { read: { attempts: 1, delay: 0 } } });
  cleanups.push(() => s.stop());
  assert.equal(s.world.seed, 555);
  assert.equal(s.world.get(3, 40, 3), PLANKS);
  assert.match(s.server.warnings[0], /восстановлен из резервной копии world\.json\.bak1/);
  assert.ok(fs.existsSync(path.join(dir, 'world.old-format.json')));
});

test('welcome без изменений мира; изменения приходят по запросу чанков, компактно', async (t) => {
  const dir = makeTempDir();
  const worldDir = path.join(dir, 'world');
  writeWorld(worldDir, { mods: [[5, 50, 5, 'stone'], [6, 50, 5, 'planks'], [-1, 50, -1, 'glass']] });
  const s = await startServer({ dir, seed: null });
  t.after(async () => { await s.stop(); removeDir(dir); });

  const a = await s.join('Алиса', { load: 0 });
  assert.equal(a.welcome.mods, undefined);
  const chunks = await a.chunks([[0, 0], [-1, -1], [3, 3]]);
  assert.deepEqual([...chunks.get('0,0')].sort(), [[index(5, 50, 5), STONE], [index(6, 50, 5), PLANKS]].sort());
  assert.equal(chunks.get('-1,-1').get(index(-1, 50, -1)), BLOCK_BY_NAME.get('glass'));
  assert.equal(chunks.get('3,3').size, 0);
  assert.ok(a.sizes.chunk < 60, `пустой чанк: ${a.sizes.chunk} байт`);
});

test('запросы чанков: не больше 64 за раз, далёкие и неверные пропускаются', async (t) => {
  const s = await startServer();
  t.after(() => s.stop());
  const a = await s.join('Алиса', { load: 0 });
  const pcx = Math.floor(s.spawn.x / 16), pcz = Math.floor(s.spawn.z / 16);

  const list = [];
  for (let i = 0; i < 100; i++) list.push([pcx - 5 + (i % 10), pcz - 5 + Math.floor(i / 10)]);
  a.send({ type: 'chunks', list });
  for (const [cx, cz] of list.slice(0, 64)) await a.waitFor('chunk', (m) => m.cx === cx && m.cz === cz);
  await a.expectNone('chunk', () => true, 300);

  a.send({ type: 'chunks', list: [[pcx + 30, pcz], 'мусор', [1], [1.5, 2], null, [99999, 0], [pcx, pcz]] });
  await a.waitFor('chunk', (m) => m.cx === pcx && m.cz === pcz);
  await a.expectNone('chunk', () => true, 300);

  a.send({ type: 'chunks', list: 'не список' });
  a.send({ type: 'chunks' });
  await a.expectNone('chunk', () => true, 200);
});

test('block и fall — только тем, у кого чанк загружен; загрузившему — уже с изменением', async (t) => {
  const s = await startServer();
  t.after(() => s.stop());
  const a = await s.join('Алиса');
  const b = await s.join('Боб', { load: 0 }); // чанки ещё не запрашивал
  const g = groundNearSpawn(s.world);
  const cx = Math.floor(g.x / 16), cz = Math.floor(g.z / 16);

  a.send({ type: 'set', x: g.x, y: g.y + 1, z: g.z, b: 'stone' });
  await a.waitFor('block', at(g.x, g.y + 1, g.z));
  await b.expectNone('block', () => true, 300);

  // Запросил чанк — изменение пришло в ответе, дальше — отдельными block
  assert.equal(await b.modAt(g.x, g.y + 1, g.z), STONE);
  a.send({ type: 'set', x: g.x, y: g.y + 2, z: g.z, b: 'sand' });
  assert.equal((await b.waitFor('block', at(g.x, g.y + 2, g.z))).b, 'sand');
  a.send({ type: 'set', x: g.x, y: g.y + 1, z: g.z, b: 'air' });
  await b.waitFor('block', at(g.x, g.y + 1, g.z));
  assert.equal((await b.waitFor('fall')).to, g.y + 1);
  assert.ok(s.server.sessions.get(b.id).loaded.has(((cx + 2048) << 12) | (cz + 2048)));
});

test('блоки до и после перезапуска — новый клиент получает их в нужных чанках', async (t) => {
  const dir = makeTempDir();
  let s1 = null, s2 = null;
  t.after(async () => { await s1?.stop(); await s2?.stop(); removeDir(dir); });

  s1 = await startServer({ dir });
  const a = await s1.join('Алиса', { load: 2 });
  const g = groundNearSpawn(s1.world);
  const placed = [[g.x, g.y + 1, g.z, 'planks'], [g.x + 17, 60, g.z, 'glass'], [g.x - 17, 61, g.z - 17, 'stone']];
  for (const [x, y, z, b] of placed) {
    a.send({ type: 'set', x, y, z, b });
    await a.waitFor('block', at(x, y, z));
  }
  // Блоки в воздухе дальше руки не ставятся — для дальних чанков меняем мир напрямую, как сделал бы игрок рядом
  s1.world.set(g.x + 17, 60, g.z, BLOCK_BY_NAME.get('glass'));
  s1.world.set(g.x - 17, 61, g.z - 17, STONE);
  await s1.stop();

  s2 = await startServer({ dir });
  const b = await s2.join('Боб', { load: 0 });
  b.send({ type: 'set', x: g.x, y: g.y + 2, z: g.z, b: 'stone' }); // после перезапуска (чанк ещё не загружен — придёт с ответом)
  await sleep(200);
  for (const [x, y, z, name] of [...placed, [g.x, g.y + 2, g.z, 'stone']]) {
    assert.equal(await b.modAt(x, y, z), BLOCK_BY_NAME.get(name), `${name} в ${x},${y},${z}`);
  }
});

test('мир с 300 000 изменений: маленький welcome, быстрый вход, сохранение не замораживает сервер', async (t) => {
  const dir = makeTempDir();
  const worldDir = path.join(dir, 'world');
  const mods = syntheticMods(300_000, 1024);
  writeWorld(worldDir, { mods });
  const t0 = performance.now();
  const s = await startServer({ dir, seed: null });
  const loadMs = performance.now() - t0;
  t.after(async () => { await s.stop(); removeDir(dir); });
  assert.equal(s.world.modCount, 300_000);

  const t1 = performance.now();
  const a = await s.join('Алиса', { load: 0 });
  const joinMs = performance.now() - t1;
  assert.ok(a.sizes.welcome < 10 * 1024, `welcome ${a.sizes.welcome} байт`);
  assert.ok(joinMs < 1000, `вход ${joinMs.toFixed(0)} мс`);

  // Меняем по блоку в каждом регионе — автосохранение пишет все 16 регионов
  for (let rx = -2; rx < 2; rx++) for (let rz = -2; rz < 2; rz++) s.world.set(rx * 512 + 3, 63, rz * 512 + 3, STONE);
  assert.equal(s.world.dirtyRegions.size, 16);
  const h = monitorEventLoopDelay({ resolution: 5 });
  h.enable();
  const t2 = performance.now();
  assert.equal(await s.world.save(), true);
  const saveMs = performance.now() - t2;
  h.disable();
  const maxDelay = h.max / 1e6;
  const t3 = performance.now();
  for (let rx = -2; rx < 2; rx++) for (let rz = -2; rz < 2; rz++) s.world.set(rx * 512 + 4, 63, rz * 512 + 4, STONE);
  s.world.saveSync();
  const syncMs = performance.now() - t3;
  t.diagnostic(`загрузка ${loadMs.toFixed(0)} мс · welcome ${a.sizes.welcome} Б · вход ${joinMs.toFixed(0)} мс · автосохранение 16 регионов ${saveMs.toFixed(0)} мс, худшая задержка event loop ${maxDelay.toFixed(1)} мс · синхронное сохранение ${syncMs.toFixed(0)} мс`);
  assert.ok(maxDelay < 50, `худшая задержка event loop ${maxDelay.toFixed(1)} мс`);
});
