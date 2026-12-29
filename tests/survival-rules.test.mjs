// Правила выживания без сервера: жажда и урон до порога, отравление и его шансы, вода, костёр,
// новые предметы, рецепты бутылки и костра, дроп угля, таблицы блоков (вода, костёр).
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { SURVIVAL, PROTOCOL } from '../game/js/config.js';
import {
  createNeeds, stepNeeds, thirstRate, drinkBottle, sipWater, waterKind, bottleFrom, applyHarm, regenFactor,
  thirstIcons, packNeeds, unpackNeeds, addFuel, boilState, heldLongEnough, survivalConfig, poisonNeeds,
} from '../game/js/survival.js';
import { ITEMS, craftResult, dropsFor, breakTime, drinkOf, fuelTime, maxStack, HOW_TO, isItem } from '../game/js/items.js';
import {
  BLOCKS, BLOCK_BY_NAME as B, WATER, SPRING_WATER, WATER_FLOW_1, CAMPFIRE, CAMPFIRE_LIT, CAMPFIRE_WET, WORKBENCH, FURNACE, COAL_ORE, MOSSY_STONE, LIQUID, LOW, SOLID, OPAQUE,
  PLACEABLE, TILE_NAMES, TILE_OF,
} from '../game/js/blocks.js';
import { ATLAS_COLS, ATLAS_ROWS } from '../game/js/atlas.js';

const st = (id, n = 1) => ({ id, n });
const grid = (a, b, c, d) => [a, b, c, d].map((id) => (id ? st(id) : null));

test('протокол и параметры выживания и станций находятся в конфиге', () => {
  assert.equal(PROTOCOL, 30);
  assert.equal(SURVIVAL.thirst.max, 20);
  assert.equal(SURVIVAL.thirst.secondsPerUnit, 60);
  assert.equal(SURVIVAL.thirst.sprint, 2.5);
  assert.equal(SURVIVAL.thirst.desert, 1.5);
  assert.equal(SURVIVAL.thirst.poisoned, 2);
  assert.equal(SURVIVAL.poison.chanceBottle, 0.7);
  assert.equal(SURVIVAL.poison.duration, 15);
  assert.equal(SURVIVAL.fire.boilTime, 8);
  assert.equal(SURVIVAL.fire.wetPlacementDrySeconds, 2);
  assert.equal(SURVIVAL.bottleStack, 16);
});

test('жажда убывает: 1 единица за 60 с стоя; бег ×2.5, пустыня ×1.5, отравление ×2 (складываются)', () => {
  const n = createNeeds();
  stepNeeds(n, 60);
  assert.ok(Math.abs(n.thirst - 19) < 1e-9);
  assert.ok(Math.abs(thirstRate({ sprint: true }) - 2.5 / 60) < 1e-12);
  assert.ok(Math.abs(thirstRate({ desert: true }) - 1.5 / 60) < 1e-12);
  assert.ok(Math.abs(thirstRate({ poisoned: true }) - 2 / 60) < 1e-12);
  assert.ok(Math.abs(thirstRate({ sprint: true, desert: true, poisoned: true }) - 7.5 / 60) < 1e-12);
  const run = createNeeds();
  stepNeeds(run, 60, { sprint: true });
  assert.ok(Math.abs(run.thirst - 17.5) < 1e-9);
});

test('на нуле: каждые 4 с — половинка сердца, но не ниже одного сердца (жажда не убивает)', () => {
  const n = createNeeds();
  n.thirst = 0;
  let hp = 20, hits = 0;
  for (let t = 0; t < 400; t += 0.05) {
    for (const h of stepNeeds(n, 0.05)) {
      assert.equal(h.cause, 'thirst');
      hp = applyHarm(hp, h.amount, h.floor);
      hits++;
    }
  }
  assert.equal(hits, 99, 'урон раз в 4 с');
  assert.equal(hp, SURVIVAL.thirst.damageFloor, 'осталось одно сердце');
  assert.equal(applyHarm(2, 1, 2), 2);
  assert.equal(applyHarm(1, 1, 2), 1, 'уже ниже порога — не трогать');
  assert.equal(applyHarm(5, 3, 2), 2);
});

test('восстановление здоровья: выше 70% — обычно, ниже — медленнее, на нуле — нет; жажда выключена — как обычно', () => {
  assert.equal(regenFactor(20, true), 1);
  assert.equal(regenFactor(14.5, true), 1);
  assert.equal(regenFactor(14, true), SURVIVAL.thirst.regenSlow);
  assert.equal(regenFactor(0.4, true), SURVIVAL.thirst.regenSlow);
  assert.equal(regenFactor(0, true), 0);
  assert.equal(regenFactor(0, false), 1);
});

test('бутылки: +6 жажды; грязная травит с шансом 70%, чистая — никогда', () => {
  const n = createNeeds();
  n.thirst = 10;
  assert.deepEqual(drinkBottle(n, 'clean', () => 0), { poisoned: false }, 'чистая не травит даже при random() = 0');
  assert.equal(n.thirst, 16);
  drinkBottle(n, 'clean', () => 0);
  assert.equal(n.thirst, 20, 'не больше полной шкалы');
  assert.equal(n.poison, 0);
  const d = createNeeds();
  assert.equal(drinkBottle(d, 'dirty', () => 0.69).poisoned, true);
  assert.equal(d.poison, 15);
  assert.equal(drinkBottle(createNeeds(), 'dirty', () => 0.7).poisoned, false);
  // Доля отравлений на 20 000 бутылок — около 70%
  let seed = 7;
  const rand = () => ((seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0) / 2 ** 32);
  let bad = 0;
  for (let i = 0; i < 20000; i++) if (drinkBottle(createNeeds(), 'dirty', rand).poisoned) bad++;
  assert.ok(Math.abs(bad / 20000 - 0.7) < 0.02, `доля ${bad / 20000}`);
});

test('отравление: 15 с, урон каждые 2 с до половинки сердца, жажда вдвое быстрее; продлевается, не складывается', () => {
  const n = createNeeds();
  poisonNeeds(n);
  let hp = 3, hits = 0;
  for (let t = 0; t < 20; t += 0.05) {
    for (const h of stepNeeds(n, 0.05)) {
      assert.equal(h.cause, 'poison');
      hp = applyHarm(hp, h.amount, h.floor);
      hits++;
    }
  }
  assert.equal(hits, 7, 'за 15 с — 7 уронов (на 2, 4, … 14 с)');
  assert.equal(hp, 1, 'отравление оставляет половинку');
  assert.equal(n.poison, 0);
  // Жажда за время отравления ушла вдвое быстрее: 15 с × 2 / 60 + 5 с / 60
  assert.ok(Math.abs(n.thirst - (20 - 30 / 60 - 5 / 60)) < 0.01);
  const m = createNeeds();
  poisonNeeds(m);
  stepNeeds(m, 10);
  poisonNeeds(m);
  assert.equal(m.poison, 15, 'новое отравление — снова полное, не 20');
});

test('глоток из воды: родник безопасен, обычная вода травит с тем же шансом, морская сушит', () => {
  const n = createNeeds();
  n.thirst = 5;
  assert.equal(sipWater(n, 'spring', () => 0).poisoned, false);
  assert.equal(n.thirst, 6);
  assert.equal(sipWater(n, 'fresh', () => 0.5).poisoned, true);
  assert.equal(n.thirst, 7);
  const s = createNeeds();
  s.thirst = 5;
  assert.equal(sipWater(s, 'salt', () => 0).poisoned, false);
  assert.equal(s.thirst, 4, 'морская вода — минус единица');
  assert.equal(waterKind(SPRING_WATER, { cont: -1 }), 'spring');
  assert.equal(waterKind(WATER, { cont: -0.2 }), 'salt');
  assert.equal(waterKind(WATER, { cont: 0.05 }), 'fresh');
  assert.equal(waterKind(WATER_FLOW_1), 'fresh', 'текучая вода из бутылки считается обычной');
  assert.equal(waterKind(B.get('stone'), {}), null);
  assert.equal(bottleFrom(SPRING_WATER), 'bottle_clean');
  assert.equal(bottleFrom(WATER), 'bottle_dirty');
  assert.equal(bottleFrom(WATER_FLOW_1), 'bottle_dirty', 'из текучей воды набирается грязная вода');
  assert.equal(bottleFrom(B.get('air')), null);
});

test('сохранение жажды: упаковка и проверка; в старом сохранении нет — полная шкала', () => {
  const n = createNeeds();
  n.thirst = 7.456;
  n.poison = 3.21;
  assert.deepEqual(packNeeds(n), { th: 7.5, ps: 3.2 });
  const back = unpackNeeds(packNeeds(n));
  assert.equal(back.thirst, 7.5);
  assert.equal(back.poison, 3.2);
  assert.deepEqual(unpackNeeds(undefined), createNeeds());
  assert.deepEqual(unpackNeeds({ th: 'x', ps: null }), createNeeds());
  assert.equal(unpackNeeds({ th: 999, ps: 999 }).thirst, 20);
  assert.equal(unpackNeeds({ th: -5, ps: 999 }).poison, 15);
  assert.deepEqual(thirstIcons(20), Array(10).fill('full'));
  assert.deepEqual(thirstIcons(19.5).slice(-1), ['full'], 'единица ещё не ушла целиком');
  assert.deepEqual(thirstIcons(19).slice(-1), ['half']);
  assert.deepEqual(thirstIcons(0), Array(10).fill('empty'));
});

test('костёр: топливо прибавляет запас, не больше 10 минут; кипячение сбрасывается, если погас или отошли', () => {
  const f = addFuel({ until: 0 }, 1000, fuelTime('stick'));
  assert.equal(f.until, 1000 + 15000);
  addFuel(f, 2000, fuelTime('coal'));
  assert.equal(f.until, 16000 + 180000);
  for (let i = 0; i < 10; i++) addFuel(f, 2000, fuelTime('log'));
  assert.equal(f.until, 2000 + 600000);
  assert.equal(fuelTime('planks'), 45);
  assert.equal(fuelTime('log'), 90);
  assert.equal(fuelTime('dirt'), 0);
  assert.ok(fuelTime('coal') > fuelTime('log') && fuelTime('log') > fuelTime('planks') && fuelTime('planks') > fuelTime('stick'));
  const job = { start: 0 };
  assert.equal(boilState(job, 7000, { lit: true, dist: 1 }), 'wait');
  assert.equal(boilState(job, 8000, { lit: true, dist: 1 }), 'done');
  assert.equal(boilState(job, 3000, { lit: false, dist: 1 }), 'fire');
  assert.equal(boilState(job, 3000, { lit: true, dist: 4.5 }), 'far');
  assert.equal(heldLongEnough(0, 1200, 1.2), true);
  assert.equal(heldLongEnough(0, 700, 1.2), false);
  const fast = survivalConfig({ thirst: { secondsPerUnit: 1 } });
  assert.equal(fast.thirst.secondsPerUnit, 1);
  assert.equal(fast.thirst.max, 20);
  assert.equal(fast.poison.duration, 15);
  assert.equal(SURVIVAL.thirst.secondsPerUnit, 60, 'основной конфиг не изменился');
});

test('предметы: бутылки по 16, уголь; рецепты бутылки и костра; подсказки в книге', () => {
  for (const id of ['bottle', 'bottle_dirty', 'bottle_clean']) assert.equal(maxStack(id), 16, id);
  assert.equal(maxStack('coal'), 64);
  assert.equal(ITEMS.bottle.block, undefined, 'бутылка — не блок');
  assert.equal(drinkOf('bottle_dirty'), 'dirty');
  assert.equal(drinkOf('bottle_clean'), 'clean');
  assert.equal(drinkOf('bottle'), null);
  assert.deepEqual(craftResult(grid('glass', null, 'glass', null)), { id: 'bottle', n: 2 });
  assert.deepEqual(craftResult(grid(null, 'glass', null, 'glass')), { id: 'bottle', n: 2 }, 'в любом столбце');
  assert.equal(craftResult(grid('glass', 'glass', null, null)), null, 'строкой — не бутылка');
  assert.deepEqual(craftResult(grid('stick', 'stick', 'log', 'log')), { id: 'campfire', n: 1 });
  assert.equal(craftResult(grid('log', 'log', 'stick', 'stick')), null);
  assert.equal(ITEMS.campfire.block, CAMPFIRE);
  assert.equal(ITEMS.mossy_stone.block, MOSSY_STONE);
  assert.ok(!isItem('campfire_lit') && !isItem('spring_water') && !isItem('coal_ore'), 'горящий костёр, родник и руда — не предметы');
  assert.ok(HOW_TO.length >= 5 && HOW_TO.every((h) => typeof h.text === 'string' && (h.icon === null || isItem(h.icon))));
  // Старые рецепты на месте
  assert.deepEqual(craftResult(grid('log', null, null, null)), { id: 'planks', n: 4 });
  assert.deepEqual(craftResult(grid('planks', 'planks', 'stick', 'stick')), { id: 'wood_pickaxe', n: 1 });
});

test('угольная руда: только киркой, выпадает уголь; костёр выпадает целым, даже горящий', () => {
  assert.deepEqual(dropsFor(COAL_ORE, 'wood_pickaxe'), [{ id: 'coal', n: 1 }]);
  assert.deepEqual(dropsFor(COAL_ORE, 'stone_pickaxe'), [{ id: 'coal', n: 1 }]);
  assert.deepEqual(dropsFor(COAL_ORE, null), [], 'рукой — ничего');
  assert.deepEqual(dropsFor(COAL_ORE, 'wood_axe'), []);
  assert.ok(breakTime(COAL_ORE, 'wood_pickaxe') < breakTime(COAL_ORE, null));
  assert.deepEqual(dropsFor(CAMPFIRE, null), [{ id: 'campfire', n: 1 }]);
  assert.deepEqual(dropsFor(CAMPFIRE_LIT, null), [{ id: 'campfire', n: 1 }]);
  assert.deepEqual(dropsFor(MOSSY_STONE, 'wood_pickaxe'), [{ id: 'mossy_stone', n: 1 }]);
  assert.deepEqual(dropsFor(MOSSY_STONE, null), []);
  assert.equal(breakTime(SPRING_WATER, null), Infinity, 'воду не сломать');
});

test('блоки: новые — в конце, старые номера прежние; родник — вода, костёр низкий, плитки помещаются в атлас', () => {
  const old = ['air', 'grass', 'dirt', 'stone', 'sand', 'gravel', 'cactus', 'log', 'leaves', 'planks', 'glass', 'water', 'bedrock', 'wool'];
  old.forEach((name, id) => assert.equal(B.get(name), id, name));
  assert.deepEqual([SPRING_WATER, CAMPFIRE, CAMPFIRE_LIT, COAL_ORE, MOSSY_STONE], [14, 15, 16, 17, 18]);
  assert.deepEqual([CAMPFIRE_WET, WORKBENCH, FURNACE], [26, 27, 28]);
  assert.equal(LIQUID[WATER], 1);
  assert.equal(LIQUID[SPRING_WATER], 1);
  assert.equal(SOLID[SPRING_WATER], 0, 'сквозь родник плывут');
  assert.equal(OPAQUE[CAMPFIRE], 0);
  assert.equal(SOLID[CAMPFIRE], 1);
  assert.ok(LOW[CAMPFIRE] > 0 && LOW[CAMPFIRE] < 1 && LOW[CAMPFIRE_LIT] === LOW[CAMPFIRE]);
  assert.equal(OPAQUE[COAL_ORE], 1);
  assert.ok(PLACEABLE.has(CAMPFIRE) && !PLACEABLE.has(CAMPFIRE_LIT) && !PLACEABLE.has(SPRING_WATER) && !PLACEABLE.has(COAL_ORE));
  assert.ok(TILE_NAMES.length <= ATLAS_COLS * ATLAS_ROWS);
  for (const b of BLOCKS) for (let k = 0; k < 3; k++) assert.ok(TILE_OF[b.id * 3 + k] < TILE_NAMES.length, b.name);
  assert.notEqual(TILE_OF[SPRING_WATER * 3], TILE_OF[WATER * 3], 'у родника своя плитка');
});
