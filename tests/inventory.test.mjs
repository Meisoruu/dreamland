// Предметы, добыча, выпадение, рецепты и инвентарь — чистые функции (общие для клиента и сервера).
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { ITEMS, ITEM_IDS, breakTime, dropsFor, craftResult, rightTool, maxStack, HAND_TIME } from '../game/js/items.js';
import {
  createInventory, addItem, click, quickMove, closeWindow, take, wear, apply, packInventory, unpackInventory,
  RESULT, CRAFT_START, HOTBAR, MAIN_START, SLOTS, roomFor,
} from '../game/js/inventory.js';
import { BLOCK_BY_NAME as B, PLACEABLE } from '../game/js/blocks.js';

const st = (id, n = 1) => ({ id, n });

test('предметы: все блоки, которые можно ставить, — предметы; инструменты по одному в стопке', () => {
  for (const id of PLACEABLE) assert.ok(ITEM_IDS.some((i) => ITEMS[i].block === id));
  assert.equal(maxStack('dirt'), 64);
  assert.equal(maxStack('wood_pickaxe'), 1);
  assert.equal(ITEMS.stone_axe.title, 'Каменный топор');
  assert.equal(ITEMS.wood_shovel.title, 'Деревянная лопата');
});

test('время добычи: рукой — по твёрдости; нужный инструмент быстрее, каменный быстрее деревянного; камень без кирки — долго', () => {
  assert.equal(breakTime(B.get('dirt'), null), 0.5 * HAND_TIME);
  assert.ok(breakTime(B.get('dirt'), 'wood_shovel') < breakTime(B.get('dirt'), null));
  assert.equal(breakTime(B.get('dirt'), 'wood_pickaxe'), breakTime(B.get('dirt'), null), 'чужой инструмент не помогает');
  assert.ok(breakTime(B.get('log'), 'stone_axe') < breakTime(B.get('log'), 'wood_axe'));
  assert.ok(breakTime(B.get('stone'), null) > 3 * breakTime(B.get('stone'), 'wood_pickaxe'));
  assert.ok(breakTime(B.get('leaves'), null) < 0.5);
  for (const n of ['bedrock', 'water', 'air']) assert.equal(breakTime(B.get(n), 'stone_pickaxe'), Infinity);
  assert.ok(rightTool(B.get('stone'), 'stone_pickaxe') && !rightTool(B.get('stone'), 'stone_axe'));
});

test('выпадение: трава → земля, камень только киркой, стекло бьётся, листва иногда даёт палку, остальное — само', () => {
  assert.deepEqual(dropsFor(B.get('grass'), null), [st('dirt')]);
  assert.deepEqual(dropsFor(B.get('stone'), null), []);
  assert.deepEqual(dropsFor(B.get('stone'), 'wood_pickaxe'), [st('cobblestone')]);
  assert.deepEqual(dropsFor(B.get('cobblestone'), 'wood_pickaxe'), [st('cobblestone')]);
  assert.deepEqual(dropsFor(B.get('glass'), null), []);
  assert.deepEqual(dropsFor(B.get('leaves'), null, () => 0.05), [st('stick')]);
  assert.deepEqual(dropsFor(B.get('leaves'), null, () => 0.5), []);
  for (const n of ['dirt', 'sand', 'gravel', 'log', 'planks', 'cactus']) assert.deepEqual(dropsFor(B.get(n), null), [st(n)]);
  assert.deepEqual(dropsFor(B.get('bedrock'), 'stone_pickaxe'), []);
});

test('рецепты 2×2: в любом месте сетки и зеркально; неверный узор — ничего', () => {
  const g = (a, b, c, d) => [a, b, c, d].map((x) => (x ? st(x) : null));
  assert.deepEqual(craftResult(g('log', null, null, null)), st('planks', 4));
  assert.deepEqual(craftResult(g(null, null, null, 'log')), st('planks', 4), 'сдвиг');
  assert.deepEqual(craftResult(g(null, 'planks', null, 'planks')), st('stick', 4));
  assert.deepEqual(craftResult(g('planks', 'planks', 'stick', 'stick')), st('wood_pickaxe'));
  assert.deepEqual(craftResult(g('stone', 'stone', 'stone', 'stick')), st('stone_axe'));
  assert.deepEqual(craftResult(g('stone', 'stone', 'stick', 'stone')), st('stone_axe'), 'зеркально');
  assert.deepEqual(craftResult(g('cobblestone', 'stone', 'cobblestone', 'stick')), st('stone_axe'), 'булыжник и камень вперемешку');
  assert.deepEqual(craftResult(g(null, 'stone', null, 'stick')), st('stone_shovel'));
  assert.deepEqual(craftResult(g('planks', 'log', 'stone', 'planks')), st('workbench'));
  assert.deepEqual(craftResult(g('sand', 'sand', 'sand', 'sand')), st('glass'));
  assert.equal(craftResult(g('planks', 'log', null, null)), null);
  assert.equal(craftResult(g(null, null, null, null)), null);
});

test('инвентарь: добавление дополняет стопки, потом пустые ячейки (панель первой); лишнее возвращается', () => {
  const inv = createInventory();
  assert.equal(addItem(inv, st('dirt', 70)), 0);
  assert.deepEqual([inv.slots[0], inv.slots[1]], [st('dirt', 64), st('dirt', 6)]);
  addItem(inv, st('dirt', 10));
  assert.equal(inv.slots[1].n, 16);
  for (let i = 0; i < 36; i++) inv.slots[i] = st('stone', 64);
  assert.equal(addItem(inv, st('dirt', 5)), 5);
  assert.equal(roomFor(inv, 'dirt'), 0);
});

test('щелчки: взять, положить, сложить, поменять; правой — половина и по одной', () => {
  const inv = createInventory();
  inv.slots[0] = st('dirt', 10);
  inv.slots[1] = st('dirt', 60);
  inv.slots[2] = st('sand', 3);
  click(inv, 0, 'right');                     // половина: 5 в руку
  assert.deepEqual([inv.cursor, inv.slots[0]], [st('dirt', 5), st('dirt', 5)]);
  click(inv, 9, 'right');                     // по одной в пустую
  assert.deepEqual([inv.cursor.n, inv.slots[9]], [4, st('dirt', 1)]);
  click(inv, 1, 'left');                      // сложить: влезет 4 → 64
  assert.deepEqual([inv.cursor, inv.slots[1]], [null, st('dirt', 64)]);
  click(inv, 2, 'left');                      // взять песок
  click(inv, 0, 'left');                      // поменять с землёй
  assert.deepEqual([inv.slots[0], inv.cursor], [st('sand', 3), st('dirt', 5)]);
  click(inv, 2, 'left');
  assert.deepEqual([inv.slots[2], inv.cursor], [st('dirt', 5), null]);
  assert.equal(click(inv, 41, 'left'), false, 'броня пока ничего не принимает');
});

test('создание: забрать результат тратит по штуке из каждой клетки; Shift — сколько влезет; закрыть окно — всё обратно', () => {
  const inv = createInventory();
  inv.slots[CRAFT_START] = st('log', 3);
  assert.equal(click(inv, CRAFT_START + 3, 'left'), false, 'пусто и в руке пусто — ничего');
  apply(inv, { op: 'shift', slot: CRAFT_START }); // сетка → рюкзак
  assert.equal(inv.slots[CRAFT_START], null);
  assert.deepEqual(inv.slots[0], st('log', 3));
  click(inv, 0, 'left');
  click(inv, CRAFT_START, 'left');
  assert.deepEqual(inv.slots[RESULT], st('planks', 4));
  click(inv, RESULT, 'left');
  assert.deepEqual([inv.cursor, inv.slots[CRAFT_START].n], [st('planks', 4), 2]);
  click(inv, RESULT, 'left'); // в руке уже доски — добавляются
  assert.deepEqual(inv.cursor, st('planks', 8));
  quickMove(inv, RESULT);     // последнее бревно → 4 доски в рюкзак
  assert.equal(inv.slots[CRAFT_START], null);
  assert.equal(inv.slots[RESULT], null);
  assert.deepEqual(inv.slots[0], st('planks', 4));
  inv.slots[CRAFT_START + 2] = st('planks', 1);
  const out = closeWindow(inv);
  assert.deepEqual(out, []);
  assert.equal(inv.cursor, null);
  assert.equal(inv.slots[0].n, 4 + 8 + 1);
});

test('Shift: панель ↔ рюкзак', () => {
  const inv = createInventory();
  inv.slots[3] = st('stone', 10);
  quickMove(inv, 3);
  assert.deepEqual([inv.slots[3], inv.slots[MAIN_START]], [null, st('stone', 10)]);
  quickMove(inv, MAIN_START);
  assert.deepEqual(inv.slots[0], st('stone', 10));
  assert.ok(HOTBAR === 9 && SLOTS === 54); // 45–53 — карманы
});

test('износ инструмента, взятие, выбрасывание; творческий режим блоки не тратит', () => {
  const inv = createInventory();
  inv.slots[0] = { id: 'wood_pickaxe', n: 1, d: ITEMS.wood_pickaxe.tool.uses - 2 };
  assert.equal(wear(inv, 0), false);
  assert.equal(wear(inv, 0), true, 'сломалась');
  assert.equal(inv.slots[0], null);
  inv.slots[1] = st('dirt', 5);
  assert.deepEqual(take(inv, 1, 2), st('dirt', 2));
  const a = { op: 'drop', slot: 1, all: true };
  assert.ok(apply(inv, a));
  assert.deepEqual([a.out, inv.slots[1]], [[st('dirt', 3)], null]);
  inv.slots[2] = st('sand', 2);
  assert.equal(apply(inv, { op: 'use', slot: 2 }, true), false);
  assert.equal(inv.slots[2].n, 2);
  assert.ok(apply(inv, { op: 'use', slot: 2 }, false));
  assert.equal(inv.slots[2].n, 1);
  assert.equal(apply(inv, { op: 'creative', id: 'glass' }, false), false, 'в выживании каталога нет');
  assert.ok(apply(inv, { op: 'creative', id: 'glass' }, true));
  assert.deepEqual(inv.cursor, st('glass', 64));
});

test('сохранение: упаковка и распаковка; мусор и превышения отбрасываются', () => {
  const inv = createInventory();
  inv.slots[0] = st('dirt', 12);
  inv.slots[5] = { id: 'stone_axe', n: 1, d: 7 };
  inv.cursor = st('stick', 3);
  const back = unpackInventory(JSON.parse(JSON.stringify(packInventory(inv))));
  assert.deepEqual(back.slots[0], st('dirt', 12));
  assert.deepEqual(back.slots[5], { id: 'stone_axe', n: 1, d: 7 });
  assert.deepEqual(back.cursor, st('stick', 3));
  const bad = unpackInventory({ s: [['алмаз', 5], ['dirt', 999], ['dirt', -1], 'x', ['wood_axe', 3, 9999]], c: 7 });
  assert.equal(bad.slots[0], null);
  assert.deepEqual(bad.slots[1], st('dirt', 64));
  assert.equal(bad.slots[2], null);
  assert.equal(bad.slots[3], null);
  assert.deepEqual(bad.slots[4], { id: 'wood_axe', n: 1, d: ITEMS.wood_axe.tool.uses - 1 });
  assert.equal(bad.cursor, null);
  assert.deepEqual(unpackInventory(null), createInventory());
});
