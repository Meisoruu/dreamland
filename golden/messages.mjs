// Сообщения сервера: правильные, испорченные и случайные — что из них оставила бы прежняя игра → golden/messages.json.gz.
import { mulberry32, saveJson, use } from './lib.mjs';
const { sanitize } = await use('net.js'), { BLOCKS } = await use('blocks.js'), P = await use('protocol.js'), S = await use('skin-file.js');
const { ITEM_IDS } = await use('items.js');
const r = mulberry32(90), int = (n) => Math.floor(r() * n), pick = (l) => l[int(l.length)];
const c = () => Math.round((r() - 0.5) * 60000 * 100) / 100, h = () => Math.round(r() * 120 * 100) / 100, block = () => pick(BLOCKS).name;
const at = () => ({ x: int(60000) - 30000, y: int(124), z: int(60000) - 30000 }), spot = () => ({ x: c(), y: h(), z: c() });
const item = () => pick([...ITEM_IDS]), stack = () => (r() < 0.3 ? 0 : [item(), 1 + int(70), int(200)]), nick = () => pick(['Вася', 'Bob_1', ' a  b ', '火星人', '', 'x'.repeat(40), '<b>', 'é́q', 'Ⅷ½']);
const hex = 'a0'.repeat(16), png = Buffer.alloc(120);
Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 13, 0x49, 0x48, 0x44, 0x52, 0, 0, 0, 64, 0, 0, 0, 64]).copy(png);
const skin = png.toString('base64');
const inv = () => ({ s: Array.from({ length: int(56) }, stack), c: stack() });
const player = () => ({ id: int(90), nick: nick(), item: item(), worn: [null, 'x', item(), item()], ...spot(), yaw: r() * 20 - 10, pitch: r(), crouch: r() < 0.5, poison: r() < 0.5 });
const sky = () => ({ wind: { mode: pick(['auto', 'fixed', 1]), t0: r() * 9, ox: 1, oz: 2, vx: 50, vz: -3 }, cover: { mode: 'fixed', t0: 1, from: pick([null, 0.5, 7]), value: 2 } });
const many = (n, f) => Array.from({ length: int(n) }, f), flat = (n, f) => many(n, f).flat();
const obst = (n) => flat(n, () => [int(100) - 50, int(100) - 50, int(30)]);
const enemy = () => [int(50), pick(['dusk', 'rustle', 'crag', 'skeleton', 'cow']), c(), h(), c(), r() * 6, pick(['Idle', 'Chase', 'Bones', 'Death', 'Attack', 'Rise', 'Hurt']), r() * 9, int(40), int(9) - 4, r() < 0.5, int(99), pick([0, 0.5, 1]), pick([null, undefined, [spot(), spot()], [{}]])];
const sheep = () => [int(99), int(11), int(25), r() * 99, c(), h(), c(), r() * 6, c(), c(), r() * 99, r() * 4, int(10), int(70000), int(5)];
const kinds = {
  welcome: () => ({ id: int(9), seed: int(2 ** 31), time: r() * 600, dayLength: 600, pos: spot(), players: many(5, player), resume: pick([hex, 'zz', null]), nick: nick(), host: true, local: r() < 0.5, difficulty: pick(['hard', 'peaceful', 'x']), caves: int(5), flora: true, trees: r() < 0.5, land: int(4), fly: true, skins: true, gestures: true, day: int(9), sky: sky(), mode: pick(['creative', 'survival', 0]), inv: inv(), needs: { th: r() * 30, ps: r() * 20 }, thirst: true, hp: int(25) }),
  needs: () => ({ th: r() * 30, ps: r() * 20, on: true }), harm: () => ({ amount: int(24), cause: pick(['thirst', 'poison', 'hunger', 'x']), floor: int(24) }),
  boil: () => ({ state: pick(['start', 'done', 'cancel', 'x']), ...at(), dur: r() * 130, reason: pick(['fire', 'far', 'item', 'q']) }),
  fx: () => ({ id: int(9), poison: true }), equip: () => ({ id: int(9), item: pick([item(), 'x', null]) }), worn: () => ({ id: 1, list: many(6, item) }),
  gesture: () => ({ id: 2, place: true, item: item() }), act: () => ({ id: 3, a: pick(['drink', null, undefined, 'x']) }), fly: () => ({ allowed: true }),
  chest: () => ({ token: int(9), heat: r() * 100, progress: r() * 10, slots: Array.from({ length: pick([27, 18, 3, 4]) }, stack) }), chestClose: () => ({}),
  sleep: () => ({ total: 3, list: many(5, () => { const p = at(); return [1, p.x, p.y, p.z, int(5)]; }) }), egg: () => ({ ...spot(), vx: r(), vy: r(), vz: r() }),
  season: () => ({ weather: int(7), n: int(30) - 3, on: true }), farmFx: () => ({ p: Object.values(at()), name: pick(['grow', 'love', 'x']) }),
  roast: () => ({ p: Object.values(at()), id: pick([null, 'beef', 'x', undefined]), t: r() * 9 }), homeFx: () => ({ p: Object.values(at()), name: pick(['door', 'barrel', 'x']) }),
  inv: () => ({ ack: int(99), ...inv() }), mode: () => ({ mode: pick(['creative', 'x']) }), items: () => ({ list: many(6, () => [int(99), item(), int(5), c(), h(), c(), 5]) }),
  graves: () => ({ list: many(5, () => [int(9), c(), h(), c(), int(4)]), fresh: pick([1, null, 'x']) }), hurt: () => ({ amount: int(24), by: 2, nick: nick(), kx: r() * 4 - 2, kz: r() * 4 - 2 }),
  hit: () => ({ id: 4 }), difficulty: () => ({ value: pick(['easy', 'x', 'constructor']) }), enemyHurt: () => ({ kind: pick(['dusk', 'x']), hp: int(25), rev: int(9), kx: r() * 3 - 1.5, kz: r() * 3 - 1.5 }),
  enemies: () => ({ list: many(70, enemy), armed: many(30, () => int(50)), t: pick([5.5, null]), ms: 0.3, count: 3, aggressive: true, difficulty: pick(['hard', 'normal', 'x']) }),
  sheep: () => ({ list: many(9, sheep) }), music: () => ({ name: pick(['start', 'x']) }), sheepGone: () => ({ id: 5, dead: r() < 0.5, t: pick([4.5, -1, null]) }), sheepHit: () => ({ id: 6 }),
  itemGone: () => ({ eid: 7, to: pick([1, null]) }), chunk: () => ({ cx: int(4000) - 2000, cz: int(4000) - 2000, m: flat(9, () => [int(31744), int(311)]), o: obst(18) }), join: player,
  skin: () => ({ id: 8, data: pick([skin, skin.slice(4), skin + 'AAA=', skin.replace('A', '!')]) }), leave: () => ({ id: 9 }), pos: () => ({ list: many(6, () => [int(9), c(), h(), c(), r() * 9, r(), pick([0, 1, 2.5, 4, 5, 'x'])]) }),
  block: () => ({ ...at(), b: pick([block(), 'x']) }), blocks: () => ({ list: flat(9, () => [...Object.values(at()), 1 + int(310)]) }), fall: () => { const p = at(); return { ...p, to: int(p.y + 2), b: block(), o: block() }; },
  chat: () => ({ text: pick(['привет', ' a\u200b  b\n', '', 'я'.repeat(200), '😀'.repeat(90)]), nick: nick(), system: r() < 0.3 }), players: () => ({ list: many(5, () => ({ id: int(9), nick: nick(), ping: int(20000) - 5000, host: r() < 0.5 })) }),
  pong: () => ({ t: r() * 1e6 }), time: () => ({ t: r() * 600, day: pick([3, -1, null]) }), paused: () => ({ on: true, time: 5, day: int(4) - 1 }), sky: () => ({ sky: sky() }), obst: () => ({ list: obst(30) }),
  correct: spot, respawned: spot, error: () => ({ code: 'version', message: pick(['Нет', '', 'я'.repeat(400)]) }),
};
// Как это снова записал бы сервер: только понятые поля
const pack = (st) => (st ? (st.d ? [st.id, st.n, st.d] : [st.id, st.n]) : null);
function wire(m, raw) {
  if (!m) return null;
  switch (m.type) {
    case 'chunk': return { type: 'chunk', cx: m.cx, cz: m.cz, m: m.mods, o: m.obst };
    case 'block': return { type: 'block', x: m.x, y: m.y, z: m.z, b: BLOCKS[m.id].name };
    case 'fall': return { type: 'fall', x: m.x, y: m.y, z: m.z, to: m.to, b: BLOCKS[m.id].name, o: BLOCKS[m.origin].name };
    case 'chest': return { ...m, slots: m.slots.map((s) => s && (s.d ? { id: s.id, n: s.n, d: s.d } : { id: s.id, n: s.n })) };
    case 'farmFx': return { type: m.type, p: m.p, name: m.name };
    case 'roast': return { type: m.type, p: m.p, id: m.id, t: m.t };
    case 'items': return { type: m.type, list: m.list.map((e) => e.slice(0, 6)) };
    case 'graves': return { ...m, list: m.list.map((e) => e.slice(0, 5)) };
    case 'enemyHurt': return { type: m.type, kind: m.kind, hp: m.hp, rev: m.rev, kx: m.kx, kz: m.kz };
    case 'enemies': return { ...m, t: P.isNum(raw.t) ? raw.t : null, armed: m.list.filter((e) => e[1] === 'skeleton' && m.armed.includes(e[0])).map((e) => e[0]),
      list: m.list.map((e) => { e = [...e]; if (!STATES.includes(e[6])) e[6] = 'Idle'; if (e[13]) e[13] = e[13].map(({ x, y, z }) => ({ x, y, z })); return e; }) };
    default: return m;
  }
}
const STATES = ['Idle', 'Wander', 'Investigate', 'Alert', 'Chase', 'Search', 'Flee', 'PrepareAttack', 'Attack', 'Recovery', 'Hurt', 'Death', 'Bones', 'Rise'];
const junk = () => pick([null, true, false, 0, -1, 1.5, 1e9, 1e15, -70000, '', 'x', '5', 'dusk', [], {}, [1, 2, 3], { x: 1, y: 2, z: 3 }, [null], [[]], '__proto__', 'toString']);
// Испортить одно место где-нибудь внутри
function spoil(v, depth = 0) {
  if (v === null || typeof v !== 'object' || (depth && r() < 0.35)) return junk();
  const keys = Object.keys(v).filter((k) => depth || k !== 'type' || r() < 0.1);
  if (!keys.length) return junk();
  const k = pick(keys), copy = Array.isArray(v) ? [...v] : { ...v }, how = r();
  if (how < 0.15) Array.isArray(copy) ? copy.splice(+k, 1) : delete copy[k];
  else if (how < 0.25 && Array.isArray(copy)) copy.push(junk());
  else copy[k] = spoil(v[k], depth + 1);
  return copy;
}
const texts = [];
for (const [type, make] of Object.entries(kinds)) for (let i = 0; i < 90; i++) {
  let m = JSON.parse(JSON.stringify({ type, ...make() }));
  if (i >= 25) m = spoil(m);
  if (i >= 75) m = spoil(m);
  let text = JSON.stringify(m);
  if (i >= 82) { const at = int(text.length); text = text.slice(0, at) + pick(['', '"', '}', '\\ud83d', '\\', ',', ' ', '1', 'é', '\u0001']) + text.slice(at + int(3)); }
  texts.push(text.toWellFormed());
}
for (let i = 0; i < 400; i++) texts.push(Array.from({ length: int(60) }, () => pick(['{', '}', '[', ']', '"', ':', ',', 'type', '1', '-', 'e', '.', 'null', 'true', '\\', 'u', ' ', 'pos', 'я'])).join(''));
for (const m of [null, 1, 'type', [], {}, { type: null }, { type: 5 }, { type: 'constructor' }]) texts.push(JSON.stringify(m));
let kept = 0;
// Половинка значка (обрезанная пара) в Rust становится знаком �, а в самом конце текста — отбрасывается
const whole = (v) => typeof v === 'string' ? v.replace(/[\ud800-\udbff]$/, '').toWellFormed() : Array.isArray(v) ? v.map(whole) : v && typeof v === 'object' ? Object.fromEntries(Object.entries(v).map(([k, x]) => [k, whole(x)])) : v;
const messages = texts.map((t) => { let m; try { m = JSON.parse(t); } catch { return [t, null]; } const w = wire(sanitize(m), m); if (w) kept++; return [t, whole(w)]; });
// Тексты, ники и адреса
const alphabet = ['a', 'Я', ' ', '  ', '\n', '\t', '_', '-', '.', '<', '\u200b', '\u202e', '\u00a0', '\u3000', '😀', '火', 'é', '́', 'Ⅷ', '½', '٣', '\ufeff', '\0', 'ß', '0', '\u0903', '\u2028'];
const words = Array.from({ length: 1500 }, () => Array.from({ length: int(60) }, () => pick(alphabet)).join('')).filter((s) => s.isWellFormed());
const clean = words.map((s) => [s, P.cleanText(s), P.cleanText(s, 20), P.cleanNick(s)]).filter((e) => e.every((s) => s.isWellFormed()));
const hosts = ['localhost', '::1', '127.0.0.1', '10.0.0.5', '192.168.1.5', '172.16.0.1', '172.32.0.1', '169.254.3.3', '26.1.2.3', '25.9.9.9', '100.64.0.1', '100.128.0.1', '8.8.8.8', '::ffff:192.168.0.2', '192.168.01.5', '192.168.1', '1.2.3.4.5', '256.1.1.1', '10.0.0.x', '', 'example.com', '0x1a.1.1.1', ' 26.1.1.1', '26', '100', '1e1.0.0.1'];
const addresses = [...hosts, ...hosts.map((s) => s + ':25565'), ...hosts.map((s) => `[${s}]:80`), 'a:0', 'a:65535', 'a:65536', 'a:99999', 'a:123456', 'a:', ':5', '[::1]', '[::1]:', '[::1]:0', '[::1]:00080', '[]:5', ' a.b:7 ', 'a b', 'я.рф', 'a_b', 'a:1:2', '[fe80::1%5]:3', '[::1]x', 'x'.repeat(253), 'x'.repeat(254)];
saveJson('messages.json.gz', { messages, clean, lan: hosts.map((s) => [s, P.isLanHost(s), P.vpnOf(s)]), addresses: addresses.map((s) => [s, P.parseAddress(s)]),
  skins: [skin, skin.slice(4), skin + '====', skin + 'AAAA', skin.slice(0, 60), skin.slice(0, 64), 'A'.repeat(32768), 'A'.repeat(32772), skin + 'AA==', skin + 'A==='].map((s) => [s, !!S.cleanSkin(s)]) });
console.log(texts.length, 'сообщений, принято', kept);
