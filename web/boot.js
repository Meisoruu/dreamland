// Веб-версия Кубомира: одиночная игра прямо в браузере. Тот же сервер игры (server/server.mjs) работает
// в этой странице: node:fs, node:http, ws и прочее подменены (import map → web/shim), мир хранится в
// IndexedDB браузера. Меню игры (game/js/main.js) получает window.desktop с запуском этого сервера —
// и одиночная игра идёт по тому же пути, что в приложении.

import { Buffer } from 'https://cdn.jsdelivr.net/npm/buffer@6.0.3/+esm';

globalThis.Buffer = Buffer;
globalThis.process ??= { pid: 1, env: {}, platform: 'browser' };

const status = document.getElementById('status-text');
const say = (t) => { if (status) status.textContent = t; };

try {
  const { loadStore, flush } = await import('./shim/fs.js');
  const saved = await loadStore();

  const { GameServer } = await import('../server/server.mjs');
  const W = await import('../server/worlds.mjs');
  const ROOT = '/worlds';
  let server = null;
  let current = null; // id открытого мира
  const listeners = [];

  window.desktop = {
    web: true,
    async listWorlds() { return W.listWorlds(ROOT); },
    async createWorld(o) { const w = W.createWorld(ROOT, o ?? {}); flush(); return w; },
    async renameWorld(id, name) { const w = W.renameWorld(ROOT, id, name); flush(); return w; },
    async deleteWorld(id) {
      if (server && current === id) throw new Error('Этот мир сейчас открыт — сначала выйдите из него.');
      W.deleteWorld(ROOT, id, { trash: false });
      flush();
      return true;
    },
    async startServer(opts = {}) {
      if (opts.mode === 'single') return this.openLocalWorld(opts.world);
      if (server) await server.stop();
      const world = opts.world ?? 'single';
      const { worldDir } = W.worldPaths(ROOT, world);
      if (W.worldInfo(ROOT, world)) W.touchWorld(ROOT, world);
      current = world;
      server = new GameServer({
        port: 0, host: '127.0.0.1', worldDir, legacyFile: null, gameDir: '/game', threePath: '',
        log: (m) => console.info('[сервер]', m),
        onEvent: (e) => { if (e.type !== 'saved') for (const fn of listeners) fn({ ...e, single: true }); },
      });
      const port = await server.start();
      const warnings = [...(server.warnings ?? [])];
      if (!saved) warnings.push('Браузер не дал сохранять данные (частный режим?) — мир живёт, пока открыта страница.');
      return { port, token: server.hostToken, warnings };
    },
    async openBenchWorld() {
      const { root, id } = W.createBenchWorld(ROOT);
      return this.openLocalWorld(id, root);
    },
    async openLocalWorld(worldId = 'single', root = ROOT) {
      if (server) await server.stop();
      const { worldDir } = W.worldPaths(root, worldId);
      if (W.worldInfo(root, worldId)) W.touchWorld(root, worldId);
      current = worldId;
      server = new GameServer({
        mode: 'local', worldDir, legacyFile: null, gameDir: '/game', threePath: '',
        log: (m) => console.info('[игра]', m),
        onEvent: (e) => { if (e.type !== 'saved') for (const fn of listeners) fn({ ...e, single: true }); },
      });
      await server.start({ listen: false });
      const channel = new MessageChannel();
      server.attachLocalPort(channel.port1);
      window.postMessage({ type: 'kubomir-local-port' }, '*', [channel.port2]);
      const warnings = [...(server.warnings ?? [])];
      if (!saved) warnings.push('Браузер не дал сохранять данные (частный режим?) — мир живёт, пока открыта страница.');
      return { warnings };
    },
    async stopServer() {
      const s = server;
      server = null;
      if (s) await s.stop();
      W.clearBenchWorld(ROOT);
      flush();
    },
    async restartServer() {
      return this.startServer({ world: current ?? 'single' });
    },
    onServerEvent: (fn) => listeners.push(fn),
    openLink: (url) => window.open(url, '_blank', 'noopener'),
    log: (t) => console.info('[окно]', t),
    openPort: async () => ({ ok: false }),
    externalIp: async () => null,
    info: async () => ({ version: '1.11.0', userData: 'браузер' }),
  };

  // Уходим со страницы — сохранить мир сразу
  window.addEventListener('pagehide', () => {
    try { server?.saveNow(); } catch { /* сохранится автосохранением */ }
    flush();
  });

  await import('../game/js/main.js');
} catch (err) {
  console.error(err);
  say(`Игра не запустилась: ${err?.message ?? err}`);
}
