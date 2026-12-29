// Этап 11: чистые функции графики — затенение углов (AO), диагональ квадрата, покачивание листвы,
// глубина воды, цвет неба и тумана по времени суток, настройки и выбор качества «Авто».
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { PAD_SIZE, P, buildChunkArrays, cornerAO, splitAlong03, swayWeight } from '../game/js/mesh-core.js';
import { STONE, LOG, LEAVES, WATER, GLASS } from '../game/js/blocks.js';
import {
  palette, skyState, skyColorAt, fogColorAt, cloudColor, sunDirection,
  graphicsFeatures, autoDecide, autoStart, GRAPHICS_MODES,
} from '../game/js/sky-model.js';
import { defaultSettings, normalizeSettings } from '../game/js/settings.js';

// Чанк в буфере с полями (как его заполняет fillPad): блок (x, y, z) чанка лежит в (x+1, y+1, z+1)
const PP = P * P;
function makePad() {
  const pad = new Uint8Array(PAD_SIZE);
  pad.fill(STONE, 0, PP);
  return { pad, set: (x, y, z, id) => { pad[(y + 1) * PP + (z + 1) * P + (x + 1)] = id; } };
}
const TOP = [1, 0.8, 0.6, 0.42]; // яркости верхних граней (shade 1 × AO): у боковых и нижних — другие значения
const near = (a, b) => Math.abs(a - b) < 1e-6;

test('каустика только на дне и стенках у воды, без следов после осушения', () => {
  const { pad, set } = makePad();
  set(4, 5, 4, STONE);
  set(5, 6, 4, STONE);
  set(4, 7, 4, STONE);
  set(4, 6, 4, WATER);
  const wet = buildChunkArrays(pad, 7).solid.submerged;
  assert.equal(wet.filter(v => v > 0).length, 8);
  assert.equal(wet.filter(v => v > 16).length, 6);
  set(4, 6, 4, 0);
  assert.ok(buildChunkArrays(pad, 7).solid.submerged.every(v => v === 0));
});

// Вершины группы: [{ x, y, z, light, aux }]
function vertices(g) {
  const out = [];
  for (let v = 0; v < g.position.length / 3; v++) {
    out.push({
      x: g.position[v * 3], y: g.position[v * 3 + 1], z: g.position[v * 3 + 2],
      light: g.color[v * 3], aux: g.aux ? [g.aux[v * 2], g.aux[v * 2 + 1]] : null,
    });
  }
  return out;
}

test('AO угла: открыт — 3; сосед сбоку или по диагонали — 2; сбоку и по диагонали — 1; две стороны — 0', () => {
  assert.equal(cornerAO(0, 0, 0), 3);
  assert.equal(cornerAO(1, 0, 0), 2);
  assert.equal(cornerAO(0, 1, 0), 2);
  assert.equal(cornerAO(0, 0, 1), 2);
  assert.equal(cornerAO(1, 0, 1), 1);
  assert.equal(cornerAO(0, 1, 1), 1);
  assert.equal(cornerAO(1, 1, 0), 0, 'внутренний угол тёмный, даже если диагональ свободна');
  assert.equal(cornerAO(1, 1, 1), 0);
});

test('диагональ квадрата: тёмный угол никогда не лежит на диагонали (нет «ёлочки»); ровный — как обычно', () => {
  for (let k = 0; k < 4; k++) {
    const ao = [3, 3, 3, 3];
    ao[k] = 0;
    const along03 = splitAlong03(...ao);
    assert.equal(along03, k === 1 || k === 2, `тёмный угол ${k}`);
  }
  assert.equal(splitAlong03(3, 3, 3, 3), false);
  assert.equal(splitAlong03(2, 2, 2, 2), false);
  // Полоса вдоль края (два соседних угла темнее) — любая диагональ даёт одно и то же, берём обычную
  assert.equal(splitAlong03(1, 1, 3, 3), false);
});

test('AO в меше чанка: пол без препятствий светлый; у поставленного блока углы пола темнеют; в углу стен — темнее всего', () => {
  const { pad, set } = makePad();
  for (let z = 0; z < 16; z++) for (let x = 0; x < 16; x++) set(x, 10, z, STONE);
  // Верхние грани пола (у боковых граней на краю чанка другие яркости — их отсекает фильтр по TOP)
  const flat = vertices(buildChunkArrays(pad, 11).solid).filter((v) => v.y === 11 && TOP.some((t) => near(t, v.light)));
  assert.ok(flat.length > 0 && flat.every((v) => v.light === 1), 'ровный пол — без затенения');

  set(5, 11, 5, STONE);       // одиночный блок
  set(10, 11, 10, STONE);     // угол из двух стен: (10,11,10)-(11,11,10) и (10,11,11)
  set(11, 11, 10, STONE);
  set(10, 11, 11, STONE);
  const top = vertices(buildChunkArrays(pad, 11).solid).filter((v) => v.y === 11 && TOP.some((t) => near(t, v.light)));
  const at = (x, z) => top.filter((v) => v.x === x && v.z === z).map((v) => v.light);
  assert.ok(at(5, 5).length && at(5, 5).every((l) => near(l, 0.8)), 'у угла одиночного блока — AO 2');
  assert.ok(at(5, 6).every((l) => near(l, 0.6) || near(l, 0.8)), 'вдоль стены блока — темнее');
  assert.ok(at(11, 11).some((l) => near(l, 0.42)), 'во внутреннем углу двух стен — темнее всего');
  assert.ok(at(1, 1).every((l) => l === 1), 'вдали — без затенения');
});

test('листва: вес покачивания у углов, касающихся ствола и земли, — 0; у свободных — 1; общий угол одинаков у всех граней', () => {
  const { pad, set } = makePad();
  for (let y = 10; y <= 13; y++) set(8, y, 8, LOG);
  for (let x = 6; x <= 10; x++) for (let z = 6; z <= 10; z++) for (let y = 13; y <= 15; y++) if (!(x === 8 && z === 8 && y === 13)) set(x, y, z, LEAVES);
  set(3, 20, 3, LEAVES); // одиночный лист в воздухе
  set(3, 20, 5, GLASS);  // стекло тоже в группе cutout, но не качается
  const cut = vertices(buildChunkArrays(pad, 20).cutout);
  assert.ok(cut.every((v) => v.aux), 'у вершин листвы есть aux');
  const byCorner = new Map();
  for (const v of cut) {
    const k = `${v.x},${v.y},${v.z}`;
    if (!byCorner.has(k)) byCorner.set(k, new Set());
    byCorner.get(k).add(v.aux[0]);
  }
  for (const [k, set2] of byCorner) {
    // стекло (вес 0) не делит углы с листвой в этой сцене, поэтому у каждого угла ровно один вес
    assert.equal(set2.size, 1, `угол ${k}: разные веса у граней — шов разошёлся бы`);
  }
  // Углы листвы, касающиеся ствола (блок 8,13,8 — ствол внутри кроны), неподвижны
  assert.equal(swayWeight(pad, 8, 14, 8), 0, 'верх ствола внутри кроны');
  assert.equal(swayWeight(pad, 9, 13, 9), 0);
  assert.equal(swayWeight(pad, 6, 16, 6), 1, 'верхний угол кроны свободен');
  const lone = cut.filter((v) => v.x >= 3 && v.x <= 4 && v.z >= 3 && v.z <= 4 && v.y >= 20);
  assert.ok(lone.length === 24 && lone.every((v) => v.aux[0] === 1), 'одиночный лист качается целиком');
  const glass = cut.filter((v) => v.z >= 5 && v.z <= 6 && v.x >= 3 && v.x <= 4);
  assert.ok(glass.length && glass.every((v) => v.aux[0] === 0), 'стекло не качается');
});

test('вода: глубина у середины водоёма больше, чем у берега; у стенки — доля берега; поверхность чуть ниже блока', () => {
  const { pad, set } = makePad();
  for (let z = 0; z < 16; z++) for (let x = 0; x < 16; x++) {
    set(x, 5, z, STONE);
    for (let y = 6; y <= 9; y++) set(x, y, z, x === 0 || x === 15 || z === 0 || z === 15 ? STONE : WATER);
  }
  set(7, 6, 7, STONE); // дно у одного столбца выше: там мельче
  set(7, 7, 7, STONE);
  const w = vertices(buildChunkArrays(pad, 9).water);
  const top = w.filter((v) => v.y > 9.5);
  assert.ok(top.length > 0 && top.every((v) => v.y < 10), 'поверхность ниже верха блока');
  const at = (x, z) => top.find((v) => v.x === x && v.z === z).aux;
  assert.ok(near(at(4, 4)[0], 4 / 8) && at(4, 4)[1] === 0, 'середина: 4 блока воды, не берег');
  assert.ok(at(1, 1)[1] > 0, 'у стенки — берег');
  assert.ok(at(1, 1)[0] < at(4, 4)[0], 'у стенки мельче');
  assert.ok(at(7, 7)[0] < at(4, 4)[0], 'над подводной горкой мельче');
});

test('небо по времени суток: днём голубое и светлое, ночью тёмное, на закате тёплый горизонт; зенит темнее горизонта днём', () => {
  const noon = skyState(0.25), night = skyState(0.75), sunset = skyState(0.5);
  const lum = (c) => 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
  assert.ok(noon.zenith[2] > noon.zenith[0] && lum(noon.horizon) > 0.6);
  assert.ok(lum(noon.zenith) < lum(noon.horizon));
  assert.ok(lum(night.zenith) < 0.06 && lum(night.horizon) < 0.1);
  assert.ok(sunset.horizon[0] > sunset.horizon[2] + 0.2, 'горизонт на закате тёплый');
  assert.ok(night.stars > 0.9 && noon.stars === 0 && noon.sunVisible > 0.5 && night.moonVisible > 0.5);
  assert.ok(lum(noon.light) > 0.95 && lum(night.light) < 0.3 && lum(night.light) > 0.15, 'ночью темно, но не в ноль');
  assert.ok(night.cool > 0.9 && noon.cool === 0 && sunset.warm > 0.5 && noon.warm === 0);
  // Солнце на восходе — на востоке (+X), на закате — на западе, в полдень — сверху
  assert.ok(sunDirection(0)[0] > 0.9 && sunDirection(0.5)[0] < -0.9 && sunDirection(0.25)[1] > 0.9);
  // Пасмурно — небо серее и свет тусклее
  const grey = skyState(0.25, 1);
  assert.ok(grey.zenith[2] - grey.zenith[0] < noon.zenith[2] - noon.zenith[0]);
  assert.ok(lum(grey.light) < lum(noon.light));
});

test('цвет неба, тумана, света, облаков и звёзд непрерывен по суткам: нет скачков ни на границах палитры, ни в полночь', () => {
  const dirs = [[0, 1, 0], [1, 0, 0], [-1, 0, 0], [0, 0, 1], [0.6, 0.5, 0.62], [0.7, -0.3, 0.64]].map((d) => {
    const l = Math.hypot(...d);
    return d.map((v) => v / l);
  });
  const sample = (phase) => {
    const s = skyState(phase, 0.5);
    return [...dirs.flatMap((d) => skyColorAt(s, d)), ...s.light, ...cloudColor(phase, 0.5), s.stars, s.sunVisible, s.moonVisible, s.warm, s.cool];
  };
  const N = 8000; // шаг — 1/8000 суток (0.075 с при сутках 10 минут)
  let worst = 0, at = 0;
  let prev = sample(0);
  for (let i = 1; i <= N; i++) {
    const cur = sample(i / N);
    const d = Math.max(...cur.map((v, k) => Math.abs(v - prev[k])));
    if (d > worst) { worst = d; at = i / N; }
    prev = cur;
  }
  assert.ok(worst < 0.01, `наибольший скачок за 1/8000 суток: ${worst.toFixed(4)} (фаза ${at})`);
  // Полночь не особая точка: phase 1 = phase 0
  const a = sample(0), b = sample(1 - 1e-9);
  assert.ok(Math.max(...a.map((v, k) => Math.abs(v - b[k]))) < 1e-6);
  // Границы опорных точек палитры: значения слева и справа совпадают
  for (const h of [-0.4, -0.16, 0.03, 0.22, 0.48]) {
    const l = palette(h - 1e-7), r = palette(h + 1e-7);
    for (const k of ['zenith', 'horizon', 'glow', 'light', 'sun']) {
      assert.ok(Math.max(...l[k].map((v, i) => Math.abs(v - r[k][i]))) < 1e-5, `граница ${h}, ${k}`);
    }
  }
});

test('туман на горизонте совпадает с небом в том же направлении; ниже горизонта — без шва', () => {
  for (let i = 0; i < 300; i++) {
    const phase = (i * 0.618) % 1;
    const s = skyState(phase, (i % 7) / 6);
    const az = i * 2.399;
    const d = [Math.cos(az), 0, Math.sin(az)];
    assert.deepEqual(fogColorAt(s, d), skyColorAt(s, d));
    // Чуть выше и чуть ниже горизонта — почти тот же цвет (дальняя земля в тумане сливается с небом)
    const up = [Math.cos(az) * 0.9999, 0.01, Math.sin(az) * 0.9999], down = [Math.cos(az) * 0.9999, -0.01, Math.sin(az) * 0.9999];
    const diff = Math.max(...fogColorAt(s, down).map((v, k) => Math.abs(v - skyColorAt(s, up)[k])));
    assert.ok(diff < 0.03, `фаза ${phase.toFixed(3)}: шов ${diff}`);
  }
});

test('настройка «Графика»: по умолчанию «Авто»; старые настройки без поля и мусор загружаются', () => {
  assert.equal(defaultSettings(false).graphics, 'auto');
  assert.equal(defaultSettings(true).graphics, 'auto');
  const old = { nick: 'Аня', radius: 6, sensitivity: 1.2, fps: 60, port: 25565, volume: 0.5, clouds: 'simple' };
  const n = normalizeSettings(old, false);
  assert.equal(n.graphics, 'auto');
  assert.equal(n.clouds, 'simple');
  assert.equal(n.radius, 6);
  assert.equal(normalizeSettings({ ...old, graphics: 'ультра' }, false).graphics, 'auto');
  for (const m of GRAPHICS_MODES) assert.equal(normalizeSettings({ ...old, graphics: m }, true).graphics, m);
});

test('уровни графики: низкая — без пост-обработки и покачивания; средняя — с ними; bloom только на высокой и только на ПК', () => {
  assert.deepEqual(graphicsFeatures('low', false), { level: 'low', sway: false, post: false, bloom: false });
  assert.deepEqual(graphicsFeatures('medium', false), { level: 'medium', sway: true, post: true, bloom: false });
  assert.deepEqual(graphicsFeatures('high', false), { level: 'high', sway: true, post: true, bloom: true });
  assert.equal(graphicsFeatures('high', true).bloom, false, 'на телефоне bloom нет');
  assert.equal(graphicsFeatures('что-то', false).level, 'low');
});

test('«Авто»: ПК начинает с высокой и опускается до средней, телефон — со средней до низкой, потом дальность', () => {
  assert.equal(autoStart(false), 'high');
  assert.equal(autoStart(true), 'medium');
  // ПК
  assert.deepEqual(autoDecide({ touch: false, level: 'high', fps: 60, target: 60, radius: 7 }), { level: 'high', radius: null });
  assert.deepEqual(autoDecide({ touch: false, level: 'high', fps: 41, target: 60, radius: 7 }), { level: 'medium', radius: null });
  assert.deepEqual(autoDecide({ touch: false, level: 'medium', fps: 20, target: 60, radius: 7 }), { level: 'medium', radius: null }, 'ниже средней на ПК не опускаемся');
  assert.deepEqual(autoDecide({ touch: false, level: 'high', fps: 29, target: 30, radius: 7 }), { level: 'high', radius: null }, 'лимит 30 FPS — 29 это норма');
  assert.deepEqual(autoDecide({ touch: false, level: 'high', fps: 140, target: 0, radius: 7 }), { level: 'high', radius: null }, 'без лимита цель — 60');
  // Телефон
  assert.deepEqual(autoDecide({ touch: true, level: 'medium', fps: 58, target: 60, radius: 4 }), { level: 'medium', radius: null });
  assert.deepEqual(autoDecide({ touch: true, level: 'medium', fps: 38, target: 60, radius: 4 }), { level: 'medium', radius: null }, '36+ на средней — оставляем');
  assert.deepEqual(autoDecide({ touch: true, level: 'medium', fps: 30, target: 60, radius: 4 }), { level: 'low', radius: null });
  assert.deepEqual(autoDecide({ touch: true, level: 'low', fps: 34, target: 60, radius: 4 }), { level: 'low', radius: null });
  assert.deepEqual(autoDecide({ touch: true, level: 'low', fps: 24, target: 60, radius: 4 }), { level: 'low', radius: 3 }, 'и на низкой тормозит — дальность меньше');
  assert.deepEqual(autoDecide({ touch: true, level: 'low', fps: 24, target: 60, radius: 3 }), { level: 'low', radius: null }, 'меньше 3 не бывает');
});
