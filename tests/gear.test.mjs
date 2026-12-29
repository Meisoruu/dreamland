// Снаряжение: ячейки, карманы, умения каждой вещи, что видят другие игроки, модели и значки.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { startServer, waitUntil, sleep } from './helpers.mjs';
import { GEAR, abilities, cleanWorn, fireRules, softened, POCKETS } from '../game/js/gear.js';
import { GEAR_SHEET, gearParts } from '../game/js/gear-models.js';
import { gearIcons } from '../game/js/gear-icons.js';
import { ITEMS, RECIPES, isItem } from '../game/js/items.js';
import {
  createInventory, packInventory, unpackInventory, apply, addItem, roomFor, wornItems, gearOf, bagCells, countItem,
  ARMOR_START, POCKET_START, POCKET_END, MAIN_END, RESULT, CRAFT_START, CHEST_POCKETS, SLOTS,
} from '../game/js/inventory.js';
import { craftAtStation, canCraftStation } from '../game/js/stations.js';
import { chooseUse } from '../game/js/use-logic.js';
import { createBurnState, stepBurn } from '../game/js/burning-logic.js';
import { HeldGlow, brightest } from '../game/js/hand-light.js';
import { SURVIVAL, SPEED, STATIONS } from '../game/js/config.js';
import { cook } from '../game/js/farm-data.js';
import { veins } from '../game/js/caves.js';
import { STONE, WORKBENCH } from '../game/js/blocks.js';
import { species, skeletons, rules } from '../game/js/enemy-config.js';
import { mulberry32 } from '../game/js/noise.js';
import { sanitize } from '../game/js/net.js';
import { chestMove } from '../server/homes.mjs';
import { Enemies } from '../server/enemies.mjs';

const st = (id, n = 1) => ({ id, n });
const HEAD = ARMOR_START, BODY = HEAD + 1, LEGS = HEAD + 2, FEET = HEAD + 3;
const dressed = (...ids) => {
  const inv = createInventory();
  for (const id of ids) inv.slots[ARMOR_START + GEAR[id].at] = st(id);
  return inv;
};
const total = (list) => {
  const sum = {};
  for (const s of list) if (s) sum[s.id] = (sum[s.id] ?? 0) + s.n;
  return sum;
};
const everything = (inv) => total([...inv.slots.filter((_, i) => i !== RESULT), inv.cursor]);

test('рецепты верстака: из своих материалов получается своя вещь, одна в стопке', () => {
  for (const [id, g] of Object.entries(GEAR)) {
    assert.equal(ITEMS[id].wear, g.at);
    assert.equal(ITEMS[id].max, 1);
    const inv = createInventory();
    assert.equal(canCraftStation(inv, 'workbench', id), false, `${id}: без материалов нельзя`);
    for (const [need, n] of g.needs) { assert.ok(isItem(need), need); addItem(inv, st(need, n)); }
    assert.ok(craftAtStation(inv, 'workbench', id), id);
    assert.deepEqual(everything(inv), { [id]: 1 }, 'материалы потрачены ровно');
  }
});

test('всё снаряжение можно сделать в выживании: материалы добываются, выпадают или собираются', () => {
  // Что есть в мире без рецептов: простые блоки, руды из жил, добыча врагов и животных, обсидиан — лава и вода
  const have = new Set(['log', 'cobblestone', 'sand', 'coal', 'leather', 'feather', 'obsidian']);
  for (const [id] of veins) have.add(Object.keys(ITEMS).find((name) => ITEMS[name].block === id));
  for (const c of Object.values(species)) for (const [id] of c.loot ?? []) have.add(id);
  for (let size = 0; size !== have.size;) {
    size = have.size;
    for (const [from, to] of Object.entries(cook)) if (have.has(from)) have.add(to);
    for (const r of RECIPES) if (r.pattern.flat().every((id) => !id || have.has(id))) have.add(r.out.id);
    for (const r of STATIONS.recipes) if (r.needs.every(([id]) => have.has(id))) have.add(r.out.id);
  }
  assert.ok(!have.has('crystal'), 'кристаллов в мире нет');
  for (const id of Object.keys(GEAR)) assert.ok(have.has(id), `${id}: не из чего сделать`);
});

test('надеть и снять: щелчком, Shift и взаимодействием; чужое место вещь не берёт', () => {
  const inv = createInventory();
  inv.slots[0] = st('pelt_cloak');
  apply(inv, { op: 'click', slot: 0 });
  assert.equal(apply(inv, { op: 'click', slot: HEAD }), false, 'плащ не на голову');
  assert.ok(apply(inv, { op: 'click', slot: BODY }));
  assert.deepEqual([wornItems(inv), inv.cursor], [[null, 'pelt_cloak', null, null], null]);
  // Второе — взаимодействием: снятое ложится туда, откуда взяли новое
  inv.slots[4] = st('obsidian_plate');
  assert.ok(apply(inv, { op: 'equip', slot: 4 }));
  assert.deepEqual([wornItems(inv)[1], inv.slots[4].id], ['obsidian_plate', 'pelt_cloak']);
  // Shift по надетому — в рюкзак, по вещи в рюкзаке — на свободное место
  assert.ok(apply(inv, { op: 'shift', slot: BODY }));
  assert.equal(wornItems(inv)[1], null);
  assert.ok(apply(inv, { op: 'shift', slot: 4 }));
  assert.equal(wornItems(inv)[1], 'pelt_cloak');
  // Обычный предмет ни надеть, ни положить в ячейку
  inv.slots[5] = st('stone', 5);
  assert.equal(apply(inv, { op: 'equip', slot: 5 }), false);
  inv.cursor = st('stone', 5);
  assert.equal(apply(inv, { op: 'click', slot: FEET }), false);
  for (const slot of [-1, RESULT, HEAD, SLOTS, 1.5, null, 'cursor']) assert.equal(apply(inv, { op: 'equip', slot }), false, String(slot));
});

test('карманы: есть только в штанах, туда ложится найденное и оттуда берутся материалы', () => {
  const inv = createInventory();
  assert.equal(apply(inv, { op: 'click', slot: POCKET_START }), false);
  assert.equal(bagCells(inv).length, MAIN_END);
  for (let i = 0; i < MAIN_END; i++) inv.slots[i] = st('stone', 64);
  assert.equal(roomFor(inv, 'leather'), 0);
  inv.slots[LEGS] = st('pocket_pants');
  assert.equal(bagCells(inv).length, MAIN_END + POCKETS);
  assert.equal(roomFor(inv, 'leather'), POCKETS * 64);
  assert.equal(addItem(inv, st('leather', 6)), 0);
  assert.deepEqual(inv.slots[POCKET_START], st('leather', 6));
  assert.equal(countItem(inv, 'leather'), 6);
  assert.ok(craftAtStation(inv, 'workbench', 'pocket_pants'), 'материалы из кармана');
  // Сохранение и сеть: карманы и надетое на месте
  inv.slots[POCKET_END - 1] = st('coal', 3);
  assert.deepEqual(unpackInventory(JSON.parse(JSON.stringify(packInventory(inv)))).slots, inv.slots);
});

test('снять штаны: вещи из карманов уходят в рюкзак, а если им нет места — штаны не снимаются', () => {
  for (const how of ['click', 'shift', 'drop']) {
    const inv = dressed('pocket_pants');
    inv.slots[POCKET_START] = st('coal', 10);
    inv.slots[POCKET_START + 5] = st('egg', 3);
    inv.slots[2] = st('coal', 60);
    const a = { op: how, slot: LEGS };
    const before = everything(inv);
    assert.ok(apply(inv, a), how);
    assert.equal(wornItems(inv)[2], null);
    assert.ok(inv.slots.slice(POCKET_START, POCKET_END).every((s) => s === null));
    assert.deepEqual(total([...inv.slots, inv.cursor, ...(a.out ?? [])]), before, `${how}: ничего не потерялось`);
    // Полный рюкзак
    const full = dressed('pocket_pants');
    for (let i = 0; i < MAIN_END; i++) full.slots[i] = st('stone', 64);
    full.slots[POCKET_START] = st('coal', 1);
    const was = JSON.stringify(full);
    assert.equal(apply(full, { op: how, slot: LEGS }), false, how);
    assert.equal(JSON.stringify(full), was, `${how}: ничего не изменилось`);
  }
});

test('сундук: карман кладёт в сундук и берёт из него, без штанов закрыт', () => {
  const inv = dressed('pocket_pants'), chest = Array(27).fill(null);
  inv.slots[POCKET_START + 2] = st('coal', 5);
  assert.ok(chestMove(inv, chest, { op: 'shift', slot: CHEST_POCKETS + 2 }));
  assert.deepEqual([chest[0], inv.slots[POCKET_START + 2]], [st('coal', 5), null]);
  assert.ok(chestMove(inv, chest, { op: 'click', slot: 36 }));
  assert.ok(chestMove(inv, chest, { op: 'click', slot: CHEST_POCKETS + 8 }));
  assert.deepEqual([chest[0], inv.slots[POCKET_END - 1], inv.cursor], [null, st('coal', 5), null]);
  for (const slot of [63, CHEST_POCKETS + POCKETS, -1]) assert.equal(chestMove(inv, chest, { op: 'click', slot }), false, String(slot));
  inv.slots[LEGS] = null;
  assert.equal(chestMove(inv, chest, { op: 'click', slot: CHEST_POCKETS + 8 }), false);
});

test('сохранения: старые (45 ячеек) открываются, чужое в ячейках снаряжения отбрасывается', () => {
  const old = unpackInventory({ s: [['stone', 5], ...Array(44).fill(0)], c: 0 });
  assert.deepEqual([old.slots.length, old.slots[0]], [SLOTS, st('stone', 5)]);
  const s = Array(SLOTS).fill(0);
  s[HEAD] = ['stone', 5]; s[BODY] = ['feather_boots', 1]; s[FEET] = ['feather_boots', 9];
  const inv = unpackInventory({ s, c: 0 });
  assert.deepEqual([wornItems(inv), inv.slots[FEET].n], [[null, null, null, 'feather_boots'], 1]);
});

test('случайные действия: предметы не теряются и не размножаются', () => {
  const random = mulberry32(77), pick = (a) => a[Math.floor(random() * a.length)];
  for (let round = 0; round < 60; round++) {
    const inv = createInventory();
    for (const id of Object.keys(GEAR)) addItem(inv, st(id));
    for (let k = 0; k < 6 + (round % 40); k++) addItem(inv, st(pick(['stone', 'coal', 'egg', 'leather', 'pocket_pants']), 1));
    for (let i = 0; i < MAIN_END; i++) if (!inv.slots[i] && round % 2) inv.slots[i] = st('dirt', 64);
    const before = everything(inv);
    for (let k = 0; k < 250; k++) {
      let slot = Math.floor(random() * SLOTS);
      if (random() < 0.3) slot = ARMOR_START + Math.floor(random() * 4);
      if (slot === RESULT || (slot >= CRAFT_START && slot < RESULT)) continue;
      const a = { op: pick(['click', 'click', 'shift', 'equip']), slot, button: pick(['left', 'right']) };
      apply(inv, a);
      assert.deepEqual(everything(inv), before, JSON.stringify(a));
      if (!gearOf(inv).pockets) assert.ok(inv.slots.slice(POCKET_START).every((s) => !s), 'в закрытых карманах пусто');
      wornItems(inv).forEach((id, i) => assert.ok(!id || GEAR[id].at === i));
    }
  }
});

test('умения складываются; список надетого из сети проверяется', () => {
  assert.deepEqual(abilities([null, null, null, null]), { light: null, sight: 1, noise: 1, speed: 1, armor: 1, push: 1, fireproof: false, pockets: false });
  const all = abilities(['miner_helmet', 'obsidian_plate', 'pocket_pants', 'feather_boots']);
  assert.ok(Math.abs(all.speed - GEAR.obsidian_plate.speed * GEAR.feather_boots.speed) < 1e-9);
  assert.deepEqual([all.light, all.armor, all.noise, all.fireproof, all.pockets, all.sight], ['miner_helmet', 0.5, 0.5, true, true, 1]);
  assert.deepEqual(cleanWorn(['pelt_cloak', 'pelt_cloak', 'stone', {}, 'feather_boots']), [null, 'pelt_cloak', null, null]);
  assert.deepEqual(cleanWorn('x'), [null, null, null, null]);
  assert.deepEqual(sanitize({ type: 'worn', id: 3, list: ['miner_helmet', 'stone'] }), { type: 'worn', id: 3, list: ['miner_helmet', null, null, null] });
  assert.equal(sanitize({ type: 'worn', id: 'a', list: [] }), null);
});

test('взаимодействие: вещь в руке надевается, но верстак и блоки — как раньше', () => {
  const ground = { x: 0, y: 1, z: 0, block: STONE };
  for (const id of Object.keys(GEAR)) {
    assert.equal(chooseUse(id, ground, null).kind, 'equip');
    assert.equal(chooseUse(id, null, null).kind, 'equip');
    assert.equal(chooseUse(id, { ...ground, block: WORKBENCH }, null).kind, 'station');
  }
  assert.equal(chooseUse('stone', ground, null).kind, 'place');
});

test('панцирь: удар вдвое слабее, но полсердца проходит всегда; горение не начинается, лава жжёт втрое реже', () => {
  const able = abilities([null, 'obsidian_plate', null, null]), bare = abilities([null, null, null, null]);
  assert.deepEqual([1, 2, 3, 5, 6, 8].map((n) => softened(n, able)), [1, 1, 2, 3, 3, 4]);
  assert.equal(softened(6, bare), 6);
  const burn = (gear, seconds) => {
    const state = createBurnState();
    let lost = 0, flames = false;
    for (let t = 0; t < seconds; t += 0.05) {
      const r = stepBurn(state, 0.05, true, false, fireRules(gear, SURVIVAL.fire));
      lost += r.hits.reduce((a, b) => a + b, 0);
      flames ||= r.burning;
    }
    return { lost, flames };
  };
  const without = burn(bare, 6), plate = burn(able, 6);
  assert.ok(without.flames && !plate.flames);
  assert.ok(plate.lost > 0 && plate.lost * 3 < without.lost, `${plate.lost} против ${without.lost}`);
  // Надел панцирь, уже горя, — пламя гаснет
  assert.equal(stepBurn({ remaining: 4, contactTime: 0, damageTime: 0 }, 0.05, false, false, fireRules(able, SURVIVAL.fire)).burning, false);
});

test('каска светит как факел и в чужой руке не мешает; ярче — лава', () => {
  const glow = new HeldGlow();
  for (let i = 0; i < 120; i++) glow.update(1 / 60, brightest('stone_pickaxe', 'miner_helmet'), 0, 0, 0);
  assert.equal(glow.level, GEAR.miner_helmet.light);
  assert.deepEqual(glow.color.toArray().map((v) => +v.toFixed(2)), GEAR.miner_helmet.color);
  assert.deepEqual([brightest('torch', 'miner_helmet'), brightest('lava_bucket', 'miner_helmet'), brightest('torch', null), brightest(null, null)], ['torch', 'lava_bucket', 'torch', null]);
});

// Ровный пол и враги без сервера
function arena() {
  const w = { mode: 'survival', time: 450, day: 1, gen: { column: () => ({ h: 4, biome: 3 }) }, isChunkLoaded: () => true, get: (x, y) => (y < 5 ? STONE : 0) };
  return new Enemies(w, { list: new Map() }, new Map(), { hurt() {}, drop() {} }, mulberry32(5));
}
const player = (x, inv, extra = {}) => ({ x: x + 0.5, y: 5, z: 0.5, yaw: 0, id: 1, inv, ...extra });
test('плащ: враги замечают ближе, скелет не собирается издалека', () => {
  const far = species.dusk.sight * 0.8;
  assert.ok(far > species.dusk.sight * GEAR.pelt_cloak.sight);
  for (const [inv, x, seen] of [[createInventory(), far, true], [dressed('pelt_cloak'), far, false], [dressed('pelt_cloak'), species.dusk.sight * 0.45, true]]) {
    const e = arena(), m = e.add('dusk', player(0));
    e.players = [player(Math.floor(x), inv)];
    assert.equal(!!e.target(m), seen, `${x}`);
  }
  for (const [inv, sneak, x, seen] of [[createInventory(), false, 10, true], [dressed('pelt_cloak'), false, 10, false], [dressed('pelt_cloak'), false, 5, true], [dressed('pelt_cloak'), true, 5, false]]) {
    const e = arena(), m = e.add('skeleton', player(0));
    m.yaw = Math.PI / 2;
    assert.equal(e.notices(m, player(x, inv, { sneak })), seen, `${x} ${sneak} (груда видит с ${skeletons.detect})`);
  }
});

const sessionOf = (s, bot) => s.server.sessions.get(bot.id);
const wear = (s, bot, ...ids) => { for (const id of ids) sessionOf(s, bot).inv.slots[ARMOR_START + GEAR[id].at] = st(id); };

test('сервер: другие видят, что надето, — сразу и при входе; надеть можно действием equip', async (t) => {
  const s = await startServer({ mode: 'survival' });
  t.after(() => s.stop());
  const a = await s.join('А'), b = await s.join('Б');
  sessionOf(s, a).inv.slots[3] = st('miner_helmet');
  a.send({ type: 'inv', op: 'equip', slot: 3, seq: 5 });
  const inv = unpackInventory(await a.waitFor('inv', (m) => m.ack === 5));
  assert.deepEqual([wornItems(inv)[0], inv.slots[3]], ['miner_helmet', null]);
  const seen = await b.waitFor('worn', (m) => m.id === a.id && m.list[0]);
  assert.deepEqual(seen.list, ['miner_helmet', null, null, null]);
  const c = await s.join('В');
  assert.deepEqual(c.welcome.players.find((p) => p.id === a.id).worn, ['miner_helmet', null, null, null]);
  // Чужие и битые номера ячеек ничего не ломают
  for (const slot of [99, -1, 'x', undefined]) a.send({ type: 'inv', op: 'equip', slot, seq: 6 });
  await a.waitFor('inv', (m) => m.ack === 6);
});

test('сервер: панцирь смягчает удары игроков и врагов и отбрасывание', async (t) => {
  const s = await startServer({ mode: 'survival' });
  t.after(() => s.stop());
  const a = await s.join('А'), b = await s.join('Б');
  sessionOf(s, a).inv.slots[0] = st('iron_sword');
  sessionOf(s, b).x += 1.5;
  wear(s, b, 'obsidian_plate');
  a.send({ type: 'attack', id: b.id, slot: 0 });
  const hurt = await b.waitFor('hurt');
  assert.equal(hurt.amount, 4, 'железный меч: 7 → 4');
  assert.ok(hurt.kx > 0.4 && hurt.kx <= 0.5, `отбрасывание вдвое слабее: ${hurt.kx}`);
  await sleep(500);
  const p = sessionOf(s, b), hp = p.hp;
  s.server.enemies.io.hurt({ kind: 'crag' }, p, 6, 1, 0, rules.wave);
  const hit = await b.waitFor('enemyHurt');
  assert.deepEqual([hp - hit.hp, hit.kx], [3, rules.wave / 2]);
});

test('сервер: в сапогах можно бежать быстрее, шаг в них — ещё не бег', async (t) => {
  const s = await startServer({ mode: 'survival' });
  t.after(() => s.stop());
  const a = await s.join('А'), me = sessionOf(s, a);
  wear(s, a, 'feather_boots');
  const run = async (speed) => {
    const t0 = Date.now(), x0 = me.x;
    a.clearInbox();
    while (Date.now() - t0 < 1500) {
      a.send({ type: 'move', x: x0 + speed * (Date.now() - t0) / 1000, y: me.y, z: me.z, yaw: 0, pitch: 0 });
      await sleep(50);
    }
    return me.sprint;
  };
  me.y = 110; // над землёй и постройками: стены не мешают
  assert.equal(await run(SPEED.walk * GEAR.feather_boots.speed), false, 'шаг');
  assert.equal(await run(-SPEED.sprint * GEAR.feather_boots.speed), true, 'бег');
  await a.expectNone('correct', () => true, 50);
});

test('сервер: после смерти надетое и карманы лежат на месте гибели', async (t) => {
  const s = await startServer({ mode: 'survival' });
  t.after(() => s.stop());
  const a = await s.join('А');
  wear(s, a, 'pelt_cloak', 'pocket_pants');
  sessionOf(s, a).inv.slots[POCKET_START + 1] = st('coal', 7);
  a.send({ type: 'respawn' });
  await waitUntil(() => s.server.graves.list.size === 1);
  assert.deepEqual(total([...s.server.items.list.values()].map((e) => e.st)), { pelt_cloak: 1, pocket_pants: 1, coal: 7 });
  assert.ok(sessionOf(s, a).inv.slots.every((x) => !x));
});

test('модели: у каждой вещи есть части для обычных и тонких рук, грани на картинке не накладываются', () => {
  const [W, H] = GEAR_SHEET.size, taken = new Uint8Array(W * H);
  for (const rects of GEAR_SHEET.layout().values()) for (const [x, y, w, h] of rects) {
    assert.ok(w > 0 && h > 0 && x + w <= W && y + h <= H, `${x},${y} ${w}×${h}`);
    for (let j = y; j < y + h; j++) for (let i = x; i < x + w; i++) { assert.equal(taken[j * W + i], 0); taken[j * W + i] = 1; }
  }
  const allowed = [['head'], ['torso', 'cape', 'rArm', 'lArm'], ['torso', 'rLeg', 'lLeg'], ['rLeg', 'lLeg']];
  for (const [id, g] of Object.entries(GEAR)) for (const slim of [false, true]) {
    const parts = gearParts(id, slim);
    assert.ok(parts.length, id);
    for (const p of parts) {
      assert.ok(allowed[g.at].includes(p.part), `${id}: ${p.part}`);
      assert.ok([...p.geometry.attributes.position.array].every(Number.isFinite));
    }
    // Правое и левое — зеркальны
    const side = (name) => parts.filter((p) => p.part === name).map((p) => { p.geometry.computeBoundingBox(); return p.geometry.boundingBox; });
    for (const [r, l] of [['rArm', 'lArm'], ['rLeg', 'lLeg']]) side(r).forEach((box, i) => assert.ok(Math.abs(box.max.x + side(l)[i].min.x) < 1e-6 && Math.abs(box.min.x + side(l)[i].max.x) < 1e-6));
  }
  assert.ok(gearParts('miner_helmet').some((p) => p.glow), 'фонарь каски светится');
});

test('значки: 16×16, у каждого символа есть цвет', () => {
  assert.deepEqual(Object.keys(gearIcons).sort(), Object.keys(GEAR).sort());
  for (const [id, [rows, colors]] of Object.entries(gearIcons)) {
    assert.equal(rows.length, 16, id);
    for (const r of rows) { assert.equal(r.length, 16, `${id}: ${r}`); for (const c of r) assert.ok(c === '.' || colors[c], `${id}: ${c}`); }
  }
});
