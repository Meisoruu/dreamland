// Проверка FPS из меню: счёт кадров, ход проверки, отчёт и временный мир
import { test } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import { createRequire } from 'node:module';
import path from 'node:path';
import { Benchmark, BENCH, summarize, verdict, benchReport } from '../game/js/bench.js';
import { createWorld, listWorlds, worldInfo, createBenchWorld, clearBenchWorld } from '../server/worlds.mjs';
import { makeTempDir, removeDir } from './helpers.mjs';

test('средний FPS — по времени, а худший процент показывает рывки', () => {
  const s = summarize([...Array(198).fill(10), 110, 90], Array(200).fill(4));
  assert.ok(Math.abs(s.fps - 200 / 2.18) < 1e-6);
  assert.equal(s.low, 10); // два худших кадра, в среднем 100 мс
  assert.equal(s.gapMax, 110);
  assert.equal(s.work, 4);
  assert.equal(summarize([]), null);
  assert.match(verdict({ fps: 20, low: 15 }), /тяжело/);
  assert.match(verdict({ fps: 90, low: 12 }), /рывки/);
  assert.match(verdict({ fps: 140, low: 70 }), /плавно/);
});

test('ход проверки: ждёт чанки, осматривается, летит и один раз отдаёт итог', () => {
  const stages = [], done = [];
  let queue = 5;
  const b = new Benchmark({ onStage: (s) => stages.push(s), onDone: (r) => done.push(r) });
  const run = (sec, gap = 20) => { for (let t = 0; t < sec * 1000; t += gap) b.frame(gap, 5, { calls: 300, triangles: 9000 }, () => queue); };
  run(5);
  assert.equal(b.stage, 'settle');
  assert.equal(b.left, null);
  queue = 0;
  run(0.02);
  run(BENCH.look + 0.04); // с запасом на сложение дробей
  assert.deepEqual(stages, ['look', 'fly']);
  run(BENCH.fly + 3, 10);
  assert.equal(done.length, 1);
  assert.equal(Math.round(done[0].look.fps), 50);
  assert.equal(Math.round(done[0].fly.fps), 100);
  const text = benchReport(done[0], { 'Видеокарта': 'Тест' });
  assert.match(text, /Осмотр на месте: средний 50 FPS/);
  assert.match(text, /Видеокарта: Тест/);
  const slow = new Benchmark(); // очередь не пустеет — всё равно начинает
  for (let t = 0; t <= BENCH.settleMax; t += 0.1) slow.frame(100, 5, {}, () => 9);
  assert.equal(slow.stage, 'look');
});

test('в копируемом логе — характеристики компьютера, без его имени', () => {
  const { buildReport, pcSpecs } = createRequire(import.meta.url)('../server/log-report.cjs');
  const specs = pcSpecs([{ size: { width: 1536, height: 864 }, scaleFactor: 1.25, displayFrequency: 144 }]);
  const text = buildReport({ log: '', report: 'Видеокарта: Тест', version: '1', specs });
  for (const s of [os.cpus()[0].model.trim(), /Память: [\d.]+ ГБ, свободно/, 'Экран: 1920×1080, 144 Гц, масштаб 125%', 'Видеокарта: Тест'])
    assert.ok(typeof s === 'string' ? text.includes(s) : s.test(text), String(s));
  assert.ok(!specs.join().includes(os.hostname()));
});

test('временный мир одинаковый, в списке не виден и стирается, свои миры на месте', () => {
  const root = makeTempDir();
  try {
    const mine = createWorld(root, { name: 'Мой' });
    const a = createBenchWorld(root), seed = worldInfo(a.root, a.id).seed;
    const b = createBenchWorld(root);
    assert.equal(worldInfo(b.root, b.id).seed, seed);
    assert.equal(fs.readdirSync(b.root).length, 1);
    assert.deepEqual(listWorlds(root).map((w) => w.id), [mine.id]);
    clearBenchWorld(root);
    clearBenchWorld(root);
    assert.deepEqual(fs.readdirSync(root), [mine.id]);
    assert.ok(fs.existsSync(path.join(root, mine.id, 'level.json')));
  } finally {
    removeDir(root);
  }
});
