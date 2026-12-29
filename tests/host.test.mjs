// Этап 5: сервер в отдельном процессе. createHost (server/host.mjs) — с настоящим GameServer в обычном Node;
// ServerSupervisor (server/supervisor.cjs) — с подменным fork, который запускает тот же createHost у себя.

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { EventEmitter } from 'node:events';
import fs from 'node:fs';
import path from 'node:path';
import { WebSocket } from 'ws';
import { createHost } from '../server/host.mjs';
import supervisorModule from '../server/supervisor.cjs';
import { makeTempDir, removeDir, writeWorld, GAME_DIR, THREE_PATH, TEST_SEED } from './helpers.mjs';
import { PROTOCOL } from '../game/js/config.js';
import { STONE } from '../game/js/blocks.js';

const { ServerSupervisor, TIMEOUTS } = supervisorModule;
const tick = () => new Promise((r) => setImmediate(r));

function options(dir, extra = {}) {
  return { port: 0, host: '127.0.0.1', worldDir: path.join(dir, 'world'), gameDir: GAME_DIR, threePath: THREE_PATH, hostToken: 'т'.repeat(16) + 'x'.repeat(16), ...extra };
}

// Host «в процессе»: сообщения копятся, exit записывается
function makeHost() {
  const sent = [];
  const exits = [];
  const host = createHost((m) => sent.push(m), { exit: (code) => exits.push(code) });
  const wait = async (type, timeout = 5000) => {
    const end = Date.now() + timeout;
    for (;;) {
      const m = sent.find((x) => x.type === type);
      if (m) return m;
      if (Date.now() > end) throw new Error(`нет сообщения ${type}: ${JSON.stringify(sent.map((x) => x.type))}`);
      await new Promise((r) => setTimeout(r, 10));
    }
  };
  return { host, sent, exits, wait };
}

test('host: start → ready, событие saved, stop → stopped после сохранения, выход с кодом 0', async (t) => {
  const dir = makeTempDir();
  t.after(() => removeDir(dir));
  const { host, sent, exits, wait } = makeHost();
  await host.handle({ type: 'start', id: 1, opts: options(dir) });
  const ready = await wait('ready');
  assert.equal(ready.id, 1);
  assert.ok(ready.port > 0);
  assert.equal(ready.worldDir, path.join(dir, 'world'));
  assert.deepEqual(ready.warnings, []);
  assert.equal(host.server.hostToken, options(dir).hostToken); // токен задаёт главный процесс

  // Клиент подключается к серверу в «процессе»
  const welcome = await new Promise((resolve, reject) => {
    const ws = new WebSocket(`ws://127.0.0.1:${ready.port}`);
    ws.on('open', () => ws.send(JSON.stringify({ type: 'hello', v: PROTOCOL, nick: 'Хост', token: options(dir).hostToken })));
    ws.on('message', (d) => { const m = JSON.parse(d); if (m.type === 'welcome') { ws.close(); resolve(m); } });
    ws.on('error', reject);
  });
  assert.equal(welcome.host, true);

  host.server.world.set(2, 50, 2, STONE);
  await host.handle({ type: 'stop', id: 2 });
  const stopped = await wait('stopped');
  assert.deepEqual(stopped, { type: 'stopped', id: 2, saved: true });
  assert.ok(sent.some((m) => m.type === 'event' && m.ev.type === 'saved'));
  assert.ok(sent.some((m) => m.type === 'log' && /Сервер остановлен, мир сохранён/.test(m.line)));
  await new Promise((r) => setTimeout(r, 100));
  assert.deepEqual(exits, [0]);
  assert.ok(fs.existsSync(path.join(dir, 'world', 'r.0.0.bin')));
});

test('host: мир нельзя загрузить — error с понятным текстом, процесс не падает', async (t) => {
  const dir = makeTempDir();
  t.after(() => removeDir(dir));
  writeWorld(path.join(dir, 'world'), { seed: TEST_SEED });
  fs.rmSync(path.join(dir, 'world', 'level.json'));
  fs.mkdirSync(path.join(dir, 'world', 'level.json'));
  const { host, exits, wait } = makeHost();
  await host.handle({ type: 'start', id: 7, opts: options(dir, { storage: { read: { attempts: 1, delay: 0 } } }) });
  const err = await wait('error');
  assert.equal(err.id, 7);
  assert.match(err.message, /Не удалось прочитать файл мира.*Мир не тронут/);
  assert.equal(host.server, null);
  assert.deepEqual(exits, []);
});

test('host: save-now сохраняет сразу; crash — последнее сохранение, сообщение и выход с кодом 1', async (t) => {
  const dir = makeTempDir();
  t.after(() => removeDir(dir));
  const { host, sent, exits, wait } = makeHost();
  await host.handle({ type: 'start', id: 1, opts: options(dir) });
  await wait('ready');
  const server = host.server;
  t.after(() => server.stop());

  server.world.set(3, 50, 3, STONE);
  host.handle({ type: 'save-now', id: 2 });
  const savedNow = await wait('saved-now');
  assert.equal(savedNow.ok, true);
  assert.ok(Math.abs(savedNow.at - Date.now()) < 5000);

  server.world.set(4, 50, 4, STONE);
  host.crash(new Error('отладочное падение'));
  const crash = await wait('crash');
  assert.equal(crash.message, 'отладочное падение');
  assert.ok(crash.savedAt >= savedNow.at);
  await new Promise((r) => setTimeout(r, 100));
  assert.deepEqual(exits, [1]);
  // После падения на диске и последнее изменение
  const { WorldStore } = await import('../server/world-store.mjs');
  assert.equal(new WorldStore(path.join(dir, 'world'), { log: () => {} }).get(4, 50, 4), STONE);
  assert.ok(sent.some((m) => m.type === 'log' && /Сервер упал/.test(m.line)));
});

// --- ServerSupervisor с подменным процессом ---

class FakeChild extends EventEmitter {
  constructor({ ignore = [] } = {}) {
    super();
    this.ignore = new Set(ignore);
    this.host = createHost((m) => setImmediate(() => this.emit('message', m)), {
      exit: (code) => setImmediate(() => { if (!this.dead) { this.dead = true; this.emit('exit', code); } }),
    });
  }

  postMessage(m) {
    if (!this.ignore.has(m.type)) setImmediate(() => this.host.handle(m));
  }

  kill() {
    this.killed = true;
    setImmediate(() => { if (!this.dead) { this.dead = true; this.emit('exit', null); } });
  }
}

function makeSupervisor(childOpts) {
  const children = [];
  const logs = [];
  const sup = new ServerSupervisor({
    fork: () => { const c = new FakeChild(childOpts); children.push(c); return c; },
    entry: 'host.mjs',
    log: (l) => logs.push(l),
  });
  return { sup, children, logs };
}

test('supervisor: старт, событие сохранения, остановка — без «падения»', async (t) => {
  const dir = makeTempDir();
  t.after(() => removeDir(dir));
  const { sup, children } = makeSupervisor();
  const crashes = [];
  sup.on('crash', (c) => crashes.push(c));
  const info = await sup.start(options(dir));
  assert.ok(info.port > 0);
  assert.equal(sup.running, true);
  children[0].host.server.world.set(5, 50, 5, STONE);
  assert.equal(await sup.saveNow(), true);
  assert.ok(sup.lastSavedAt);
  assert.equal(await sup.stop(), true);
  await tick();
  assert.equal(sup.running, false);
  assert.deepEqual(crashes, []);
});

test('supervisor: процесс упал — событие crash со временем сохранения; перезапуск работает', async (t) => {
  const dir = makeTempDir();
  t.after(() => removeDir(dir));
  const { sup, children } = makeSupervisor();
  const crashes = [];
  sup.on('crash', (c) => crashes.push(c));
  await sup.start(options(dir));
  const crashedServer = children[0].host.server;
  t.after(() => crashedServer.stop()); // настоящий процесс умер бы сам, подменный — нет
  children[0].host.server.world.set(6, 50, 6, STONE);
  children[0].host.crash(new Error('отладочное падение'));
  for (let i = 0; i < 50 && !crashes.length; i++) await new Promise((r) => setTimeout(r, 10));
  assert.equal(crashes.length, 1);
  assert.equal(crashes[0].message, 'отладочное падение');
  assert.equal(crashes[0].code, 1);
  assert.ok(crashes[0].savedAt);
  assert.equal(sup.running, false);

  // «Запустить снова»: тот же мир, блок на месте
  const info = await sup.start(options(dir));
  assert.ok(info.port > 0);
  assert.equal(children[1].host.server.world.get(6, 50, 6), STONE);
  await sup.stop();
});

test('supervisor: сервер не ответил на остановку — через таймаут процесс убит, stop() вернул false', async (t) => {
  const dir = makeTempDir();
  t.after(() => removeDir(dir));
  const saved = TIMEOUTS.stop;
  TIMEOUTS.stop = 300;
  t.after(() => { TIMEOUTS.stop = saved; });
  const { sup, children, logs } = makeSupervisor({ ignore: ['stop'] });
  const crashes = [];
  sup.on('crash', (c) => crashes.push(c));
  await sup.start(options(dir));
  const server = children[0].host.server;
  t.after(() => server.stop());
  const t0 = Date.now();
  assert.equal(await sup.stop(), false);
  assert.ok(Date.now() - t0 >= 300);
  assert.equal(children[0].killed, true);
  assert.ok(logs.some((l) => /принудительно/.test(l)));
  await tick();
  assert.deepEqual(crashes, []); // это не «падение» — мы сами его остановили
});
