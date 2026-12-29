// Этап 8: звуки — чистая логика (без Web Audio): выбор звука по блоку, громкость, шаги, расстояние,
// миграция настроек; модуль Web Audio без браузера не падает.

import { test } from 'node:test';
import assert from 'node:assert/strict';
import {
  BLOCKS,
  AIR,
  GRASS,
  STONE,
  SAND,
  GLASS,
  PLANKS,
  LOG,
  WATER,
  BEDROCK,
  GRAVEL,
  LEAVES,
  CACTUS,
  DIRT,
  LIQUID,
} from '../game/js/blocks.js';
import {
  materialOf,
  stepSound,
  breakSound,
  placeSound,
  RECIPES,
  volumeToGain,
  distanceGain,
  StepTracker,
  STRIDE,
} from '../game/js/sound-logic.js';
import { normalizeSettings, defaultSettings } from '../game/js/settings.js';
import { readFileSync } from 'node:fs';
import { SoundSystem } from '../game/js/sounds.js';
import { hitSound, soundPan } from '../game/js/sound-logic.js';

test('удар по каждому твёрдому материалу отличается от шага и разрушения', () => {
  for (const { id } of BLOCKS) {
    const hit = hitSound(id);
    if (id === AIR || LIQUID[id]) {
      assert.equal(hit, null);
      continue;
    }
    assert.ok(RECIPES[hit]);
    assert.notDeepEqual(RECIPES[hit], RECIPES[stepSound(id)]);
    assert.notDeepEqual(RECIPES[hit], RECIPES[breakSound(id)]);
  }
});

test('панорама поворачивается вместе с камерой, в центре нет деления на ноль', () => {
  const camera = { position: { x: 2, y: 3, z: 4 }, matrixWorld: { elements: [1, 0, 0] } };
  assert.equal(soundPan(camera, 2, 3, 4), 0);
  assert.ok(soundPan(camera, 6, 3, 4) > 0);
  camera.matrixWorld.elements = [-1, 0, 0];
  assert.ok(soundPan(camera, 6, 3, 4) < 0);
});

test('каждый дубль в банке WAV содержит звук и отделён от остальных', () => {
  const bank = readFileSync(new URL('../game/audio/effects.wav', import.meta.url));
  assert.equal(bank.toString('ascii', 0, 4), 'RIFF');
  assert.equal(bank.toString('ascii', 8, 12), 'WAVE');
  assert.equal(bank.toString('ascii', 36, 40), 'data');
  assert.equal(bank.readUInt16LE(20), 1);
  assert.equal(bank.readUInt16LE(22), 1);
  assert.equal(bank.readUInt16LE(34), 16);
  const rate = bank.readUInt32LE(24);
  const clips = [];
  for (const [name, takes] of Object.entries(RECIPES)) {
    assert.ok(takes.length >= (/^(step|hit|place|break):/.test(name) ? 2 : 1), name);
    for (const [offset, duration] of takes) {
      assert.ok(duration > 0 && duration <= 5, name);
      if (name === 'wind') assert.ok(duration > 0.8);
      if (name === 'rain' || name === 'rainWood') assert.equal(duration, 1.28);
      if (name === 'boil') assert.equal(duration, 1.14);
      // При самом медленном воспроизведении глоток заканчивается до следующего.
      if (name === 'drink') assert.ok(duration / 0.98 < 0.4);
      const start = 44 + 2 * Math.round(offset * rate),
        end = start + 2 * Math.round(duration * rate);
      assert.ok(start >= 44 && end <= bank.length, name);
      clips.push([start, end]);
      let peak = 0;
      for (let i = start; i < end; i += 2) peak = Math.max(peak, Math.abs(bank.readInt16LE(i)));
      assert.ok(peak > 100 && peak < 32000, name);
      assert.equal(bank.readInt16LE(start), 0, name);
      assert.equal(bank.readInt16LE(end - 2), 0, name);
    }
  }
  clips.sort((a, b) => a[0] - b[0]);
  for (let i = 1; i < clips.length; i++) assert.ok(clips[i - 1][1] < clips[i][0]);
});

test('звук выбирается по материалу блока; для каждого блока есть рецепт', () => {
  assert.equal(stepSound(GRASS), 'step:grass');
  assert.equal(stepSound(STONE), 'step:stone');
  assert.equal(stepSound(BEDROCK), 'step:stone');
  assert.equal(stepSound(PLANKS), 'step:wood');
  assert.equal(stepSound(LOG), 'step:wood');
  assert.equal(breakSound(GLASS), 'break:glass');
  assert.equal(placeSound(SAND), 'place:sand');
  assert.equal(breakSound(WATER), 'splash');
  assert.equal(stepSound(AIR), null);
  assert.equal(stepSound(WATER), null);
  assert.equal(stepSound(-1), null); // чанк не загружен
  assert.equal(stepSound(BLOCKS.length), null); // нет такого блока
  for (const b of BLOCKS) {
    if (b.id === AIR || LIQUID[b.id]) continue; // вода любого вида (и родниковая) — без шагов
    for (const name of [stepSound(b.id), breakSound(b.id), placeSound(b.id)]) {
      assert.ok(RECIPES[name], `${b.name}: нет рецепта ${name}`);
    }
  }
  for (const id of [GRASS, DIRT, STONE, SAND, GRAVEL, LOG, LEAVES, GLASS, CACTUS]) assert.ok(materialOf(id));
  for (const name of ['jump', 'land', 'splash', 'swim', 'hurt']) assert.ok(RECIPES[name], name);
});

test('громкость: кривая «на слух», границы и мусор', () => {
  assert.equal(volumeToGain(0), 0);
  assert.equal(volumeToGain(1), 1);
  assert.equal(volumeToGain(0.5), 0.25);
  assert.equal(volumeToGain(2), 1);
  assert.equal(volumeToGain(-1), 0);
  assert.equal(volumeToGain(NaN), 0);
  assert.equal(volumeToGain(undefined), 0);
});

test('чужие звуки тише с расстоянием, дальше 16 блоков — тишина', () => {
  assert.equal(distanceGain(0), 1);
  assert.ok(distanceGain(4) > distanceGain(8));
  assert.ok(distanceGain(8) > 0);
  assert.equal(distanceGain(16), 0);
  assert.equal(distanceGain(100), 0);
  assert.equal(distanceGain(NaN), 0);
});

test('шаги: по пройденному пути на земле; в воздухе, в полёте и в воде — нет; подкрадывание тише', () => {
  const walk = (tracker, meters, state, dt = 0.05, speed = 4.3) => {
    const out = [];
    for (let d = 0; d < meters; d += speed * dt) {
      const r = tracker.update(speed * dt, state);
      if (r) out.push(r);
    }
    return out;
  };
  const ground = { onGround: true, flying: false, inWater: false, sneaking: false };
  const steps = walk(new StepTracker(), 17, ground);
  assert.ok(Math.abs(steps.length - 17 / STRIDE) <= 1.5, `шагов ${steps.length}`);
  assert.ok(steps.every((s) => s.volume === 1));
  assert.equal(walk(new StepTracker(), 17, { ...ground, onGround: false }).length, 0);
  assert.equal(walk(new StepTracker(), 17, { ...ground, flying: true }).length, 0);
  assert.equal(walk(new StepTracker(), 17, { ...ground, inWater: true }).length, 0);
  const sneak = walk(new StepTracker(), 5, { ...ground, sneaking: true }, 0.05, 1.3);
  assert.ok(sneak.length >= 2 && sneak.every((s) => s.volume < 0.5));
  assert.equal(new StepTracker().update(0, ground), null); // стоит на месте
  const t = new StepTracker();
  assert.ok(t.update(40, ground)); // рывок (откат сервера) — один шаг,
  assert.equal(t.update(0.1, ground), null); // а не очередь шагов
});

test('настройки: старые без громкости загружаются, неверная громкость — по умолчанию', () => {
  const old = { nick: 'Алиса', radius: 9, sensitivity: 1.5, fps: 144, port: 25570 }; // версия до этапа 8
  const s = normalizeSettings(old, false);
  const d = defaultSettings(false);
  assert.deepEqual(s, {
    ...old,
    binds: d.binds,
    ambient: d.ambient,
    rain: d.rain,
    volume: d.volume,
    clouds: d.clouds,
    graphics: d.graphics,
    pauseOnFocus: d.pauseOnFocus,
    minimap: d.minimap,
    minimapZoom: d.minimapZoom,
    speedEffect: d.speedEffect,
  });
  assert.equal(defaultSettings(false).volume, 0.7);
  assert.equal(normalizeSettings({ ...old, volume: 0.3 }, false).volume, 0.3);
  assert.equal(normalizeSettings({ ...old, volume: 0 }, false).volume, 0); // «без звука» — допустимо
  for (const bad of [5, -1, 'громко', null, NaN])
    assert.equal(normalizeSettings({ ...old, volume: bad }, false).volume, 0.7);
  assert.deepEqual(normalizeSettings(null, true), defaultSettings(true));
  assert.deepEqual(normalizeSettings('мусор', false), defaultSettings(false));
});

test('SoundSystem без Web Audio (Node) не падает и молчит', () => {
  const s = new SoundSystem(0.7);
  assert.equal(s.supported, false);
  assert.equal(s.play('jump'), false);
  s.setVolume(0.2);
  s.dispose();
});

test('загрузка один раз, чередование дублей, ограничение голосов и остановка взмаха', async () => {
  const sources = [],
    wakes = [],
    bank = {};
  let loads = 0,
    decodes = 0;
  const node = () => ({
    connect(to) {
      return to;
    },
    disconnect() {},
  });
  class Context {
    state = 'running';
    currentTime = 0;
    createGain() {
      return { ...node(), gain: { setTargetAtTime() {} } };
    }
    createBufferSource() {
      const src = {
        ...node(),
        playbackRate: {},
        start(t, start, length) {
          this.take = [start, length];
        },
        stop() {
          this.stopped = true;
        },
      };
      sources.push(src);
      return src;
    }
    decodeAudioData() {
      decodes++;
      return bank;
    }
    close() {}
  }
  const saved = globalThis.window;
  globalThis.window = {
    AudioContext: Context,
    addEventListener(type, fn) {
      wakes.push(fn);
    },
    async fetch() {
      loads++;
      return {
        ok: true,
        async arrayBuffer() {
          return new ArrayBuffer(2);
        },
      };
    },
  };
  try {
    const s = new SoundSystem();
    wakes[0]();
    wakes[1]();
    assert.equal(s.play('step:grass'), false);
    await s.ready;
    assert.equal(loads, 1);
    assert.equal(decodes, 1);
    for (const [name, takes] of Object.entries(RECIPES)) {
      let previous;
      for (let i = 0; i < 5; i++) {
        s.ctx.currentTime += 0.5;
        assert.equal(s.play(name), true, name);
        assert.equal(s.play(name), false);
        const src = sources.at(-1);
        assert.equal(src.buffer, bank);
        assert.ok(
          takes.some(([a, b]) => a === src.take[0] && b === src.take[1]),
          name,
        );
        if (takes.length > 1) assert.notDeepEqual(src.take, previous, name);
        previous = src.take;
        src.onended();
      }
    }
    for (let i = 0; i < 7; i++) {
      s.ctx.currentTime += 0.3;
      assert.ok(s.play('rain'));
    }
    s.ctx.currentTime += 0.3;
    assert.equal(s.play('rain'), false);
    assert.ok(s.play('step:wood'));
    assert.equal(s.voices, 8);
    for (const src of sources.slice(-8)) src.onended();
    assert.equal(s.weatherVoices, 0);
    const stop = s.playSwordSpin(0.8);
    stop();
    for (const src of sources.slice(-2)) {
      assert.ok(src.stopped);
      src.onended();
    }
    assert.equal(s.voices, 0);
    s.dispose();
    assert.equal(s.bank, null);
  } finally {
    globalThis.window = saved;
  }
});
