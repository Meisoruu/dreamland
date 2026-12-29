// Этап 10: живые облака. Поле облаков и состояние неба — чистые функции (Node, без three).

import { test } from 'node:test';
import assert from 'node:assert/strict';
import {
  CloudField, SkyModel, defaultSky, normalizeSky, cloudColor, worldClock, WIND_DIRS, COVER_PRESETS, COVER_FADE, windName,
  WAKE,
} from '../game/js/cloud-field.js';
import { DAY_LENGTH } from '../game/js/config.js';
import { normalizeSettings, defaultSettings, CLOUD_MODES } from '../game/js/settings.js';
import { CloudGrid, KEYFRAME } from '../game/js/cloud-grid.js';

const grid = (field, f, obstacle, pushers, size = 40, step = 4) => {
  const out = [];
  for (let z = -size; z < size; z += step) for (let x = -size; x < size; x += step) out.push(field.density(x, z, f, obstacle, pushers));
  return out;
};

test('поле облаков детерминировано: те же seed, время и небо — те же облака', () => {
  const sky = defaultSky();
  const a = new CloudField(12345), b = new CloudField(12345), c = new CloudField(777);
  for (const t of [0, 13.5, 600, 12345.6]) {
    assert.deepEqual(grid(a, a.frame(sky, t)), grid(b, b.frame(sky, t)));
  }
  assert.notDeepEqual(grid(a, a.frame(sky, 100)), grid(c, c.frame(sky, 100)));
  const g = grid(a, a.frame(sky, 100));
  assert.ok(g.every((d) => d >= 0 && d <= 1));
  assert.ok(g.some((d) => d > 0.5) && g.some((d) => d < 0.1), 'есть и облака, и просветы');
});

test('облака дрейфуют по ветру и непрерывны во времени', () => {
  const f = new CloudField(4242);
  const sky = defaultSky();
  // За 0.05 с облака почти не меняются, за 60 с — уезжают
  const g0 = grid(f, f.frame(sky, 1000)), g1 = grid(f, f.frame(sky, 1000.05)), g2 = grid(f, f.frame(sky, 1060));
  const diff = (a, b) => a.reduce((s, v, i) => s + Math.abs(v - b[i]), 0) / a.length;
  assert.ok(diff(g0, g1) < 0.01, `за 0.05 с: ${diff(g0, g1)}`);
  assert.ok(diff(g0, g2) > 0.05, `за 60 с: ${diff(g0, g2)}`);
  const [wx, wz] = f.sky.wind(sky, 1000);
  assert.ok(Math.hypot(wx, wz) > 1 && Math.hypot(wx, wz) < 9, `ветер ${Math.hypot(wx, wz)}`);
});

test('/wind и /clouds: положение облаков без скачка, облачность переходит плавно', () => {
  const m = new SkyModel(99);
  let sky = defaultSky();
  const t = 5000;
  const before = m.offset(sky, t);
  sky = m.setWind(sky, t, WIND_DIRS.N.map((v) => v * 6));
  assert.deepEqual(m.offset(sky, t).map((v) => +v.toFixed(9)), before.map((v) => +v.toFixed(9)));
  const later = m.offset(sky, t + 10);
  assert.ok(Math.abs(later[0] - before[0]) < 1e-9 && Math.abs(later[1] - before[1] - 60) < 1e-9, 'северный ветер 6 — на юг (+Z) на 60 блоков за 10 с');
  assert.deepEqual(m.wind(sky, t + 10), [0, 6]);
  assert.equal(windName(...m.wind(sky, t)), 'северный');
  // Обратно в «авто» — тоже без скачка
  const back = m.offset(sky, t + 30);
  sky = m.setWind(sky, t + 30, 'auto');
  assert.deepEqual(m.offset(sky, t + 30).map((v) => +v.toFixed(9)), back.map((v) => +v.toFixed(9)));

  const c0 = m.cover(sky, t + 40);
  sky = m.setCover(sky, t + 40, COVER_PRESETS['пасмурно']);
  assert.ok(Math.abs(m.cover(sky, t + 40) - c0) < 1e-9, 'в момент команды облачность прежняя');
  assert.ok(m.cover(sky, t + 50) > c0 && m.cover(sky, t + 50) < COVER_PRESETS['пасмурно']);
  assert.equal(m.cover(sky, t + 40 + COVER_FADE), COVER_PRESETS['пасмурно']);
  // Больше облачности — больше облаков
  const f = new CloudField(99);
  const avg = (s, tt) => { const g = grid(f, f.frame(s, tt)); return g.reduce((a, b) => a + b, 0) / g.length; };
  const clear = m.setCover(defaultSky(), 0, COVER_PRESETS['ясно']);
  const overcast = m.setCover(defaultSky(), 0, COVER_PRESETS['пасмурно']);
  assert.ok(avg(overcast, 100) > avg(clear, 100) + 0.3);
});

test('постройка раздвигает облака, а когда её убрали — облака возвращаются', () => {
  const f = new CloudField(2024);
  const sky = new SkyModel(2024).setCover(defaultSky(), 0, COVER_PRESETS['пасмурно']);
  const fr = f.frame(sky, 100);
  // Башня в (0, 0): размытая карта — 1 в центре, спадает к 12 блокам
  const tower = (x, z) => Math.max(0, 1 - Math.hypot(x, z) / 12);
  const none = () => 0;
  const base = f.density(0, 0, fr, none);
  assert.ok(base > 0.5, `без постройки над ней облако: ${base}`);
  assert.ok(f.density(0, 0, fr, tower) < 0.05, 'над башней облако расступилось');
  // Позади башни (по ветру) — просвет
  const lee = [fr.dx * 14, fr.dz * 14];
  assert.ok(f.density(lee[0], lee[1], fr, tower) < f.density(lee[0], lee[1], fr, none) - 0.1, 'позади по ветру — просвет');
  // Перед башней (против ветра) — не меньше, чем было
  const front = [-fr.dx * 12, -fr.dz * 12];
  assert.ok(f.density(front[0], front[1], fr, tower) >= f.density(front[0], front[1], fr, none) - 1e-9);
  // Постройку убрали — облака те же, что без неё
  assert.deepEqual(grid(f, fr, none), grid(f, fr, null));
});

test('игрок на высоте облаков раздвигает их вокруг себя', () => {
  const f = new CloudField(2024);
  const sky = new SkyModel(2024).setCover(defaultSky(), 0, 1);
  const fr = f.frame(sky, 100);
  const d0 = f.density(5, 5, fr);
  const d1 = f.density(5, 5, fr, null, [{ x: 5, z: 5, r: 3, s: 0.9 }]);
  assert.ok(d0 > 0.5 && d1 < d0 * 0.2);
  assert.equal(f.density(40, 40, fr, null, [{ x: 5, z: 5, r: 3, s: 0.9 }]), f.density(40, 40, fr));
});

test('цвет облаков: днём светлые, ночью тёмные, на закате тёплые, пасмурно темнее; без скачков', () => {
  const noon = cloudColor(0.25, 0.3), night = cloudColor(0.75, 0.3), sunset = cloudColor(0.5, 0.3);
  assert.ok(noon.every((c) => c > 0.95));
  assert.ok(night.every((c) => c < 0.4));
  assert.ok(sunset[0] > sunset[2] + 0.2, 'на закате теплее (красный больше синего)');
  assert.ok(cloudColor(0.25, 0.95)[0] < noon[0] - 0.2, 'пасмурно — темнее');
  let worst = 0;
  for (let i = 0; i < 4000; i++) {
    const a = cloudColor(i / 4000, 0.5), b = cloudColor((i + 1) / 4000, 0.5);
    worst = Math.max(worst, ...a.map((v, k) => Math.abs(v - b[k])));
  }
  assert.ok(worst < 0.01, `наибольший скачок за 1/4000 суток: ${worst}`);
});

test('состояние неба из сохранения: старое (нет) и битое — по умолчанию, верное — как есть', () => {
  assert.deepEqual(normalizeSky(undefined), defaultSky());
  assert.deepEqual(normalizeSky('мусор'), defaultSky());
  const good = { wind: { mode: 'fixed', t0: 10, ox: 3, oz: 4, vx: 6, vz: 0 }, cover: { mode: 'fixed', t0: 10, from: 0.4, value: 0.9 } };
  assert.deepEqual(normalizeSky(good), good);
  assert.equal(normalizeSky({ wind: { mode: 'fixed', vx: 1000, vz: NaN } }).wind.vx, 20);
  assert.equal(worldClock(3, 12.5), 3 * DAY_LENGTH + 12.5);
});


test('настройка облаков: по умолчанию живые (телефон по замерам тянет); старые настройки загружаются', () => {
  assert.deepEqual(CLOUD_MODES, ['off', 'simple', 'live']);
  assert.equal(defaultSettings(false).clouds, 'live');
  assert.equal(defaultSettings(true).clouds, 'live');
  const old = { nick: 'Алиса', radius: 7, sensitivity: 1, fps: 60, port: 25565, volume: 0.5 }; // до этапа 10
  assert.equal(normalizeSettings(old, false).clouds, 'live');
  assert.equal(normalizeSettings(old, true).clouds, 'live');
  assert.equal(normalizeSettings({ ...old, clouds: 'off' }, false).clouds, 'off');
  assert.equal(normalizeSettings({ ...old, clouds: 'красивые' }, false).clouds, 'live');
});


// Прогон сетки по времени мира с шагом кадра игры; возвращает плотность клетки под точкой (x, z) по кадрам
function runGrid(grid, ctx, from, to, x, z, dt = 1 / 60) {
  const out = [];
  for (let t = from; t <= to + 1e-9; t += dt) {
    grid.step(t, ctx, 1e9);
    const i = Math.floor((x - grid.origin[0]) / grid.cell), j = Math.floor((z - grid.origin[1]) / grid.cell);
    const k = j * grid.n + i;
    const a = grid.alpha(t);
    out.push({ t, d: (grid.rg[k * 2] * (1 - a) + grid.rg[k * 2 + 1] * a) / 255 });
  }
  return out;
}

test('сетка облаков: одинаковые данные — одинаковые кадры у разных клиентов', () => {
  const sky = new SkyModel(5).setCover(defaultSky(), 0, 0.7);
  const ctx = { sky, camX: 100, camZ: -40, pushers: null };
  const a = new CloudGrid(new CloudField(5), { cell: 4, n: 32 }), b = new CloudGrid(new CloudField(5), { cell: 4, n: 32 });
  runGrid(a, ctx, 50, 51, 0, 0);
  runGrid(b, ctx, 50, 51, 0, 0);
  assert.deepEqual(Array.from(a.rg), Array.from(b.rg));
  assert.ok(a.rg.some((v) => v > 128));
});

test('сетка облаков: постройку снесли — облако возвращается плавно, за несколько секунд, без скачка', () => {
  const sky = new SkyModel(2024).setCover(defaultSky(), 0, 1);
  const ctx = { sky, camX: 0, camZ: 0, pushers: null };
  const grid = new CloudGrid(new CloudField(2024), { cell: 4, n: 32 });
  // Постройка (башня) в клетке карты (0, 0) — уже стоит, пришла в ответе на чанк
  grid.setChunkObstacles(0, 0, [0, 0, 40, 1, 0, 40, 0, 1, 40, 1, 1, 40]);
  let s = runGrid(grid, ctx, 10, 12, 4, 4);
  const withTower = s[s.length - 1].d;
  // Снесли (сообщение obst) — смотрим, как возвращается
  grid.updateObstacles([0, 0, 0, 1, 0, 0, 0, 1, 0, 1, 1, 0]);
  s = runGrid(grid, ctx, 12, 18, 4, 4);
  const at = (sec) => s.find((p) => p.t >= 12 + sec).d;
  const free = new CloudField(2024).density(4, 4, new CloudField(2024).frame(sky, 18));
  assert.ok(withTower < 0.2, `с башней: ${withTower}`);
  assert.ok(at(0.5) < at(2) && at(2) < at(4), 'возвращается постепенно');
  assert.ok(Math.abs(at(6) - free) < 0.15, `через 6 с как без постройки: ${at(6)} ≈ ${free}`);
  let jump = 0;
  for (let i = 1; i < s.length; i++) jump = Math.max(jump, Math.abs(s[i].d - s[i - 1].d));
  assert.ok(jump < 0.08, `наибольший скачок за кадр: ${jump}`);
  assert.equal(KEYFRAME, 0.1);
});

test('обтекание: за столбом по ветру — просвет (облако не заполняет место за препятствием), до него и далеко позади — облако; по бокам облако остаётся', () => {
  // Сплошная облачность, ветер на +X (западный); столб — клетка 4×4 у (0…4, 0…4)
  let sky = new SkyModel(7).setCover(defaultSky(), 0, 1);
  sky = new SkyModel(7).setWind(sky, 0, [6, 0]);
  const f = new CloudField(7);
  const fr = f.frame(sky, 100);
  const pillar = (x, z) => (x >= 0 && x < 4 && z >= 0 && z < 4 ? 1 : 0);
  const d = (x, z) => f.density(x, z, fr, pillar);
  const free = (x, z) => f.density(x, z, fr);
  assert.ok(free(14, 2) > 0.6, 'без столба там облако');
  assert.equal(d(2, 2), 0, 'сквозь столб облако не проходит');
  for (const x of [8, 14, 20]) assert.ok(d(x, 2) < 0.05, `за столбом в ${x - 4} блоках — просвет: ${d(x, 2)}`);
  assert.ok(d(-10, 2) > 0.6, 'с наветренной стороны облако не тронуто');
  assert.ok(d(4 + WAKE + 12, 2) > 0.6, 'далеко позади облако снова сомкнулось');
  for (const z of [2 + 12, 2 - 12, 2 + 7]) assert.ok(d(14, z) >= free(14, z) - 1e-9, `сбоку от тени (z = ${z}) облако не меньше, чем без столба — оно обходит столб`);
});
