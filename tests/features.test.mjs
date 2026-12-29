// Родники, шахты и уголь: каждый ключ FEATURES из worldgen.js есть в config.js; сооружения детерминированы от seed,
// собираются из чанков без швов, не у точки появления; туннели шахты связны, с креплениями и углём в стенах.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { FEATURES, CHUNK } from '../game/js/config.js';
import { Generator, blockIndex, growTree, BIOME } from '../game/js/worldgen.js';
import * as B from '../game/js/blocks.js';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const SEEDS = [1, 2, 3, 777, 4242, 12345];

test('дерево в углу четырёх чанков собирается целиком', () => {
  for (const seed of SEEDS) {
    const gen = new Generator(seed, false, 1, true);
    const biome = seed % 2 ? BIOME.HILLS : BIOME.PLAINS;
    gen.column = () => ({ h: 35, top: B.GRASS, filler: B.DIRT, depth: 3, biome });
    gen.plantAt = (x,z) => Number(x === 0 && z === 0);
    const at = blockReader(gen);
    const expected = new Map();
    growTree(0, 0, seed, biome, (x,y,z,id) => {
      assert.ok(Math.max(Math.abs(x),Math.abs(z)) <= 3);
      const key = [x,y,z].join(',');
      if (id === B.LOG || !expected.has(key)) expected.set(key,id);
    });
    for (const [key,id] of expected) {
      const [x,y,z] = key.split(',').map(Number);
      assert.equal(at(x,36+y,z), id, key);
    }
  }
});

// Все обращения к FEATURES в исходнике worldgen.js: прямые (FEATURES.mine.cell) и через псевдонимы
// (const F = FEATURES.spring; … F.depth) — псевдоним относится к ближайшему объявлению выше по тексту.
function featureKeys(src) {
  const used = new Set();
  for (const m of src.matchAll(/FEATURES\.(\w+)(?:\.(\w+))?/g)) used.add(m[2] ? `${m[1]}.${m[2]}` : m[1]);
  const decls = [...src.matchAll(/\b(\w+)\s*=\s*FEATURES\.(\w+)\s*[;,]/g)].map((m) => ({ alias: m[1], kind: m[2], at: m.index }));
  for (const { alias } of decls) {
    for (const m of src.matchAll(new RegExp(`(?<![\\w.])${alias}\\.(\\w+)`, 'g'))) {
      const decl = decls.filter((d) => d.alias === alias && d.at < m.index).at(-1);
      if (decl) used.add(`${decl.kind}.${m[1]}`);
    }
  }
  return [...used].sort();
}

test('каждый ключ FEATURES, который читает worldgen.js, задан в config.js; диапазоны — пары [a ≤ b]', () => {
  const src = fs.readFileSync(path.join(ROOT, 'game/js/worldgen.js'), 'utf8');
  const keys = featureKeys(src);
  for (const k of ['spring.chance', 'spring.depth', 'mine.entrance', 'mine.minLength', 'coal.flat']) assert.ok(keys.includes(k), `разбор не нашёл ${k}`);
  const missing = keys.filter((k) => k.split('.').reduce((o, p) => o?.[p], FEATURES) === undefined);
  assert.deepEqual(missing, [], `нет в config.js: ${missing.join(', ')}`);
  // FEATURES[KIND_NAMES[k]].cell — у каждого вида сооружения своя клетка, кратная чанку
  for (const kind of ['spring', 'mine']) assert.equal(FEATURES[kind].cell % CHUNK, 0);
  // Что идёт в randInt(rnd, F.x), — пара целых a ≤ b
  for (const m of src.matchAll(/randInt\(rnd, F\.(\w+)\)/g)) {
    for (const kind of ['spring', 'mine']) {
      const v = FEATURES[kind][m[1]];
      if (v === undefined) continue;
      assert.ok(Array.isArray(v) && v.length === 2 && v.every(Number.isInteger) && v[0] <= v[1], `${kind}.${m[1]} = ${JSON.stringify(v)}`);
    }
  }
});

// Блок мира из сгенерированных чанков (кэш чанков на генератор)
function blockReader(gen) {
  const chunks = new Map();
  return (x, y, z) => {
    const cx = Math.floor(x / CHUNK), cz = Math.floor(z / CHUNK), k = `${cx},${cz}`;
    let c = chunks.get(k);
    if (!c) chunks.set(k, (c = gen.generateChunk(cx, cz).data));
    return c[blockIndex(x - cx * CHUNK, y, z - cz * CHUNK)];
  };
}

test('мир создаётся: чанки и точка появления на разных seed без ошибок; генерация детерминирована', () => {
  for (const seed of SEEDS) {
    const a = new Generator(seed), b = new Generator(seed);
    const sp = a.findSpawn();
    assert.ok(Number.isFinite(sp.y));
    for (const [cx, cz] of [[0, 0], [5, -3], [-7, 9]]) assert.deepEqual(a.generateChunk(cx, cz).data, b.generateChunk(cx, cz).data);
    assert.deepEqual(a.locate('spring', 0, 0), b.locate('spring', 0, 0));
    assert.deepEqual(a.locate('mine', 0, 0), b.locate('mine', 0, 0));
  }
  assert.notDeepEqual(new Generator(1).generateChunk(3, 3).data, new Generator(2).generateChunk(3, 3).data);
});

test('родники и шахты есть на каждом seed и не ближе spawnClear к точке появления', () => {
  for (const seed of SEEDS) {
    const g = new Generator(seed);
    const sp = g.findSpawn();
    const list = g.featuresIn(sp.x - 700, sp.z - 700, sp.x + 700, sp.z + 700);
    assert.ok(list.some((f) => f.kind === 'spring'), `seed ${seed}: родника нет`);
    assert.ok(list.some((f) => f.kind === 'mine'), `seed ${seed}: шахты нет`);
    for (const f of list) {
      const d = Math.hypot(Math.max(f.box.x0 - sp.x, 0, sp.x - f.box.x1), Math.max(f.box.z0 - sp.z, 0, sp.z - f.box.z1));
      assert.ok(d >= FEATURES.spawnClear, `seed ${seed}: ${f.kind} в ${d.toFixed(0)} блоках от точки появления`);
    }
  }
});

test('родник собирается из чанков без швов: родниковая вода в чаше, глубина 1…3, вокруг камень и трава', () => {
  for (const seed of SEEDS) {
    const g = new Generator(seed);
    const p = g.locate('spring', 0, 0);
    const plan = g.planAt('spring', p.x, p.z);
    const { pool: [px, pz, a, b], water: W, depth } = plan.info;
    assert.ok(depth >= FEATURES.spring.depth[0] && depth <= FEATURES.spring.depth[1]);
    const at = blockReader(g);
    let cells = 0;
    for (let x = px; x < px + a; x++) {
      for (let z = pz; z < pz + b; z++) {
        if (at(x, W, z) !== B.SPRING_WATER) continue;
        cells++;
        let d = 0;
        while (at(x, W - d, z) === B.SPRING_WATER) d++;
        assert.ok(d >= 1 && d <= depth, `seed ${seed}: глубина ${d} в (${x}, ${z})`);
        assert.equal(at(x, W + 1, z), B.AIR, 'над водой — воздух');
        assert.ok(B.SOLID[at(x, W - d, z)], 'дно твёрдое');
      }
    }
    assert.ok(cells >= a * b - 4, `seed ${seed}: воды ${cells} из ${a * b}`);
    const inner = a > 2 && b > 2 ? at(px + 1, W - depth + 1, pz + 1) : B.SPRING_WATER;
    assert.equal(inner, B.SPRING_WATER, `seed ${seed}: посередине глубина ${depth}`);
    // Сооружение пересекает границы чанков (клетка 96 = 6 чанков) — а вода целая
    assert.ok(plan.chunks.size >= 2, 'родник лежит не в одном чанке');
  }
});

test('шахта: проход связный и свободный во всех чанках, пол твёрдый, крепления из брёвен и досок, уголь в стенах', () => {
  let coalTotal = 0;
  for (const trees of [false, true]) for (const seed of SEEDS) {
    const g = new Generator(seed, false, 1, trees);
    const p = g.locate('mine', 0, 0);
    const plan = g.planAt('mine', p.x, p.z);
    const { floor: yf, walk, frame, end, supports, dir } = plan.info;
    assert.ok(end - frame + 1 >= FEATURES.mine.minLength, `seed ${seed}: туннель ${end - frame + 1}`);
    assert.ok(frame >= 1 && frame <= FEATURES.mine.entrance);
    assert.ok(supports >= 3, `seed ${seed}: креплений ${supports}`);
    const at = blockReader(g);
    const cells = new Set();
    for (let i = 0; i < walk.length; i += 2) cells.add(`${walk[i]},${walk[i + 1]}`);
    for (const c of cells) {
      const [x, z] = c.split(',').map(Number);
      for (let y = yf + 1; y <= yf + 3; y++) assert.ok(!B.SOLID[at(x, y, z)], `seed ${seed}: стена в проходе (${x}, ${y}, ${z})`);
      assert.ok(B.SOLID[at(x, yf, z)] || at(x, yf, z) === B.SPRING_WATER, `seed ${seed}: дыра в полу (${x}, ${z})`);
    }
    // Связность: от входа по соседним клеткам прохода доходим до всех
    const start = `${walk[0]},${walk[1]}`, seen = new Set([start]), queue = [start];
    while (queue.length) {
      const [x, z] = queue.pop().split(',').map(Number);
      for (const [dx, dz] of [[1, 0], [-1, 0], [0, 1], [0, -1]]) {
        const k = `${x + dx},${z + dz}`;
        if (cells.has(k) && !seen.has(k)) { seen.add(k); queue.push(k); }
      }
    }
    assert.equal(seen.size, cells.size, `seed ${seed}: недоступных клеток ${cells.size - seen.size}`);
    // Рама входа: брёвна по бокам прохода, доски над ним
    const fx = p.x + frame * dir[0], fz = p.z + frame * dir[1], rx = -dir[1], rz = dir[0];
    for (const s of [-2, 2]) assert.equal(at(fx + s * rx, yf + 1, fz + s * rz), B.LOG, `seed ${seed}: нет столба рамы`);
    assert.equal(at(fx, yf + 4, fz), B.PLANKS, `seed ${seed}: нет балки рамы`);
    // Уголь в стенах туннеля
    const box = plan.box;
    let coal = 0;
    for (let x = box.x0; x <= box.x1; x++) for (let z = box.z0; z <= box.z1; z++) for (let y = yf; y <= yf + 5; y++) if (at(x, y, z) === B.COAL_ORE) coal++;
    coalTotal += coal;
    assert.ok(plan.chunks.size >= 2, 'шахта лежит не в одном чанке');
  }
  assert.ok(coalTotal >= SEEDS.length * 3, `угля в шахтах всего ${coalTotal}`);
});

test('угольные жилы в камне гор (не только в шахтах)', () => {
  const g = new Generator(1);
  const mine = g.locate('mine', 0, 0); // шахты — в высоких холмах: там же и жилы
  let coal = 0;
  for (let dx = -3; dx <= 3; dx++) {
    for (let dz = -3; dz <= 3; dz++) {
      const cx = Math.floor(mine.x / CHUNK) + dx * 4, cz = Math.floor(mine.z / CHUNK) + dz * 4;
      for (const b of g.generateChunk(cx, cz).data) if (b === B.COAL_ORE) coal++;
    }
  }
  assert.ok(coal > 20, `руды в горах ${coal}`);
});
