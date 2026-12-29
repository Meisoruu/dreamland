// Музыка начала: в новом мире — когда впервые срубили дерево, один раз на мир (и после перезапуска — нет).
import { test } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { LOG } from '../game/js/blocks.js';
import { sanitize } from '../game/js/net.js';
import { startServer, sleep } from './helpers.mjs';

// Поставить бревно рядом с игроком (на сервере) и срубить его
async function chop(s, c, dx) {
  const p = c.welcome.pos;
  const x = Math.floor(p.x) + dx, y = Math.floor(p.y) + 1, z = Math.floor(p.z) + 2;
  s.server.world.set(x, y, z, LOG);
  c.send({ type: 'set', x, y, z, b: 'air', slot: 0 });
  await c.waitFor('block', (m) => m.x === x && m.y === y && m.z === z && m.b === 'air', 3000);
}

test('новый мир: первое срубленное дерево — музыка тому, кто срубил; второе — нет; после перезапуска мира — тоже нет', async (t) => {
  const s = await startServer({ mode: 'creative' });
  const a = await s.join('Лесоруб', { token: s.server.hostToken });
  const b = await s.join('Сосед');
  await chop(s, a, 0);
  assert.equal((await a.waitFor('music', () => true, 2000)).name, 'start');
  await b.expectNone('music', () => true, 400);
  await sleep(150);
  await chop(s, b, 1);
  await chop(s, a, -1);
  await a.expectNone('music', () => true, 400);
  await b.expectNone('music', () => true, 100);
  await s.stop({ keepDir: true });
  assert.equal(JSON.parse(fs.readFileSync(path.join(s.dir, 'world', 'level.json'), 'utf8')).firstWood, true, 'отметка — в сохранении мира');
  const s2 = await startServer({ dir: s.dir, mode: 'creative' });
  t.after(() => s2.stop({ keepDir: false }));
  const a2 = await s2.join('Лесоруб', { token: s2.server.hostToken });
  await chop(s2, a2, 2);
  await a2.expectNone('music', () => true, 500);
});

test('мир, сохранённый до появления музыки (без отметки), где уже играли, считается начатым — музыки нет; сеть пропускает только известную музыку', async (t) => {
  const s = await startServer({ mode: 'creative' });
  await s.stop({ keepDir: true });
  const file = path.join(s.dir, 'world', 'level.json');
  const level = JSON.parse(fs.readFileSync(file, 'utf8'));
  delete level.firstWood;
  level.players = { Старожил: { x: 0.5, y: 40, z: 0.5 } }; // в нём уже играли
  fs.writeFileSync(file, JSON.stringify(level));
  const s2 = await startServer({ dir: s.dir, mode: 'creative' });
  t.after(() => s2.stop({ keepDir: false }));
  const a = await s2.join('Старожил', { token: s2.server.hostToken });
  await chop(s2, a, 0);
  await a.expectNone('music', () => true, 500);
  assert.deepEqual(sanitize({ type: 'music', name: 'start' }), { type: 'music', name: 'start' });
  assert.equal(sanitize({ type: 'music', name: '../../evil' }), null);
});
