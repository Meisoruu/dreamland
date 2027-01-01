// Эталон разговоров с сервером: игроки ходят, строят, дерутся, едят, спят, пишут в чат, теряют связь и возвращаются,
// а часы и случайные числа — под управлением. Записано всё, что сервер получил, и всё, что ответил каждому.
// Новый сервер получает то же самое и должен ответить тем же, слово в слово.
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { EventEmitter } from 'node:events';
import { GONE, mulberry32, sameTrig, saveJson, seedRandom, use, useServer } from './lib.mjs';
sameTrig();

// --- Время ---
let clock = 1_700_000_000_000, serial = 0;
const START = clock, timers = new Map(), realImmediate = setImmediate, realDate = Date.now;
Date.now = () => clock;
globalThis.setTimeout = (fn, ms = 0, ...a) => { timers.set(++serial, { at: clock + ms, fn: () => fn(...a) }); return serial; };
globalThis.setInterval = (fn, ms) => { timers.set(++serial, { at: clock + ms, fn, every: ms }); return serial; };
globalThis.clearTimeout = globalThis.clearInterval = (id) => timers.delete(id);
function runUntil(to) {
  for (;;) {
    let next = null;
    for (const [id, t] of timers) if (t.at <= to && (!next || t.at < next[1].at)) next = [id, t];
    if (!next) break;
    const [id, t] = next;
    clock = Math.max(clock, t.at);
    if (t.every) t.at += t.every; else timers.delete(id);
    t.fn();
  }
  clock = to;
}
const settle = async (server) => { while (server.world.saving) await new Promise((r) => realImmediate(r)); };

const { GameServer } = await useServer('server.mjs');
const { ITEMS } = await use('items.js');
const B = await use('blocks.js');
const { IDs, F } = await use('farm-data.js');
const { HOME } = await use('home-models.js');
const { createInventory, packInventory, SLOTS } = await use('inventory.js');
const { STATION_RECIPES } = await use('stations.js');
const { species, rules: ENEMY } = await use('enemy-config.js');
const { move: moveBody } = await useServer('enemy-terrain.mjs');
const { PROTOCOL, HEIGHT } = await use('config.js');
const { WorldStore } = await useServer('world-store.mjs');
const { SheepManager } = await useServer('sheep.mjs');
const byName = new Map(B.BLOCKS.flatMap((b, i) => (b ? [[b.name, i]] : [])));
const id = (name) => { const v = byName.get(name); if (v === undefined) throw new Error('нет блока ' + name); return v; };
const ours = (name) => !GONE.includes(name);
const NAMES = Object.keys(ITEMS).filter(ours), PLACE = [...B.PLACEABLE].map((i) => B.BLOCKS[i].name).filter(ours);
const r2 = (v) => Math.round(v * 1000) / 1000;

// --- Подключения ---
let outs = [];
class Socket extends EventEmitter {
  constructor(n) { super(); this.n = n; this.readyState = 1; }
  send(text) { outs.push([this.n, JSON.parse(text)]); }
  close(code, reason) { if (this.readyState > 1) return; this.readyState = 2; outs.push([this.n, { close: code, reason }]); dying.push(this); }
  terminate() { if (this.readyState === 3) return; if (this.readyState === 1) { outs.push([this.n, { cut: 1 }]); dying.push(this); } this.readyState = 2; }
  ping() { outs.push([this.n, { ping: 1 }]); }
}
let dying = [];

// Враги и хозяйство просят сервер что-то сделать прямо посреди шага. В новой игре просьбы выполняются по порядку,
// но после шага: у этого эталона — тоже. И погибший враг лежит там, где его убили
function defer(server) {
  const E = server.enemies, S = server.stock, io = E.io;
  let queue = null;
  const later = (obj, name) => {
    const was = obj[name].bind(obj);
    obj[name] = (...a) => (queue ? void queue.push(() => was(...a)) : was(...a));
  };
  const wrap = (obj, name, before = () => {}) => {
    const was = obj[name].bind(obj);
    obj[name] = (...a) => {
      if (queue) return was(...a);
      queue = [];
      before();
      const out = was(...a), list = queue;
      queue = null;
      for (const f of list) f();
      return out;
    };
  };
  for (const name of ['drop', 'hurt']) later(io, name);
  // Удар по овце действует сразу, сообщения и добыча — потом
  const sheep = io.sheep;
  io.sheep = (m, sh, dmg) => {
    if (!queue) return sheep(m, sh, dmg);
    const hit = server.sheep.hit.bind(server.sheep), res = hit(sh.id, dmg, m.x, m.z, server.clock), body = { ...sh };
    queue.push(() => { server.sheep.hit = () => res; try { sheep(m, body, dmg); } finally { server.sheep.hit = hit; } });
  };
  const hit = E.hit.bind(E);
  E.hit = (m, ...a) => {
    const alive = m.hp, out = hit(m, ...a);
    if (alive && !m.hp) Object.assign(m, { vx: 0, vz: 0, kx: 0, kz: 0, vy: Math.min(m.vy, 0), fire: false, target: 0 });
    return out;
  };
  // Убитый в воздухе падает прямо вниз; прежний сервер подвешивал его в воздухе
  const step = E.step.bind(E);
  E.step = (dt, ...a) => {
    const dead = [...E.list.values()].filter((m) => !m.hp).map((m) => [m, m.skip + dt]);
    step(dt, ...a);
    for (const [m, all] of dead) {
      if (!E.list.has(m.id) || m.far) continue;
      const steps = Math.ceil(all / ENEMY.maxStep - 1e-6);
      for (let i = 0; i < steps; i++) moveBody(server.world, m, all / steps, 0, 0);
    }
  };
  for (const name of ['step', 'hit', 'summon']) wrap(E, name);
  // Хозяйство: блок кормушки меняется сразу, всё остальное — после
  const farm = server.farm, own = Object.create(farm);
  S.f = own;
  own.fx = (...a) => (queue ? void queue.push(() => farm.fx(...a)) : farm.fx(...a));
  own.spend = (...a) => (queue ? void queue.push(() => farm.spend(...a)) : farm.spend(...a));
  own.io = Object.create(farm.io);
  for (const name of ['around', 'drop']) if (farm.io[name]) own.io[name] = (...a) => (queue ? void queue.push(() => farm.io[name](...a)) : farm.io[name](...a));
  for (const name of ['step', 'action']) wrap(S, name);
}

// --- Миры ---
const bag = (hotbar, rest = []) => {
  const inv = createInventory();
  hotbar.forEach((s, i) => { if (s) inv.slots[i] = { id: s[0], n: s[1] ?? 1, ...(s[2] ? { d: s[2] } : {}) }; });
  rest.forEach((s, i) => { if (s) inv.slots[9 + i] = { id: s[0], n: s[1] ?? 1 }; });
  return packInventory(inv);
};
const KITS = {
  кухня: bag([['bread', 9], ['milk'], ['beef', 30], ['bucket'], ['water_bucket'], ['iron_bucket'], ['bottle_dirty'], ['coal', 64], ['chicken', 30]], [['bottle_dirty'], ['bottle_dirty'], ['stick', 64], ['potato', 9]]),
  огород: bag([['iron_hoe'], ['potato', 9], ['torch', 9], ['sand', 9], ['cobblestone', 9], ['water_bucket'], ['shears'], ['wood_slab', 9], ['bottle', 3]], [['bucket'], ['bread', 9]]),
  печник: bag([['beef', 30], ['potato', 30], ['coal', 64], ['mutton', 9], ['chicken', 9], ['egg', 9], ['bottle', 9], ['stick', 64], ['iron_ore', 9]], [['campfire', 9], ['furnace', 9], ['sand', 64], ['bottle_dirty', 1], ['log', 64]]),
  водонос: bag([['bucket'], ['water_bucket'], ['lava_bucket'], ['iron_bucket'], ['bottle', 20], ['milk', 1], ['bottle_dirty', 1], ['bottle_clean', 1], ['wheat', 64]], [['campfire', 9], ['coal', 64], ['bucket'], ['bucket'], ['stick', 64]]),
  садовник: bag([['iron_hoe'], ['daisy', 30], ['tall_grass', 60], ['fertilizer', 64], ['seeds', 64], ['carrot', 64], ['shears'], ['wheat', 64], ['tomato_seed', 30]], [['pot', 9], ['composter', 9], ['trough', 9], ['scarecrow', 9], ['potato', 64], ['lily_pad', 20]]),
  строитель: bag([['iron_pickaxe'], ['iron_shovel'], ['iron_axe'], ['planks', 64], ['door', 64], ['torch', 64], ['chest', 64], ['wood_stairs', 64], ['fence', 64]],
    [['bed', 9], ['gate', 9], ['stone_slab', 64], ['wood_slab', 64], ['furnace', 9], ['workbench', 9], ['sand', 64], ['gravel', 64], ['cactus', 64], ['log', 64], ['campfire', 20], ['barrel', 9], ['lantern', 9], ['glass', 64]]),
  повар: bag([['bottle', 9], ['bottle_dirty', 1], ['campfire', 20], ['coal', 64], ['bread', 9], ['beef', 20], ['bottle_clean', 1], ['apple', 20], ['furnace', 9]],
    [['bottle_dirty', 1], ['bottle_dirty', 1], ['stick', 64], ['iron_ore', 64], ['milk', 1], ['potato', 30], ['soup', 3], ['log', 64], ['chicken', 20], ['cobblestone', 64]]),
  фермер: bag([['iron_hoe'], ['seeds', 64], ['water_bucket'], ['bucket', 1], ['fertilizer', 64], ['wheat', 64], ['shears'], ['egg', 60], ['trough', 9]],
    [['carrot', 30], ['potato', 30], ['tomato_seed', 30], ['composter', 9], ['pot', 9], ['daisy', 9], ['scarecrow', 9], ['hay', 9], ['iron_bucket', 1], ['lava_bucket', 1], ['lily_pad', 9]]),
  боец: bag([['iron_sword'], ['stone_sword', 1, 120], ['bread', 20], ['torch', 64], ['dusk_blade'], ['fang_knife'], ['cobblestone', 64], ['bow', 1].slice(0, 0).length ? null : ['stick', 9], ['apple', 9]],
    [['miner_helmet'], ['pelt_cloak'], ['obsidian_plate'], ['pocket_pants'], ['feather_boots']]),
};
const base = (seed, extra) => ({ seed, land: 2, trees: 2, caves: 3, flora: true, time: 100, players: {}, ...extra });
const player = (kit, at, extra = {}) => ({ ...at, inv: KITS[kit], food: [14, 0], needs: { th: 12, ps: 0 }, hp: 17, ...extra });

const HOST = 'x'.repeat(20);
const SAY = [
  'привет', '/time ночь', '/time 7', '/time', '/time 99', '/time день', '/time полдень пожалуйста', '/fly', '/fly Боря', '/fly Никто', '/clouds', '/clouds мало', '/clouds авто', '/clouds гроза', '/wind',
  '/wind N 7', '/wind з 3,5', '/wind авто', '/wind ю 99', '/wind e 0', '/mode', '/mode творчество', '/mode выживание', '/mode что', '/pvp', '/pvp выкл', '/pvp вкл', '/thirst', '/thirst выкл', '/thirst вкл',
  '/locate родник', '/locate шахта', '/locate тайга', '/locate бол', '/locate ну', '/locate', '/sheep', '/sheep 5', '/sheep 50', '/face', '/face wink 3', '/face авто', '/face кто', '/face yawn 9999', '/sheepstate', '/sheepstate sleep',
  '/sheepstate crouch', '/sheepstate 1 walk', '/sheepstate 999 eat', '/sheepstate где', '/weather', '/weather дождь', '/weather гроза', '/weather ясно', '/weather авто', '/hunger выкл', '/hunger вкл', '/hunger', '/difficulty', '/difficulty hard',
  '/difficulty EASY', '/kick', '/kick Никто', '/kick Вера', '/kick Аня', '/thirst вкл', '/locate саванна', '/неизвестно', '/', '//time', '  много   пробелов  ', 'x'.repeat(180), '😀 смайлик',
];

// Площадка в небе: грядки с посевами, печи с едой, сундуки, кровати, двери, вода, костры, стадо за забором
function yard(seed, at, plan, { size = 9, dense = 0.4, thing: place } = {}) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'kubomir-golden-'));
  fs.writeFileSync(path.join(dir, 'level.json'), JSON.stringify(base(seed)));
  const w = new WorldStore(dir, { log: () => {} }), X = Math.floor(at.x), Z = Math.floor(at.z), Y = 100;
  const below = (n) => Math.floor(plan() * n), pick = (l) => l[below(l.length)], key = (...p) => p.join();
  const home = (item, d, state) => { const i = HOME.findIndex((h) => h?.item === item && h.d === d && h.state === state); if (i < 0) throw new Error(item); return i; };
  const boxes = {}, plots = [], troughs = [], kitchens = [], DIR = [[0, -1], [1, 0], [0, 1], [-1, 0]];
  const free = (x, z) => Math.hypot(x - X, z - Z) > 1.5 && Math.max(Math.abs(x - X), Math.abs(z - Z)) < size && !w.get(x, Y + 1, z) && w.get(x, Y, z) === B.GRASS;
  for (let x = -size; x <= size; x++) for (let z = -size; z <= size; z++) {
    w.set(X + x, Y - 1, Z + z, B.DIRT);
    w.set(X + x, Y, Z + z, B.GRASS);
    if (Math.max(Math.abs(x), Math.abs(z)) === size) w.set(X + x, Y + 1, Z + z, home('fence', 0, 0));
  }
  place?.(w, X, Z, home, id);
  const thing = (n) => Array.from({ length: n }, () => (below(3) ? null : { id: pick(NAMES), n: 1 }));
  for (let i = 0; i < size * size * 4 * dense; i++) {
    const x = X + below(size * 2 - 1) - size + 1, z = Z + below(size * 2 - 1) - size + 1, y = Y + 1, what = below(17);
    if (!free(x, z)) continue;
    if (what < 5) {
      const crop = pick(['wheat', 'carrot', 'potato', 'tomato']), stages = IDs[`crop_${crop}`], wet = below(2);
      w.set(x, Y, z, IDs.soil[wet]);
      if (below(6)) w.set(x, y, z, stages[below(stages.length)]);
      plots.push([key(x, Y, z), [r2(1000 - below(300)), below(700), wet ? below(110) : -below(300)]]);
    } else if (what === 5) w.set(x, Y, z, below(3) ? B.WATER : B.SPRING_WATER);
    else if (what === 6) w.set(x, y, z, below(4) ? B.CAMPFIRE : B.CAMPFIRE_WET);
    else if (what === 7) {
      w.set(x, y, z, B.FURNACE);
      if (below(4)) boxes[key(x, y, z)] = [{ id: pick(['beef', 'potato', 'iron_ore', 'sand', 'egg']), n: 1 + below(9) }, { id: pick(['coal', 'stick', 'planks']), n: 1 + below(5) }, null];
      if (below(2)) kitchens.push([key(x, y, z), { heat: below(20), t: below(7), id: 'roast_beef' }]);
    } else if (what === 8) { w.set(x, y, z, home('chest', below(4), 0)); boxes[key(x, y, z)] = thing(27); }
    else if (what === 9) { w.set(x, y, z, id('barrel')); boxes[key(x, y, z)] = thing(18); }
    else if (what === 10 || what === 11) {
      const d = below(4), [q, r] = [x + DIR[d][0], z + DIR[d][1]];
      if (what === 11) { w.set(x, y, z, home('door', d, 0)); w.set(x, y + 1, z, home('door', d, 1)); }
      else if (free(q, r)) { w.set(x, y, z, home('bed', d, 0)); w.set(q, y, r, home('bed', d, 1)); }
    } else if (what === 12) { const n = below(5); w.set(x, y, z, IDs.trough[n]); if (n) troughs.push(key(x, y, z)); }
    else if (what === 13) w.set(x, y, z, IDs.composter[below(5)]);
    else if (what === 14) w.set(x, y, z, IDs.pot[below(2)]);
    else if (what === 15) w.set(x, y, z, pick([B.WORKBENCH, home('gate', below(4), 0), home('torch', 0, 0), id('hay')]));
    else { w.set(x, y, z, home('stone_slab', 0, 0)); }
  }
  const herd = new SheepManager(w, { random: plan, simNow: () => 0 });
  for (const k of [0, 1, 2, 0]) for (const a of herd.spawnHerd(X + below(9) - 4, Z + below(9) - 4, 2)) Object.assign(a, { kind: k, coat: below(200) });
  if (!w.saveSync()) throw new Error('площадка не записана');
  const files = Object.fromEntries(fs.readdirSync(dir, { recursive: true, withFileTypes: true }).filter((f) => f.isFile() && !f.name.startsWith('level')).map((f) => { const p = path.join(f.parentPath ?? f.path, f.name); return [path.relative(dir, p).replaceAll('\\', '/'), fs.readFileSync(p).toString('base64')]; }));
  const mods = w.modCount;
  fs.rmSync(dir, { recursive: true, force: true });
  return { files, mods, level: { sheep: herd.save(), home: { looted: [], boxes }, farm: { clock: 1000, weather: 1, auto: true, hunger: true, next: 30, plots, kitchens, troughs, campfires: [] } } };
}

async function play({ name, seed, level, steps, cast, local = false, natural = true, weights, cfg = {}, after, files = {}, max = null, script = null }) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'kubomir-golden-'));
  fs.writeFileSync(path.join(dir, 'level.json'), JSON.stringify(level));
  for (const [f, data] of Object.entries(files)) { fs.mkdirSync(path.dirname(path.join(dir, f)), { recursive: true }); fs.writeFileSync(path.join(dir, f), Buffer.from(data, 'base64')); }
  const plan = mulberry32(seed + 5), below = (n) => Math.floor(plan() * n), chance = (p) => plan() < p, pick = (l) => l[below(l.length)];
  const peek = seedRandom(seed);
  clock = START;
  timers.clear();
  const server = new GameServer({ port: 0, host: '127.0.0.1', worldDir: dir, gameDir: path.resolve('reference/game'), threePath: 'x', log: () => {}, defaultMode: 'survival', animals: natural, hostToken: HOST, mode: local ? 'local' : 'public', survival: cfg, ...(max ? { maxMods: max } : {}) });
  defer(server);
  const w = server.world;
  if (local) await server.start(); else await server.start();
  const log = [], stats = {};
  // Всё, что случилось: [время от начала, что, кто, сообщение], и ответы
  const note = (what, n = null, m = null) => {
    const got = new Map();
    for (const [to, msg] of outs) {
      stats[msg.type ?? Object.keys(msg)[0]] = (stats[msg.type ?? Object.keys(msg)[0]] ?? 0) + 1;
      const text = JSON.stringify(msg.type === 'enemies' ? { ...msg, ms: 0 } : msg);
      if (!got.has(to)) got.set(to, []);
      got.get(to).push(text);
    }
    outs = [];
    // Одинаковые ответы разным игрокам — одной записью
    const same = new Map();
    for (const [to, list] of got) { const k = `[${list.join()}]`; same.set(k, [...(same.get(k) ?? []), to]); }
    log.push([clock - START, what, n, m, [...same].map(([k, to]) => [to, JSON.parse(k)]), what === 'tick' ? peek() : 0]);
  };
  const bury = () => { while (dying.length) { const ws = dying.shift(); ws.readyState = 3; ws.emit('close'); note('gone', ws.n); } };
  let conns = 0;
  const bots = cast.map((c) => ({ ...c, queue: [], next: 0, seq: 1, hp: 20, rev: 0, token: 0, boxSeq: 0 }));
  const portOf = new EventEmitter();
  portOf.postMessage = (m) => outs.push([portOf.n, JSON.parse(JSON.stringify(m))]);
  portOf.close = () => {};

  const say = (b, m) => {
    if (!b.ws) return;
    if (b.local) portOf.emit('message', m); else b.ws.emit('message', Buffer.from(JSON.stringify(m)));
    note('msg', b.n, m.resume ? { ...m, resume: `ключ ${m.nick}` } : m);
    listen();
  };
  const listen = () => { // что увидел бы клиент: ответы этого шага уже записаны
    const last = log.at(-1);
    for (const [to, list] of last[4]) for (const n of to) {
      const b = bots.find((o) => o.n === n);
      if (!b) continue;
      for (const m of list) {
        if (m.type === 'welcome') Object.assign(b, { id: m.id, key: m.resume, hp: m.hp, rev: 0, seq: 1, inside: true });
        if (m.type === 'chest') b.token = m.token;
        if (m.type === 'chestClose') b.token = 0;
        if (m.type === 'hurt' || m.type === 'harm') { b.hp = Math.max(m.floor ?? 0, b.hp - m.amount); b.by = m.by; b.tell = true; }
        if (m.type === 'enemyHurt') { b.hp = m.hp; b.rev = m.rev; }
        if (m.type === 'respawned') { b.hp = 20; b.queue = []; }
        if (m.type === 'error') b.inside = false;
      }
    }
  };
  const enter = (b, how = {}) => {
    b.n = ++conns;
    if (b.local) { b.ws = portOf; portOf.n = b.n; server.attachLocalPort(portOf); note('local', b.n); } else {
      b.ws = new Socket(b.n);
      server.wss.emit('connection', b.ws, { socket: { remoteAddress: '127.0.0.1' } });
      note('connect', b.n);
    }
    if (how.silent) return;
    say(b, { type: 'hello', v: PROTOCOL, nick: b.nick, ...(b.host ? { token: HOST } : {}), ...(b.key && !how.keyless ? { resume: b.key } : {}), ...how.hello });
    if (!b.inside) return;
    const s = server.sessions.get(b.id), cx = Math.floor(s.x) >> 4, cz = Math.floor(s.z) >> 4, list = [];
    for (let x = -2; x <= 2; x++) for (let z = -2; z <= 2; z++) list.push([cx + x, cz + z]);
    say(b, { type: 'chunks', list });
  };
  const drop = (b) => { const ws = b.ws; b.inside = false; b.ws = null; if (ws && ws.readyState === 1) { ws.readyState = 3; ws.emit('close'); note('gone', ws.n); } };

  // --- Что вокруг ---
  const feet = (x, y, z) => { let j = Math.floor(y); while (j > 1 && !B.SOLID[w.get(x, j - 1, z)]) j--; return j; };
  const around = (s, test, r = 4) => {
    const list = [], X = Math.floor(s.x), Y = Math.floor(s.y) + 1, Z = Math.floor(s.z);
    for (let x = -r; x <= r; x++) for (let y = -r; y <= r; y++) for (let z = -r; z <= r; z++) if (test(w.get(X + x, Y + y, Z + z), X + x, Y + y, Z + z)) list.push([X + x, Y + y, Z + z]);
    return list.length ? pick(list) : null;
  };
  const cell = (s) => [Math.floor(s.x) + below(9) - 4, Math.floor(s.y) + below(6) - 2, Math.floor(s.z) + below(9) - 4];
  const xyz = ([x, y, z]) => ({ x, y, z });
  const slotOf = (s, test) => { const l = []; for (let i = 0; i < 9; i++) if (s.inv.slots[i] && test(s.inv.slots[i].id)) l.push(i); return l.length ? pick(l) : below(9); };
  const later = (b, ms, m) => b.queue.push({ at: clock + ms, m });
  const near = (s, list, r) => { const l = list.filter((o) => Math.hypot(o.x - s.x, o.y - s.y, o.z - s.z) < r); return l.length ? pick(l) : null; };

  const walk = (b, s) => {
    b.goal = b.goal && Math.hypot(b.goal.x - s.x, b.goal.z - s.z) > 1.5 && !chance(0.01) ? b.goal : null;
    if (!b.goal) {
      const prey = chance(0.5) && near(s, [...server.enemies.list.values(), ...server.sheep.list.values(), ...[...server.sessions.values()].filter((o) => o !== s && o.joined)], 20);
      const c = b.home ??= { x: s.x, z: s.z }, a = plan() * 6.28, r = 2 + plan() * (b.roam ?? 9);
      b.goal = prey ? { x: prey.x, z: prey.z } : { x: c.x + Math.sin(a) * r, z: c.z + Math.cos(a) * r };
      b.speed = pick([0, 1.2, 4.3, 4.3, 5.6]);
      b.sn = b.speed === 1.2 || chance(0.1) ? 1 : 0;
    }
    const d = Math.hypot(b.goal.x - s.x, b.goal.z - s.z) || 1, go = Math.min(d, b.speed * 0.1);
    const x = r2(s.x + ((b.goal.x - s.x) / d) * go), z = r2(s.z + ((b.goal.z - s.z) / d) * go);
    let y = s.y;
    const sides = [[-0.31, -0.31], [-0.31, 0.31], [0.31, -0.31], [0.31, 0.31]].map(([a, c]) => [Math.floor(x + a), Math.floor(z + c)]);
    const wall = (yy) => sides.some(([a, c]) => B.SOLID[w.get(a, Math.floor(yy), c)] || B.SOLID[w.get(a, Math.floor(yy) + 1, c)]);
    if (wall(y)) {
      if (wall(Math.floor(y) + 1)) { b.goal = null; if (chance(0.9)) return; } else y = Math.floor(y) + 1;
    } else y = Math.max(...sides.map(([a, c]) => feet(a, y, c)), y - 0.9);
    if (chance(0.01)) y += 1;
    if (chance(0.004)) return say(b, { type: 'move', x: x + 40, y, z, yaw: 1, pitch: 0 });
    if (b.goal) b.yaw = r2(Math.atan2(-(b.goal.x - s.x), -(b.goal.z - s.z)) + (chance(0.2) ? 1 : 0));
    say(b, { type: 'move', x, y: r2(y), z, yaw: b.yaw ?? 0, pitch: r2(plan() - 0.6), sn: chance(0.02) ? 2 + below(3) : b.sn, slot: b.slot ??= below(9) });
  };

  const ACTS = {
    dig(b, s) {
      const p = chance(0.9) ? around(s, (i) => i && !B.isLiquid(i) && i !== B.BEDROCK, 3) : cell(s), slot = below(9);
      if (!p) return;
      const hard = B.BLOCKS[w.get(...p)];
      say(b, { type: 'dig', ...xyz(p) });
      later(b, pick([60, 300, 900, 1600, 2600]) * (hard ? 1 : 1), { type: 'set', ...xyz(p), b: 'air', slot, seq: ++b.seq });
    },
    place(b, s) {
      const p = chance(0.9) ? around(s, (i, x, y, z) => !i && w.get(x, y - 1, z) && y > 1, 3) : cell(s), slot = chance(0.9) ? slotOf(s, (i) => byName.has(i)) : below(9);
      if (!p) return;
      const held = s.inv.slots[slot]?.id, name_ = w.mode === 'creative' ? pick(PLACE) : byName.has(held) ? held : chance(0.5) ? pick(PLACE) : held;
      const m = { type: 'set', ...xyz(p), b: name_ ?? 'air', slot, seq: ++b.seq };
      if (['torch', 'lantern'].includes(name_) && chance(0.5)) m.wall = below(4);
      if (chance(0.5)) m.up = chance(0.5);
      if (name_ === 'roots') { const r = pick(['hanging_roots', 'roots_up', 'roots']); if (byName.has(r)) m.b = r; }
      say(b, m);
    },
    house(b, s) {
      const p = around(s, (i) => HOME[i] && ['door', 'gate', 'bed', 'chest'].includes(HOME[i].item) || F[i]?.item === 'barrel' || i === B.FURNACE);
      say(b, { type: 'home', ...xyz(p ?? cell(s)) });
    },
    box(b, s) {
      if (!b.token) return ACTS.house(b, s);
      const n = below(4) + 1;
      for (let i = 0; i < n; i++) say(b, { type: 'chestMove', token: b.token, seq: ++b.boxSeq, slot: below(100), op: chance(0.5) ? 'click' : 'shift', button: chance(0.3) ? 'right' : 'left' });
      if (chance(0.3)) say(b, { type: 'chestClose' });
    },
    wake: (b) => say(b, { type: 'wake' }),
    bag(b, s) {
      const op = pick(['click', 'click', 'click', 'shift', 'shift', 'drop', 'equip', 'close', 'creative', 'creativeSet', 'stationCraft', 'stationCraft', 'что']);
      const m = { type: 'inv', op, seq: ++b.seq, slot: chance(0.05) ? 'cursor' : below(SLOTS), button: chance(0.3) ? 'right' : 'left' };
      if (op === 'drop') m.all = chance(0.3);
      if (op.startsWith('creative')) m.id = pick(NAMES);
      if (op === 'stationCraft') { Object.assign(m, xyz(around(s, (i) => i === B.WORKBENCH || i === B.FURNACE) ?? cell(s)), { recipe: pick(STATION_RECIPES).id }); delete m.slot; delete m.button; }
      say(b, m);
      if (op === 'click' && chance(0.8)) later(b, 80, { type: 'inv', op: 'click', seq: ++b.seq, slot: below(36), button: 'left' });
    },
    drink(b, s) {
      if (chance(0.5)) {
        const slot = slotOf(s, (i) => /^bottle_/.test(i));
        say(b, { type: 'useStart', act: 'drink', slot });
        if (chance(0.1)) later(b, 200, { type: 'useStop' });
        later(b, pick([300, 1500, 1800, 2100]), { type: 'use', act: 'drink', slot, seq: ++b.seq });
      } else {
        const p = around(s, (i) => B.isLiquid(i)) ?? cell(s), slot = chance(0.8) ? [...Array(9).keys()].find((i) => !s.inv.slots[i]) ?? 0 : below(9);
        say(b, { type: 'useStart', act: 'sip', slot, ...xyz(p) });
        for (let i = 1; i < 4; i++) later(b, i * 1100, { type: 'use', act: 'sip', slot, ...xyz(p) });
      }
    },
    use(b, s) {
      const act = pick(['fill', 'fuel', 'fuel', 'boil']);
      const slot = slotOf(s, (i) => act === 'fill' ? i === 'bottle' : act === 'boil' ? i === 'bottle_dirty' : ['coal', 'stick', 'log', 'planks'].includes(i));
      say(b, { type: 'use', act, slot, seq: ++b.seq, ...xyz(around(s, (i) => act === 'fill' ? B.isLiquid(i) : [B.CAMPFIRE, B.CAMPFIRE_LIT, B.CAMPFIRE_WET].includes(i)) ?? cell(s)) });
    },
    eat(b, s) {
      const slot = slotOf(s, (i) => ITEMS[i].good?.food || ITEMS[i].food);
      say(b, { type: 'farm', op: 'eat', slot });
      later(b, pick([500, 1200, 1500, 1700]), { type: 'farm', op: chance(0.9) ? 'finish' : 'cancel', slot });
    },
    farm(b, s) {
      const op = pick(['till', 'use', 'use', 'use', 'fill', 'pour', 'animal', 'throw']);
      const slot = slotOf(s, (i) => op === 'till' ? /_hoe$/.test(i) : op === 'fill' ? /bucket$/.test(i) : op === 'pour' ? /_bucket$/.test(i) : op === 'throw' ? i === 'egg' : op === 'animal' ? ['wheat', 'seeds', 'bucket'].includes(i) : true);
      const m = { type: 'farm', op, slot };
      if (op === 'animal') m.id = near(s, [...server.sheep.list.values()], 5)?.id ?? 3;
      else if (op !== 'throw') Object.assign(m, xyz(around(s, (i, x, y, z) => op === 'till' ? B.SOIL_KIND[i] && !w.get(x, y + 1, z) : op === 'fill' ? B.isLiquid(i) : op === 'pour' ? !i || F[i]?.soil || i === B.CAMPFIRE_LIT || HOME[i]?.slab : F[i] || i === B.CAMPFIRE_LIT, 3) ?? cell(s)));
      say(b, m);
    },
    fight(b, s) {
      const e = near(s, [...server.enemies.list.values()], 6), a = near(s, [...server.sheep.list.values()], 6), o = near(s, [...server.sessions.values()].filter((o) => o !== s && o.joined), 6), slot = chance(0.7) ? slotOf(s, (i) => ITEMS[i].tool) : below(9);
      if (e && chance(0.8)) say(b, { type: 'hitEnemy', id: e.id, slot });
      else if (a && chance(0.5)) say(b, { type: chance(0.4) ? 'shear' : 'hitSheep', id: a.id, slot: chance(0.5) ? slotOf(s, (i) => i === 'shears') : slot });
      else say(b, { type: 'attack', id: o?.id ?? below(6), slot });
      if (chance(0.5)) say(b, { type: 'swing', slot });
    },
    enemy: (b) => say(b, { type: 'enemyDebug', open: chance(0.4), ...(chance(0.2) ? { aggressive: chance(0.8) } : {}), spawn: pick(Object.keys(species)) }),
    chat: (b) => say(b, { type: 'chat', text: pick(SAY) }),
    skin: (b) => say(b, { type: 'skin', data: SKINS[below(SKINS.length)] }),
    chunks: (b, s) => say(b, { type: 'chunks', list: Array.from({ length: below(12) }, () => [(Math.floor(s.x) >> 4) + below(15) - 7, (Math.floor(s.z) >> 4) + below(15) - 7]) }),
    ping: (b) => say(b, { type: 'ping', t: r2(clock - START), rtt: below(300) + 0.4 }),
    cave: (b, s) => say(b, { type: 'caveVisit', ...xyz(around(s, (i, x, y, z) => !i && B.SOLID[w.get(x, y - 1, z)], 6) ?? cell(s)) }),
    hp(b) { b.hp = Math.min(20, b.hp + 1); say(b, { type: 'hp', v: b.hp, rev: b.rev || undefined }); },
    die(b) { b.hp = 0; b.tell = true; },
    odd: (b, s) => say(b, pick([{ type: 'move', x: 'a' }, { type: 'set' }, { type: 'нет' }, { type: 'inv' }, { type: 'use', seq: ++b.seq }, { type: 'farm', op: 'use', slot: 40 }, { type: 'move', x: 1e9, y: 1, z: 1, yaw: 0, pitch: 0 }, { type: 'kick', nick: 'Никто' }, { type: 'pause', on: true }, { type: 'set', ...xyz(cell(s)), b: 'bedrock', seq: ++b.seq }])),
    pause(b) { b.paused = !b.paused; say(b, { type: 'pause', on: b.paused }); },
    leave(b) { drop(b); b.back = clock + pick([300, 2000, 6000]); },
    twin(b) { const old = b.ws; b.inside = false; enter(b); if (old.readyState === 1) throw new Error('прежнее подключение живо'); },
  };

  const lines = script?.map(([t, who, m]) => ({ t, b: bots.find((o) => o.nick === who), m }));
  const table = Object.entries(weights ?? {});
  const total = table.reduce((n, [, v]) => n + v, 0);
  const choose = () => { let r = plan() * total; for (const [k, v] of table) if ((r -= v) < 0) return k; return table[0][0]; };

  for (let tick = 0; tick < steps; tick++) {
    const base_ = START + tick * 50;
    if (local && tick === after) {
      // Одиночную игру открыли для других
      await server.openLan(0);
      note('lan');
    }
    for (const b of bots) {
      clock = base_ + 1 + bots.indexOf(b) * Math.min(9, Math.floor(48 / bots.length));
      if (!b.ws && tick >= (b.from ?? 0) && clock >= (b.back ?? 0)) {
        if (b.bad) for (const hello of b.bad) enter({ ...b, ws: null, key: null }, hello.silent ? hello : { hello });
        if (chance(0.15) && b.back) enter({ ...b, ws: null, key: null }, { hello: pick([{ v: 7 }, { v: undefined }, { nick: '  ' }, { nick: bots.find((o) => o !== b && o.inside)?.nick ?? '' }]) });
        enter(b, { keyless: chance(0.3) });
        if (!b.inside) { drop(b); b.back = clock + 2000; }
      }
      const s = b.inside && server.sessions.get(b.id);
      if (!s?.joined) continue;
      if (b.paused) { if (chance(0.03)) ACTS.pause(b); continue; }
      if (script) {
        for (const l of lines) if (l.t === tick && l.b === b && b.inside) {
          const m = typeof l.m === 'function' ? l.m(b, { server, enter, drop }) : l.m;
          if (m) say(b, ['set', 'use', 'inv'].includes(m.type) ? { ...m, seq: ++b.seq } : m);
        }
        if (tick % 40 === 0 && b.inside && !b.mute) ACTS.ping(b);
        bury();
        continue;
      }
      if (b.tell && s.joined && !s.respawnTimer) {
        b.tell = false;
        say(b, { type: 'hp', v: b.hp, rev: b.rev || undefined });
        if (!b.hp) say(b, { type: 'respawn', ...(b.by ? { by: b.by } : {}) });
        b.by = 0;
      }
      if (tick % 2 === 0 && !s.asleep && !s.respawnTimer) walk(b, s);
      const due = b.queue.filter((q) => q.at <= clock);
      b.queue = b.queue.filter((q) => q.at > clock);
      for (const q of due) if (b.inside) say(b, q.m);
      if (b.inside && clock >= b.next) {
        b.next = clock + 40 + below(b.busy ?? 260);
        const act = b.only && chance(0.75) ? pick(b.only) : choose();
        if (!b.host && ['enemy', 'cave'].includes(act) && chance(0.8)) continue;
        if (act === 'pause' && !b.local) continue;
        if (['leave', 'twin'].includes(act) && b.local) continue;
        ACTS[act](b, s);
      }
      bury();
    }
    runUntil(base_ + 50);
    await settle(server);
    note('tick');
    listen();
    bury();
    for (const b of bots) if (b.ws?.readyState === 3) { b.inside = false; b.ws = null; b.back = clock + 1000; }
  }
  if (!server.saveNow()) throw new Error('мир не сохранён');
  const saved = JSON.parse(fs.readFileSync(path.join(dir, 'level.json')));
  for (const t of server.timers) clearInterval(t);
  server.timers = [];
  timers.clear();
  server.http?.closeAllConnections?.();
  await new Promise((r) => (server.http?.listening ? server.http.close(r) : r()));
  fs.rmSync(dir, { recursive: true, force: true });
  console.log(name, log.length, 'событий;', Object.entries(stats).sort((a, c) => c[1] - a[1]).map(([k, v]) => `${k} ${v}`).join(', '));
  return { name, seed, level, files, max, local, natural, token: HOST, start: START, log, saved };
}

// Три настоящих скина 64×64: проверяется только заголовок
const png = (n) => { const b = Buffer.alloc(60 + n); b.set([0x89, 0x50, 0x4e, 0x47, 13, 10, 26, 10, 0, 0, 0, 13]); b.write('IHDR', 12); b.writeUInt32BE(64, 16); b.writeUInt32BE(64, 20); b.fill(n, 30); return b.toString('base64'); };
const SKINS = [png(1), png(2), 'AAAA', png(3).slice(0, 40)];
function spawnOf(seed) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'kubomir-golden-'));
  fs.writeFileSync(path.join(dir, 'level.json'), JSON.stringify(base(seed)));
  const { x, y, z } = new WorldStore(dir, { log: () => {} }).spawn;
  fs.rmSync(dir, { recursive: true, force: true });
  return { x, y, z };
}

const { OBST_Y0 } = await use("cloud-field.js"), CLOUDS = OBST_Y0 + new WorldStore(path.join(os.tmpdir(), "kubomir-golden-sky"), { log: () => {}, land: 2 }).gen.offset + 1;
const STEPS = +(process.argv[3] ?? 0);
const only = process.argv[4];
// Новой прежней игрой, где у Камнеспина три приёма и есть медведь: <папка> 0 night -bear → talk-night-bear.json.gz
const mark = process.argv[5] ?? '';
const RUNS = [
  () => { const seed = 12345, at = spawnOf(seed); return {
    name: 'build', seed, steps: 2400, level: base(seed, { mode: 'creative', time: 60, players: { Аня: player('строитель', at), Боря: player('строитель', { ...at, x: at.x + 2 }) } }),
    cast: [{ nick: 'Аня', host: true, only: ['place', 'place', 'dig', 'house'] }, { nick: 'Боря', only: ['place', 'dig', 'house', 'box'] }, { nick: 'Вера', from: 60, only: ['place', 'dig'] }],
    weights: { place: 30, dig: 12, house: 8, box: 8, bag: 8, chat: 10, farm: 5, use: 5, skin: 1, chunks: 3, ping: 2, odd: 3, leave: 0.6, twin: 0.4, cave: 1, fight: 2, wake: 1 },
  }; },
  () => { const seed = 777, at = spawnOf(seed), p = (dx, dz) => ({ x: at.x + dx, y: at.y, z: at.z + dz }); return {
    name: 'survive', seed, steps: 4800, cfg: {},
    level: base(seed, { time: 200, players: { Аня: player('строитель', p(0, 0)), Боря: player('повар', p(1, 1)), Вера: player('фермер', p(-1, 0), { food: [20, 5] }), Гоша: player('боец', p(0, -1)) } }),
    cast: [{ nick: 'Аня', host: true, only: ['place', 'dig', 'house', 'box', 'bag'] }, { nick: 'Боря', only: ['drink', 'use', 'use', 'eat', 'place', 'farm', 'box'] }, { nick: 'Вера', only: ['farm', 'farm', 'farm', 'fight', 'place'] }, { nick: 'Гоша', from: 100, only: ['fight', 'eat', 'dig'] }],
    weights: { place: 14, dig: 10, house: 8, box: 8, bag: 8, drink: 6, use: 8, eat: 5, farm: 12, fight: 8, chat: 2, skin: 0.5, chunks: 1, ping: 2, odd: 1, leave: 0.4, twin: 0.2, hp: 4, die: 0.8, wake: 2 },
  }; },
  () => { const seed = 4242, at = spawnOf(seed), p = (dx, dz) => ({ x: at.x + dx, y: at.y, z: at.z + dz }); return {
    name: 'night', seed, steps: 1800,
    level: base(seed, { time: 330, difficulty: 'normal', players: { Аня: player('боец', p(40, 0)), Боря: player('боец', p(41, 1)), Вера: player('фермер', p(39, 0)) } }),
    cast: [{ nick: 'Аня', host: true, only: ['fight', 'fight', 'enemy'] }, { nick: 'Боря', only: ['fight', 'fight', 'bag'] }, { nick: 'Вера', only: ['farm', 'fight'] }],
    weights: { place: 4, dig: 6, house: 1, bag: 4, eat: 4, farm: 4, fight: 30, enemy: 2, chat: 0.6, ping: 1, leave: 0.4, hp: 8, cave: 0.3 },
  }; },
  () => { const seed = 90125, at = spawnOf(seed), p = (dx, dz) => ({ x: at.x + dx, y: at.y, z: at.z + dz }); return {
    name: 'single', seed, steps: 1600, local: true, after: 900,
    level: base(seed, { time: 280, players: { Аня: player('строитель', p(0, 0)), Боря: player('повар', p(1, 0)) } }),
    cast: [{ nick: 'Аня', host: true, local: true, only: ['place', 'dig', 'house', 'pause'] }, { nick: 'Боря', from: 960, only: ['use', 'house', 'box', 'drink'] }],
    weights: { place: 14, dig: 14, house: 10, box: 8, bag: 6, drink: 3, use: 6, eat: 5, farm: 5, fight: 2, chat: 3, pause: 1.5, hp: 2, die: 0.4, odd: 2 },
  }; },
  () => { const seed = 31337, at = spawnOf(seed), y = yard(seed, at, mulberry32(seed)), p = (dx, dz) => ({ x: Math.floor(at.x) + 0.5 + dx, y: 101, z: Math.floor(at.z) + 0.5 + dz }); return {
    name: 'farm', seed, steps: 4400, files: y.files, natural: false,
    level: base(seed, { time: 100, ...y.level, players: { Аня: player('садовник', p(0, 0)), Боря: player('печник', p(1, 0)), Вера: player('фермер', p(0, 1), { food: [0, 0], needs: { th: 1, ps: 9 } }), Гоша: player('водонос', p(-1, 0)) } }),
    cast: [{ nick: 'Аня', host: true, roam: 6, only: ['farm', 'farm', 'farm', 'eat'] }, { nick: 'Боря', roam: 6, only: ['farm', 'use', 'eat', 'box', 'drink'] }, { nick: 'Вера', roam: 6, only: ['farm', 'farm', 'fight', 'house'] }, { nick: 'Гоша', roam: 6, only: ['farm', 'use', 'drink', 'farm'] }],
    weights: { place: 6, dig: 4, house: 8, box: 8, bag: 10, drink: 6, use: 10, eat: 6, farm: 20, fight: 8, chat: 1.5, leave: 0.3, hp: 2, die: 0.4, wake: 2 },
  }; },
  () => { let box; const seed = 808, at = spawnOf(seed), y = yard(seed, at, mulberry32(seed), { dense: 0, thing: (w, X, Z, home, id) => {
    const set = (x, dy, z, b) => w.set(X + x, 101 + dy, Z + z, b);
    set(2, 0, 1, B.CAMPFIRE); set(-2, 0, 0, B.CAMPFIRE); set(1, 0, 1, B.CAMPFIRE);
    for (let x = 0; x < 3; x++) w.set(X + 20 + x, CLOUDS - 1, Z, B.STONE); set(3, -1, -1, B.WATER); set(-3, -1, -1, B.SPRING_WATER); set(-3, -1, 2, B.LAVA ?? id('lava'));
    set(1, 0, -2, home('wood_slab', 0, 0)); set(-1, -1, -3, IDs.soil[0]); set(1, -1, -3, IDs.soil[1]); set(1, 0, -3, IDs.crop_wheat[1]);
    set(4, 0, 4, B.DIRT); set(4, 0, 5, B.DIRT);
    set(4, 1, 5, home('door', 0, 0)); set(4, 2, 5, home('door', 0, 1)); set(4, 1, 4, id('torch') ?? home('torch', 0, 0));
    // Сундук заброшенной шахты: рядом — карман, где стоит шахтёр
    const mine = w.gen.locate('mine', X, Z), chest = id('chest');
    look: for (let r = 0; r < 8; r++) for (let cx = (mine.x >> 4) - r; cx <= (mine.x >> 4) + r; cx++) for (let cz = (mine.z >> 4) - r; cz <= (mine.z >> 4) + r; cz++) {
      const at = Math.max(Math.abs(cx - (mine.x >> 4)), Math.abs(cz - (mine.z >> 4))) === r ? w.chunk(cx, cz).indexOf(chest) : -1;
      if (at < 0) continue;
      box = { x: cx * 16 + (at & 15), y: at >> 8, z: cz * 16 + ((at >> 4) & 15) };
      for (let i = 0; i < 3; i++) w.set(box.x + 1, box.y + i, box.z, B.AIR);
      w.set(box.x + 1, box.y - 1, box.z, B.STONE); w.set(box.x, box.y + 1, box.z, B.AIR);
      break look;
    }
    if (!box) throw new Error('нет сундука шахты');
    [-1, 1, 3].forEach((x) => { set(x, 0, 3, home('bed', 2, 0)); set(x, 0, 4, home('bed', 2, 1)); });
  } }), X = Math.floor(at.x), Z = Math.floor(at.z), p = (dx, dz) => ({ x: X + 0.5 + dx, y: 101, z: Z + 0.5 + dz }), c = (x, dy, z) => ({ x: X + x, y: 101 + dy, z: Z + z });
    y.level.sheep.s.push([9, X - 5.5, 109, Z + 5.5, 1, 8, 9, 0, 0, 0, 0, 9, null, null, null, null, null, null, 0, null]); y.level.sheep.n = 10;
    y.level.farm.plots.push([`${X - 1},100,${Z - 3}`, [990, 50, -9]], [`${X + 1},100,${Z - 3}`, [990, 300, 60]]);
    y.level.farm.roasts = [[`${X - 2},101,${Z}`, ['beef', 5]]];
    const A = 'Аня', Б = 'Боря', В = 'Вера', farm = (op, slot, at) => ({ type: 'farm', op, slot, ...at }), use = (act, slot, at) => ({ type: 'use', act, slot, ...at }), chat = (text) => ({ type: 'chat', text }), move = (dx, dy, dz) => ({ type: 'move', x: X + 0.5 + dx, y: 101 + dy, z: Z + 0.5 + dz, yaw: 0, pitch: 0, sn: 0, slot: 0 });
    const eat = (t, slot) => [[t, A, farm('eat', slot)], [t + 36, A, farm('finish', slot)]], K = c(2, 0, 1), K2 = c(-2, 0, 0), K3 = c(1, 0, 1), put = (t, who, at, b, slot, more) => [t, who, { type: 'set', ...at, b, slot, ...more }];
    return {
    name: 'exact', seed, steps: 2500, files: y.files, natural: false,
    level: { ...base(seed, { time: 100, flora: false, ...y.level, players: { Аня: player('кухня', p(0, 0), { food: [3, 0], needs: { th: 4, ps: 9 } }), Боря: player('огород', p(1, 0)), Вера: player('фермер', p(0, 1), { food: [0, 0], needs: { th: 0, ps: 0 } }), Облачный: player('строитель', { x: X + 20.5, y: CLOUDS, z: Z + 0.5 }), Шахтёр: player('боец', { x: box.x + 1.5, y: box.y, z: box.z + 0.5 }) } }) },
    cast: [{ nick: A, host: true }, { nick: Б }, { nick: В }, { nick: 'Плохой', from: 50, bad: [{ v: 7 }, { v: undefined }, { nick: 'Аня' }, { nick: 'Боря' }, { nick: ' ' }, { nick: 'Гость', token: 'не тот' }, { silent: true }] },
      { nick: 'Шахтёр' }, { nick: 'Облачный' }, ...Array.from({ length: 13 }, (_, i) => ({ nick: `Гость ${i + 1}`, from: 1100 + i })), { nick: 'Немой', from: 1760, mute: true }],
    script: [
      [10, 'Шахтёр', { type: 'home', ...box }], [20, 'Шахтёр', { type: 'chestClose' }], [24, 'Шахтёр', { type: 'home', ...box }], [300, 'Шахтёр', (b, h) => { h.drop(b); b.back = Infinity; }],
      [6, A, use('fuel', 7, K3)], [9, A, farm('use', 2, K3)], [12, A, use('boil', 6, K3)], [14, В, farm('pour', 2, c(1, 1, 1))], [18, В, farm('fill', 2, c(1, 1, 1))],
      ...[1, 2].flatMap((i) => [put(20 + i * 9, 'Облачный', { x: X + 20 + i, y: CLOUDS, z: Z }, 'planks', 3), put(140 + i * 9, 'Облачный', { x: X + 20 + i, y: CLOUDS, z: Z }, 'air', 2)]), [100, 'Облачный', { type: 'dig', x: X + 21, y: CLOUDS, z: Z }], [330, 'Облачный', (b, h) => { h.drop(b); b.back = Infinity; }],
      ...eat(20, 0), ...eat(60, 1), ...[...Array(6).keys()].flatMap((i) => eat(100 + i * 38, i % 2 ? 2 : 8)),
      [328, A, move(-1, 0, -1)], [330, A, farm('fill', 3, c(-3, -1, -1))], [333, A, move(0, 0, -1)], [334, A, farm('pour', 3, c(1, 0, -2))], [338, A, farm('pour', 3, c(1, 0, -2))], [342, A, farm('fill', 3, c(1, 0, -2))], [346, A, farm('pour', 3, c(-1, -1, -3))], [350, A, farm('pour', 4, c(1, -1, -3))],
      [352, A, move(1, 0, -1)], [354, A, farm('fill', 3, c(3, -1, -1))], [358, A, farm('pour', 3, K)], [362, A, use('fuel', 7, K)], [363, A, move(0, 0, 0)], [365, A, move(-1, 0, 1)], [366, A, farm('fill', 5, c(-3, -1, 2))], [370, A, farm('pour', 5, c(-3, -1, 2))],
      [373, A, move(0, 0, 0)], [374, A, use('fuel', 7, K2)], [378, A, farm('use', 2, K2)], [382, A, farm('use', 2, K2)], [384, В, { type: 'chunks', list: [[(X - 2) >> 4, Z >> 4]] }], [390, A, use('boil', 6, K2)], [392, Б, { type: 'dig', ...c(-3, 0, -1) }],
      [400, В, { type: 'chunksDrop' }], [700, A, use('fuel', 7, K2)], [705, A, { type: 'inv', op: 'click', slot: 9, button: 'left' }], [706, A, { type: 'inv', op: 'click', slot: 6, button: 'left' }], [707, A, { type: 'inv', op: 'click', slot: 9, button: 'left' }],
      [710, A, use('boil', 6, K2)], [730, A, { type: 'inv', op: 'click', slot: 6, button: 'left' }], [735, A, { type: 'inv', op: 'click', slot: 20, button: 'left' }], [738, A, { type: 'inv', op: 'click', slot: 10, button: 'left' }], [739, A, { type: 'inv', op: 'click', slot: 6, button: 'left' }], [741, A, { type: 'inv', op: 'click', slot: 21, button: 'left' }],
      [742, A, { type: 'inv', op: 'click', slot: 20, button: 'left' }], [744, A, { type: 'inv', op: 'click', slot: 4, button: 'left' }],
      [745, A, use('boil', 6, K2)], [750, A, use('boil', 4, K2)], [755, A, farm('use', 8, K2)], [780, Б, farm('pour', 5, K2)], [790, Б, use('fuel', 4, K2)],
      // факел смывает вода, песок падает, грядку топчут, по костру — вода сверху
      put(800, Б, c(2, 0, -1), 'torch', 2), put(804, Б, c(0, 0, -2), 'torch', 2, { wall: 1 }), [808, Б, farm('fill', 5, c(3, -1, -1))], [812, Б, farm('pour', 5, c(2, 0, -2))], [830, Б, farm('fill', 5, c(2, 0, -2))],
      put(840, Б, c(1, 1, -1), 'sand', 3), put(844, Б, c(1, 0, -1), 'cobblestone', 4), put(848, Б, c(1, 1, -1), 'sand', 3), [852, Б, { type: 'dig', ...c(1, 0, -1) }], put(900, Б, c(1, 0, -1), 'air', 0),
      [912, В, move(0, 0, -1)], [914, В, move(0, 0.9, -2)], [916, В, move(-1, 1.8, -3)], [920, В, move(-1, 3.4, -3)], [922, В, move(-1, 2, -3)], [924, В, move(-1, 0.6, -3)], [926, В, move(-1, -0.06, -3)], [928, В, move(-1, -0.06, -3)], [936, В, move(0, 0, -1)], [940, В, move(0, 0, 1)],
      [942, Б, { type: 'dig', ...c(4, 0, 4) }], [944, Б, move(2, 0, 2)], put(1002, Б, c(4, 0, 4), 'air', 0), [1004, Б, { type: 'dig', ...c(4, 0, 5) }], put(1060, Б, c(4, 0, 5), 'air', 0), [1064, Б, move(1, 0, 0)],
      [1010, A, use('fuel', 7, K2)], [1014, A, farm('use', 2, K2)], [1016, A, use('boil', 21, K2)], [1018, A, { type: 'inv', op: 'click', slot: 20, button: 'left' }], [1019, A, { type: 'inv', op: 'click', slot: 6, button: 'left' }], [1020, A, use('boil', 6, K2)], [1024, Б, farm('fill', 5, c(3, -1, -1))], [1080, Б, farm('pour', 5, c(-2, 1, 0))], [1090, A, use('fuel', 7, K2)],
      [1094, A, use('fuel', 7, K)], [1096, A, move(1, 0, -1)], [1098, A, use('boil', 6, K)],
      [950, Б, farm('till', 0, c(-1, -1, -2))], [954, Б, farm('till', 0, c(0, -1, -3))], [958, Б, farm('use', 1, c(-1, -1, -2))], [962, Б, use('fill', 8, c(-3, -1, -1))],
      [1160, A, use('fuel', 7, K3)], [1163, A, use('boil', 6, K3)], [1166, A, { type: 'inv', op: 'drop', slot: 6, all: true }],
      [1200, A, { type: 'skin', data: SKINS[0] }], [1201, В, { type: 'skin', data: SKINS[2] }], [1210, A, { type: 'skin', data: SKINS[1] }], [1250, A, { type: 'skin', data: SKINS[1] }], [1252, A, { type: 'skin', data: SKINS[1] }],
      ...['noon', 'полночь', 'night', 'ночь', 'вечер', 'midnight', 'полдень', '3'].map((t, i) => [1230 + i * 24, A, chat('/time ' + t)]), [1454, A, chat('/fly !')], [1298, Б, chat('/fly')],
      [1296, 'Плохой', (b, h) => { h.drop(b); b.back = Infinity; }], ...Array.from({ length: 13 }, (_, i) => [1300 + i, `Гость ${i + 1}`, (b, h) => { h.drop(b); b.back = Infinity; }]),
      [1500, A, chat('/time 20')], [1480, A, move(0, 0, 0)], [1482, A, move(0, 0, 1)], ...[A, Б, В].map((who, i) => [1510 + i * 4, who, { type: 'home', ...c(-1 + i * 2, 0, 3) }]), [1530, A, { type: 'chat', text: 'спим' }], [1700, A, { type: 'home', ...c(-1, 0, 3) }], [1704, A, { type: 'wake' }],
      [1720, A, chat('/mode творчество')], put(1724, A, c(0, 1, 2), 'glass', 0), [1728, A, { type: 'inv', op: 'creative', id: 'diamond', slot: 3 }], [1750, A, chat('/mode выживание')], [1740, A, { type: 'difficulty', value: 'hard' }], [1742, Б, { type: 'difficulty', value: 'easy' }], [1744, A, { type: 'pause', on: true }], [1746, A, { type: 'kick', nick: 'Вера' }],
      [2196, A, move(0, 0, 1)], [2198, A, move(0, 0, 0)], [2202, A, use('fuel', 7, K)], [2206, A, farm('use', 2, K)], ...[3, 4, 5, 6].map((i) => [2208 + i, A, use('boil', i, K)]), [2212, Б, farm('fill', 5, c(-2, 1, 0))], [2230, Б, farm('pour', 5, c(2, 1, 1))], [2236, A, use('fuel', 7, K)],
      [2300, A, { type: 'respawn' }], [2302, A, { type: 'hp', v: 0 }], [2303, A, { type: 'respawn' }],
    ],
  }; },
  () => { const seed = 5150, at = spawnOf(seed), y = yard(seed, at, mulberry32(seed), { size: 7 }), p = (dx, dz) => ({ x: Math.floor(at.x) + 0.5 + dx, y: 101, z: Math.floor(at.z) + 0.5 + dz }); return {
    name: 'words', seed, steps: 3600, files: y.files, max: y.mods + 90,
    level: base(seed, { time: 500, mode: 'survival', ...y.level, players: { Аня: player('строитель', p(0, 0)), Боря: player('боец', p(1, 0)), Вера: player('строитель', p(0, 1)) } }),
    cast: [{ nick: 'Аня', host: true, roam: 5, only: ['chat', 'chat', 'chat', 'skin'] }, { nick: 'Боря', roam: 5, only: ['fight', 'enemy', 'chat', 'skin'] }, { nick: 'Вера', roam: 5, only: ['place', 'dig', 'house'] }],
    weights: { place: 14, dig: 10, house: 8, box: 4, bag: 4, eat: 3, farm: 4, fight: 6, chat: 8, enemy: 3, skin: 3, ping: 1, hp: 2, cave: 1, chunks: 1, odd: 1 },
  }; },
  () => { const seed = 2024, at = spawnOf(seed), y = yard(seed, at, mulberry32(seed), { size: 6 }), p = (dx, dz) => ({ x: Math.floor(at.x) + 0.5 + dx, y: 101, z: Math.floor(at.z) + 0.5 + dz }); return {
    name: 'sleep', seed, steps: 3000, files: y.files, local: true, after: 2400,
    level: base(seed, { time: 290, ...y.level, players: { Аня: player('печник', p(0, 0)), Боря: player('садовник', p(1, 0)) } }),
    cast: [{ nick: 'Аня', host: true, local: true, roam: 4, only: ['house', 'house', 'box'] }, { nick: 'Боря', from: 2450, roam: 4, only: ['house', 'farm', 'fight'] }],
    weights: { place: 8, dig: 8, house: 14, box: 8, bag: 6, use: 8, eat: 5, farm: 12, chat: 2, pause: 0.6, hp: 2, die: 1.4, fight: 3 },
  }; },
];
// Каждый прогон — свой файл: снимать и сверять их можно одновременно. С числом шагов — короткая запись для разбора
for (const make of RUNS) {
  const run = make();
  if (only && run.name !== only) continue;
  if (STEPS) run.steps = Math.min(run.steps, STEPS);
  saveJson(`${STEPS ? '../target/' : ''}talk-${run.name}${mark}.json.gz`, await play(run));
}
process.exit(0);
