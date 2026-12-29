// Помощники для тестов сервера: сервер во временной папке и боты на WebSocket.
// Тесты не трогают %APPDATA%: каждый мир лежит в своей папке в os.tmpdir() и удаляется после теста.

import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { WebSocket } from 'ws';
import { GameServer } from '../server/server.mjs';
import { writeWorldFiles } from '../server/world-store.mjs';
import { PROTOCOL, HEIGHT } from '../game/js/config.js';
import { AIR, WATER } from '../game/js/blocks.js';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
export const GAME_DIR = path.join(ROOT, 'game');
export const THREE_PATH = path.join(ROOT, 'node_modules', 'three', 'build', 'three.module.js');
export const TEST_SEED = 12345; // постоянный seed: мир у тестов всегда один и тот же

export const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

// Подождать, пока условие станет истинным (проверка раз в 25 мс); не дождались — исключение
export async function waitUntil(cond, timeout = 2000, what = 'условие') {
  const end = Date.now() + timeout;
  while (!cond()) {
    if (Date.now() > end) throw new Error(`Не дождались: ${what}`);
    await sleep(25);
  }
}

export function makeTempDir() {
  return fs.mkdtempSync(path.join(os.tmpdir(), 'kubomir-test-'));
}

export function removeDir(dir) {
  // На Windows файл может быть занят ещё пару мгновений после закрытия — повторяем
  fs.rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
}

// Мир в старом формате — один JSON-файл (FORMAT 1); mods: { "x,y,z": "имя" }
export function writeLegacyWorld(file, { seed = TEST_SEED, time = 30, mods = {}, players = {} } = {}) {
  fs.mkdirSync(path.dirname(file), { recursive: true });
  fs.writeFileSync(file, JSON.stringify({ format: 1, seed, time, mods, players }));
}

// Мир в новом формате — папка (level.json + регионы); mods: [[x, y, z, 'имя'], …]
export function writeWorld(worldDir, { seed = TEST_SEED, time = 30, mods = [], players = {} } = {}) {
  writeWorldFiles(worldDir, { seed, time, mods, players });
}

// Бот: подключается, шлёт hello, складывает входящие сообщения в «ящик» и ждёт нужные
export class Bot {
  constructor(ws) {
    this.ws = ws;
    this.inbox = [];   // пришло, но ещё никто не забрал
    this.waiters = []; // { match, resolve }
    this.sizes = {};   // тип сообщения → размер последнего такого сообщения в байтах
    this.closed = new Promise((resolve) => ws.once('close', (code, reason) => resolve({ code, reason: reason.toString() })));
    ws.on('message', (data) => {
      let m;
      try {
        m = JSON.parse(data.toString());
      } catch {
        return;
      }
      if (typeof m?.type === 'string') this.sizes[m.type] = data.length; // размер последнего сообщения этого типа, байт
      const i = this.waiters.findIndex((w) => w.match(m));
      if (i >= 0) this.waiters.splice(i, 1)[0].resolve(m);
      else this.inbox.push(m);
    });
    ws.on('error', () => {});
  }

  static connect(port) {
    return new Promise((resolve, reject) => {
      const ws = new WebSocket(`ws://127.0.0.1:${port}`);
      const bot = new Bot(ws);
      ws.once('open', () => resolve(bot));
      ws.once('error', reject);
    });
  }

  send(msg) {
    this.ws.send(JSON.stringify(msg));
  }

  // Приветствие → welcome или error (что придёт первым)
  async hello({ nick, v = PROTOCOL, token, resume } = {}) {
    this.send({ type: 'hello', v, nick, token, resume });
    const m = await this.waitFor((x) => x.type === 'welcome' || x.type === 'error');
    if (m.type === 'welcome') {
      this.welcome = m;
      this.id = m.id;
    }
    return m;
  }

  // Ждёт сообщение: type — строка или функция-условие; pred — доп. условие
  waitFor(type, pred = () => true, timeout = 2000) {
    const match = typeof type === 'function' ? type : (m) => m.type === type && pred(m);
    const i = this.inbox.findIndex(match);
    if (i >= 0) return Promise.resolve(this.inbox.splice(i, 1)[0]);
    return new Promise((resolve, reject) => {
      const waiter = {
        match,
        resolve: (m) => {
          clearTimeout(timer);
          resolve(m);
        },
      };
      const timer = setTimeout(() => {
        this.waiters.splice(this.waiters.indexOf(waiter), 1);
        const seen = this.inbox.map((m) => m.type).join(', ') || 'ничего';
        reject(new Error(`Не дождались сообщения ${typeof type === 'string' ? `«${type}»` : 'по условию'} за ${timeout} мс (в ящике: ${seen})`));
      }, timeout);
      this.waiters.push(waiter);
    });
  }

  // Подождать ms и убедиться, что подходящего сообщения не пришло
  async expectNone(type, pred = () => true, ms = 300) {
    await sleep(ms);
    const m = this.inbox.find((x) => x.type === type && pred(x));
    if (m) throw new Error(`Пришло лишнее сообщение: ${JSON.stringify(m)}`);
  }

  // Запросить изменения чанков и дождаться ответов: Map "cx,cz" → Map(индекс → id)
  async chunks(list, timeout = 2000) {
    this.send({ type: 'chunks', list });
    const out = new Map();
    for (const [cx, cz] of list) {
      const m = await this.waitFor('chunk', (x) => x.cx === cx && x.cz === cz, timeout);
      const mods = new Map();
      for (let i = 0; i < m.m.length; i += 2) mods.set(m.m[i], m.m[i + 1]);
      out.set(`${cx},${cz}`, mods);
    }
    return out;
  }

  // Блок (x, y, z) по ответу сервера на запрос чанка: id изменения или undefined (сгенерированный)
  async modAt(x, y, z) {
    const cx = Math.floor(x / 16), cz = Math.floor(z / 16);
    const mods = (await this.chunks([[cx, cz]])).get(`${cx},${cz}`);
    return mods.get((y << 8) | ((z & 15) << 4) | (x & 15));
  }

  clearInbox() {
    this.inbox = [];
  }

  async close() {
    if (this.ws.readyState === WebSocket.CLOSED) return;
    this.ws.close();
    // «Замёрзший» бот (ws.pause) на закрытие не ответит — через секунду рвём соединение
    const kill = setTimeout(() => this.ws.terminate(), 1000);
    await this.closed;
    clearTimeout(kill);
  }
}

// Сервер во временной папке: мир — dir/world (папка), старый формат для миграции — dir/world.json.
// seed: число — заранее записать мир с этим seed (если мира ещё нет); null — сервер создаст мир сам.
// maxMods, storage, timing, port — передаются в GameServer; события сервера (onEvent) копятся в ctx.events.
// mode — режим мира без сохранённого режима: старые проверки — про блоки, им нужно «творчество»
// (ставить без инвентаря); проверки выживания передают mode: 'survival'.
// survival — быстрые числа выживания (как survivalConfig), random() — 0…1 для шансов отравления.
export async function startServer({ dir = null, seed = TEST_SEED, maxMods, storage, timing, port: wantPort = 0, mode = 'creative', animals = false, survival, random } = {}) {
  const ownDir = !dir;
  dir ??= makeTempDir();
  const worldDir = path.join(dir, 'world');
  const legacyFile = path.join(dir, 'world.json');
  if (seed !== null && !fs.existsSync(worldDir) && !fs.existsSync(legacyFile)) writeWorld(worldDir, { seed });
  const logs = [];
  const events = [];
  let server;
  try {
    server = new GameServer({
      port: wantPort, host: '127.0.0.1', worldDir, legacyFile, gameDir: GAME_DIR, threePath: THREE_PATH, timing,
      defaultMode: mode, animals, log: (m) => logs.push(m), onEvent: (e) => { if (e.type !== 'saved') events.push(e); }, maxMods, storage, // saved — каждые 30 с, в проверках не нужен
      survival, ...(random ? { random } : {}),
    });
  } catch (err) {
    if (ownDir) removeDir(dir);
    throw err;
  }
  const port = await server.start();
  const bots = [];

  const ctx = {
    server, port, dir, worldDir, legacyFile, logs, events, bots,
    levelFile: path.join(worldDir, 'level.json'),
    get world() { return server.world; },
    get spawn() { return server.world.spawn; },
    session(bot) { return server.sessions.get(bot.id); }, // сессия бота на сервере (инвентарь, жажда, позиция)

    // Подключить бота без приветствия
    async connect() {
      const bot = await Bot.connect(port);
      bots.push(bot);
      return bot;
    },

    // Подключить и войти; ошибка входа — исключение. Как настоящий клиент, бот сразу запрашивает
    // чанки вокруг себя (load — радиус, 0 — не запрашивать): без этого сервер не шлёт ему block и fall.
    async join(nick, { load = 1, ...opts } = {}) {
      const bot = await ctx.connect();
      const m = await bot.hello({ nick, ...opts });
      if (m.type !== 'welcome') throw new Error(`Вход не удался: ${m.code} — ${m.message}`);
      if (load > 0) {
        const pcx = Math.floor(m.pos.x / 16), pcz = Math.floor(m.pos.z / 16), list = [];
        for (let dz = -load; dz <= load; dz++) for (let dx = -load; dx <= load; dx++) list.push([pcx + dx, pcz + dz]);
        await bot.chunks(list);
      }
      return bot;
    },

    // Остановить сервер (с сохранением мира); папку удаляем, только если создали её сами
    async stop({ keepDir = !ownDir } = {}) {
      if (ctx.stopped) return;
      ctx.stopped = true;
      await server.stop();
      await Promise.all(bots.map((b) => b.close()));
      if (!keepDir) removeDir(dir);
    },
  };
  return ctx;
}

// Верхний занятый блок столбца (не воздух); -1 — столбец пуст
export function topBlock(world, x, z) {
  for (let y = HEIGHT - 1; y >= 0; y--) if (world.get(x, y, z) !== AIR) return y;
  return -1;
}

// Клетка земли рядом с точкой появления (в соседнем столбце, не в столбце игрока):
// сверху два блока воздуха, сама не вода. Возвращает { x, y, z } верхнего блока земли.
export function groundNearSpawn(world) {
  const sx = Math.floor(world.spawn.x), sz = Math.floor(world.spawn.z), feet = Math.floor(world.spawn.y);
  for (const [dx, dz] of [[1, 0], [0, 1], [-1, 0], [0, -1], [1, 1], [-1, 1], [1, -1], [-1, -1]]) {
    const x = sx + dx, z = sz + dz;
    const y = topBlock(world, x, z);
    if (y < 1 || world.get(x, y, z) === WATER) continue;
    if (world.get(x, y + 1, z) !== AIR || world.get(x, y + 2, z) !== AIR) continue;
    if (Math.abs(y + 1 - feet) > 2) continue; // слишком высоко или низко — может не дотянуться
    return { x, y, z };
  }
  throw new Error('Рядом с точкой появления нет подходящей клетки — смените TEST_SEED');
}

// Заголовок PNG нужного размера (сама картинка тут не нужна)
export function fakePng(w = 64, h = 64, length = 200) {
  const b = Buffer.alloc(length, 7);
  b.set([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 13, 0x49, 0x48, 0x44, 0x52]);
  b.writeUInt32BE(w, 16);
  b.writeUInt32BE(h, 20);
  return b;
}
