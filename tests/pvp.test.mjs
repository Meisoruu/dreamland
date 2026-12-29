// Бои между игроками: проверки сервера — дальность, перезарядка, урон от предмета, износ, /pvp, объявление победы.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { startServer, sleep } from './helpers.mjs';
import { attackDamage, ITEMS } from '../game/js/items.js';

const sessionOf = (s, bot) => s.server.sessions.get(bot.id);

test('урон по предмету: рукой и блоком 1, лопата < кирка < топор, каменный сильнее деревянного', () => {
  assert.equal(attackDamage(null), 1);
  assert.equal(attackDamage('dirt'), 1);
  assert.ok(attackDamage('wood_shovel') < attackDamage('wood_pickaxe') && attackDamage('wood_pickaxe') < attackDamage('wood_axe'));
  assert.equal(attackDamage('stone_axe'), attackDamage('wood_axe') + 1);
});

test('удар рядом: пострадавший получает урон и направление отбрасывания, остальные — вспышку; вторым ударом сразу — нельзя', async (t) => {
  const s = await startServer({ mode: 'survival' });
  t.after(() => s.stop());
  const a = await s.join('Атакующий');
  const b = await s.join('Цель');
  const c = await s.join('Зритель');
  sessionOf(s, b).x += 1.5; // чуть в стороне по X
  a.send({ type: 'attack', id: b.id, slot: 0 });
  const hurt = await b.waitFor('hurt');
  assert.deepEqual([hurt.amount, hurt.by, hurt.nick], [1, a.id, 'Атакующий']);
  assert.ok(hurt.kx > 0.9, 'отбрасывает от атакующего');
  assert.equal((await c.waitFor('hit')).id, b.id);
  a.send({ type: 'attack', id: b.id, slot: 0 });
  await b.expectNone('hurt', () => true, 250);
  await sleep(300);
  a.send({ type: 'attack', id: b.id, slot: 0 });
  await b.waitFor('hurt');
});

test('далеко — удар не засчитан; себя ударить нельзя', async (t) => {
  const s = await startServer({ mode: 'survival' });
  t.after(() => s.stop());
  const a = await s.join('А');
  const b = await s.join('Б');
  sessionOf(s, b).x += 8;
  a.send({ type: 'attack', id: b.id, slot: 0 });
  a.send({ type: 'attack', id: a.id, slot: 0 });
  await b.expectNone('hurt');
  await a.expectNone('hurt');
});

test('инструмент: урон каменного топора и износ', async (t) => {
  const s = await startServer({ mode: 'survival' });
  t.after(() => s.stop());
  const a = await s.join('Дровосек');
  const b = await s.join('Чурбан');
  sessionOf(s, a).inv.slots[3] = { id: 'stone_axe', n: 1 };
  a.send({ type: 'attack', id: b.id, slot: 3 });
  assert.equal((await b.waitFor('hurt')).amount, attackDamage('stone_axe'));
  assert.equal(sessionOf(s, a).inv.slots[3].d, 1);
  assert.ok(ITEMS.stone_axe.tool);
});

test('/pvp выкл (только хост): удары не проходят, атакующему — пояснение; смерть в бою объявляется', async (t) => {
  const s = await startServer({ mode: 'survival' });
  t.after(() => s.stop());
  const host = await s.join('Хост', { token: s.server.hostToken });
  const b = await s.join('Гость');
  b.send({ type: 'chat', text: '/pvp выкл' });
  assert.match((await b.waitFor('chat', (m) => m.system && /хост/.test(m.text))).text, /только хост/);
  host.send({ type: 'chat', text: '/pvp выкл' });
  await b.waitFor('chat', (m) => m.system && /выключены/.test(m.text));
  host.send({ type: 'attack', id: b.id, slot: 0 });
  await b.expectNone('hurt');
  assert.match((await host.waitFor('chat', (m) => m.system && /выключены/.test(m.text) && !/Хост:/.test(m.text))).text, /выключены/);
  await sleep(1100); // чат — не чаще раза в секунду
  host.send({ type: 'chat', text: '/pvp вкл' });
  await sleep(1100);
  host.send({ type: 'attack', id: b.id, slot: 0 });
  await b.waitFor('hurt');
  b.send({ type: 'respawn', by: host.id }); // гость «умер» от удара хоста
  assert.match((await host.waitFor('chat', (m) => m.system && /Победа/.test(m.text))).text, /Победа в бою: Хост \(против Гость\)/);
});
