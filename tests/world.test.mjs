// Этап 4: мир на клиенте с воркерами. Вместо настоящих воркеров — управляемый пул, который выполняет
// тот же код (генерация по seed, buildChunk) и отдаёт результаты, когда скажет тест.

import { test } from 'node:test';
import assert from 'node:assert/strict';
import * as THREE from 'three';
import { World } from '../game/js/world.js';
import { Generator } from '../game/js/worldgen.js';
import { BIG_SIZE, fillBig, buildChunk } from '../game/js/mesh-core.js';
import { GLASS, STONE } from '../game/js/blocks.js';

const SEED = 12345;

class FakePool {
  constructor() {
    this.failed = false;
    this.jobs = []; // { msg, resolve, reject }
    this.gen = new Generator(SEED);
  }

  get available() {
    return !this.failed;
  }

  get size() {
    return this.failed ? 0 : 2;
  }

  run(msg) {
    if (this.failed) return Promise.reject(new Error('отказ'));
    return new Promise((resolve, reject) => this.jobs.push({ msg, resolve, reject }));
  }

  #answer(job) {
    const m = job.msg;
    if (m.op === 'gen') {
      const { data, maxY } = this.gen.generateChunk(m.cx, m.cz);
      job.resolve({ data, maxY });
    } else {
      const big = new Uint16Array(BIG_SIZE);
      job.resolve({ out: buildChunk(big, m.top, fillBig(big, (x, z) => m.area[z * 3 + x], { cx: 1, cz: 1 }), m.cx, m.cz) });
    }
  }

  // Выполнить задачи (все, выбранные условием или первые limit); результаты придут в микрозадачах
  async flush(filter = () => true, limit = Infinity) {
    const now = this.jobs.filter((j) => filter(j.msg)).slice(0, limit);
    this.jobs = this.jobs.filter((j) => !now.includes(j));
    for (const j of now) this.#answer(j);
    await new Promise((r) => setTimeout(r, 0));
    return now.length;
  }

  fail() {
    this.failed = true;
    for (const j of this.jobs.splice(0)) j.reject(new Error('отказ'));
  }

  dispose() {}
}

// Прокрутить кадры: пул отвечает на всё, пока мир не перестанет просить
async function settle(world, pool, frames = 200) {
  for (let i = 0; i < frames; i++) {
    world.update(8, 8, 7);
    const n = await pool.flush();
    if (!n && !world.ready.length && !world.dirty.size && !world.urgent.size) {
      const q = world.queueStats();
      if (!q.gen && !q.mesh) return;
    }
  }
  throw new Error('мир не догрузился');
}

const vertexCount = (c) => ['solid', 'cutout', 'water'].reduce((n, k) => n + (c[k]?.geometry.attributes.position.count ?? 0), 0);
const positions = (c) => ['solid', 'cutout', 'water'].map((k) => Array.from(c[k]?.geometry.attributes.position.array ?? []));

test('с воркерами мир собирается так же, как без них', async () => {
  const pool = new FakePool();
  const a = new World(new THREE.Scene(), SEED, null, 3, { pool });
  const b = new World(new THREE.Scene(), SEED, null, 3, { workers: false });
  await settle(a, pool);
  b.update(8, 8, 10_000);
  for (let i = 0; i < 5; i++) b.update(8, 8, 10_000);
  let compared = 0;
  for (const [key, cb] of b.chunks) {
    if (!cb.meshed) continue;
    const ca = a.chunks.get(key);
    assert.ok(ca?.meshed, `чанк ${key} собран`);
    assert.deepEqual(positions(ca), positions(cb), `чанк ${key}`);
    compared++;
  }
  assert.ok(compared >= 25, `сравнено чанков: ${compared}`);
  a.dispose();
  b.dispose();
});

test('чанк изменился во время сборки — результат выброшен, сборка повторена', async () => {
  const pool = new FakePool();
  const w = new World(new THREE.Scene(), SEED, null, 2, { pool });
  await settle(w, pool);
  const c = w.getChunk(0, 0);
  const before = vertexCount(c);

  w.setBlock(5, 60, 5, STONE);  // изменение от сервера → в очередь сборки
  w.update(8, 8, 7);           // ушло воркеру
  assert.equal(c.meshing, c.version);
  w.setBlock(6, 60, 5, STONE);  // пока воркер собирал — ещё изменение
  await pool.flush();
  w.update(8, 8, 7);           // устаревший результат не вставлен, чанк снова в очереди
  assert.equal(vertexCount(c), before);
  await settle(w, pool);
  // Оба блока на месте: два камня рядом в воздухе — 10 граней (общая не видна) по 4 вершины
  assert.equal(vertexCount(c), before + 40);
  w.dispose();
});

test('свой блок игрока пересобирается сразу, в этом же кадре', async () => {
  const pool = new FakePool();
  const w = new World(new THREE.Scene(), SEED, null, 2, { pool });
  await settle(w, pool);
  const c = w.getChunk(0, 0);
  const before = vertexCount(c);
  w.setBlock(5, 60, 5, GLASS, { urgent: true });
  w.update(8, 8, 7); // без ответа воркеров
  assert.equal(vertexCount(c), before + 24);
  w.dispose();
});

test('блок на стыке чанков: оба чанка обновляются в одном кадре', async () => {
  const pool = new FakePool();
  const w = new World(new THREE.Scene(), SEED, null, 2, { pool });
  await settle(w, pool);
  const left = w.getChunk(-1, 0), right = w.getChunk(0, 0);
  const geoL = left.solid.geometry, geoR = right.solid.geometry;

  w.setBlock(0, 1, 5, 0); // сломали блок в глубине на краю чанка (0, 0) — у соседа (-1, 0) появляется грань
  w.update(8, 8, 7);     // оба ушли на сборку одной пачкой
  // Воркер ответил только по одному — ничего не вставлено (иначе на миг была бы дыра)
  // Пересобираются и соседи вокруг (свет от изменения расходится до 14 блоков) — все одной пачкой
  assert.ok(pool.jobs.filter((j) => j.msg.op === 'mesh').length >= 2);
  await pool.flush((m) => m.op === 'mesh', 1);
  w.update(8, 8, 7);
  assert.equal(left.solid.geometry, geoL);
  assert.equal(right.solid.geometry, geoR);
  await pool.flush();
  w.update(8, 8, 7);     // пришли оба — вставлены вместе
  assert.notEqual(left.solid.geometry, geoL);
  assert.notEqual(right.solid.geometry, geoR);
  w.dispose();
});

test('ответ для выгруженного чанка игнорируется', async () => {
  const pool = new FakePool();
  const w = new World(new THREE.Scene(), SEED, null, 2, { pool });
  w.update(8, 8, 7);                      // задачи генерации вокруг (0, 0)
  w.update(16 * 40, 8, 7);                // игрок «телепортировался» далеко
  for (let i = 0; i < 60; i++) w.update(16 * 40, 8, 7);
  await pool.flush((m) => m.op === 'gen' && Math.abs(m.cx) < 5);
  w.update(16 * 40, 8, 7);
  assert.equal(w.getChunk(0, 0), undefined);
  w.dispose();
});

test('воркеры отказали — мир достраивается синхронно', async () => {
  const pool = new FakePool();
  const w = new World(new THREE.Scene(), SEED, null, 2, { pool });
  w.update(8, 8, 7);
  w.update(8, 8, 7);
  pool.fail();
  await new Promise((r) => setTimeout(r, 0));
  for (let i = 0; i < 20; i++) w.update(8, 8, 1000);
  assert.ok(w.getChunk(0, 0)?.meshed);
  assert.equal(w.queueStats().workers, 0);
  w.dispose();
});
