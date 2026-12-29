import { test } from 'node:test';
import assert from 'node:assert/strict';
import { debugLine, pausePlayerList } from '../game/js/net-ui.js';
import { localGame } from './local-server-helper.mjs';
import { sleep, groundNearSpawn } from './helpers.mjs';
import { AIR, STONE } from '../game/js/blocks.js';

test('local transport runs hello, chunks, movement, placement and breaking without a listening socket', async (t) => {
  const { server, net, welcome, messages } = await localGame(t);
  assert.equal(server.http, undefined);
  assert.equal(server.wss, undefined);
  assert.equal(server.port, 0);
  assert.equal(welcome.local, true);
  assert.equal(welcome.host, true);
  assert.equal(server.localSession.local, true);

  const cx = Math.floor(welcome.pos.x / 16), cz = Math.floor(welcome.pos.z / 16);
  net.send({ type: 'chunks', list: [[cx, cz]] });
  await messages.wait('chunk');

  const nextX = Math.round((welcome.pos.x + 0.1) * 100) / 100;
  net.send({ type: 'move', x: nextX, y: welcome.pos.y, z: welcome.pos.z, yaw: 0, pitch: 0 });
  await new Promise((resolve) => {
    const check = setInterval(() => {
      if (server.localSession.x === nextX) { clearInterval(check); resolve(); }
    }, 10);
  });

  const g = groundNearSpawn(server.world);
  // The nearest suitable block may be across the chunk boundary.
  const gx = Math.floor(g.x / 16), gz = Math.floor(g.z / 16);
  if (gx !== cx || gz !== cz) {
    net.send({ type: 'chunks', list: [[gx, gz]] });
    await messages.wait(m => m.type === 'chunk' && m.cx === gx && m.cz === gz);
  }
  net.send({ type: 'set', x: g.x, y: g.y + 1, z: g.z, b: 'stone' });
  await messages.wait((m) => m.type === 'block' && m.x === g.x && m.y === g.y + 1 && m.z === g.z);
  assert.equal(server.world.get(g.x, g.y + 1, g.z), STONE);
  net.send({ type: 'set', x: g.x, y: g.y + 1, z: g.z, b: 'air' });
  await messages.wait((m) => m.type === 'block' && m.x === g.x && m.y === g.y + 1 && m.z === g.z && m.id === AIR);
  assert.equal(server.world.get(g.x, g.y + 1, g.z), AIR);
});

test('local transport has no ping timer, flood kick or silence timeout', async (t) => {
  const { server, net } = await localGame(t);
  assert.equal(net.pingTimer, null);
  assert.equal(net.reconnecting, false);
  assert.equal(server.localSession.host, true);
  for (let i = 0; i < 160; i++) net.send({ type: 'ping', t: i });
  await sleep(180);
  assert.equal(server.localSession.joined, true);
  assert.equal(net.pingTimer, null);
});

test('F3 and pause player list omit network details for local play', () => {
  const line = debugLine({ x: 1, y: 2, z: 3, biome: 'лес', hour: 9, playerCount: 1, rtt: 42, local: true, fps: 60 });
  assert.doesNotMatch(line, /пинг|мс|хост|порт|сервер/i);
  assert.deepEqual(pausePlayerList([{ id: 1, nick: 'Один', ping: 42, host: true }], 1, true), []);
});
