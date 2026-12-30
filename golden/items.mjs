// Предметы, добыча, инвентарь, верстак, снаряжение, выживание, кнопка взаимодействия → golden/items.json.gz.
import zlib from 'node:zlib';
import { mulberry32, saveJson, use } from './lib.mjs';
const B = await use('blocks.js'), I = await use('items.js'), V = await use('inventory.js'), T = await use('stations.js'), G = await use('gear.js');
const S = await use('survival.js'), A = await use('air-logic.js'), U = await use('burning-logic.js'), F = await use('fov-logic.js'), C = await use('use-logic.js');
const { SURVIVAL } = await use('config.js');
const out = {}, pick = (r, a) => a[Math.floor(r() * a.length)];
const plain = (v) => (v === Infinity ? 'inf' : v);

// Все блоки × все инструменты
const tools = [null, 'dirt', ...I.ITEM_IDS.filter((i) => I.ITEMS[i].tool)];
{
  const r = mulberry32(31);
  out.tools = tools;
  out.drops = B.BLOCKS.map((b) => tools.map((t) => [plain(I.breakTime(b.id, t)), +I.rightTool(b.id, t), I.dropsFor(b.id, t, r).map((s) => [s.id, s.n])]));
  out.ofBlock = B.BLOCKS.map((b) => I.itemOfBlock(b.id) ?? null);
  out.byItem = I.ITEM_IDS.map((i) => [i, I.maxStack(i), I.attackDamage(i), I.fuelTime(i), I.blockOfItem(i) ?? -1, I.drinkOf(i)]);
}
// Сетка создания
{
  const r = mulberry32(32), used = [...new Set(I.RECIPES.flatMap((x) => x.pattern.flat()).filter(Boolean)), 'stone', 'birch_log', 'red_sand', 'dirt'];
  out.craft = Array.from({ length: 6000 }, () => {
    const some = [pick(r, used), pick(r, used)];
    const grid = Array.from({ length: 4 }, () => (r() < 0.35 ? null : { id: r() < 0.9 ? pick(r, some) : pick(r, used), n: 1 }));
    const got = I.craftResult(grid);
    return [grid.map((s) => s?.id ?? null), got ? [got.id, got.n] : null];
  });
  out.craft.push(...I.RECIPES.map((x) => { const g = [0, 1, 2, 3].map((k) => { const id = x.pattern[k >> 1]?.[k & 1]; return id ? { id, n: 1 } : null; }); const got = I.craftResult(g); return [g.map((s) => s?.id ?? null), got ? [got.id, got.n] : null]; }));
}
const state = (inv) => zlib.crc32(JSON.stringify(V.packInventory(inv)));
// Цепочки щелчков
{
  out.chains = [];
  const useful = ['log', 'planks', 'stick', 'cobblestone', 'sand', 'glass', 'pelt', 'coal', 'dirt', 'bottle', 'milk', 'stone_core'];
  for (let c = 0; c < 10; c++) {
    const r = mulberry32(3300 + c), creative = c % 5 === 4, inv = V.createInventory(), wearing = Object.keys(G.GEAR);
    const fill = () => pick(r, r() < 0.5 ? useful : r() < 0.5 ? wearing : I.ITEM_IDS);
    const steps = [];
    for (let i = 0; i < V.MAIN_END; i++) if (r() < 0.6) { const id = fill(); inv.slots[i] = { id, n: 1 + Math.floor(r() * I.maxStack(id)) }; }
    const start = V.packInventory(inv);
    for (let k = 0; k < 2500; k++) {
      const slot = r() < 0.03 ? pick(r, [-1, 54, 1000]) : r() < 0.4 ? 36 + Math.floor(r() * 18) : Math.floor(r() * V.SLOTS), p = r();
      let a;
      if (p < 0.45) a = { op: 'click', slot, button: r() < 0.5 ? 'left' : 'right' };
      else if (p < 0.65) a = { op: 'shift', slot };
      else if (p < 0.67) a = { op: 'close' };
      else if (p < 0.7) a = { op: 'creative', id: r() < 0.1 ? 'nothing' : fill() };
      else if (p < 0.73) a = { op: 'creativeSet', slot, id: fill() };
      else if (p < 0.78) a = { op: 'use', slot };
      else if (p < 0.83) a = { op: 'wear', slot };
      else if (p < 0.88) a = { op: 'equip', slot };
      else if (p < 0.94) a = { op: 'drop', slot: r() < 0.2 ? 'cursor' : slot, all: r() < 0.5 };
      else { const id = fill(); a = { op: 'give', id, n: 1 + Math.floor(r() * 80) }; }
      // give — подобрал с земли: не действие окна, а addItem
      const got = a.op === 'give' ? V.addItem(inv, { id: a.id, n: a.n }) : V.apply(inv, a, creative);
      const thrown = a.out;
      delete a.out;
      const id = pick(r, I.ITEM_IDS);
      steps.push([a, +got, thrown ? thrown.map((s) => (s ? [s.id, s.n, s.d ?? 0] : 0)) : null, state(inv), id, V.roomFor(inv, id), V.countItem(inv, id)]);
    }
    out.chains.push({ creative, start, steps, end: V.packInventory(inv) });
  }
  const junk = [null, 0, 'dirt', [], ['dirt'], ['dirt', 5], ['dirt', '7'], ['dirt', 1e9], ['dirt', 0.5], ['dirt', -4], ['dirt', null], ['dirt', NaN], ['dirt', true], ['dirt', [3]], ['nope', 3], ['wood_axe', 9, 12], ['wood_axe', 1, 999], ['wood_axe', 1, -5], ['wood_axe', 1, '7'], ['dirt', 3, 5], { id: 'dirt', n: 3 }, { id: 'stone_axe', n: 1, d: 5.7 }, { id: 'toString', n: 1 }, { n: 1 }, ['dirt', '0x10'], ['dirt', ' 12 '], ['dirt', '1e1'], ['dirt', 'inf'], ['dirt', {}], [['dirt'], 1]];
  out.junk = junk.map((raw) => [raw, V.packInventory({ slots: [V.cleanStack(JSON.parse(JSON.stringify(raw)))], cursor: null }).s[0]]);
  const wrong = [null, 5, {}, { s: 5 }, { s: [['dirt', 5], 0, null, ['miner_helmet', 1]] }, { s: Array.from({ length: 80 }, (_, i) => (i % 3 ? ['miner_helmet', 1] : ['log', 70])), c: ['log', 3] }, { s: Array.from({ length: 54 }, (_, i) => ['pelt_cloak', 1, i]), c: 'x' }];
  out.unpack = wrong.map((raw) => [raw, V.packInventory(V.unpackInventory(raw))]);
}
// Верстак и печь
{
  const r = mulberry32(34), needs = [...new Set(T.STATION_RECIPES.flatMap((x) => x.needs.map((n) => n[0])))].concat('stone', 'birch_log', 'red_sand');
  out.stations = [];
  for (let k = 0; k < 1500; k++) {
    const inv = V.createInventory(), rec = pick(r, T.STATION_RECIPES);
    for (let i = 0; i < V.MAIN_END; i++) if (r() < 0.55) { const id = r() < 0.6 ? pick(r, rec.needs.map((n) => n[0])) : pick(r, needs); inv.slots[i] = { id, n: Math.min(I.maxStack(id), 1 + Math.floor(r() * 6)) }; }
    const station = r() < 0.95 ? rec.station : 'furnace', creative = r() < 0.1, start = V.packInventory(inv);
    const can = T.canCraftStation(inv, station, rec.id, creative), made = T.craftAtStation(inv, station, rec.id, creative);
    out.stations.push([start, station, rec.id, creative, can, made, V.packInventory(inv)]);
  }
}
// Снаряжение
{
  const r = mulberry32(35), ids = [null, ...Object.keys(G.GEAR)];
  out.gear = Array.from({ length: 200 }, () => {
    const raw = Array.from({ length: 4 }, () => (r() < 0.1 ? pick(r, [5, 'dirt', {}, 'toString']) : pick(r, ids))), worn = G.cleanWorn(raw), able = G.abilities(worn), fire = G.fireRules(able, SURVIVAL.fire);
    return [raw, worn, { ...able, light: able.light ?? null }, Array.from({ length: 20 }, (_, i) => G.softened(i + 1, able)), fire.burnSeconds, fire.contactEvery];
  });
}
// Жажда, отравление, воздух, огонь, угол обзора: случайные отрезки времени
{
  const r = mulberry32(36), n = S.createNeeds(), air = A.createAir(), burn = U.createBurnState(), row = [];
  let fov = 75;
  for (let k = 0; k < 6000; k++) {
    const dt = r() < 0.02 ? pick(r, [0, -1, 9]) : r() * 0.4, sprint = r() < 0.5, desert = r() < 0.5, act = r();
    const harm = S.stepNeeds(n, dt * 12, { sprint, desert }).map((h) => [h.cause, h.amount, h.floor]);
    let did = -1, sick = false;
    if (act < 0.01) { did = 0; sick = S.drinkBottle(n, 'dirty', r); }
    else if (act < 0.012) { did = 1; sick = S.drinkBottle(n, 'clean', r); }
    else if (act < 0.016) { did = 2; sick = S.sipWater(n, 'fresh', r); }
    else if (act < 0.022) { did = 3; sick = S.sipWater(n, 'salt', r); }
    else if (act < 0.024) { did = 4; sick = S.sipWater(n, 'spring', r); }
    const under = r() < 0.7 && k % 700 > 200, touching = r() < 0.6 && k % 90 < 40, wet = r() < 0.01, proof = k % 1000 > 800, speed = r() * 9, effect = r() * 1.2 - 0.1;
    const hits = A.stepAir(air, dt, under), rules = proof ? { ...SURVIVAL.fire, burnSeconds: 0 } : SURVIVAL.fire, b = U.stepBurn(burn, dt, touching, wet, rules);
    fov = F.smoothFov(fov, F.sprintFovTarget({ baseFov: 80, speed, effect }), dt);
    row.push([dt, +sprint + 2 * desert, did, +!!sick.poisoned, harm, n.thirst, n.poison, n.thirstT, n.poisonT, S.thirstIcons(n.thirst).join(''), S.regenFactor(n.thirst, k % 9 > 0), JSON.stringify(S.packNeeds(n)),
      +under, +touching, +wet, +proof, air.air, air.damageT, A.airBubbles(air), hits, burn.remaining, burn.contactTime, burn.damageTime, b.hits, +b.burning, +b.extinguished, speed, effect, fov]);
  }
  out.needs = row;
  out.damage = Array.from({ length: 200 }, (_, i) => S.fallDamage(i * 0.173));
  out.harm = Array.from({ length: 60 }, (_, i) => S.applyHarm(i % 7, i % 5, i % 3));
  out.water = B.BLOCKS.map((b) => [S.waterKind(b.id, { cont: -1 }), S.waterKind(b.id), S.bottleFrom(b.id)]);
  out.unpackNeeds = [null, {}, { th: 5, ps: 3 }, { th: -5, ps: 99 }, { th: '7' }, { th: null, ps: 2.5 }, 5].map((raw) => [raw, S.unpackNeeds(raw).thirst, S.unpackNeeds(raw).poison]);
}
// Кнопка взаимодействия
{
  const r = mulberry32(37), log = [], held = [null, null, 'bottle', 'bottle_dirty', 'bottle_clean', 'coal', 'dirt', 'miner_helmet', 'log'], name = (n) => B.BLOCKS.find((b) => b.name === n).id;
  const blocks = ['campfire', 'campfire_lit', 'campfire_wet', 'workbench', 'furnace', 'stone'].map(name);
  let events = [], seq = 0;
  const push = (k) => (...a) => events.push([k, ...a.map((v) => v?.kind ?? v)]);
  const on = Object.fromEntries(['place', 'hint', 'equip', 'start', 'stop', 'gulp', 'drank', 'sip', 'station', 'used'].map((k) => [k, push(k)]));
  const u = new C.UseControl({ send: (m) => events.push(['send', m]), seq: () => ++seq, on });
  const make = () => ({ held: pick(r, held), slot: Math.floor(r() * 3), target: r() < 0.4 ? null : { x: 1 + Math.floor(r() * 2), y: 2, z: 3, block: pick(r, blocks) }, water: r() < 0.4 ? null : { x: 4 + Math.floor(r() * 2), y: 5, z: 6, block: B.WATER } });
  let ctx = make();
  for (let k = 0; k < 6000; k++) {
    events = [];
    if (r() < 0.06) ctx = make();
    const p = r(), dt = r() * 0.12;
    let kind, arg = 0;
    if (p < 0.05) { kind = 'press'; u.press(ctx); }
    else if (p < 0.1) { kind = 'repeat'; u.press(ctx, true); }
    else if (p < 0.93) { kind = 'hold'; u.hold(dt, ctx); }
    else if (p < 0.95) { kind = 'release'; u.hold(dt, null); }
    else if (p < 0.998) { kind = 'ack'; arg = seq; u.ack(seq); }
    else { kind = 'reset'; u.reset(); }
    log.push([kind, dt, ctx, arg, events, +u.drinking]);
  }
  out.use = log;
  const h = new C.HpSync(20), t = { t: 0 };
  let hp = 20, since = 0;
  out.heal = Array.from({ length: 3000 }, () => {
    const dt = r() * 0.3, hurt = r() < 0.02 ? 1 + Math.floor(r() * 3) : 0, thirst = r() * 20, active = r() < 0.8;
    since = hurt ? 0 : since + dt;
    hp = C.regenStep(t, dt, Math.max(0, hp - hurt), { max: 20, sinceHurt: since, thirst, active });
    const now = r() < 0.01;
    h.set(hp, now);
    return [dt, hurt, thirst, +active, hp, +now, h.tick(dt)];
  });
}
saveJson('items.json.gz', out);
