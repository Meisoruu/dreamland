import { test } from 'node:test';
import assert from 'node:assert/strict';
import { SimClock } from '../server/sim-clock.mjs';
import { localGame } from './local-server-helper.mjs';
import { waitUntil } from './helpers.mjs';
import { AIR, STONE, WATER, isLiquid } from '../game/js/blocks.js';
import { CAMPFIRE_LIT, SAND } from '../game/js/blocks.js';
import { createSheep } from '../game/js/sheep-logic.js';
import { createAir, stepAir } from '../game/js/air-logic.js';
import { createBurnState, stepBurn } from '../game/js/burning-logic.js';

test('simClock freezes through 30 seconds and resumes with a zero first step', () => {
  let real = 1000;
  const clock = new SimClock({ now: () => real });
  assert.equal(clock.step(), 0);
  real += 500;
  assert.equal(clock.step(), 0.5);
  const before = clock.now();
  clock.pause(true);
  real += 30_000;
  assert.equal(clock.step(), 0);
  assert.equal(clock.now(), before);
  clock.pause(false);
  real += 50;
  assert.equal(clock.step(), 0);
  assert.equal(clock.now(), before);
  real += 100;
  assert.equal(clock.step(), 0.1);
});

test('local pause locks world time, saves on entry and rejects pause with a second player', async (t) => {
  const { server, net, messages } = await localGame(t);
  const s = server.localSession;
  const fake = { id: 99, joined: true, nick: 'Гость', local: false, moved: false, chunkQueue: new Set(), loaded: new Set(), send() {}, open: () => true };
  server.sessions.set(fake.id, fake);
  net.send({ type: 'pause', on: true });
  await new Promise((resolve) => setTimeout(resolve, 100));
  assert.equal(server.paused, false);
  server.sessions.delete(fake.id);

  net.send({ type: 'pause', on: true });
  const paused = await messages.wait('paused');
  assert.equal(paused.on, true);
  assert.equal(server.paused, true);
  assert.equal(server.world.dirty, false, 'entry save should finish promptly');
  const worldTime = server.world.time;
  const simTime = server.simClock.now();
  await new Promise((resolve) => setTimeout(resolve, 180));
  assert.equal(server.world.time, worldTime);
  assert.equal(server.simClock.now(), simTime);

  const wx = (Math.floor(server.world.spawn.x) >> 4) * 16 + 8;
  const wz = (Math.floor(server.world.spawn.z) >> 4) * 16 + 8;
  server.world.chunk(wx >> 4, wz >> 4);
  server.world.set(wx, 1, wz, STONE);
  server.world.set(wx + 1, 1, wz, STONE);
  server.world.set(wx, 2, wz, WATER);
  server.world.set(wx + 1, 2, wz, AIR);
  const fire = { x: wx + 4, y: 2, z: wz };
  server.world.set(fire.x, fire.y, fire.z, CAMPFIRE_LIT);
  server.surv.fires.fuel(fire.x, fire.y, fire.z, simTime, 300, server.cfg);
  s.needs.thirst = 3;
  s.needs.poison = 4;
  s.boil = { ...fire, start: simTime, slot: 0 };
  const sheep = createSheep({ id: 1, x: wx + 8, y: 4, z: wz + 4 });
  server.sheep.list.set(sheep.id, sheep);
  const item = server.items.spawn({ id: 'dirt', n: 1 }, wx + 8, 5, wz + 4);
  server.world.set(wx + 10, 20, wz + 4, SAND);
  server.physics.notify(wx + 10, 20, wz + 4);
  const air = createAir(); air.air = 4;
  const burn = createBurnState(); burn.remaining = 3;
  const frozen = {
    day: server.world.day,
    needs: { thirst: s.needs.thirst, poison: s.needs.poison },
    sheep: { x: sheep.x, y: sheep.y, z: sheep.z, timer: sheep.timer, state: sheep.state },
    fireUntil: server.surv.fires.get(fire.x, fire.y, fire.z).until,
    boil: { ...s.boil },
    item: { x: item.x, y: item.y, z: item.z, born: item.born },
    sand: server.world.get(wx + 10, 20, wz + 4),
    physicsQueue: server.physics.queue.length,
    air: { ...air },
    burn: { ...burn },
  };
  stepAir(air, 0, true);
  stepBurn(burn, 0, true, false);
  await new Promise((resolve) => setTimeout(resolve, 350));
  assert.equal(server.world.get(wx + 1, 2, wz), AIR, 'вода не растекается во время паузы');
  assert.equal(server.world.day, frozen.day);
  assert.deepEqual({ thirst: s.needs.thirst, poison: s.needs.poison }, frozen.needs);
  assert.deepEqual({ x: sheep.x, y: sheep.y, z: sheep.z, timer: sheep.timer, state: sheep.state }, frozen.sheep);
  assert.equal(server.surv.fires.get(fire.x, fire.y, fire.z).until, frozen.fireUntil);
  assert.deepEqual(s.boil, frozen.boil);
  assert.deepEqual({ x: item.x, y: item.y, z: item.z, born: item.born }, frozen.item);
  assert.equal(server.world.get(wx + 10, 20, wz + 4), frozen.sand);
  assert.equal(server.physics.queue.length, frozen.physicsQueue);
  assert.deepEqual(air, frozen.air);
  assert.deepEqual(burn, frozen.burn);

  net.send({ type: 'pause', on: false });
  assert.equal((await messages.wait('paused')).on, false);
  assert.equal(server.paused, false);
  await waitUntil(() => server.simClock.now() > simTime, 1500, 'симуляция после снятия паузы');
  await waitUntil(() => isLiquid(server.world.get(wx + 1, 2, wz)), 1500, 'растекание после снятия паузы');
});
