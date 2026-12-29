// Выживание на сервере: добыча со временем, выпадение и подбор, постройка из инвентаря, создание,
// инструменты, выбрасывание, сохранение инвентаря, режим мира (/mode).
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { startServer, sleep } from './helpers.mjs';
import { BLOCK_BY_NAME } from '../game/js/blocks.js';
import { unpackInventory, CRAFT_START, RESULT } from '../game/js/inventory.js';
import { ITEMS, breakTime } from '../game/js/items.js';

const st = (id, n = 1) => ({ id, n });
const sessionOf = (s, bot) => s.server.sessions.get(bot.id);
// Блок под ногами бота и его координаты
const under = (bot) => {
  const p = bot.welcome.pos;
  return { x: Math.floor(p.x), y: Math.floor(p.y) - 1, z: Math.floor(p.z) };
};
const invOf = (m) => unpackInventory(m);
let seq = 0;

test('выживание: новый мир — режим и пустой инвентарь; поставить без блока в руке нельзя', async (t) => {
  const s = await startServer({ mode: 'survival' });
  t.after(() => s.stop());
  const a = await s.join('Алиса');
  assert.equal(a.welcome.mode, 'survival');
  assert.ok(invOf(a.welcome.inv).slots.every((x) => x === null));
  const { x, y, z } = under(a);
  a.send({ type: 'set', x, y: y + 3, z, b: 'dirt', slot: 0, seq: ++seq });
  const back = await a.waitFor('block', (m) => m.y === y + 3);
  assert.equal(back.b, 'air', 'сервер вернул как было');
  const inv = await a.waitFor('inv');
  assert.equal(inv.ack, seq);
});

test('добыча: быстрее положенного — отказ; после нужного времени — блок выпадает и подбирается', async (t) => {
  const s = await startServer({ mode: 'survival' });
  t.after(() => s.stop());
  const a = await s.join('Боб');
  const { x, y, z } = under(a);
  const block = s.world.get(x, y, z);
  const name = Object.keys(ITEMS).find((k) => ITEMS[k].block === block) ?? 'dirt';
  // Без начала добычи — отказ
  a.send({ type: 'set', x, y, z, b: 'air', slot: 0, seq: ++seq });
  assert.notEqual((await a.waitFor('block', (m) => m.x === x && m.y === y && m.z === z)).b, 'air');
  // Начали и сразу ломаем — отказ
  a.send({ type: 'dig', x, y, z });
  a.send({ type: 'set', x, y, z, b: 'air', slot: 0, seq: ++seq });
  assert.notEqual((await a.waitFor('block', (m) => m.x === x && m.y === y && m.z === z)).b, 'air');
  // Ждём положенное — сломалось, выпал предмет
  a.send({ type: 'dig', x, y, z });
  await sleep(breakTime(block, null) * 1000 + 50);
  a.clearInbox();
  a.send({ type: 'set', x, y, z, b: 'air', slot: 0, seq: ++seq });
  assert.equal((await a.waitFor('block', (m) => m.x === x && m.y === y && m.z === z)).b, 'air');
  const items = await a.waitFor('items');
  const [eid, id, n] = items.list[0];
  assert.equal(id, block === BLOCK_BY_NAME.get('grass') ? 'dirt' : name);
  assert.equal(n, 1);
  // Встаём в яму — предмет подбирается
  const p = a.welcome.pos;
  a.send({ type: 'move', x: p.x, y: p.y - 1, z: p.z, yaw: 0, pitch: 0 });
  const gone = await a.waitFor('itemGone', (m) => m.eid === eid, 3000);
  assert.equal(gone.to, a.id);
  const inv = invOf(await a.waitFor('inv', (m) => m.s.some(Boolean)));
  assert.deepEqual(inv.slots[0], st(id));
});

test('постройка тратит блок из своей ячейки; чужой предмет в руке — отказ', async (t) => {
  const s = await startServer({ mode: 'survival' });
  t.after(() => s.stop());
  const a = await s.join('Вера');
  const ses = sessionOf(s, a);
  ses.inv.slots[0] = st('planks', 2);
  ses.inv.slots[1] = st('stick', 5);
  const { x, y, z } = under(a);
  a.send({ type: 'set', x: x + 2, y: y + 1, z, b: 'planks', slot: 0, seq: ++seq });
  assert.equal((await a.waitFor('block', (m) => m.x === x + 2)).b, 'planks');
  assert.deepEqual(invOf(await a.waitFor('inv', (m) => m.ack === seq)).slots[0], st('planks', 1));
  a.send({ type: 'set', x: x + 2, y: y + 2, z, b: 'planks', slot: 1, seq: ++seq }); // в руке палки
  assert.equal((await a.waitFor('block', (m) => m.y === y + 2)).b, 'air');
  assert.equal(ses.inv.slots[0].n, 1);
});

test('создание через сервер: бревно → доски, доски → палки, кирка; закрыть окно — сетка обратно', async (t) => {
  const s = await startServer({ mode: 'survival' });
  t.after(() => s.stop());
  const a = await s.join('Гоша');
  const ses = sessionOf(s, a);
  ses.inv.slots[0] = st('log', 2);
  const act = async (op) => {
    a.send({ type: 'inv', seq: ++seq, ...op });
    return invOf(await a.waitFor('inv', (m) => m.ack === seq));
  };
  await act({ op: 'click', slot: 0 });                    // бревно в руку
  let inv = await act({ op: 'click', slot: CRAFT_START }); // в сетку
  assert.deepEqual(inv.slots[RESULT], st('planks', 4));
  inv = await act({ op: 'shift', slot: RESULT });          // создать всё → 8 досок
  assert.deepEqual(inv.slots[0], st('planks', 8));
  await act({ op: 'click', slot: 0, button: 'right' });    // половина (4) в руку
  await act({ op: 'click', slot: CRAFT_START, button: 'right' });
  inv = await act({ op: 'click', slot: CRAFT_START + 2, button: 'right' });
  assert.deepEqual(inv.slots[RESULT], st('stick', 4));
  assert.deepEqual(inv.cursor, st('planks', 2));
  await act({ op: 'click', slot: 0 });                     // остаток досок — обратно
  inv = await act({ op: 'click', slot: RESULT });          // палки в руку
  assert.deepEqual(inv.cursor, st('stick', 4));
  inv = await act({ op: 'close' });
  assert.equal(inv.cursor, null);
  assert.ok(inv.slots.slice(CRAFT_START, CRAFT_START + 4).every((x) => x === null));
  const count = (id) => inv.slots.reduce((n, x) => n + (x?.id === id ? x.n : 0), 0);
  assert.equal(count('stick'), 4);
  assert.equal(count('planks'), 6);
});

test('камень: без кирки — ничего не выпадает; киркой — выпадает, кирка изнашивается', async (t) => {
  const s = await startServer({ mode: 'survival' });
  t.after(() => s.stop());
  const a = await s.join('Даша');
  const ses = sessionOf(s, a);
  const { x, y, z } = under(a);
  const STONE = BLOCK_BY_NAME.get('stone');
  s.world.set(x + 1, y, z, STONE);
  s.world.set(x - 1, y, z, STONE);
  // Рукой
  a.send({ type: 'dig', x: x + 1, y, z });
  await sleep(breakTime(STONE, null) * 1000 * 0.8);
  a.clearInbox();
  a.send({ type: 'set', x: x + 1, y, z, b: 'air', slot: 0, seq: ++seq });
  assert.equal((await a.waitFor('block', (m) => m.x === x + 1)).b, 'air');
  await a.expectNone('items');
  // Киркой
  ses.inv.slots[2] = { id: 'wood_pickaxe', n: 1, d: 5 };
  a.send({ type: 'dig', x: x - 1, y, z });
  await sleep(breakTime(STONE, 'wood_pickaxe') * 1000);
  a.send({ type: 'set', x: x - 1, y, z, b: 'air', slot: 2, seq: ++seq });
  assert.equal((await a.waitFor('items')).list[0][1], 'cobblestone');
  assert.equal(invOf(await a.waitFor('inv', (m) => m.ack === seq)).slots[2].d, 6);
});

test('выбросить: предмет летит вперёд, сам игрок подбирает его не сразу', async (t) => {
  const s = await startServer({ mode: 'survival' });
  t.after(() => s.stop());
  const a = await s.join('Ева');
  sessionOf(s, a).inv.slots[0] = st('sand', 10);
  a.send({ type: 'inv', seq: ++seq, op: 'drop', slot: 0 });
  const inv = invOf(await a.waitFor('inv', (m) => m.ack === seq));
  assert.deepEqual(inv.slots[0], st('sand', 9));
  const [eid, id, n] = (await a.waitFor('items')).list[0];
  assert.deepEqual([id, n], ['sand', 1]);
  await a.expectNone('itemGone', (m) => m.eid === eid, 800);
});

test('инвентарь сохраняется с миром и возвращается после перезапуска сервера', async (t) => {
  const s = await startServer({ mode: 'survival' });
  const a = await s.join('Жора');
  sessionOf(s, a).inv.slots[4] = st('glass', 7);
  await s.stop({ keepDir: true });
  const s2 = await startServer({ dir: s.dir, mode: 'survival' });
  t.after(() => s2.stop({ keepDir: false }));
  const b = await s2.join('Жора');
  assert.deepEqual(invOf(b.welcome.inv).slots[4], st('glass', 7));
});

test('/mode: только хост; творчество — ставить без инвентаря, мгновенно ломать без выпадения; режим сохраняется', async (t) => {
  const s = await startServer({ mode: 'survival' });
  const host = await s.join('Хост', { token: s.server.hostToken });
  const guest = await s.join('Гость');
  guest.send({ type: 'chat', text: '/mode творчество' });
  assert.match((await guest.waitFor('chat', (m) => m.system && /хост/.test(m.text))).text, /только хост/);
  host.send({ type: 'chat', text: '/mode творчество' });
  assert.equal((await guest.waitFor('mode')).mode, 'creative');
  const { x, y, z } = under(guest);
  guest.send({ type: 'set', x, y: y + 3, z, b: 'stone', slot: 0, seq: ++seq });
  assert.equal((await guest.waitFor('block', (m) => m.y === y + 3)).b, 'stone');
  guest.send({ type: 'set', x, y: y + 3, z, b: 'air', slot: 0, seq: ++seq });
  assert.equal((await guest.waitFor('block', (m) => m.y === y + 3 && m.b === 'air')).b, 'air');
  await guest.expectNone('items');
  await s.stop({ keepDir: true });
  const s2 = await startServer({ dir: s.dir, mode: 'survival' });
  t.after(() => s2.stop({ keepDir: false }));
  assert.equal((await s2.join('Гость')).welcome.mode, 'creative', 'режим из сохранения сильнее режима по умолчанию');
});

test('шерсть: предмет и блок; ломается рукой за 1.2 с и выпадает сама; ставится и сохраняется с миром', async (t) => {
  const WOOL = BLOCK_BY_NAME.get('wool');
  assert.equal(ITEMS.wool.block, WOOL);
  assert.ok(Math.abs(breakTime(WOOL, null) - 1.2) < 1e-9);
  const { dropsFor } = await import('../game/js/items.js');
  assert.deepEqual(dropsFor(WOOL, null), [st('wool')]);
  const s = await startServer({ mode: 'survival' });
  const a = await s.join('Пряха');
  sessionOf(s, a).inv.slots[0] = st('wool', 3);
  const { x, y, z } = under(a);
  a.send({ type: 'set', x: x + 2, y: y + 1, z, b: 'wool', slot: 0, seq: ++seq });
  assert.equal((await a.waitFor('block', (m) => m.x === x + 2)).b, 'wool');
  await s.stop({ keepDir: true });
  const s2 = await startServer({ dir: s.dir, mode: 'survival' });
  t.after(() => s2.stop({ keepDir: false }));
  assert.equal(s2.world.get(x + 2, y + 1, z), WOOL, 'шерсть сохранилась в мире');
});
