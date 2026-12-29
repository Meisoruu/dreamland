// Предел сообщений: быстрый компьютер при входе в большой мир не отключается, настоящий флуд — отключается
import { test } from 'node:test';
import assert from 'node:assert/strict';
import * as THREE from 'three';
import { World } from '../game/js/world.js';
import { startServer, waitUntil, sleep, TEST_SEED } from './helpers.mjs';

test('вход в мир: сотни запросов чанков подряд и накопившиеся сообщения — не флуд', async (t) => {
  const s = await startServer();
  t.after(() => s.stop());
  const a = await s.join('Хозяин'), me = s.session(a), cx = Math.floor(me.x / 16), cz = Math.floor(me.z / 16);
  let n = 0;
  for (let x = -13; x <= 13; x++) for (let z = -13; z <= 13; z++) { a.send({ type: 'chunks', list: [[cx + x, cz + z]] }); n++; }
  assert.equal(n, 729);
  await waitUntil(() => me.loaded.size > 400, 15000, 'чанки');
  await sleep(200);
  assert.ok(s.session(a), 'игрок остался в игре');
});

test('флуд без конца — отключение', async (t) => {
  const s = await startServer();
  t.after(() => s.stop());
  const a = await s.join('Флудер');
  for (let i = 0; i < 3000; i++) a.send({ type: 'ping', t: i, rtt: 0 });
  await waitUntil(() => !s.session(a), 5000, 'отключение');
});

test('клиент копит запросы чанков и шлёт их пачкой, а не по одному за кадр', async () => {
  const world = new World(new THREE.Scene(), TEST_SEED, null, 3, { workers: false }), sent = [];
  world.onNeed = (list) => sent.push(list.length);
  const t0 = performance.now();
  let frames = 0;
  while (performance.now() - t0 < 400) { world.update(0.5, 0.5, 1); frames++; await sleep(0); } // короткие кадры: чанк-другой за раз
  await sleep(60);
  world.update(0.5, 0.5, 1);
  assert.ok(sent.length <= 11, `сообщений ${sent.length}, кадров ${frames}`);
  assert.equal(sent.reduce((a, b) => a + b, 0), world.chunks.size - world.need.length);
  assert.ok(world.need.length <= 1 || performance.now() - world.askedAt < 50);
  world.dispose?.();
});
