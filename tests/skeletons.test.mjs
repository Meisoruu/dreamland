// Скелеты шахт: где лежат, когда просыпаются, как встают, бьют и гибнут, что остаётся в сохранении
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import path from 'node:path';
import * as T from 'three';
import { Enemies } from '../server/enemies.mjs';
import { piles } from '../server/skeletons.mjs';
import { WorldStore } from '../server/world-store.mjs';
import { distance, stand } from '../server/enemy-terrain.mjs';
import { species, skeletons as S, swordsman, difficulty, rules, bodyOf } from '../game/js/enemy-config.js';
import { Generator } from '../game/js/worldgen.js';
import { AIR, C, STONE } from '../game/js/blocks.js';
import { mulberry32 } from '../game/js/noise.js';
import { sanitize } from '../game/js/net.js';
import { RECIPES } from '../game/js/sound-palette.js';
import { attackDamage, ITEMS, RECIPES as crafts } from '../game/js/items.js';
import { STATION_RECIPES } from '../game/js/stations.js';
import { SNAPS, skeletonRig, skeletonBoxes } from '../game/js/skeleton-rig.js';
import { localGame } from './local-server-helper.mjs';
import { makeTempDir, removeDir, waitUntil } from './helpers.mjs';

const c = species.skeleton;
const at = (x, z = 0) => ({ x: x + 0.5, y: 5, z: z + 0.5, yaw: 0, id: 1 });

// Ровный каменный пол на высоте 5; груда костей в начале координат смотрит в сторону +X
function arena() {
  const blocks = new Map(),
    hits = [],
    drops = [];
  const w = {
    mode: 'survival',
    difficulty: 'normal',
    time: 450,
    day: 1,
    gen: { column: () => ({ h: 4, biome: 3 }) },
    isChunkLoaded: () => true,
    get: (x, y, z) => blocks.get([x, y, z].join()) ?? (y < 5 ? STONE : AIR),
  };
  const io = { hurt: (m, p, dmg) => hits.push(dmg), drop: (m, loot) => drops.push(loot) };
  const e = new Enemies(w, { list: new Map() }, new Map(), io, mulberry32(52));
  const m = e.add('skeleton', at(0));
  m.yaw = Math.PI / 2;
  const run = (players, n = 1) => {
    for (let i = 0; i < n; i++) e.step(0.1, [players].flat(), false);
  };
  const wall = (x, z0, z1, h = 3) => {
    for (let z = z0; z <= z1; z++) for (let y = 5; y < 5 + h; y++) blocks.set([x, y, z].join(), STONE);
  };
  return { e, w, m, hits, drops, blocks, run, wall };
}

// Настоящий мир без сервера: блоки берутся из генератора
function realWorld(seed) {
  const gen = new Generator(seed, true, 3, true),
    cache = new Map();
  const get = (x, y, z) => {
    const key = [x >> 4, z >> 4].join();
    if (!cache.has(key)) cache.set(key, gen.generateChunk(x >> 4, z >> 4).data);
    return cache.get(key)[(y << 8) | ((z & 15) << 4) | (x & 15)];
  };
  return { seed, gen, get, mode: 'survival', difficulty: 'normal', time: 450, day: 1, isChunkLoaded: () => true };
}
function mines(gen) {
  const list = [];
  for (let i = -3; i < 3; i++) for (let j = -3; j < 3; j++) list.push(gen.planAt('mine', i * 160 + 1, j * 160 + 1));
  return list.filter(Boolean);
}

test('дистанция, угол, здоровье, урон, скорость и число скелетов берутся из настроек', () => {
  assert.deepEqual([c.hp, c.damage, c.run, c.rise, c.sight], [S.hp, S.damage, S.speed, S.rise, S.chase]);
  assert.ok(S.detect > 0 && S.fov > 0 && S.fov < 360 && S.count[0] <= S.count[1]);
  const { m } = arena();
  assert.deepEqual([m.state, m.hp], ['Bones', S.hp]);
});

test('груды лежат в шахтах: столько, сколько в настройках, на полу, врозь и не у входа', () => {
  const seen = new Set();
  let total = 0;
  for (const seed of [1234, 7, 2024]) {
    const w = realWorld(seed),
      e = new Enemies(w, { list: new Map() }, new Map(), {});
    for (const mine of mines(w.gen)) {
      const list = piles(seed, mine);
      total++;
      assert.ok(list.length >= S.count[0] && list.length <= S.count[1], `${list.length} в шахте`);
      assert.deepEqual(piles(seed, mine), list); // от seed: при каждом запуске там же
      for (const [i, q] of list.entries()) {
        assert.ok(stand(w, c, q.x, q.y, q.z), 'есть где встать: ' + q.key);
        assert.ok(Math.hypot(q.x - mine.x, q.z - mine.z) >= S.entrance - 1);
        for (const o of list.slice(0, i)) assert.ok(Math.hypot(q.x - o.x, q.z - o.z) >= S.apart);
        // Есть откуда попасться ей на глаза, иначе она никогда не проснётся
        const { walk } = mine.info,
          spots = [];
        for (let k = 0; k < walk.length; k += 2)
          for (let y = q.y - 5; y <= q.y + 5; y++) spots.push({ x: walk[k] + 0.5, y, z: walk[k + 1] + 0.5 });
        assert.ok(
          spots.some((s) => distance(s, q) > 3 && stand(w, c, s.x, s.y, s.z) && e.notices(q, s)),
          'груда что-то видит: ' + q.key,
        );
      }
      seen.add(list.map((q) => [q.x - mine.x, q.z - mine.z].join()).join(' '));
    }
  }
  assert.ok(total >= 5 && seen.size === total); // в каждой шахте по-своему
});

test('груды не появляются у точки появления и вплотную к игроку', () => {
  const w = realWorld(1234),
    mine = mines(w.gen).find((p) => piles(w.seed, p).length >= 2),
    [a, ...rest] = piles(w.seed, mine),
    spawns = [];
  const e = new Enemies(w, { list: new Map() }, new Map(), { spawns: () => spawns }, mulberry32(1));
  const keys = () => new Set([...e.list.values()].map((m) => m.pile));
  const player = { ...a, x: a.x + 2, id: 1, yaw: 0 };
  // Игрок вошёл в игру прямо в шахте, рядом с грудой a
  e.lay([player]);
  assert.ok(!keys().has(a.key));
  assert.ok(rest.filter((q) => distance(q, player) > S.near).every((q) => keys().has(q.key)));
  // Отошёл — груда на месте, вторая такая же не появляется
  player.x = a.x + S.near + 1;
  e.lay([player]);
  e.lay([player]);
  assert.ok(keys().has(a.key));
  assert.equal(e.list.size, keys().size);
  // Кровать рядом: груды вокруг неё не возникают
  e.list.clear();
  spawns.push({ x: a.x + S.spawn - 1, y: a.y, z: a.z });
  e.lay([player]);
  assert.ok(!keys().has(a.key));
});

test('просыпается, только если видит: дистанция, угол обзора, стены', () => {
  const wakes = (place, setup) => {
    const s = arena();
    setup?.(s);
    s.run({ ...at(0), ...place }, 5);
    return s.m.state === 'Rise';
  };
  const around = (deg, d) => {
    const a = Math.PI / 2 + (deg * Math.PI) / 180;
    return { x: 0.5 + Math.sin(a) * d, z: 0.5 + Math.cos(a) * d };
  };
  assert.ok(wakes(around(0, S.detect - 0.5)));
  assert.ok(!wakes(around(0, S.detect + 0.5)));
  for (const side of [1, -1]) {
    assert.ok(wakes(around(side * (S.fov / 2 - 4), 6)));
    assert.ok(!wakes(around(side * (S.fov / 2 + 4), 6)));
  }
  assert.ok(!wakes(around(180, 2))); // за затылком
  assert.ok(!wakes(at(6), ({ wall }) => wall(3, -4, 4)));
  assert.ok(wakes(at(6), ({ wall }) => wall(4, -4, 4, 1))); // через низкую стенку игрока видно
  assert.ok(!wakes({ ...around(0, S.detect * 0.7), sneak: true })); // крадущегося — с меньшего расстояния
  assert.ok(wakes({ ...around(0, S.detect * 0.4), sneak: true }));
});

test('лежит неподвижно, а до конца подъёма не атакует', () => {
  const { e, m, hits, run } = arena();
  const start = [m.x, m.y, m.z, m.yaw];
  e.add('dusk', at(-2));
  run({ ...at(-1), id: 1 }, 30); // игрок и сумрачник топчутся за спиной
  assert.deepEqual([m.x, m.y, m.z, m.yaw, m.state], [...start, 'Bones']);
  e.list.delete(m.id + 1);
  hits.length = 0;

  const player = at(1);
  run(player);
  assert.equal(m.state, 'Rise');
  let time = 0;
  while (m.state === 'Rise') {
    assert.deepEqual([m.x, m.y, m.z, hits.length], [...start.slice(0, 3), 0]);
    run(player);
    time += 0.1;
    assert.ok(time < S.rise + 0.5, 'встаёт за отведённое время');
  }
  assert.ok(time > S.rise - 0.2);
  for (let i = 0; i < 20 && !hits.length; i++) run(player);
  assert.deepEqual(hits, [S.damage]);
});

test('преследует, обходя препятствия, и бьёт вблизи', () => {
  const { m, hits, run, wall } = arena(),
    player = at(7);
  run(player);
  assert.equal(m.state, 'Rise');
  wall(3, -5, 5); // проход — только вокруг
  const states = new Set();
  let turn = 0;
  for (let i = 0; i < 140 && !hits.length; i++) {
    run(player);
    states.add(m.state);
    turn = Math.max(turn, Math.abs(m.z - 0.5));
  }
  assert.ok(hits.length && turn > 5, `обошёл стену: ${turn.toFixed(1)}`);
  for (const s of ['Chase', 'PrepareAttack', 'Attack']) assert.ok(states.has(s), s);
  assert.ok(distance(m, player) < c.range + 0.6);
});

test('удар будит груду; погибший оставляет добычу и не возвращается', () => {
  const { e, w, m, drops, run } = arena(),
    back = at(-3);
  m.pile = '1,2,3';
  run(back, 5);
  assert.equal(m.state, 'Bones'); // подошли со спины
  assert.ok(e.hit(m, 4, back));
  assert.deepEqual([m.state, m.hp, m.target], ['Rise', S.hp - 4, 1]);
  run(back, 6);
  assert.ok(e.hit(m, 4, back));
  assert.equal(m.state, 'Rise'); // удар подъём не прерывает
  run(back, 6);
  assert.ok(e.hit(m, 99, back));
  assert.deepEqual([m.state, drops.length, w.levelDirty], ['Death', 1, true]);
  run(back, Math.ceil(c.death * 10) - 1);
  assert.equal(e.list.size, 1); // кости ещё осыпаются
  run(back, 3);
  assert.equal(e.list.size, 0);
  assert.deepEqual(e.bones.save(), ['1,2,3']);
});

test('творчество и мирная сложность, счёт отдельно от остальных врагов', () => {
  const { e, w, m, run } = arena();
  w.mode = 'creative';
  run(at(3), 10);
  assert.equal(m.state, 'Bones');
  for (let i = 1; i < rules.limit + 5; i++) e.add('dusk', at(i * 3, 20));
  assert.ok(e.full() && !e.full('skeleton'));
  for (let i = 1; i < S.limit + 5; i++) e.add('skeleton', at(i * 3, -20));
  assert.equal([...e.list.values()].filter((o) => o.kind === 'skeleton').length, S.limit);
  // Полный список проходит проверку клиента целиком
  const list = [...e.list.values()].map((o) => [
    o.id,
    o.kind,
    o.x,
    o.y,
    o.z,
    0,
    o.state,
    0,
    o.hp,
    0,
    false,
    0,
    0,
    null,
  ]);
  const packet = { type: 'enemies', list, count: list.length, ms: 1, aggressive: true, difficulty: 'normal' };
  assert.equal(sanitize(packet).list.length, rules.limit + S.limit);
  e.setLevel('peaceful');
  assert.ok(!e.list.size && !e.add('skeleton', at(0)) && difficulty.peaceful.rate === 0);
});

test('разбитые скелеты запоминаются в мире, старое сохранение загружается', (t) => {
  const dir = makeTempDir();
  t.after(() => removeDir(dir));
  const open = () => new WorldStore(path.join(dir, 'world'), { log: () => {} });
  const load = (saved) => {
    const e = new Enemies({ ...realWorld(1234), bonesSaved: saved }, { list: new Map() }, new Map(), {});
    e.bones.load(saved);
    return e.bones;
  };
  const w = open(),
    mine = mines(realWorld(1234).gen)[0],
    [a] = piles(1234, mine);
  const bones = load(undefined);
  assert.ok(bones.near(a, 1).length);
  bones.kill(a.key);
  w.extraLevel = () => ({ bones: bones.save() });
  assert.ok(w.saveSync());
  const again = load(open().bonesSaved);
  assert.equal(again.near(a, 1).length, 0);
  // Мир до появления скелетов и испорченное поле
  w.extraLevel = null;
  w.levelDirty = true;
  assert.ok(w.saveSync());
  assert.deepEqual(load(open().bonesSaved).save(), []);
  assert.deepEqual(load(['1,2,3', 7, null, 'x', '1,2']).save(), ['1,2,3']);
});

test('в игре: груда в шахте просыпается и попадает в сохранение после гибели', async (t) => {
  const { server, net } = await localGame(t),
    s = server.localSession,
    w = server.world;
  w.mode = 'survival';
  const found = w.gen.locate('mine', 0, 0),
    [q] = piles(w.seed, w.gen.planAt('mine', found.x, found.z));
  t.diagnostic(`мир ${w.seed}, груда ${q.key}`);
  Object.assign(s, { x: q.x + Math.sin(q.yaw) * 3, y: q.y, z: q.z + Math.cos(q.yaw) * 3 });
  // Мир случайный, а игрок может оказаться за углом: расчищаем между ним и черепом проход шириной с тело
  for (let i = -1; i <= 4; i += 0.05)
    for (const side of [-0.45, 0, 0.45])
      for (let y = 0; y < 2; y++) {
        const x = Math.floor(q.x + Math.sin(q.yaw) * i + Math.cos(q.yaw) * side),
          z = Math.floor(q.z + Math.cos(q.yaw) * i - Math.sin(q.yaw) * side);
        if (w.get(x, q.y + y, z)) w.set(x, q.y + y, z, AIR);
      }
  server.sheep.natural = true; // как в настоящей игре
  s.x += 40; // издалека груда уже лежит
  w.chunk(Math.floor(q.x) >> 4, Math.floor(q.z) >> 4);
  await waitUntil(() => [...server.enemies.list.values()].some((m) => m.pile === q.key), 3000, 'груда костей');
  const m = [...server.enemies.list.values()].find((o) => o.pile === q.key);
  assert.equal(m.state, 'Bones');
  s.x -= 40;
  await waitUntil(() => m.state === 'Rise', 2000, 'подъём');
  m.hp = 1;
  net.send({ type: 'hitEnemy', id: m.id, slot: 0 });
  await waitUntil(() => m.state === 'Death', 2000, 'гибель');
  assert.deepEqual(w.extraLevel().bones, [q.key]);
});

test('меч привязан к месту груды, виден всем, выпадает только у мечника и не крафтится', () => {
  const id = 'blunt_stone_sword';
  const { e, m, drops } = arena();
  const fighter = e.add('skeleton', at(4));
  assert.ok(fighter.armed && !m.armed);
  assert.equal(fighter.c, swordsman);
  assert.deepEqual(sanitize(e.packet(at(1))).armed, [fighter.id]);
  assert.equal(attackDamage(id), 5);
  assert.ok(attackDamage(id) < attackDamage('stone_sword'));
  assert.equal(ITEMS[id].max, 1);
  assert.ok(![...crafts, ...STATION_RECIPES].some((recipe) => recipe.out.id === id));
  for (const enemy of [m, fighter]) assert.ok(e.hit(enemy, 99, at(2)));
  assert.ok(!drops[0].some((d) => d.id === id));
  assert.deepEqual(drops[1].filter((d) => d.id === id), [{ id, n: 1 }]);
  e.list.clear();
  assert.ok(e.add('skeleton', at(4)).armed);
});

test('мечник замахивается дольше и наносит усиленный удар', () => {
  const { e, m, run, hits } = arena();
  e.list.delete(m.id);
  const fighter = e.add('skeleton', at(4));
  fighter.yaw = Math.PI / 2;
  assert.ok(fighter.c.wind > c.wind && fighter.c.range > c.range);
  for (let i = 0; i < 60 && !hits.length; i++) run(at(5));
  assert.deepEqual(hits, [swordsman.damage]);
});

// ---------- модель и движения

function doll(id, state) {
  const m = { id, c, rig: skeletonRig(id), pos: new T.Vector3(), yaw: 0.4, state, age: 0 };
  Object.assign(m, { phase: 0, stride: 0, flash: 0, fade: 0, target: 0, t: id });
  m.frame = (dt = 1 / 60, speed = 0) => {
    m.age += dt;
    m.t += dt;
    m.phase += (speed * dt * Math.PI * 2) / c.stride;
    m.rig.pose(m, dt, m.t, speed);
    return m;
  };
  return m;
}
const corners = [-0.5, 0.5].flatMap((x) => [-0.5, 0.5].flatMap((y) => [-0.5, 0.5].map((z) => [x, y, z])));
function bounds(m) {
  const box = new T.Box3(),
    v = new T.Vector3();
  for (const { node } of m.rig.parts)
    for (const p of corners) box.expandByPoint(v.set(...p).applyMatrix4(node.matrixWorld));
  return box;
}

test('груда низкая и лежит на полу, стоящий скелет — в рост', () => {
  for (const id of [1, 2, 9]) {
    const pile = bounds(doll(id, 'Bones').frame());
    assert.ok(pile.min.y > -0.001 && pile.max.y < bodyOf({ c, state: 'Bones' }).h + 0.25, `высота ${pile.max.y}`);
    assert.ok(Math.max(-pile.min.x, pile.max.x, -pile.min.z, pile.max.z) < 0.85);
    const m = doll(id, 'Idle');
    for (let i = 0; i < 60; i++) m.frame();
    const tall = bounds(m);
    assert.ok(
      Math.abs(tall.max.y - c.h) < 0.12 && Math.abs(tall.min.y) < 0.03,
      `рост ${tall.max.y}, ноги ${tall.min.y}`,
    );
    assert.ok(m.rig.parts.length <= 110);
  }
});

test('кости слетаются плавно, к концу подъёма стоят на местах; после гибели осыпаются', () => {
  const m = doll(3, 'Bones').frame();
  assert.equal(m.rig.glow, 0); // глаза погасли
  const v = new T.Vector3();
  const spots = () => m.rig.bones.map((b) => b.node.getWorldPosition(new T.Vector3()));
  let old = spots(),
    fastest = 0;
  const follow = (seconds, dt = 1 / 60) => {
    for (let t = 0; t < seconds - 1e-6; t += dt) {
      m.frame(dt);
      const now = spots();
      now.forEach((p, i) => (fastest = Math.max(fastest, v.copy(p).sub(old[i]).length() / dt)));
      old = now;
    }
  };
  Object.assign(m, { state: 'Rise', age: 0 });
  follow(S.rise);
  assert.ok(fastest < 9, `без рывков: ${fastest.toFixed(1)} блока в секунду`);
  assert.ok(m.rig.glow > 0.5 && bounds(m).max.y > c.h - 0.2);
  for (const b of m.rig.bones) {
    b.joint.getWorldPosition(v).applyMatrix4(m.rig.root.matrixWorld);
    assert.ok(v.distanceTo(b.node.getWorldPosition(new T.Vector3())) < 0.01, b.name);
  }
  // Дальше — обычная поза, без скачка
  Object.assign(m, { state: 'Alert', age: 0 });
  fastest = 0;
  follow(0.1);
  assert.ok(fastest < 2);
  Object.assign(m, { state: 'Death', age: 0 });
  follow(0.8);
  assert.ok(bounds(m).max.y < 0.9 && m.rig.glow === 0);
  follow(c.death - 0.8);
  assert.ok(bounds(m).max.y < 0.35, 'кости обратились в прах');
});

test('стопы на бегу не скользят по полу', () => {
  const m = doll(5, 'Chase');
  m.yaw = 0;
  for (let i = 0; i < 60; i++) m.frame(1 / 60, S.speed);
  const foot = m.rig.bones.find((b) => b.name === 'foot0').node;
  let path = 0,
    drift = 0;
  const last = new T.Vector3(),
    now = new T.Vector3();
  foot.getWorldPosition(last);
  for (let i = 0; i < 60; i++) {
    m.frame(1 / 60, S.speed);
    foot.getWorldPosition(now);
    // Стопа на полу: в мире стоит на месте, то есть относительно тела едет назад с его скоростью
    if (now.y < 0.075 && last.y < 0.075) {
      drift += Math.abs(now.z - last.z + S.speed / 60);
      path += S.speed / 60;
    }
    last.copy(now);
  }
  assert.ok(path > 1 && drift / path < 0.12, `скольжение ${((drift / path) * 100).toFixed(0)}%`);
});

test('клинок следует за кистью, а свечение гаснет при гибели', () => {
  const m = doll(4, 'Chase');
  m.rig = skeletonRig(m.id, true);
  m.c = swordsman;
  assert.equal(m.rig.parts.length, skeletonBoxes);
  assert.equal(m.rig.parts.filter((part) => part.glow && part.tile === 11).length, 2);
  const blade = m.rig.bones.find((b) => b.name === 'sword');
  const tip = () => new T.Vector3(0, 12, 0).applyMatrix4(blade.node.matrixWorld);
  m.state = 'PrepareAttack';
  for (let i = 0; i < 35; i++) m.frame();
  const raised = tip();
  m.state = 'Attack';
  m.age = 0;
  for (let i = 0; i < 10; i++) m.frame();
  assert.ok(tip().y < raised.y - 0.4 && tip().z > raised.z);
  m.state = 'Death';
  m.age = 0;
  m.frame(0.35);
  assert.equal(m.rig.glow, 0);
  assert.equal(blade.node.scale.x, 0);
});

test('тупой меч сделан из обычного каменного: рукоять и гарда те же, клинок короче и в сколах', () => {
  const points = (id) => {
    const file = new URL(`../game/models/${id}.json`, import.meta.url);
    const { position, normal, uv } = JSON.parse(readFileSync(file, 'utf8')).data.attributes;
    assert.equal(normal.array.length, position.array.length);
    assert.equal(uv.array.length * 3, position.array.length * 2);
    assert.ok([...position.array, ...normal.array, ...uv.array].every(Number.isFinite));
    return Array.from({ length: position.array.length / 3 }, (_, i) => position.array.slice(i * 3, i * 3 + 3));
  };
  const plain = points('stone_sword'),
    worn = points('blunt_stone_sword');
  const key = (p) => p.map((v) => v.toFixed(3)).join();
  const known = new Set(plain.map(key)),
    kept = new Set(worn.map(key).filter((k) => known.has(k)));
  assert.ok(kept.size > known.size * 0.6, `от обычного меча осталось ${kept.size} точек из ${known.size}`);
  const end = (list, pick, axis) => pick(...list.map((p) => p[axis]));
  assert.equal(end(worn, Math.min, 0), end(plain, Math.min, 0)); // целый край гарды
  assert.ok(Math.abs(end(worn, Math.min, 1) - end(plain, Math.min, 1)) < 0.001);
  const [tip, was] = [end(worn, Math.max, 1), end(plain, Math.max, 1)];
  assert.ok(tip < was - 0.03 && tip > was - 0.12, 'остриё отломано');
  assert.ok(skeletonRig(1, true).blade && !skeletonRig(1).blade);
});

test('у сборки, шагов, удара и гибели есть звуки', () => {
  for (const name of ['rise', 'bone', 'step', 'ready', 'strike', 'idle', 'death', 'blade', 'swing'])
    assert.ok(RECIPES['skeleton_' + name]?.length, name);
  assert.equal(SNAPS.length, skeletonRig(1).bones.length);
  assert.ok(SNAPS.every((k, i) => k > 0 && k < 1 && (!i || k >= SNAPS[i - 1])));
  assert.ok(C.rail); // рельсы шахты остаются проходимыми для скелетов
});

test('в обычных пещерах скелеты без меча, редко и не больше предела рядом с игроком', () => {
  // Сплошной камень, под ним пещера высотой 4; игрок в ней
  const w = {
    mode: 'survival', difficulty: 'normal', time: 150, day: 1, gen: { column: () => ({ h: 40, biome: 3 }) },
    isChunkLoaded: () => true, get: (x, y) => (y > 40 || (y >= 10 && y < 14) ? AIR : STONE),
  };
  const e = new Enemies(w, { list: new Map() }, new Map(), {}, mulberry32(9));
  const p = { x: 0.5, y: 10, z: 0.5, yaw: 0, id: 1 }, bones = () => [...e.list.values()].filter((m) => m.kind === 'skeleton');
  e.sky = 14;
  const born = [];
  for (let t = 0; t < 400; t++) {
    e.time = t * 3;
    const n = bones().length;
    e.populate([p]);
    if (bones().length > n) born.push(e.time);
    // Камнеспины не должны занять все места
    for (const m of e.list.values()) if (m.kind !== 'skeleton') e.list.delete(m.id);
  }
  assert.equal(bones().length, S.cave.count);
  assert.ok(born[1] - born[0] >= S.cave.every);
  for (const m of bones()) {
    assert.ok(!m.armed && m.c === species.skeleton && m.state === 'Bones' && m.y === 10);
    assert.ok(distance(p, m) >= rules.min && m.home);
  }
  // На одном и том же месте, где в шахте лежал бы мечник, в пещере меча нет
  const { e: other } = arena();
  assert.ok(!other.add('skeleton', at(4), true).armed);
});
