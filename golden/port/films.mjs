// Сценки для записи движений: обе игры проигрывают их кадр за кадром (`film` в записке), записи ставятся рядом.
//   node golden/port/films.mjs reference <папка записки>
// Сценка: площадка в воздухе, камера, ровные часы и сообщения сервера по времени.
import fs from 'node:fs';
import path from 'node:path';
import { use } from '../lib.mjs';

const out = process.argv[3];
const { HOME, BLOCKS } = await use('blocks.js').then(async (b) => ({ ...b, ...(await use('home-models.js')) }));
const { CLIP_INDEX } = await use('sheep-clips.js'), { STATE_NAMES } = await use('sheep-logic.js');
const { species, swordsman } = await use('enemy-config.js');
const day = 1, noon = 150, CLOCK = day * 600, X = 8.5, Y = 101, Z = 8.5, GRASS = 1;
const home = (item, want = {}) => HOME.findIndex((h) => h?.item === item && Object.entries(want).every(([k, v]) => h[k] === v));
const films = [], views = JSON.parse(fs.readFileSync(new URL('../scenes.json', import.meta.url), 'utf8')).scenes;
// Животные прежних сценок уходят: иначе они загородят новых
const known = new Set();
const film = (name, seconds, events, o = {}) => {
  const own = events.flatMap(([, e]) => (e.type === 'sheep' ? e.list.map((s) => s[0]) : []));
  const gone = [...known].filter((id) => !own.includes(id)).map((id) => [0, { type: 'sheepGone', id }]);
  known.clear();
  for (const id of own) known.add(id);
  films.push({
  name, seconds, fps: 20, day, time: noon, at: [X, Y, Z + 6], yaw: 0, pitch: -0.2,
  blocks: o.at && Math.abs(o.at[0] - X) > 50 ? [] : [[X - 12.5, Y, Z - 12.5, X + 11.5, Y + 6, Z + 11.5, 0], [X - 12.5, Y - 1, Z - 12.5, X + 11.5, Y - 1, Z + 11.5, GRASS], ...(o.extra ?? [])], ...o, extra: undefined, events: [...(o.hand ? [] : [[0, { type: 'inv', ack: 0, s: [], c: 0 }]]), ...gone, ...events].sort((a, b) => a[0] - b[0]),
  });
};
const row = (n, k, gap) => X + (k - (n - 1) / 2) * gap;

// --- Овцы: [id, состояние, клип, начало, x, y, z, yaw, цель x, z, начало пути, скорость, лицо, флаги, взгляд] ---
let next = 100;
const beast = (k, n, { clip = 'idle', state = 'idle', start, face = 0, flags = 0, speed = 0, gap = 1.9, yaw = 0.5, z = Z + 1.5, t = 0, who, time = noon }) => {
  const x = row(n, k, gap), clock = CLOCK + time + t;
  yaw += Math.PI; // лицом к камере
  return [who, STATE_NAMES.indexOf(state), CLIP_INDEX[clip], start ?? clock, x, Y, z, yaw, x + Math.sin(yaw) * speed * 9, z + Math.cos(yaw) * speed * 9, clock, speed, face, flags, 0];
};
const flock = (name, clips, o = {}) => {
  const ids = clips.map(() => next++), n = clips.length;
  const start = ids.map((who, k) => beast(k, n, { who, ...o, clip: 'idle', state: 'idle' }));
  const then = ids.map((who, k) => beast(k, n, { who, t: 0.6, state: 'act', ...o, ...clips[k] }));
  film(name, o.seconds ?? 4, [[0, { type: 'sheep', list: start }], [0.6, { type: 'sheep', list: then }], ...(o.also?.(ids) ?? [])], { pitch: -0.12, at: [X, Y - 0.4, Z + 5] });
};
flock('sheep-1', [{ clip: 'graze', state: 'eat' }, { clip: 'yawn', state: 'yawn', face: 7 }, { clip: 'stretch', state: 'stretch' }, { clip: 'sleep', state: 'sleep', face: 3 }]);
flock('sheep-2', [{ clip: 'jump' }, { clip: 'scared', face: 4 }, { clip: 'joy_hop', face: 1 }, { clip: 'headbutt' }]);
flock('sheep-3', [{ clip: 'crouch' }, { clip: 'notice_player', state: 'alert', face: 2 }, { clip: 'wake', face: 3 }, { clip: 'hurt', face: 5 }], { also: (ids) => [[0.6, { type: 'sheepHit', id: ids[3] }]] });
flock('sheep-4', [{ clip: 'walk', state: 'walk', speed: 0.9, yaw: 1.2 }, { clip: 'panic_run', state: 'flee', speed: 2.6, face: 4, yaw: -2.4 }, { clip: 'death', face: 5 }, { clip: 'idle', flags: 1 }], { seconds: 5, also: (ids) => [[0.6, { type: 'sheepGone', id: ids[2], dead: true, t: CLOCK + noon + 0.6 }]] });
{
  const ids = Array.from({ length: 9 }, () => next++);
  film('sheep-faces', 2, [[0, { type: 'sheep', list: ids.map((who, k) => beast(k % 5, k < 5 ? 5 : 4, { who, face: k, yaw: 0, gap: 1.5, z: k < 5 ? Z + 2.5 : Z - 0.5 })) }]], { pitch: -0.25, at: [X, Y + 0.4, Z + 5.4] });
}
const kind = (n, young = 0, coat = 0) => (n << 2) | (young << 4) | (coat << 8);
for (const [n, name] of [[1, 'cow'], [2, 'hen']]) {
  const near = n === 2 ? { gap: 1.1, z: Z + 3 } : { gap: 2.3, z: Z + 0.5 };
  flock(`${name}-1`, [{ clip: 'graze', state: 'eat' }, { state: 'yawn' }, { state: 'stretch' }, { clip: 'sleep', state: 'sleep' }].map((c, k) => ({ ...c, flags: kind(n, 0, 3 + k * 40) })), near);
  flock(`${name}-2`, [{ state: 'alert' }, { clip: 'joy_hop' }, { clip: 'walk', state: 'walk', speed: 0.8, yaw: 1.4 }, { clip: 'walk', state: 'walk', speed: 0.8, yaw: -1.2, flags: kind(n, 8, 99) }].map((c, k) => ({ flags: kind(n, 0, 7 + k * 60), ...c })), near);
}

// --- Враги: снимки 20 раз в секунду по расписанию состояний ---
const play = (list, seconds, more = {}) => {
  const events = [], T0 = 1000, places = list.map(({ x = X, z = Z, yaw = 0 }) => ({ x, z, yaw }));
  for (let k = 0; k <= seconds * 20 + 1; k++) {
    const t = k / 20, armed = [];
    const mobs = list.flatMap((m, i) => {
      let at = 0, now = null;
      for (const step of m.plan) { if (t >= at - 1e-9) now = { ...step, age: t - at }; at += step.for; }
      if (!now || now.gone) return [];
      const p = places[i];
      if (now.yaw !== undefined) p.yaw = now.yaw;
      if (now.speed) { p.x += Math.sin(p.yaw) * now.speed / 20; p.z += Math.cos(p.yaw) * now.speed / 20; }
      if (m.armed) armed.push(i + 1);
      const hits = m.plan.slice(0, m.plan.findIndex((s) => s.state === now.state && s.at === now.at) + 1).filter((s) => s.hit).length;
      const up = now.state === 'Attack' && m.kind === 'rustle' ? Math.sin(Math.min(1, now.age / 0.4) * Math.PI) * 0.6 : 0;
      return [[more.base + i, m.kind, p.x, Y + up, p.z, p.yaw, now.state, now.age, now.state === 'Death' ? 0 : 10, now.state === 'Chase' ? 1 : 0, !!now.fire, hits, 0, null]];
    });
    events.push([t, { type: 'enemies', list: mobs, armed: armed.map((i) => more.base + i - 1), t: T0 + (more.base ?? 0) * 100 + t, ms: 0, count: mobs.length, aggressive: true, difficulty: 'normal' }]);
  }
  return events;
};
let base = 1;
for (const [key, armed] of [['dusk'], ['rustle'], ['crag'], ['skeleton', false], ['skeleton', true]]) {
  const c = armed ? swordsman : species[key], bones = key === 'skeleton';
  const plan = [
    ...(bones ? [{ state: 'Bones', for: 0.6 }, { state: 'Rise', for: c.rise }] : []),
    { state: 'Idle', for: 0.8 }, { state: 'Alert', for: 0.4 }, { state: 'Chase', for: 1, speed: Math.min(c.run, 2) }, { state: 'PrepareAttack', for: c.wind }, { state: 'Attack', for: c.attack }, { state: 'Recovery', for: c.recover },
    { state: 'Hurt', for: 0.4, hit: true }, { state: 'Wander', for: 0.8, speed: -c.walk, fire: true }, { state: 'Death', for: 1.7 }, { gone: true, for: 9 },
  ].map((s, at) => ({ ...s, at }));
  const seconds = Math.ceil(plan.slice(0, -1).reduce((a, s) => a + s.for, 0) + 0.3);
  film(`foe-${armed ? 'swordsman' : key}`, seconds, play([{ kind: key, armed, x: X - 1.3, z: Z, yaw: 0.4, plan }, { kind: key, armed, x: X + 1.5, z: Z - 0.5, yaw: -1.2, plan }], seconds, { base }), { pitch: -0.1, at: [X, Y, Z + 5], time: bones ? 420 : noon });
  base += 10;
}

// --- Другие игроки: ходьба, присед, удары каждым инструментом, питьё ---
const tools = ['iron_sword', 'iron_pickaxe', 'iron_axe', 'iron_shovel', 'iron_hoe', 'shears', 'grass', null];
for (const [part, items] of [['1', tools.slice(0, 4)], ['2', tools.slice(4)]]) {
  const events = [];
  items.forEach((item, k) => {
    const who = 500 + base * 10 + k;
    events.push([0, { type: 'join', id: who, nick: `Гость ${k + 1}`, item, worn: [null, null, null, null], x: row(4, k, 1.7), y: Y, z: Z + 1.5, yaw: Math.PI + 0.5, pitch: 0, crouch: false, poison: false }]);
    for (const t of [0.4, 1, 1.6]) events.push([t, { type: 'gesture', id: who, item, place: item === 'grass' }]);
    events.push([5.9, { type: 'leave', id: who }]);
  });
  const ids = items.map((_, k) => 500 + base * 10 + k);
  for (let t = 2.4; t < 5.8; t += 0.05) events.push([t, { type: 'pos', list: ids.map((who, k) => [who, row(4, k, 1.7) + Math.sin(t * 2 - 4.8) * 0.8, Y, Z + 1.5 + Math.cos(t * 2 - 4.8) * 0.8 - 0.8, Math.PI + 0.5 + (t - 2.4), 0.2, t > 4.2 ? 1 : 0]) }]);
  if (part === '2') events.push([2.3, { type: 'act', id: ids[3], a: 'drink' }]);
  film(`players-${part}`, 6, events, { pitch: -0.05, at: [X, Y, Z + 5] });
  base += 1;
}

// --- Своя рука: удары каждым инструментом, смена вещи, блок ---
{
  const items = ['iron_sword', 'iron_pickaxe', 'iron_axe', 'iron_shovel', 'iron_hoe', 'shears', 'grass', 'torch', 'apple'];
  const events = [[0, { type: 'inv', ack: 0, s: items.map((i) => [i, 1]), c: 0 }]];
  items.forEach((_, k) => events.push([k * 1.1 + 0.05, `key Digit${k + 1}`], [k * 1.1 + 0.5, 'down Mouse0'], [k * 1.1 + 0.6, 'up Mouse0']));
  film('hand', 10, events, { pitch: 0.1, hand: true });
}

// --- Постройки: дверь, калитка, сундук, факелы ---
{
  const door = home('door', { d: 0, state: 0 }), upper = home('door', { d: 0, state: 1 }), chest = home('chest', { d: 0 }), gate = home('gate', { d: 0, state: 0 });
  const open = [34, 35], [x, y, z] = [X - 0.5, Y, Z + 2.5], set = (t, list) => [t, { type: 'blocks', list: list.flat() }], one = (t, x, y, z, id) => [t, { type: 'block', x, y, z, b: BLOCKS[id]?.name ?? id }];
  const at = [z - 0.5].map(Math.floor)[0], torch = HOME.map((h, i) => [h, i]).filter(([h]) => h?.torch).map(([, i]) => i);
  film('home', 5, [
    one(0.8, x - 2, y, at, open[0]), one(0.8, x - 2, y + 1, at, open[1]), one(0.8, x, y, at, 42), [0.8, { type: 'homeFx', name: 'open', p: [x + 2, y, at] }],
    one(2.6, x - 2, y, at, door), one(2.6, x - 2, y + 1, at, upper), one(2.6, x, y, at, gate), [2.6, { type: 'homeFx', name: 'close', p: [x + 2, y, at] }],
  ], { extra: [[x - 2, y, at, x - 2, y, at, door], [x - 2, y + 1, at, x - 2, y + 1, at, upper], [x, y, at, x, y, at, gate], [x + 2, y, at, x + 2, y, at, chest], [x - 4, y, at - 1, x + 4, y + 2, at - 1, 4], ...torch.slice(0, 1).map((t) => [x + 3, y, at, x + 3, y, at, t])], at: [X, Y, Z + 5.5], pitch: -0.15 });
}

// --- Костёр и факелы вечером, еда на огне, костёр гаснет ---
{
  const at = Z - 0.5 + 2, torch = HOME.map((h, i) => [h, i]).filter(([h]) => h?.torch).map(([, i]) => i);
  film('fire', 6, [
    [0, { type: 'block', x: X - 2.5, y: Y, z: at, b: 'campfire_lit' }], [0, { type: 'block', x: X + 0.5, y: Y, z: at, b: 'campfire_lit' }],
    [1, { type: 'roast', p: [X + 0.5, Y, at], id: 'mutton', t: 0 }], [4, { type: 'block', x: X - 2.5, y: Y, z: at, b: 'campfire' }],
  ], { extra: torch.slice(0, 5).map((t, k) => [X + 1.5 + (k % 3), Y, at - 2 + k, X + 1.5 + (k % 3), Y, at - 2 + k, t]), time: 330, at: [X, Y, Z + 5.5], pitch: -0.2 });
}

// --- Вещи на земле, падающий песок, место смерти ---
film('drops', 5, [
  [0, { type: 'items', list: ['iron_sword', 'grass', 'apple', 'iron_pickaxe', 'torch', 'wool'].map((i, k) => [900 + k, i, k === 1 ? 20 : 1, row(6, k, 1), Y + 0.3, Z + 2.5]) }],
  [1, { type: 'graves', fresh: null, list: [[1, X - 2, Y, Z - 6, 5]] }],
  [1.5, { type: 'fall', x: X - 0.5, y: Y + 6, to: Y, z: Z - 0.5, b: 'sand', o: 'air' }],
  [3.5, { type: 'itemGone', eid: 902, to: null }], [4.9, { type: 'graves', fresh: null, list: [] }],
], { pitch: -0.15, at: [X, Y, Z + 5.5], page: true });

// --- Частицы: грядка, сердечки, скорлупа, яйцо ---
film('farm', 4, ['grow', 'hoe', 'water', 'love', 'shell'].flatMap((name, k) => [0.3, 1.8].map((t) => [t, { type: 'farmFx', name, p: [Math.floor(row(5, k, 1.6)), Y - 1, Z + 1.5] }])).concat([[0.5, { type: 'egg', x: X - 3, y: Y + 1, z: Z + 2, vx: 4, vy: 5, vz: 0 }]]), { pitch: -0.25, at: [X, Y, Z + 5.5] });

// --- Погода ---
film('rain', 4, [[0, { type: 'season', n: 20, on: true, weather: 5 }]], { pitch: -0.1 });
film('calm-night', 4, [[0, { type: 'season', n: 20, on: true, weather: 0 }]], { time: 450, pitch: -0.1 });
film('calm-day', 4, [], { pitch: -0.1 });
for (const [name, seconds, view, events] of [
  ['snow', 4, 'снег', [[0, { type: 'season', n: 20, on: true, weather: 4 }]]],
  ['swamp-night', 4, 'болото', [[0, { type: 'season', n: 20, on: true, weather: 0 }]]],
  ['cave', 4, 'лава', []],
]) {
  const v = views.find((v) => v.name === name || v.name.startsWith(view)), [x, y, z] = v.at;
  film(name, seconds, events, { at: [x, y - 1.62, z], yaw: v.yaw, pitch: v.pitch, time: name === 'swamp-night' ? 430 : noon });
}
film('wake', 6, [[0, 'wake']], { page: true, pitch: 0 });

// --- Только для слуха: картинок нет, пишется список звуков ---
const ear = (name, seconds, events, o = {}) => film(`ear-${name}`, seconds, events, { silent: true, hand: true, fps: 23, ...o });
const id = (name) => BLOCKS.findIndex((b) => b?.name === name);
const bag = (...items) => [0, { type: 'inv', ack: 0, s: items, c: 0 }];
const floors = ['grass', 'dirt', 'stone', 'sand', 'gravel', 'planks', 'leaves', 'glass', 'wool', 'cactus'];
const strips = floors.map((n, k) => [X - 2.5, Y - 1, Z + 10.5 - 2 * k - 1, X + 1.5, Y - 1, Z + 10.5 - 2 * k, id(n)]);
const tap = (t, key, long = 0.1) => [[t, `real down ${key}`], [t + long, `real up ${key}`]];
ear('walk', 7, [bag(), ...tap(0.2, 'KeyW', 6)], { extra: strips, at: [X, Y, Z + 10.5], fly: false });
ear('run', 5, [bag(), [0.1, 'real down ControlLeft'], ...tap(0.2, 'KeyW', 4)], { extra: strips, at: [X, Y, Z + 10.5], fly: false });
ear('sneak', 6, [bag(), [0.1, 'real down ShiftLeft'], ...tap(0.2, 'KeyW', 5), [5.8, 'real up ShiftLeft'], [5.8, 'real up ControlLeft']], { extra: strips, at: [X, Y, Z + 10.5], fly: false });
ear('jump', 5, [bag(), ...[0.4, 1.4, 2.4, 3.4].flatMap((t) => tap(t, 'Space'))], { fly: false });
ear('drop', 3, [bag()], { at: [X, Y + 6, Z], fly: false });
ear('swim', 5, [bag(), ...tap(0.8, 'KeyW', 3.5)], { at: [X, Y + 2, Z + 9], fly: false, extra: [[X - 5.5, Y - 4, Z - 10.5, X + 5.5, Y - 1, Z + 10.5, id('water')]] });
const wall = ['stone', 'dirt', 'log', 'sand', 'leaves', 'glass', 'wool', 'cactus'];
ear('dig', 16, [bag(['iron_pickaxe', 1]), ...wall.flatMap((n, k) => [[k * 2, { type: 'block', x: X - 0.5, y: Y + 1, z: Z + 3.5, b: n }], ...tap(k * 2 + 0.2, 'Mouse0', 1.7)])], { pitch: 0, fly: false });
ear('fist', 4, [bag(), ...tap(0.2, 'Mouse0', 0.1), ...tap(1, 'Mouse0', 0.1), [2, { type: 'block', x: X - 0.5, y: Y + 1, z: Z + 3.5, b: 'stone' }], ...tap(2.2, 'Mouse0', 1.5)], { pitch: 0, fly: false });
ear('build', 8, [bag(...['stone', 'dirt', 'planks', 'sand', 'glass', 'wool', 'leaves'].map((i) => [i, 9])), ...Array.from({ length: 7 }, (_, k) => [[k + 0.1, `real key Digit${k + 1}`], ...tap(k + 0.3, 'Mouse2')]).flat()], { pitch: -0.9, fly: false });
ear('eat', 7, [bag(['apple', 3], ['bottle_clean', 1]), ...tap(0.3, 'Mouse2', 2.5), [3.2, 'real key Digit2'], ...tap(3.6, 'Mouse2', 2.6)], { pitch: 0.3, fly: false });
// Чужие действия вокруг: по материалам, с разных сторон и расстояний
const around = floors.concat('campfire', 'log', 'gravel').flatMap((n, k) => {
  const a = k * 1.1, r = 2 + k * 1.05, p = { x: Math.floor(X + Math.sin(a) * r), y: Y + 1, z: Math.floor(Z + 6 + Math.cos(a) * r) };
  return [[0.3 + k * 0.3, { type: 'block', ...p, b: n }], [4.5 + k * 0.3, { type: 'block', ...p, b: 'air' }]];
});
const news = [
  ...around,
  ...['open', 'close', 'door', 'gate', 'barrel'].flatMap((name, k) => [[9 + k * 0.2, { type: 'homeFx', name, p: [Math.floor(X) - 4 + 2 * k, Y, Z + 2.5] }]]),
  ...['grow', 'hoe', 'water', 'love', 'shell'].map((name, k) => [10.2 + k * 0.2, { type: 'farmFx', name, p: [Math.floor(X) - 2 + k, Y - 1, Z + 1.5] }]),
  [11.4, { type: 'needs', th: 10, ps: 5, on: true }], [11.8, { type: 'needs', th: 10, ps: 0, on: true }],
  [12, { type: 'boil', state: 'start', x: X - 0.5, y: Y, z: Z + 3.5, dur: 3 }], [15, { type: 'boil', state: 'done' }],
  [15.4, { type: 'join', id: 900, nick: 'Гость', item: null, worn: [null, null, null, null], x: X + 3, y: Y, z: Z + 2, yaw: 0, pitch: 0, crouch: false, poison: false }],
  [15.6, { type: 'hit', id: 900 }], [16, { type: 'enemyHurt', rev: 1, hp: 15, kx: 0, kz: 0, kind: 'dusk' }], [16.4, { type: 'itemGone', eid: 1, to: 1 }], [16.8, { type: 'leave', id: 900 }],
];
ear('news', 17, [bag(), ...news], { at: [X, Y, Z + 6] });
const [hx, hz] = [X - 0.5, Z + 5.5];
ear('indoor', 17, [bag(), ...news], { at: [X, Y, Z + 6], extra: [[hx - 2, Y, hz - 2, hx + 2, Y + 3, hz + 2, id('planks')], [hx - 1, Y, hz - 1, hx + 1, Y + 2, hz + 1, 0]] });
ear('campfire', 6, [bag(['iron_axe', 1]), [0, { type: 'block', x: X - 0.5, y: Y, z: Z + 3.5, b: 'campfire_lit' }], [0, { type: 'block', x: X + 2.5, y: Y, z: Z + 1.5, b: 'campfire_lit' }], ...tap(1, 'Mouse0', 2.5), [4, { type: 'block', x: X + 2.5, y: Y, z: Z + 1.5, b: 'campfire' }]], { pitch: -0.6, fly: false });
ear('toss', 4, [bag(['stone', 5], ['iron_sword', 1]), [0.3, 'real key KeyQ'], [1.2, 'real key KeyQ'], [2, 'real key Digit2'], [2.6, 'real key KeyQ'], [3, { type: 'music', name: 'start' }]], { fly: false });
ear('spin', 6, [bag(['iron_sword', 1], ['iron_axe', 1]), ...Array.from({ length: 10 }, (_, k) => [k * 0.55 + 0.2, `real key Digit${1 + (k % 2)}`])]);

fs.mkdirSync(out, { recursive: true });
for (const f of films) fs.writeFileSync(path.join(out, `${f.name}.json`), JSON.stringify(f));
console.log(films.map((f) => `${f.name} ${f.seconds} с`).join(', '));
