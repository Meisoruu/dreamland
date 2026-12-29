import { createSheep } from '../game/js/sheep-logic.js';
import { WorldStore } from '../server/world-store.mjs';
import { Generator } from '../game/js/worldgen.js';
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { Enemies } from '../server/enemies.mjs';
import { lit, visible, stand, path, clear, distance } from '../server/enemy-terrain.mjs';
import { species, rules } from '../game/js/enemy-config.js';
import { STONE, CAMPFIRE_LIT, WATER } from '../game/js/blocks.js';
import { EMIT } from '../game/js/emission.js';
import { attackDamage, craftResult } from '../game/js/items.js';
import { mulberry32 } from '../game/js/noise.js';
import { startServer, waitUntil } from './helpers.mjs';
import { localGame } from './local-server-helper.mjs';
const p = (x, z = 0) => ({ x: x + 0.5, y: 5, z: z + 0.5, yaw: 0, id: 1 });
function fixture() {
  const blocks = new Map(),
    hits = [],
    drops = [],
    fires = new Map();
  const w = {
    mode: 'survival',
    time: 450,
    day: 1,
    gen: { column: () => ({ h: 4, biome: 3 }) },
    isChunkLoaded: () => true,
    get: (x, y, z) => blocks.get(x + ',' + y + ',' + z) ?? (y < 5 ? STONE : 0),
  };
  const e = new Enemies(
    w,
    { list: new Map() },
    fires,
    { hurt: (m, t, d) => hits.push(d), drop: (m, loot) => drops.push(loot) },
    mulberry32(334),
  );
  const run = (player, n) => {
    for (let i = 0; i < n; i++) e.step(0.1, [player], false);
  };
  return { e, w, blocks, hits, drops, fires, run };
}
for (const [kind, c] of Object.entries(species))
  test(kind + ' — предупреждение, контакт, урон, восстановление', () => {
    const { e, hits, run } = fixture(),
      m = e.add(kind, p(0)),
      s = p(6);
    if (c.pile) m.yaw = Math.PI / 2; // груда костей лежит лицом к игроку
    const states = new Set();
    for (let i = 0; i < 75 && !hits.length; i++) {
      run(s, 1);
      states.add(m.state);
    }
    assert.deepEqual(hits, [c.damage]);
    for (const name of ['Alert', 'Chase', 'PrepareAttack', 'Attack']) assert.ok(states.has(name), name);
    run(s, 5);
    assert.equal(m.state, 'Recovery');
    assert.equal(hits.length, 1);
  });
test('Уклонение, укрытие и звук за стеной', () => {
  const { e, w, hits, run, blocks } = fixture(),
    m = e.add('dusk', p(0)),
    s = p(1);
  run(s, 6);
  assert.equal(m.state, 'PrepareAttack');
  s.x = 6;
  run(s, 9);
  assert.equal(hits.length, 0);
  for (let z = -40; z <= 40; z++) for (let y = 5; y < 9; y++) blocks.set([3, y, z].join(), STONE);
  assert.equal(visible(w, m, s, 1, 1), false);
  run(s, 15);
  assert.equal(m.state, 'Search');
  run(s, 80);
  assert.equal(m.target, 0);
  e.noise(s, 20);
  assert.equal(m.state, 'Investigate');
  assert.equal(hits.length, 0);
});
test('A* огибает стену, учитывает габариты, перепрыгивает ступень', () => {
  const { e, blocks, w, run } = fixture(),
    m = e.add('dusk', p(0)),
    s = p(6);
  for (let i = 5; i < 8; i++) blocks.set([2, i, 0].join(), STONE);
  assert.ok(path(w, m, s).some((q) => q.z !== 0.5));
  blocks.clear();
  blocks.set('0,6,0', STONE);
  assert.ok(stand(w, species.rustle, 0.5, 5, 0.5));
  assert.ok(!stand(w, m.c, 0.5, 5, 0.5));
  blocks.clear();
  for (let x = 2; x <= 7; x++) for (let z = -3; z <= 3; z++) blocks.set([x, 5, z].join(), STONE);
  s.y++;
  run(s, 35);
  assert.ok(m.x > 3, JSON.stringify(p(m.x)));
  assert.equal(m.y, 6);
});
test('Освещение факелом, костёр за стеной, рассвет и вода', () => {
  const { e, w, blocks, fires, run } = fixture(),
    q = p(0);
  assert.ok(!lit(w, q, 3, []));
  assert.ok(lit(w, q, 14, []));
  blocks.set('6,5,0', EMIT.indexOf(12));
  assert.ok(lit(w, q, 3, []));
  blocks.set('6,5,0', CAMPFIRE_LIT);
  fires.set(1, p(6));
  blocks.set('3,5,0', STONE);
  assert.ok(!lit(w, q, 3, fires.values()));
  blocks.clear();
  const m = e.add('dusk', q);
  w.time = 150;
  run(p(10), 1);
  assert.ok(m.fire);
  assert.equal(m.hp, 18);
  blocks.set('0,5,0', WATER);
  run(p(10), 1);
  assert.ok(!m.fire);
});
test('Мирная, творчество, неуязвимость и однократная добыча', () => {
  const { e, w, hits, drops, run } = fixture(),
    s = p(1),
    m = e.add('crag', p(0));
  w.mode = 'creative';
  run(s, 50);
  assert.deepEqual(hits, []);
  assert.ok(e.hit(m, 2, s));
  assert.ok(!e.hit(m, 50, s));
  run(s, 6);
  assert.ok(e.hit(m, 50, s));
  run(s, 15);
  assert.ok(!e.hit(m, 50, s));
  assert.equal(drops.length, 1);
  assert.equal(e.list.size, 0);
  e.setLevel('peaceful');
  assert.ok(!e.add('dusk', p(0)));
});
test('Ночная популяция — дистанция, сектор обзора, лимит, удаление', () => {
  const { e, w } = fixture(),
    players = [p(0), p(30)];
  w.day = 0;
  for (let i = 0; i < 50; i++) {
    e.sky = 3;
    e.populate(players);
  }
  assert.ok(e.list.size > 0);
  for (const s of players) {
    const near = [...e.list.values()].filter((m) => distance(s, m) <= 64);
    assert.ok(near.length <= Math.ceil(rules.first * rules.perPlayer));
    assert.ok(near.every((m) => distance(m, s) >= 24 && s.z - m.z <= distance(s, m) * 0.2));
  }
  for (let i = 0; i < 215; i++) e.step(0.1, [], false);
  assert.equal(e.list.size, 0);
});
test('Добыча превращается в предметы и оружие', () => {
  for (const [grid, id] of [
    [['pelt'], 'leather'],
    [['dark_fiber', 'dark_fiber'], 'wool'],
    [['stone_core', null, 'coal'], 'furnace'],
    [['fang', null, 'stick'], 'fang_knife'],
    [['dusk_shard', 'fang', 'dark_fiber', 'stick'], 'dusk_blade'],
  ]) {
    assert.equal(craftResult(grid.map((id) => (id ? { id } : null)))?.id, id);
  }
  assert.equal(attackDamage('dusk_blade'), 8);
});
test('Локальная симуляция и настройка на паузе', async (t) => {
  const { server, net, messages, welcome } = await localGame(t);
  assert.equal(welcome.difficulty, 'normal');
  net.send({ type: 'pause', on: true });
  await messages.wait('paused');
  net.send({ type: 'difficulty', value: 'hard' });
  await messages.wait('difficulty');
  assert.equal(server.world.difficulty, 'hard');
});
test('Два клиента WebSocket — права, одна атака, отключение и сохранение сложности', async (t) => {
  const ctx = await startServer({ mode: 'survival' });
  t.after(() => ctx.stop());
  const host = await ctx.join('Host', { token: ctx.server.hostToken, load: 0 });
  const guest = await ctx.join('Guest', { load: 0 });
  guest.send({ type: 'difficulty', value: 'peaceful' });
  await guest.waitFor('chat', (m) => m.text.includes('хост'));
  assert.equal(ctx.world.difficulty, 'normal');
  host.send({ type: 'chat', text: '/difficulty hard' });
  await guest.waitFor('difficulty');
  const a = ctx.session(host),
    b = ctx.session(guest);
  Object.assign(a, p(0), { id: host.id, y: 50 });
  Object.assign(b, p(9), { id: guest.id, y: 50 });
  ctx.world.time = 450;
  for (let x = -1; x < 12; x++) for (let z = -1; z <= 1; z++) ctx.world.set(x, 49, z, STONE);
  const m = ctx.server.enemies.add('dusk', { ...p(1), y: 50 });
  const [one, two] = await Promise.all(
    [host, guest].map((bot) => bot.waitFor('enemies', (v) => v.list.some((row) => row[6] === 'PrepareAttack'), 5000)),
  );
  assert.deepEqual(one.list, two.list);
  const msg = await host.waitFor('enemyHurt', () => true, 4000);
  assert.equal(msg.hp, 16);
  assert.equal(a.hp, 16);
  await host.close();
  await waitUntil(() => m.target === guest.id, 3500);
  assert.equal(ctx.world.difficulty, 'hard');
  await ctx.world.save();
  const reopened = new WorldStore(ctx.worldDir, { log: () => {} });
  assert.equal(reopened.difficulty, 'hard');
});
test('Скрытность, выбор овцы, страх стада и костёр', () => {
  const { e, fires, run } = fixture(),
    m = e.add('rustle', p(0)),
    s = { ...p(15), sneak: true };
  run(s, 1);
  assert.equal(m.target, 0);
  const sh = createSheep({ ...p(4), id: 22 });
  e.sheep.list.set(sh.id, sh);
  run(s, 1);
  assert.equal(m.target, -22);
  assert.equal(sh.state, 'flee');
  fires.set(1, { x: 2, y: 5, z: 0 });
  run(s, 4);
  assert.equal(m.state, 'Flee');
  assert.ok(m.x < 0.5);
});
test('Сервер отклоняет удар через стену, после разбора стены проходит один удар', async (t) => {
  const { server, net } = await localGame(t),
    s = server.localSession;
  Object.assign(s, { x: 0.5, y: 55, z: 0.5 });
  const w = server.world;
  w.time = 450;
  for (let x = 0; x <= 3; x++) {
    w.set(x, 54, 0, STONE);
    for (let y = 55; y <= 58; y++) w.set(x, y, 0, 0);
  }
  w.set(1, 56, 0, STONE);
  const m = server.enemies.add('dusk', { ...p(2), y: 55 });
  m.until = 20;
  server.enemies.aggressive = false;
  const send = () => net.send({ type: 'hitEnemy', id: m.id, slot: 0 });
  send();
  await waitUntil(() => server.enemies.time > 0.25);
  assert.equal(m.hp, 20);
  w.set(1, 56, 0, 0);
  send();
  send();
  await waitUntil(() => m.hp < 20);
  assert.equal(m.hp, 19);
});
test('Реальная шахта генератора даёт тёмное место для Камнеспина днём', () => {
  const { e, w } = fixture();
  const gen = (w.gen = new Generator(12345, true));
  const loc = gen.locate('mine', 0, 0);
  const plan = gen.planAt('mine', loc.x, loc.z),
    cache = new Map();
  w.get = (x, y, z) => {
    const key = [x >> 4, z >> 4].join();
    if (!cache.has(key)) cache.set(key, gen.generateChunk(x >> 4, z >> 4).data);
    return cache.get(key)[(y << 8) | ((z & 15) << 4) | (x & 15)];
  };
  w.time = 150;
  e.sky = 14;
  const [dx, dz] = plan.info.dir;
  const s = { x: loc.x - 15 * dx, y: loc.y + 1, z: loc.z - 15 * dz, yaw: Math.atan2(dx, dz) };
  // Кроме Камнеспина под землёй изредка появляется и скелет
  const crag = () => [...e.list.values()].some((m) => m.kind === 'crag');
  for (let i = 0; i < 60 && !crag(); i++) e.populate([s]);
  assert.ok(crag());
  assert.ok([...e.list.values()].every((m) => m.kind === 'crag' || m.kind === 'skeleton'));
});
// ---------- ум и движение
test('Идёт по прямой под любым углом, с плавным разгоном и поворотом', () => {
  const { e, w, run } = fixture(),
    m = e.add('dusk', p(-6, -4)),
    s = p(6, 3),
    start = { x: m.x, z: m.z },
    len = Math.hypot(s.x - m.x, s.z - m.z);
  assert.ok(clear(w, m.c, m, s));
  let speed = 0,
    yaw = m.yaw;
  for (let i = 0; i < 28; i++) {
    const old = { x: m.x, z: m.z };
    run(s, 1);
    const v = Math.hypot(m.x - old.x, m.z - old.z) / 0.1;
    assert.ok(v - speed <= m.c.accel * 0.1 + 0.01, 'разгон ' + v);
    const turn = Math.atan2(Math.sin(m.yaw - yaw), Math.cos(m.yaw - yaw));
    assert.ok(Math.abs(turn) <= m.c.turn * 0.1 + 0.01, 'поворот ' + turn);
    speed = v;
    yaw = m.yaw;
    const off = Math.abs((s.z - start.z) * (m.x - start.x) - (s.x - start.x) * (m.z - start.z)) / len;
    assert.ok(off < 0.05, 'в стороне от прямой на ' + off);
  }
  assert.ok(distance(m, s) < 6);
});
test('Обходит препятствие по спрямлённому пути, не срезая углов', () => {
  const { e, w, blocks } = fixture();
  for (let z = -2; z <= 2; z++) for (let y = 5; y < 8; y++) blocks.set([3, y, z].join(), STONE);
  for (const kind of ['dusk', 'rustle', 'crag']) {
    const m = { ...p(0), c: species[kind] },
      r = path(w, m, p(7));
    assert.ok(r.reached, kind);
    assert.ok(r.length <= 5, kind + ': ' + r.length);
    let from = m;
    for (const q of r) {
      assert.ok(clear(w, m.c, from, q), kind + ' задевает стену');
      from = q;
    }
  }
  assert.equal(e.list.size, 0);
});
test('Широкий Камнеспин забирается на уступ', () => {
  const { e, blocks, run } = fixture(),
    m = e.add('crag', p(0)),
    s = { ...p(8), y: 6 };
  for (let x = 4; x <= 12; x++) for (let z = -6; z <= 6; z++) blocks.set([x, 5, z].join(), STONE);
  run(s, 60);
  assert.equal(m.y, 6);
});
test('Удары быстрее, а щелчками врага не удержать', () => {
  for (const [kind, least] of [
    ['dusk', 15],
    ['rustle', 13],
    ['crag', 9],
  ]) {
    const { e, hits, run } = fixture();
    e.add(kind, p(0));
    run(p(5), 200);
    assert.ok(hits.length >= least, kind + ' ' + hits.length);
    const two = fixture(),
      m = two.e.add(kind, p(0)),
      s = p(1);
    m.hp = 1e6;
    for (let i = 0; i < 200; i++) {
      if (i % 5 === 4 && distance(m, s) < 4.5) two.e.hit(m, 1, s);
      two.run(s, 1);
    }
    assert.ok(two.hits.length >= 5, kind + ' под ударами ' + two.hits.length);
  }
});
test('От замаха можно уйти, если сразу отбежать', () => {
  for (const kind of ['dusk', 'crag']) {
    const { e, hits, run } = fixture(),
      m = e.add(kind, p(0)),
      s = p(4);
    for (let i = 0; i < 80 && m.state !== 'PrepareAttack'; i++) run(s, 1);
    assert.equal(m.state, 'PrepareAttack');
    for (let i = 0; i < 12; i++) {
      s.x += 0.56;
      run(s, 1);
    }
    assert.equal(hits.length, 0, kind);
  }
});
test('Стая окружает, зовёт своих и ищет сбежавшего', () => {
  const { e, blocks, run } = fixture(),
    s = p(5),
    pack = [-2, 0, 2].map((z) => e.add('dusk', p(-4, z))),
    far = e.add('dusk', p(-15, 0));
  run(s, 1);
  assert.ok(pack.every((m) => m.target === 1));
  assert.equal(far.state, 'Investigate');
  run(s, 80);
  const a = pack.map((m) => Math.atan2(m.z - s.z, m.x - s.x)).sort((x, y) => x - y);
  const gaps = a.map((v, i) => (i ? v - a[i - 1] : v + Math.PI * 2 - a.at(-1)));
  assert.ok(Math.max(...gaps) < Math.PI * 1.45, 'с одной стороны: ' + gaps);
  // Игрок скрылся за углом: идут туда, где видели, и находят
  blocks.clear();
  const one = fixture(),
    m = one.e.add('dusk', p(-6));
  for (let z = -3; z <= 3; z++) for (let y = 5; y < 9; y++) one.blocks.set([3, y, z].join(), STONE);
  const q = p(1, 3);
  one.run(q, 3);
  assert.equal(m.target, 1);
  for (const [dx, dz, n] of [
    [0, 0.43, 5],
    [0.43, 0, 12],
    [0, -0.43, 12],
  ])
    for (let i = 0; i < n; i++) {
      q.x += dx;
      q.z += dz;
      one.run(q, 1);
    }
  let lost = m.state === 'Search';
  for (let i = 0; i < 80 && !one.hits.length; i++) {
    one.run(q, 1);
    lost ||= m.state === 'Search';
  }
  assert.ok(lost);
  assert.ok(one.hits.length, 'не нашёл за стеной');
});
test('Недосягаемого не топчется под столбом, а под ударами отбегает', () => {
  const { e, hits, run, blocks } = fixture(),
    m = e.add('dusk', p(-4)),
    s = { ...p(0), y: 9 };
  for (let y = 5; y < 9; y++) blocks.set([0, y, 0].join(), STONE);
  run(s, 60);
  let sum = 0;
  for (let i = 0; i < 40; i++) {
    run(s, 1);
    sum += Math.hypot(m.x - s.x, m.z - s.z);
  }
  assert.ok(sum / 40 > 2, 'топчется: ' + sum / 40);
  assert.equal(hits.length, 0);
  m.x = 1.6;
  m.z = 0.5;
  m.sealed = e.time + 5;
  assert.ok(e.hit(m, 1, s));
  run(s, 15);
  assert.ok(distance(m, s) > 5.5);
});
test('Не залезает в игрока', () => {
  for (const kind of Object.keys(species)) {
    const { e, run } = fixture(),
      s = p(4);
    for (const z of [-1.5, 0.5, 2.5]) e.add(kind, { ...p(0), z });
    run(s, 40);
    let close = 0;
    for (let i = 0; i < 100; i++) {
      run(s, 1);
      close += [...e.list.values()].filter(
        // Шорох после прыжка приземляется вплотную и сразу отскакивает
        (m) =>
          !(m.c.leap && ['Attack', 'Recovery'].includes(m.state)) && Math.hypot(m.x - s.x, m.z - s.z) < m.c.r + 0.45,
      ).length;
    }
    assert.ok(close < 30, kind + ' вплотную ' + close + ' из 300');
  }
});
