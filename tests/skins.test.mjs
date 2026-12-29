// Скины в сетевой игре: сервер проверяет и раздаёт их остальным; длинным бывает только сообщение со скином.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { fakePng, startServer, sleep } from './helpers.mjs';

const skin = (n) => fakePng(64, 64, 6000 + n * 3).toString('base64'); // длиннее обычного предела в 4096

test('скин видят те, кто уже в игре, и те, кто зашёл позже; негодный и слишком частый не раздаётся', async (t) => {
  const s = await startServer();
  t.after(() => s.stop());
  const a = await s.join('Алекс'), b = await s.join('Стив');
  assert.equal(a.welcome.skins, true);
  a.send({ type: 'skin', data: skin(0) });
  assert.deepEqual(await b.waitFor('skin'), { type: 'skin', id: a.id, data: skin(0) });
  await a.expectNone('skin', () => true, 50);

  a.send({ type: 'skin', data: skin(1) }); // сразу второй — рано
  b.send({ type: 'skin', data: fakePng(128, 128).toString('base64') });
  b.send({ type: 'skin', data: { evil: 1 } });
  const c = await s.join('Поздний');
  assert.equal((await c.waitFor('skin')).data, skin(0));
  await c.expectNone('skin', () => true, 150);
  await b.expectNone('skin', () => true, 50);
});

test('длинное сообщение без скина закрывает подключение — и до входа, и после', async (t) => {
  const s = await startServer();
  t.after(() => s.stop());
  const { Bot } = await import('./helpers.mjs');
  const early = await Bot.connect(s.port);
  early.send({ type: 'hello', nick: 'x'.repeat(5000) });
  assert.equal((await early.closed).code, 1009);
  const a = await s.join('Болтун');
  a.send({ type: 'chat', text: 'x'.repeat(5000) });
  assert.equal((await a.closed).code, 1009);
  const b = await s.join('Скин');
  b.send({ type: 'skin', data: 'A'.repeat(200000) }); // больше любого скина — режет сам WebSocket
  assert.equal((await b.closed).code, 1009);
  await sleep(50);
  assert.equal(s.server.playerCount, 0);
});
