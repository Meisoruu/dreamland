import assert from 'node:assert/strict';
import path from 'node:path';
import { MessageChannel } from 'node:worker_threads';
import { GameServer } from '../server/server.mjs';
import { LocalTransport } from '../game/js/local-transport.js';
import { NetClient } from '../game/js/net.js';
import { GAME_DIR, THREE_PATH, makeTempDir, removeDir } from './helpers.mjs';

function inboxFor(net) {
  const inbox = [], waits = [];
  net.handler = (m) => {
    const i = waits.findIndex((w) => w.match(m));
    if (i >= 0) waits.splice(i, 1)[0].resolve(m);
    else inbox.push(m);
  };
  return {
    wait(type, timeout = 3000) {
      const match = typeof type === 'function' ? type : (m) => m.type === type;
      const i = inbox.findIndex(match);
      if (i >= 0) return Promise.resolve(inbox.splice(i, 1)[0]);
      return new Promise((resolve, reject) => {
        const timer = setTimeout(() => reject(new Error(`Не дождались ${type}`)), timeout);
        waits.push({ match, resolve: (m) => { clearTimeout(timer); resolve(m); } });
      });
    },
  };
}

export async function localGame(t, opts = {}) {
  const dir = makeTempDir();
  const server = new GameServer({
    mode: 'local', listen: false, port: 0, host: '127.0.0.1', worldDir: path.join(dir, 'world'),
    legacyFile: null, gameDir: GAME_DIR, threePath: THREE_PATH, defaultMode: 'creative', animals: false,
    log: () => {}, onEvent: () => {}, timing: { idle: 1, ...opts.timing },
  });
  await server.start({ listen: false });
  const channel = new MessageChannel();
  assert.equal(server.attachLocalPort(channel.port1), true);
  const net = new NetClient({ nick: 'Один', transport: new LocalTransport(channel.port2) });
  const welcome = await net.connect();
  const messages = inboxFor(net);
  t.after(async () => {
    net.close();
    await server.stop();
    removeDir(dir);
  });
  return { server, net, welcome, messages };
}
