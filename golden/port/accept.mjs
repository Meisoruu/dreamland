// Приёмка сервера: миры туда и обратно, шестнадцать игроков, программа, убитая посреди записи.
//   node golden/port/accept.mjs reference target/quick/dreamland-server.exe worlds|crowd|kill
import fs from 'node:fs';
import path from 'node:path';
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { pathToFileURL } from 'node:url';
import { tree } from './tree.mjs';

const [, , reference, exe, what] = process.argv;
process.env.DREAMLAND_SERVER = path.resolve(exe);
const load = (dir, f) => import(pathToFileURL(path.resolve(dir, f)).href);
const old = await load(reference, 'tests/helpers.mjs');
const fresh = await load(tree(reference), 'helpers.mjs');
const { unpackInventory } = await load(reference, 'game/js/inventory.js');
const { WorldStore } = await load(reference, 'server/world-store.mjs');
const { BLOCKS } = await load(reference, 'game/js/blocks.js');
const { sleep } = old;
const LAND = { mode: 'creative', animals: true };

// Прежний сервер отдельной программой — чтобы мерить его в тех же условиях, что новый
if (what === 'js-server') {
  const [dir, port] = process.argv.slice(5);
  const { GameServer } = await load(reference, 'server/server.mjs');
  const server = new GameServer({ port: +port, host: '127.0.0.1', worldDir: dir, legacyFile: null, gameDir: old.GAME_DIR, threePath: old.THREE_PATH, defaultMode: 'survival', animals: true, log: () => {} });
  let ticks = [];
  const step = server.simClock.step.bind(server.simClock);
  server.simClock.step = (...a) => {
    const t = performance.now();
    queueMicrotask(() => ticks.push(performance.now() - t));
    return step(...a);
  };
  console.log('Готово: порт ' + (await server.start()));
  process.stdin.setEncoding('utf8').on('data', async (d) => {
    if (d.includes('ticks')) { console.log('Шаги: ' + ticks.map((t) => t.toFixed(3)).join(' ')); ticks = []; }
    if (d.includes('stop')) { await server.stop(); process.exit(0); }
  });
}

// ——— Мир создан прежней игрой, продолжен новой, потом снова открыт прежней или ещё раз новой ———
// Миры, которые создаёт новая игра, сюда не годятся: с 2.3.0 у них другая земля, и бот, который ищет поверхность прежней игрой, её не знает.
async function day(side, dir, n) {
  const s = await side.startServer({ dir, seed: null, ...LAND });
  const token = s.server.hostToken;
  const enter = async (more) => {
    const b = await s.join('Аня', { token, ...more });
    b.inv = unpackInventory(b.welcome.inv);
    b.first = b.inv.slots.filter(Boolean).map((x) => x.id + x.n).sort();
    b.ws.on('message', (d) => {
      const m = JSON.parse(d.toString());
      if (m.type === 'inv') b.inv = unpackInventory(m);
      if (m.type === 'graves') b.graves = m.list;
      if (m.type === 'items') for (const e of m.list) (b.things ??= new Map()).set(Array.isArray(e) ? e[0] : e.eid, e);
      if (m.type === 'itemGone') b.things?.delete(m.eid);
    });
    return b;
  };
  let a = await enter();
  const at = (p) => (m) => m.x === p.x && m.y === p.y && m.z === p.z;
  const say = async (text) => { await sleep(1050); a.send({ type: 'chat', text }); await a.waitFor('chat', (m) => m.system || m.text === text); };
  let seq = 0;
  const set = async (p, b, slot = 0) => { a.send({ type: 'set', ...p, b, slot, seq: ++seq }); return (await a.waitFor('block', at(p))).b; };
  const memo = path.join(dir, 'memo.json');
  const was = n ? JSON.parse(fs.readFileSync(memo, 'utf8')) : null;
  let g = was?.g;
  if (!n) {
    g = side.groundNearSpawn(s.world);
    for (const [slot, id] of ['chest', 'stone', 'planks', 'diamond'].entries()) {
      a.send({ type: 'inv', op: 'creative', id }); // в руку
      await a.waitFor('inv');
      a.send({ type: 'inv', op: 'click', slot, button: 'left' }); // в ячейку
      await a.waitFor('inv');
    }
    await say('/mode выживание');
    await sleep(100);
    assert.equal(await set({ ...g, y: g.y + 1 }, 'chest', 0), 'chest', side === old ? 'JavaScript' : 'Rust ' + JSON.stringify(a.inbox.slice(-3)));
  } else {
    assert.equal(a.welcome.mode, 'survival', 'режим мира');
    assert.equal(a.welcome.seed, was.seed);
    const { modAt } = a;
    for (const [x, y, z, b] of was.blocks) assert.equal(await modAt.call(a, x, y, z), b, `блок ${x},${y},${z}`);
  }
  // Сундук: что положили в прошлый раз — на месте; положить ещё
  const box = { x: g.x, y: g.y + 1, z: g.z };
  a.send({ type: 'home', ...box });
  const chest = await a.waitFor('chest');
  assert.deepEqual(chest.slots.filter(Boolean).map((x) => [x.id, x.n]), was?.box ?? []);
  a.clearInbox();
  // Ячейки: 0–35 — рюкзак, с 36 — сундук. Половина камня — в сундук, одна стопка из рюкзака — туда же целиком
  const move = (slot, op, button = 'left') => a.send({ type: 'chestMove', op, token: chest.token, seq: ++seq, slot, button });
  const slot = (id) => a.inv.slots.findIndex((x) => x?.id === id);
  move(slot('stone'), 'click', 'right');
  move(36 + 9 * n, 'click');
  move(slot(['planks', 'diamond', 'glass'][n]), 'shift');
  await sleep(300);
  a.send({ type: 'chestClose' });
  a.send({ type: 'home', ...box });
  await sleep(300);
  const seen = a.inbox.filter((m) => m.type === 'chest').at(-1);
  const inBox = seen.slots.filter(Boolean).map((x) => [x.id, x.n]);
  assert.ok(inBox.length > (was?.box.length ?? 0), 'в сундук легло');
  a.send({ type: 'chestClose' });
  // Копать руками и строить
  const blocks = [...(was?.blocks ?? [])];
  if (n) assert.deepEqual(was.kept, a.first, 'рюкзак');
  const cell = [[2, 0], [0, 2], [-2, 0], [0, -2], [1, 1], [-1, 1], [1, -1], [-1, -1], [2, 1], [1, 2]]
    .map(([dx, dz]) => ({ x: g.x + dx, y: side.topBlock(s.world, g.x + dx, g.z + dz), z: g.z + dz }))
    .find((c) => Math.abs(c.y - g.y) < 3 && !blocks.some(([x, , z]) => x === c.x && z === c.z));
  assert.ok(cell, `негде копать: зерно ${a.welcome.seed}, ${JSON.stringify(g)}`);
  a.send({ type: 'dig', ...cell });
  await sleep(4500);
  const what = await a.modAt(cell.x, cell.y, cell.z), above = await a.modAt(cell.x, cell.y + 1, cell.z);
  const dug = await set(cell, 'air', 8).catch((e) => { throw new Error(`${side === old ? 'JavaScript' : 'Rust'}, день ${n}, зерно ${a.welcome.seed}, клетка ${JSON.stringify(cell)}: ${what}, над ней ${above}, ${JSON.stringify(a.inbox.slice(-4)).slice(0, 600)}\n${e.message}`); });
  assert.equal(dug, 'air', 'копать');
  blocks.push([cell.x, cell.y, cell.z, await a.modAt(cell.x, cell.y, cell.z)]);
  // Обрыв связи и возвращение по ключу
  const key = a.welcome.resume;
  a.ws.terminate();
  a = await enter({ resume: key });
  assert.equal(a.welcome.mode, 'survival');
  // Смерть: вещи упали, метка стоит; возродиться и подобрать
  a.clearInbox();
  a.send({ type: 'hp', v: 0 });
  a.send({ type: 'respawn' });
  const pos = await a.waitFor('respawned', () => true, 5000);
  await old.waitUntil(() => a.graves?.length, 3000, 'место смерти');
  // Вещи разлетелись: идти к ближайшей, пока не соберутся все. Упёрся в стену — сервер вернёт, идти иначе
  for (let i = 0, to, aside = 0; a.graves.length; i++) {
    const near = [...a.things?.values() ?? []].map((e) => [...e, Math.hypot(e[3] - pos.x, e[4] - pos.y, e[5] - pos.z)]).filter((e) => e[6] < 12).sort((p, q) => p[6] - q[6])[0];
    assert.ok(i < 500, `вещи не собрались: ${side === old ? 'JavaScript' : 'Rust'}, день ${n}, игрок ${JSON.stringify(pos)}, метка ${a.graves[0]}, ближайшая ${near}, столбик над вещью ${near && Array.from({ length: 9 }, (_, k) => BLOCKS[s.world.get(Math.floor(near[3]), Math.floor(near[4]) - 1 + k, Math.floor(near[5]))]?.name)}`);
    const [, x, y, z] = near ? [0, ...near.slice(3, 6)] : a.graves[0], back = a.inbox.findLast((m) => m.type === 'correct');
    if (back) Object.assign(pos, { x: back.x, y: back.y, z: back.z });
    a.inbox = a.inbox.filter((m) => m.type !== 'correct');
    // Сверху встать точно над клеткой вещи, потом спуститься: она могла упасть в ямку. Упёрся — сдвинуться наугад
    const [cx, cz] = [Math.floor(x) + 0.5, Math.floor(z) + 0.5], over = Math.hypot(cx - pos.x, cz - pos.z) < 0.1;
    if (back) [to, aside] = [[pos.x + Math.random() * 2 - 1, pos.y + Math.random() * 1.3, pos.z + Math.random() * 2 - 1], 6];
    else if (--aside < 0) to = [cx, over ? Math.floor(y) + 0.02 : Math.max(pos.y, Math.floor(y) + 1.05), cz];
    const d = [to[0] - pos.x, to[1] - pos.y, to[2] - pos.z], k = Math.min(1, 0.3 / Math.hypot(...d));
    pos.x += d[0] * k, pos.y += d[1] * k, pos.z += d[2] * k;
    a.send({ type: 'move', x: +pos.x.toFixed(2), y: +pos.y.toFixed(2), z: +pos.z.toFixed(2), yaw: 0, pitch: 0 });
    await sleep(50);
  }
  const kept = a.inv.slots.filter(Boolean).map((x) => x.id + x.n).sort();
  await say(`день ${n}`);
  const seed = a.welcome.seed;
  await s.stop({ keepDir: true });
  fs.writeFileSync(memo, JSON.stringify({ g, seed, box: inBox, blocks, kept }));
  const level = JSON.parse(fs.readFileSync(path.join(dir, 'world', 'level.json'), 'utf8'));
  return { dug, inBox, kept, deaths: level.graves?.length, keys: Object.keys(level).sort().join(' ') };
}

async function worlds() {
  const names = new Map([[old, 'JavaScript'], [fresh, 'Rust']]);
  const chain = async (sides) => {
    const dir = old.makeTempDir(), out = [];
    try {
      for (const [n, side] of sides.entries()) out.push([names.get(side), await day(side, dir, n)]);
    } finally {
      out.dir = dir;
      if (out.length === sides.length) old.removeDir(dir);
    }
    return out;
  };
  for (const c of await Promise.all([chain([old, fresh, old]), chain([old, fresh, fresh])])) {
    for (const [who, r] of c) console.log(`${who}: выкопано → ${r.dug}, в сундуке ${JSON.stringify(r.inBox)}, после смерти собрано ${r.kept.join(' ')}, мест смерти ${r.deaths}`);
    // Новая игра дописывает в level.json свои поля, но ни одного прежнего не теряет
    const [first, ...rest] = c.map(([, r]) => r.keys.split(' '));
    for (const keys of rest) assert.deepEqual(first.filter((k) => !keys.includes(k)), [], 'пропали поля level.json');
    console.log('  мир читают обе игры\n');
  }
}

// ——— Шестнадцать игроков ходят, строят и говорят; сколько длится шаг мира ———
async function crowd() {
  const base = old.makeTempDir();
  const run = async (name, cmd, args) => {
    const dir = path.join(base, name);
    old.writeWorld(dir, { seed: old.TEST_SEED, time: 30 });
    const p = spawn(cmd, args(dir), { windowsHide: true });
    let out = '';
    p.stdout.setEncoding('utf8').on('data', (d) => (out += d));
    p.stderr.setEncoding('utf8').on('data', (d) => (out += d));
    const until = async (re) => { for (let i = 0; i < 400; i++) { const m = out.match(re); if (m) return m; await sleep(25); } throw new Error(out); };
    const [, port] = await until(/Готово: порт (\d+)/);
    let bytes = 0;
    const bots = [];
    for (let i = 0; i < 16; i++) {
      const b = await (name === 'Rust' ? fresh : old).Bot.connect(+port);
      await b.hello({ nick: `Бот${i}` });
      b.ws.on('message', (d) => (bytes += d.length));
      b.at = { ...b.welcome.pos };
      const [cx, cz] = [Math.floor(b.at.x / 16), Math.floor(b.at.z / 16)], list = [];
      for (let z = -6; z <= 6; z++) for (let x = -6; x <= 6; x++) list.push([cx + x, cz + z]);
      while (list.length) b.send({ type: 'chunks', list: list.splice(0, 64) });
      bots.push(b);
    }
    await sleep(3000);
    p.stdin.write('ticks\n');
    await until(/Шаги: .*\n/);
    out = '';
    bytes = 0;
    const start = performance.now();
    for (let n = 0; performance.now() - start < 20_000; n++) {
      for (const [i, b] of bots.entries()) {
        const a = n * 0.12 + i * 0.4;
        b.send({ type: 'move', x: +(b.at.x + Math.cos(a) * (1 + i / 8)).toFixed(2), y: b.at.y, z: +(b.at.z + Math.sin(a) * (1 + i / 8)).toFixed(2), yaw: +(a % 3).toFixed(2), pitch: 0 });
        if (n % 5 === i % 5) b.send({ type: 'swing' });
        if (n % 40 === i) b.send({ type: 'dig', x: Math.floor(b.at.x) + 1, y: Math.floor(b.at.y) - 1, z: Math.floor(b.at.z) });
        if (n % 200 === i * 12) b.send({ type: 'chat', text: `шаг ${n}` });
      }
      for (const b of bots) b.inbox.length = 0;
      await sleep(50);
    }
    const sec = (performance.now() - start) / 1000;
    p.stdin.write('ticks\n');
    const list = (await until(/Шаги: (.*)\r?\n/))[1].split(' ').map(Number).sort((a, b) => a - b);
    const live = bots.filter((b) => b.ws.readyState === 1).length;
    p.stdin.write('stop\n');
    await new Promise((r) => p.once('exit', r));
    const q = (k) => list[Math.min(list.length - 1, Math.floor(list.length * k))].toFixed(2);
    console.log(`${name}: шагов ${list.length} (${(list.length / sec).toFixed(1)} в секунду), середина ${q(0.5)} мс, 95 % ${q(0.95)} мс, дольше всех ${q(1)} мс; на связи ${live} из 16; ${(bytes / sec / 1024).toFixed(0)} КиБ/с всем`);
  };
  try {
    await run('JavaScript', process.execPath, (dir) => [process.argv[1], reference, exe, 'js-server', dir, '0']);
    await run('Rust', path.resolve(exe), (dir) => ['--world', dir, '--port', '0']);
  } finally {
    old.removeDir(base);
  }
}

// ——— Программу убивают посреди записи; мир обязан открыться целым ———
async function kill() {
  const base = old.makeTempDir(), dir = path.join(base, 'world');
  const mods = [];
  for (let x = -96; x < 96; x++) for (let z = -96; z < 96; z++) for (let y = 60; y < 66; y++) mods.push([x, y, z, (x + y + z) % 3 ? 'stone' : 'planks']);
  old.writeWorld(dir, { seed: old.TEST_SEED, mods });
  let mid = 0, n = 0, newer = 0;
  try {
    for (; n < 40; n++) {
      const p = spawn(path.resolve(exe), ['--world', dir, '--port', '0', '--creative', '--no-animals', '--token', 'x'], { windowsHide: true });
      let out = '';
      p.stdout.setEncoding('utf8').on('data', (d) => (out += d));
      p.stderr.setEncoding('utf8').on('data', (d) => (out += d));
      while (!/Готово: порт (\d+)/.test(out)) { assert.equal(p.exitCode, null, out); await sleep(10); }
      assert.ok(!/Внимание/.test(out), out); // мир, открытый после прошлого убийства, — без потерь и восстановлений
      const b = await fresh.Bot.connect(+out.match(/порт (\d+)/)[1]);
      await b.hello({ nick: 'Аня', token: 'x' });
      const c = b.welcome.pos, spot = { x: Math.floor(c.x) + 1, y: Math.floor(c.y) + 2, z: Math.floor(c.z) };
      b.send({ type: 'set', ...spot, b: n % 2 ? 'stone' : 'planks' });
      b.send({ type: 'move', x: +(c.x + 0.01 * (n % 5)).toFixed(2), y: c.y, z: c.z, yaw: 0, pitch: 0 });
      await sleep(60);
      p.stdin.write('save\n');
      await sleep((n % 20) * 1.5);
      const done = /Записано/.test(out);
      const gone = new Promise((r) => p.once('exit', r));
      p.kill('SIGKILL');
      await gone;
      const parts = fs.readdirSync(dir).filter((f) => f.endsWith('.tmp')).length;
      if (!done) mid++;
      const w = new WorldStore(dir, { log: () => {} }); // читает прежняя игра
      assert.deepEqual(w.warnings, []);
      assert.ok(w.modCount >= mods.length, `изменений ${w.modCount} из ${mods.length}`);
      if (parts) newer++;
      await b.close();
    }
  } finally {
    old.removeDir(base);
  }
  console.log(`убит ${n} раз, из них посреди записи ${mid} (недописанный файл остался ${newer} раз): мир каждый раз открылся целым — и новой игрой, и прежней`);
}

if (what !== 'js-server') {
  await { worlds, crowd, kill }[what]();
  process.exit(0);
}
