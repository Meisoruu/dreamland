// Игровой сервер: HTTP (страница игры для телефонов и браузеров) + WebSocket на одном порту.
// Сервер главный: хранит мир, проверяет действия игроков, считает физику блоков и время суток,
// рассылает обновления. Позиции игроков — 20 раз в секунду.

import {Stock} from './stock.mjs';
import {Farm} from './farm.mjs';
import {F} from '../game/js/farm-data.js';
import { Homes } from './homes.mjs';
import { HOME } from '../game/js/home-models.js';
import http from 'node:http';
import fs from 'node:fs';
import path from 'node:path';
import crypto from 'node:crypto';
import { WebSocketServer, WebSocket } from 'ws';
import { WorldStore, describeSaveError } from './world-store.mjs';
import { ObstacleMap } from './obstacles.mjs';
import { rootsHeld } from '../game/js/roots.js';
import { BlockPhysics } from './physics.mjs';
import { LeafFall } from './leaves.mjs';
import {
  PROTOCOL, HEIGHT, WORLD_LIMIT, REACH, DAY_LENGTH, TICK_RATE, MAX_PLAYERS, CHAT_MAX, CHUNK, SPEED, CACTUS_KNOCKBACK,
  PLAYER_HALF_W, PLAYER_HEIGHT, eyeHeight, bodyHeight, boxFree,
} from '../game/js/config.js';
import { AIR, CACTUS, BEDROCK, LOG_KIND, SAND_KIND, CAMPFIRE, CAMPFIRE_WET, SOLID, PLACEABLE, ROOTS, BLOCKS, BLOCK_BY_NAME, HOTBAR as DEFAULT_BAR, isLiquid, leftAfter } from '../game/js/blocks.js';
import { cleanText, cleanNick, isNum, isInt, isLanHost } from '../game/js/protocol.js';
import { cleanSkin, SKIN_MAX_CHARS } from '../game/js/skin-file.js';
import { SkyModel, worldClock, COVER_PRESETS, WIND_DIRS, WIND_MAX, windName } from '../game/js/cloud-field.js';
import { breakTime, dropsFor, isItem, itemOfBlock, attackDamage, ITEMS } from '../game/js/items.js';
import { createInventory, unpackInventory, packInventory, apply as applyInv, take, wear, addItem, roomFor, fillCreativeBar, gearOf, wornItems, SLOTS, HOTBAR } from '../game/js/inventory.js';
import { softened } from '../game/js/gear.js';
import { ItemEntities } from './item-entities.mjs';
import {REGEN_AFTER,REGEN_EVERY} from '../game/js/use-logic.js'
import {Enemies} from './enemies.mjs'
import { Graves, takeAll } from './graves.mjs';
import {visible} from './enemy-terrain.mjs'
import { isPose } from '../game/js/climb.js';
import {rules as enemyRules,difficulty,bodyOf} from '../game/js/enemy-config.js'
import { SheepManager } from './sheep.mjs';
import { SurvivalSystem, LIMIT_NOTICE_EVERY } from './needs.mjs';
import { DIRT, GRASS } from '../game/js/blocks.js';
import { HITBOX as SHEEP_BOX, toSheepLocal } from '../game/js/sheep-rig.js';
import { EXPRESSIONS, STATE_NAMES } from '../game/js/sheep-logic.js';
import { survivalConfig, packNeeds } from '../game/js/survival.js';
import { SimClock } from './sim-clock.mjs';
import {Lava} from './lava.mjs';
import {isLava,C} from '../game/js/blocks.js';
import { WaterSimulator } from './water.mjs';
import { blockIntersectsAabb } from '../game/js/block-shapes.js';
import { stationForBlock, craftAtStation } from '../game/js/stations.js';

const MIME = {
  '.html': 'text/html; charset=utf-8', '.js': 'text/javascript; charset=utf-8', '.mjs': 'text/javascript; charset=utf-8',
  '.css': 'text/css; charset=utf-8', '.json': 'application/json', '.png': 'image/png', '.svg': 'image/svg+xml', '.ico': 'image/x-icon', '.mp3': 'audio/mpeg',
};

const SAVE_EVERY = 30_000;     // мс: мир на диск
const HELLO_TIMEOUT = 5000;    // мс: столько ждём приветствия
const HALF_W = PLAYER_HALF_W; // рост и глаза — по приседу: bodyHeight(s.crouch), eyeHeight(s.crouch)
// Блоков/с по горизонтали: бег + толчок кактуса (9.6) и 15% запаса — на неровную сеть и на сложение
// толчков в воздухе (там скорость гаснет медленнее). Раньше было 9 — меньше бега с толчком, изредка откат.
const MAX_H_SPEED = (SPEED.sprint + CACTUS_KNOCKBACK) * 1.15;
const MAX_UP_SPEED = 10;       // вверх (прыжок 8.6)
// В полёте (его разрешает хост командой /fly) — быстрее: полёт с ускорением + запас
const FLY_H_SPEED = SPEED.flySprint + 2;
const FLY_UP_SPEED = SPEED.flyUpSprint + 2;
export const MOVE_LIMITS = { h: MAX_H_SPEED, up: MAX_UP_SPEED, flyH: FLY_H_SPEED, flyUp: FLY_UP_SPEED };
const MAX_FALL_SPEED = 80;
const MOVE_SLACK = 3;          // блоков запаса (сеть неровная)
const BLOCK_RATE = 15;         // изменений блоков в секунду
const MSG_MAX = 4096;          // символов в одном сообщении (кроме скина)
const MSG_RATE = 120;          // сообщений в секунду в среднем — больше значит флуд
const MSG_BURST = 900;         // запас на всплеск: вход в мир и всё, что накопилось, пока сервер был занят
const RESPAWN_EVERY = 2000;   // мс: возрождение не чаще (слишком ранний запрос откладывается, а не теряется)
// Добыча: клиент сообщает начало (dig), сервер проверяет, что прошло не меньше DIG_SLACK × нужного времени
// (минус DIG_LAG мс — на неровную сеть). Подбор предметов — в радиусе PICKUP от середины тела.
const DIG_SLACK = 0.75, DIG_LAG = 150;
const PICKUP = 1.6;
// Бои: удар не чаще ATTACK_EVERY мс, достаёт до ATTACK_REACH блоков (от глаз до ближней точки тела, с запасом
// на сеть), после удара игрок HURT_PAUSE мс неуязвим, после возрождения — SPAWN_SAFE мс.
const ATTACK_EVERY = 400, ATTACK_REACH = 4.5, HURT_PAUSE = 450, SPAWN_SAFE = 3000;
const KNOCKBACK = 4;           // блоков/с — отбрасывание от удара (как от кактуса: укладывается в проверку скорости)
const clampN = (v, a, b) => (v < a ? a : v > b ? b : v);
const INV_OPS = new Set(['click', 'shift', 'close', 'creative', 'creativeSet', 'drop', 'equip', 'stationCraft']);
export const MODES = { 'выживание': 'survival', survival: 'survival', 'творчество': 'creative', creative: 'creative', 'творческий': 'creative' };

// Изменения мира клиент запрашивает по чанкам (сообщение chunks), сервер отвечает по одному сообщению chunk.
const CHUNK_REQUEST_MAX = 64;  // чанков в одном запросе
const CHUNK_VIEW = 20;         // запрашивать можно чанки не дальше этого (по большей из осей) от игрока
const CHUNK_KEEP = 24;         // дальше — считаем, что клиент чанк выгрузил: изменения в нём ему не шлём
const CHUNK_QUEUE_MAX = 2048;  // необслуженных запросов на игрока
const CHUNKS_PER_TICK = 32;    // ответов за тик на игрока (≈ 640 чанков в секунду) — «токены» запросов
const LIMIT_CHUNKS = Math.ceil(WORLD_LIMIT / CHUNK);
// Изменения карты построек (облака) — пачкой не чаще 4 раз в секунду. Облака реагируют на постройку
// плавно, за секунды, поэтому задержка до 250 мс незаметна, а массовая постройка (или обвал песка) даёт
// не больше 4 сообщений в секунду на игрока, сколько бы блоков ни изменилось.
const OBST_FLUSH = 250;
const chunkKey = (cx, cz) => ((cx + 2048) << 12) | (cz + 2048);

// Живость подключений (мс). Браузер телефона в фоне замедляет свои таймеры, но на протокольный
// ping отвечает сам — поэтому живым считаем любое сообщение или pong.
const TIMING = {
  idle: 20_000,    // нет ни сообщений, ни pong — игрок отключён («вышел (нет связи)»)
  ping: 10_000,    // как часто шлём протокольный ping
  takeover: 5_000, // старая сессия молчит дольше — новый вход с тем же ником её вытесняет и без ключа
};

export class GameServer {
  #solidAt = (x, y, z, aabb = null) => blockIntersectsAabb(this.world.get(x, y, z), x, y, z, aabb); // общий хитбокс блоков
  // onEvent({ type: 'save-error' | 'save-ok', message }) — события для хоста; { type: 'saved', at } — после каждого сохранения.
  // maxMods, storage ({ safe, read }) — настройки хранения (в основном для тестов).
  // Если мир нельзя загрузить, не трогая файл, конструктор бросает WorldLoadError — сервер не запускается.
  // timing — переопределить TIMING (для тестов).
  // worldDir — папка мира; legacyFile — старый файл мира (одним JSON), который нужно перевести в папку.
  // defaultMode — режим для мира, в сохранении которого режима нет ('survival' | 'creative');
  // animals — животные появляются сами (в проверках выключено, чтобы мир был предсказуем);
  // survival — изменить числа выживания (как survivalConfig: { thirst: { secondsPerUnit: 1 } }), random() — 0…1
  // для шансов отравления (по умолчанию Math.random) — для быстрых и предсказуемых проверок
  constructor({ port, host = '0.0.0.0', worldDir, legacyFile = null, gameDir, threePath, log = console.log, onEvent = () => {}, maxMods, storage = {}, timing = {}, hostToken = null, defaultMode = 'survival', animals = true, survival = {}, random = Math.random, mode = 'public', simClock = new SimClock() }) {
    this.mode = mode === 'local' ? 'local' : 'public';
    this.localOnly = this.mode === 'local';
    this.simClock = simClock;
    this.paused = false;
    this.timing = { ...TIMING, ...timing };
    this.cfg = survivalConfig(survival); // жажда, вода, отравление, костёр
    this.random = typeof random === 'function' ? random : Math.random;
    this.resumeKeys = new Map(); // ник (в нижнем регистре) → ключ возвращения (Buffer), только в памяти
    this.flyAllowed = new Set(); // ники (в нижнем регистре), которым хост разрешил полёт (до перезапуска сервера)
    this.port = port;
    this.host = host;
    this.gameDir = path.resolve(gameDir);
    this.threePath = threePath;
    this.log = log;
    this.onEvent = onEvent;
    this.world = new WorldStore(worldDir, {
      legacyFile, log, maxMods, safe: storage.safe, read: storage.read,
      onSaveError: (err) => {
        const { reason, advice } = describeSaveError(err);
        this.onEvent({ type: 'save-error', message: `Мир не сохраняется: ${reason}. Что делать: ${advice}` });
      },
      onSaveOk: () => this.onEvent({ type: 'save-ok', message: 'Мир снова сохраняется.' }),
      onSaved: (at) => this.onEvent({ type: 'saved', at }), // время последнего удачного сохранения
    });
    this.warnings = this.world.warnings; // восстановлен из копии, начат заново и т. п.
    this.world.mode ??= defaultMode === 'creative' ? 'creative' : 'survival';
    this.world.pvp ??= true; // бои между игроками по умолчанию разрешены (хост: /pvp выкл)
    this.world.thirst ??= true; // жажда в выживании по умолчанию включена (хост: /thirst выкл)
    this.items = new ItemEntities(this.world, { clock: () => this.simClock.now() / 1000 }); // предметы, лежащие в мире
    this.graves = new Graves(this.world, this.items, (nick, fresh) => this.#sendGraves(nick, fresh));
    this.graves.load(this.world.gravesSaved);
    this.sheep = new SheepManager(this.world, { natural: animals, simNow: () => this.simClock.now() });  // овцы (animals: false — сами не появляются)
    this.sheep.load(this.world.sheepSaved);
    this.world.extraLevel = () => ({ sheep: this.sheep.save(),home:this.homes.save(),farm:this.farm.save(),graves:this.graves.save(),bones:this.enemies.bones.save() });
    this.sheepTick = 0;
    this.sheepAccum = 0;
    this.skyModel = new SkyModel(this.world.seed); // ветер и облачность по seed (облака считают и клиенты)
    this.obstacles = new ObstacleMap(this.world);  // постройки в полосе облаков
    this.lava=new Lava(this.world,(x,y,z,id)=>{this.#broadcastAt(x,z,{type:'block',x,y,z,b:BLOCKS[id].name});this.physics.notify(x,y,z)})
    this.water = new WaterSimulator(this.world, { onBatch: (changes) => this.#broadcastWaterChanges(changes) });
    this.world.onChange = (x, y, z, before, after) => {
      this.farm?.change([x,y,z],before,after);
      this.homes?.change([x,y,z],before,after);
      this.obstacles.onBlockChange(x, y, z, before, after);
      this.surv?.onBlockChange(x, y, z, before, after); // горящий костёр сломали или заменили
      this.lava.change(x,y,z,before,after);this.water?.onBlockChange(x, y, z, before, after);
    };
    // Знает только приложение хоста. Главный процесс задаёт его сам — тогда после перезапуска
    // упавшего сервера хост остаётся хостом.
    this.hostToken = this.localOnly ? null : (typeof hostToken === 'string' && hostToken.length >= 16 ? hostToken : crypto.randomBytes(16).toString('hex'));
    this.sessions = new Map(); // id → сессия
    this.nextId = 1;
    this.homes=new Homes(this.world,this.sessions,{
      send:(s,m)=>this.#send(s,m), all:m=>this.#broadcast(m),around:([x,,z],m)=>this.#broadcastAt(x,z,m),
      block:(x,y,z,id)=>{this.#broadcastAt(x,z,{type:'block',x,y,z,b:BLOCKS[id].name});this.physics.notify(x,y,z)},
      drop:([x,y,z],stacks)=>this.#dropAt(x,y,z,stacks),remember:s=>this.#remember(s),inv:s=>this.#sendInv(s)
    });
    // Жажда и отравление игроков, вода, костры и кипячение (server/needs.mjs)
    this.surv = new SurvivalSystem({
      world: this.world, sessions: this.sessions, cfg: this.cfg, random: this.random,
      io: {
        send: (s, msg) => this.#send(s, msg),
        broadcast: (msg, exceptId) => this.#broadcast(msg, exceptId),
        broadcastAt: (x, z, msg, exceptId) => this.#broadcastAt(x, z, msg, exceptId),
        sendInv: (s) => this.#sendInv(s),
        throwItems: (s, stacks) => this.#throw(s, stacks),
        system: (text) => this.#system(text),
        limitNotice: (s, now) => this.#limitNotice(s, now),
        survival: () => this.survival,
      },
    });
    this.farm=new Farm(this);this.stock=new Stock(this);
    this.enemies=new Enemies(this.world,this.sheep,this.surv.fires.list,{
      drop:(m,items)=>this.#dropAt(Math.floor(m.x),Math.floor(m.y),Math.floor(m.z),items),
      sheep:(m,sh,dmg)=>this.#damageSheep(sh,dmg,m),
      hurt:(m,p,dmg,x,z,power)=>this.#enemyHurt(m,p,dmg,x,z,power),
      spawns:()=>[this.world.spawn,...[...this.sessions.values()].filter(s=>s.joined).map(s=>this.homes.respawn(s))]
    },random);
    this.enemies.bones.load(this.world.bonesSaved);
    this.physics = new BlockPhysics(this.world, {
      onBlock: (x, y, z, id, before) => {
        this.#broadcastAt(x, z, { type: 'block', x, y, z, b: BLOCKS[id].name });
        if (before !== undefined && this.survival) this.#dropAt(x, y, z, dropsFor(before, null)); // кактус, корешки без опоры
      },
      onFall: (x, y, z, to, id, origin) => {
        this.#broadcastAt(x, z, { type: 'fall', x, y, z, to, b: BLOCKS[id].name, o: BLOCKS[origin].name });
      },
    });
    this.leafFall = new LeafFall(this.world, (list) => {
      this.#broadcastWaterChanges(list);
      for (const [x, y, z, , leaf] of list) {
        this.physics.notify(x, y, z);
        if (this.survival) this.#dropAt(x, y, z, dropsFor(leaf, null, random));
      }
    }, random);
    this.timers = [];
  }

  // Запуск; в локальном режиме не поднимает HTTP или WebSocket и не занимает порт.
  start({ listen = !this.localOnly } = {}) {
    if (!listen) {
      this.#startTimers();
      this.log(`Локальный мир запущен (seed ${this.world.seed}, ${this.world.loaded ? 'мир загружен' : 'новый мир'})`);
      return Promise.resolve(null);
    }
    this.http = http.createServer((req, res) => this.#serveStatic(req, res));
    this.http.on('connection', socket => {
      if (!isLanHost(socket.remoteAddress)) socket.destroy();
    });
    this.wss = new WebSocketServer({ server: this.http, maxPayload: SKIN_MAX_CHARS + 256 });
    this.wss.on('connection', (ws, req) => this.#onConnection(ws, req));
    return new Promise((resolve, reject) => {
      this.http.once('error', (err) => {
        reject(err.code === 'EADDRINUSE'
          ? new Error(`Порт ${this.port} занят другой программой (или сервер уже запущен). Выберите другой порт.`)
          : err.code === 'EACCES' ? new Error(`Нет прав на порт ${this.port}. Возьмите порт больше 1024.`) : err);
      });
      this.http.listen(this.port, this.host, () => {
        this.port = this.http.address().port;
        this.#startTimers();
        this.log(`Сервер запущен на порту ${this.port} (seed ${this.world.seed}, ${this.world.loaded ? 'мир загружен' : 'новый мир'})`);
        resolve(this.port);
      });
    });
  }

  async openLan(port = 0) {
    if (this.lanPort) return this.lanPort;
    if (!this.localOnly || !this.localSession?.joined || this.stopping || this.opening)
      throw new Error('Мир пока недоступен.');
    this.opening = true;
    try {
      this.port = port;
      const bound = await this.start({listen:true});
      if (this.stopping) throw new Error('Мир закрывается.');
      this.#pause(this.localSession, false);
      this.localOnly = false;
      this.lanPort = bound;
      this.timers.push(setInterval(() => this.#broadcastPlayers(), 2000));
      this.timers.push(setInterval(() => this.#pingAll(), this.timing.ping));
      return bound;
    } finally {
      this.opening = false;
    }
  }

  #startTimers() {
    if (this.timers.length) return;
    this.simClock.reset(Date.now());
    this.timers.push(setInterval(() => {
      const dt = this.simClock.step(Date.now());
      this.#tick(this.simClock.now(), dt);
    }, 1000 / TICK_RATE));
        this.timers.push(setInterval(() => {
          for (const s of this.sessions.values()) if (s.joined) this.#remember(s); // позиции и инвентари — тоже
          this.world.levelDirty = true; // время мира — в каждое автосохранение (облака после сбоя — без скачка)
          this.world.save();
        }, SAVE_EVERY));
        if (!this.localOnly) this.timers.push(setInterval(() => this.#broadcastPlayers(), 2000));
        this.timers.push(setInterval(() => this.#broadcast({ type: 'time', t: this.world.time, day: this.world.day }), 10_000));
        this.timers.push(setInterval(() => this.#scanAroundPlayers(), 5000));
        if (!this.localOnly) this.timers.push(setInterval(() => this.#pingAll(), this.timing.ping));
        this.timers.push(setInterval(() => this.#flushObstacles(), OBST_FLUSH));
  }

  // Единственное подключение в локальном режиме. Сообщения идут объектами через MessagePort.
  attachLocalPort(port) {
    if (!this.localOnly || this.localPort || this.stopping) {
      try { port.close(); } catch { /* port may already be closed */ }
      return false;
    }
    this.localPort = port;
    const close = () => {
      const s = this.localSession;
      if (!s) return;
      if (this.sessions.get(s.id) === s) {this.sessions.delete(s.id);if(s.joined)this.homes.leave(s)}
      if (s.joined) {
        this.#remember(s);
        s.joined = false;
        this.#broadcast({ type: 'leave', id: s.id });
      }
      this.localSession = null;
      this.localPort = null;
    };
    const message = (event) => {
      const data = event?.data ?? event;
      if (data && typeof data === 'object' && typeof data.type === 'string') this.#receive(this.localSession, data, true);
    };
    if (port.on) {
      port.on('message', message);
      port.once?.('close', close);
      port.start?.();
    } else {
      port.onmessage = message;
      port.onmessageerror = close;
      port.addEventListener?.('close', close, { once: true });
      port.start?.();
    }
    return true;
  }

  // Остановка: дождаться идущего сохранения, записать последнее состояние, закрыть подключения.
  // Resolve: true — мир на диске. Повторный вызов возвращает ту же остановку.
  stop() {
    this.stopping ??= (async () => {
      for (const t of this.timers) clearInterval(t);
      this.timers = [];
      for (const s of this.sessions.values()) {
        if (s.joined) {
          this.#remember(s);
          s.joined = false; // обработчик закрытия не будет запоминать игрока второй раз и рассылать «вышел»
        }
        s.close?.(1001, 'server stopped');
      }
      // Подключение без связи на close не ответит — через 2 с рвём всё, что осталось, иначе выход ждёт до 30 с
      const kill = setTimeout(() => {
        for (const ws of this.wss?.clients ?? []) ws.terminate();
        this.http?.closeAllConnections?.();
        try { this.localPort?.close(); } catch { /* already closed */ }
      }, 2000);
      this.leafFall.finish();
      const saved = await this.world.close();
      await new Promise((r) => (this.wss ? this.wss.close(() => r()) : r()));
      await new Promise((r) => (this.http?.listening ? this.http.close(() => r()) : r()));
      clearTimeout(kill);
      this.log(this.localOnly
        ? (saved ? 'Игра остановлена, мир сохранён' : 'Игра остановлена, мир сохранить не удалось')
        : (saved ? 'Сервер остановлен, мир сохранён' : 'Сервер остановлен, но мир сохранить не удалось'));
      return saved;
    })();
    return this.stopping;
  }

  // Срочное синхронное сохранение (сбой программы, выключение компьютера). true — мир на диске.
  saveNow() {
    for (const s of this.sessions.values()) if (s.joined) this.#remember(s);
    return this.world.saveSync();
  }

  get playerCount() {
    let n = 0;
    for (const s of this.sessions.values()) if (s.joined) n++;
    return n;
  }

  // --- HTTP: страница игры для телефона ---

  #serveStatic(req, res) {
    if (req.method !== 'GET' && req.method !== 'HEAD') {
      res.writeHead(405, { Allow: 'GET, HEAD' });
      return res.end();
    }
    let urlPath;
    try {
      urlPath = decodeURIComponent(new URL(req.url, 'http://x').pathname);
    } catch {
      res.writeHead(400);
      return res.end();
    }
    let file;
    if (urlPath === '/vendor/three.module.js') file = this.threePath;
    else {
      if (urlPath.includes('\0')) { res.writeHead(400); return res.end(); }
      if (urlPath.endsWith('/')) urlPath += 'index.html';
      file = path.join(this.gameDir, urlPath);
      if (!file.startsWith(this.gameDir + path.sep)) { res.writeHead(404); return res.end(); }
    }
    fs.stat(file, (err, st) => {
      if (err || !st.isFile()) {
        res.writeHead(404, { 'Content-Type': 'text/plain; charset=utf-8' });
        return res.end('Не найдено');
      }
      res.writeHead(200, { 'Content-Type': MIME[path.extname(file).toLowerCase()] ?? 'application/octet-stream', 'Content-Length': st.size, 'Cache-Control': 'no-cache' });
      if (req.method === 'HEAD') return res.end();
      fs.createReadStream(file).on('error', () => res.destroy()).pipe(res);
    });
  }

  // --- Подключения ---

  #onConnection(ws, req) {
    const s = {
      id: this.nextId++, ws, local: false, ip: req.socket.remoteAddress, joined: false, nick: '', host: false,
      x: 0, y: 0, z: 0, yaw: 0, pitch: 0, moved: false, lastMove: 0, allowH: MOVE_SLACK, allowUp: MOVE_SLACK,
      blockTokens: BLOCK_RATE, lastChat: 0, ping: 0, msgs: 0, msgWindow: Date.now(), lastSeen: Date.now(),
      chunkQueue: new Set(), // запрошенные чанки, ещё без ответа
      loaded: new Set(),     // чанки, изменения которых клиент получил: только им шлём block и fall
      inv: createInventory(), invAck: 0, // инвентарь и номер последнего учтённого действия клиента
      dig: null,             // начатая добыча { x, y, z, t }
    };
    s.send = (msg) => { if (ws.readyState === WebSocket.OPEN) ws.send(JSON.stringify(msg)); };
    s.open = () => ws.readyState === WebSocket.OPEN;
    s.close = (code, reason) => ws.close(code, reason);
    s.terminate = () => ws.terminate();
    s.sendPing = () => ws.ping();
    this.sessions.set(s.id, s);
    const helloTimer = setTimeout(() => { if (!s.joined) this.#reject(s, 'timeout', 'Нет приветствия от клиента.'); }, HELLO_TIMEOUT);

    ws.on('pong', () => { s.lastSeen = Date.now(); });
    ws.on('message', (data) => {
      const now = Date.now();
      s.lastSeen = now;
      s.msgs = Math.max(0, s.msgs - (Math.max(0, now - s.msgWindow) / 1000) * MSG_RATE);
      s.msgWindow = now;
      if (++s.msgs > MSG_BURST) return this.#reject(s, 'flood', 'Слишком много сообщений.');
      if (data.length > MSG_MAX && !s.joined) return ws.close(1009); // длинным бывает только скин, и только после входа
      let m;
      try {
        m = JSON.parse(data);
      } catch {
        return;
      }
      if (data.length > MSG_MAX && m?.type !== 'skin') return ws.close(1009);
      this.#receive(s, m, false);
    });
    ws.on('close', () => {
      clearTimeout(helloTimer);
      // Сессию могли уже заменить новым подключением с тем же id — тогда чужую запись не трогаем
      if (this.sessions.get(s.id) === s) {this.sessions.delete(s.id);if(s.joined)this.homes.leave(s)}
      if (!s.joined) return;
      this.#remember(s);
      this.#broadcast({ type: 'leave', id: s.id });
      this.#system(`${s.nick} вышел${s.leaveReason ? ` (${s.leaveReason})` : ''}`);
    });
    ws.on('error', () => {});
  }

  #receive(s, m, local) {
    if (!m || typeof m.type !== 'string') return;
    if (!s) {
      if (local && m.type === 'hello' && !this.localSession && this.localPort) {
        s = this.localSession = {
          id: this.nextId++, local: true, joined: false, nick: '', host: true,
          x: 0, y: 0, z: 0, yaw: 0, pitch: 0, moved: false, lastMove: 0, allowH: MOVE_SLACK, allowUp: MOVE_SLACK,
          blockTokens: BLOCK_RATE, lastChat: 0, ping: 0, msgs: 0, msgWindow: 0, lastSeen: 0,
          chunkQueue: new Set(), loaded: new Set(), inv: createInventory(), invAck: 0, dig: null,
          send: (message) => { try { this.localPort?.postMessage(message); } catch { /* closed */ } },
          open: () => !!this.localPort,
          close: () => { try { this.localPort?.close(); } catch { /* closed */ } },
          terminate: () => { try { this.localPort?.close(); } catch { /* closed */ } },
          sendPing: () => {},
        };
        this.sessions.set(s.id, s);
      } else return;
    }
    const realNow = Date.now(), simNow = this.simClock.now();
    if (!s.local) s.lastSeen = realNow;
    if (!s.joined) return m.type === 'hello' ? this.#hello(s, m) : undefined;
    if(m.type==='difficulty')return this.#difficulty(s,m.value);
    if (s.local && this.paused && m.type !== 'pause') return;
    if(s.asleep&&['set','dig','attack','move','use','useStart','hitSheep','hitEnemy','shear'].includes(m.type))return;
    switch (m.type) {
      case 'farm': return this.farm.action(s,m,simNow);
      case 'home':return this.homes.use(s,m,simNow);
      case 'wake':return this.homes.wake(s);
      case 'chestMove':return this.homes.transfer(s,m);
      case 'chestClose':return this.homes.close(s);
      case 'shear':return this.#hitSheep(s,m,simNow,true);
      case 'pause': return this.#pause(s, m.on);
      case 'caveVisit': {
        if(!s.host||s.asleep||s.respawnTimer||this.world.caves<2)return
        const {x,y,z}=m
        if(![x,y,z].every(isInt)||Math.abs(x)>=WORLD_LIMIT||Math.abs(z)>=WORLD_LIMIT||y<2||y>=HEIGHT-2)return
        if(this.world.get(x,y,z)!==AIR||this.world.get(x,y+1,z)!==AIR)return
        const floor=this.world.get(x,y-1,z)
        if(this.survival&&(!SOLID[floor]||floor===C.magma||floor===CACTUS))return
        s.x=x+.5;s.z=z+.5;s.y=y;return this.#correct(s)
      }
      case 'swing':
        if (realNow - (s.lastSwing ?? 0) < 140 || s.respawnTimer || !isInt(m.slot) || m.slot < 0 || m.slot >= 9) return;
        s.lastSwing = realNow;
        return this.#broadcast({ type: 'gesture', id: s.id, item: s.inv.slots[m.slot]?.id ?? null }, s.id);
      case 'move': return this.#move(s, m, realNow);
      case 'skin': return this.#skin(s, m, realNow);
      case 'chunks': return this.#requestChunks(s, m);
      case 'set': return this.#setBlock(s, m, simNow);
      case 'chat': return this.#chat(s, m, realNow);
      case 'ping':
        if (s.local) return;
        if (isNum(m.t)) this.#send(s, { type: 'pong', t: m.t });
        if (isNum(m.rtt)) s.ping = Math.max(0, Math.min(9999, Math.round(m.rtt)));
        return;
      case 'kick': return this.#kick(s, m.nick);
      case 'respawn': return this.#respawn(s, simNow, m);
      case 'attack': return this.#attack(s, m, simNow);
      case 'hitEnemy':return this.#hitEnemy(s,m,simNow);
      case 'enemyDebug':
        s.enemyDebug=m.open===true;
        if(s.host){
          if(typeof m.aggressive==='boolean')this.enemies.aggressive=m.aggressive;
          if(typeof m.spawn==='string'&&!this.enemies.summon(s,m.spawn))this.#send(s,{type:'chat',system:true,text:'Нет места, достигнут лимит или включена мирная сложность.'});
        }
        return;
      case 'hitSheep': return this.#hitSheep(s, m, simNow);
      case 'dig': return this.#dig(s, m, simNow);
      case 'inv': return this.#invAction(s, m);
      case 'useStart': return this.surv.useStart(s, m, simNow);
      case 'useStop': return this.surv.useStop(s);
      case 'use': return this.surv.use(s, m, simNow);
      case 'hp': {
        // Old client-side environmental updates must not undo a newer enemy hit.
        if ((m.rev ?? 0) !== (s.enemyRev ?? 0)) return;
        if (s.enemyRev && m.v > s.hp) {
          if (simNow < s.nextHeal || m.v > s.hp + 1) return;
          s.nextHeal = simNow + REGEN_EVERY * 1000;
        }
        return this.surv.hp(s, m);
      }
      default:
    }
  }

  #send(s, msg) {
    s.send?.(msg);
  }

  // Изменение в чанке — только тем, у кого этот чанк загружен (остальные получат его с запросом чанка)
  #broadcastAt(x, z, msg, exceptId = null) {
    const ck = chunkKey(Math.floor(x / CHUNK), Math.floor(z / CHUNK));
    for (const s of this.sessions.values()) {
      if (s.joined && s.id !== exceptId && s.loaded.has(ck) && s.open?.()) this.#send(s, msg);
    }
  }

  #broadcast(msg, exceptId = null) {
    for (const s of this.sessions.values()) {
      if (s.joined && s.id !== exceptId && s.open?.()) this.#send(s, msg);
    }
  }

  #broadcastWaterChanges(changes) {
    for (const s of this.sessions.values()) {
      if (!s.joined) continue;
      const list = [];
      for (const [x, y, z, id] of changes) {
        if (s.loaded.has(chunkKey(Math.floor(x / CHUNK), Math.floor(z / CHUNK)))) list.push(x, y, z, id);
      }
      for (let i = 0; i < list.length; i += 320) this.#send(s, { type: 'blocks', list: list.slice(i, i + 320) });
    }
  }

  #system(text) {
    this.#broadcast({ type: 'chat', system: true, text });
  }

  // Отказ с понятной причиной и закрытие
  #reject(s, code, message) {
    this.#send(s, { type: 'error', code, message });
    s.close?.(4000, code);
  }

  #hello(s, m) {
    if (this.localOnly && !s.local) return this.#reject(s, 'mode', 'Это локальный мир.');
    if (!this.localOnly && s.local) return this.#reject(s, 'mode', 'Локальное подключение недоступно.');
    if (m.v !== PROTOCOL) {
      return this.#reject(s, 'version', `Версия игры не совпадает: у сервера ${PROTOCOL}, у вас ${isInt(m.v) ? m.v : 'неизвестная'}. Скачайте одинаковую версию.`);
    }
    let nick = cleanNick(m.nick);
    if (!nick) return this.#reject(s, 'nick', 'Ник пустой или из недопустимых символов (можно буквы, цифры, пробел, _ - .).');
    const old = [...this.sessions.values()].find((o) => o.joined && o.nick.toLowerCase() === nick.toLowerCase());
    if (old) {
      // Тот же игрок вернулся (ключ совпал) или старое подключение — «призрак», который давно молчит
      if (old.local) return this.#reject(s, 'nick', 'Этот ник занят хозяином мира.');
      const takeover = this.#resumeOk(nick, m.resume) || Date.now() - old.lastSeen > this.timing.takeover;
      if (!takeover) return this.#reject(s, 'nick', `Ник «${nick}» уже занят на этом сервере.`);
    } else if (this.playerCount >= MAX_PLAYERS) {
      return this.#reject(s, 'full', `Сервер заполнен (${MAX_PLAYERS} игроков).`);
    }

    s.host = s.local || (typeof m.token === 'string' && m.token === this.hostToken);
    s.fly = this.flyAllowed.has(nick.toLowerCase());
    if (old) {
      // Новое подключение занимает место старого: тот же id и позиция — у остальных ничего не меняется
      nick = old.nick;
      this.#replace(old, s);
    } else {
      const saved = this.world.players.get(nick);
      const pos = saved ?? this.world.spawn; // вернулся — туда, где вышел
      Object.assign(s, { x: pos.x, y: pos.y, z: pos.z });
      s.inv = unpackInventory(saved?.inv);
      s.bed=saved?.bed;s.food=Array.isArray(saved?.food)&&saved.food.length===2&&saved.food.every(Number.isFinite)?[...saved.food]:[20,5];
      this.surv.join(s, saved); // жажда, отравление, здоровье — из сохранения
    }
    s.invAck = 0; // клиент нумерует действия заново с каждым входом
    if (!this.survival) fillCreativeBar(s.inv, DEFAULT_BAR.map((id) => BLOCKS[id].name)); // творчество: панель как раньше
    s.nick = nick;
    Object.assign(s, { lastMove: Date.now(), allowH: MOVE_SLACK, allowUp: MOVE_SLACK });
    s.joined = true;

    const others = [];
    for (const o of this.sessions.values()) {
      if (o.joined && o.id !== s.id) others.push({ id: o.id, nick: o.nick, item: o.inv.slots[o.held ?? 0]?.id ?? null, worn: wornItems(o.inv), x: o.x, y: o.y, z: o.z, yaw: o.yaw, pitch: o.pitch, crouch: o.crouch === true, poison: o.needs?.poison > 0 });
    }
    this.#send(s, {
      type: 'welcome', difficulty:this.world.difficulty, caves:this.world.caves, flora:this.world.flora, trees:this.world.trees, land:this.world.land, v: PROTOCOL, id: s.id, nick, host: s.host,
      seed: this.world.seed, time: this.world.time, day: this.world.day, dayLength: DAY_LENGTH, sky: this.world.sky,
      pos: { x: s.x, y: s.y, z: s.z }, players: others, resume: this.#resumeKey(nick), fly: s.fly,
      mode: this.world.mode, inv: packInventory(s.inv), pvp: this.world.pvp,
      ...this.surv.welcome(s), // needs: { th, ps }, thirst — действует ли жажда, hp — сохранённое здоровье
      local: s.local === true, skins: true, gestures: true,
    });
    for (const o of this.sessions.values()) if (o.joined && o.id !== s.id && o.skin) this.#send(s, { type: 'skin', id: o.id, data: o.skin });
    if (this.items.list.size) this.#send(s, { type: 'items', list: [...this.items.list.values()].map(ItemEntities.pack) });
    this.#sendGraves(nick);
    if (old) {
      this.log(`${nick} переподключился`);
    } else {
      this.#broadcast({ type: 'join', id: s.id, nick, x: s.x, y: s.y, z: s.z, yaw: 0, pitch: 0, poison: s.needs.poison > 0 }, s.id);
      this.#system(`${nick} зашёл`);
    }
    this.#scanAround(s);
    this.homes.sleepInfo();this.farm.sync(s,true);
  }

  // Запрос изменений чанков: [[cx, cz], …]. Неверное и далёкое молча пропускаем; ответы — в #tick, понемногу.
  #requestChunks(s, m) {
    if (!Array.isArray(m.list)) return;
    const pcx = Math.floor(s.x / CHUNK), pcz = Math.floor(s.z / CHUNK);
    for (const e of m.list.slice(0, CHUNK_REQUEST_MAX)) {
      if (!Array.isArray(e)) continue;
      const [cx, cz] = e;
      if (!isInt(cx) || !isInt(cz) || Math.abs(cx) > LIMIT_CHUNKS || Math.abs(cz) > LIMIT_CHUNKS) continue;
      if (Math.max(Math.abs(cx - pcx), Math.abs(cz - pcz)) > CHUNK_VIEW) continue;
      if (s.chunkQueue.size >= CHUNK_QUEUE_MAX) return;
      s.chunkQueue.add(chunkKey(cx, cz));
    }
  }

  // Ответы на запросы чанков: не больше CHUNKS_PER_TICK за тик на игрока.
  // Чанк попадает в loaded в момент отправки ответа — все изменения после него придут отдельными block/fall,
  // а WebSocket доставляет сообщения по порядку, поэтому клиент ничего не пропустит.
  #serveChunks(s) {
    let n = 0;
    for (const ck of s.chunkQueue) {
      if (n++ >= CHUNKS_PER_TICK) break;
      s.chunkQueue.delete(ck);
      const cx = (ck >> 12) - 2048, cz = (ck & 4095) - 2048;
      s.loaded.add(ck);
      this.water.onChunkLoaded(cx, cz, this.world.chunk(cx, cz));this.lava.load(cx,cz);
      // m — изменения блоков, o — постройки в полосе облаков (клетки чанка)
      this.#send(s, { type: 'chunk', cx, cz, m: this.world.chunkMods(cx, cz), o: this.obstacles.chunkCells(cx, cz) });
      for(const a of this.sessions.values())if(a.box&&a.box.p[0]>>4===cx&&a.box.p[2]>>4===cz)this.#send(s,{type:'homeFx',name:'open',p:a.box.p});
      for(const k of this.farm.campfires.keys()){const p=k.split(',').map(Number);if(p[0]>>4===cx&&p[2]>>4===cz)this.farm.fireMsg(p,s)}
      this.sheep.onChunk(cx, cz);
      const flock = this.sheep.inChunk(cx, cz);
      if (flock.length) this.#send(s, { type: 'sheep', list: flock });
    }
  }

  // Изменения карты построек — тем, у кого загружен чанк клетки: { type: 'obst', list: [ox, oz, число, …] }
  #flushObstacles() {
    const cells = this.obstacles.takeDirty();
    if (!cells.length) return;
    const per = CHUNK / 4;
    for (const s of this.sessions.values()) {
      if (!s.joined) continue;
      const list = [];
      for (const [ox, oz, n] of cells) {
        if (s.loaded.has(chunkKey(Math.floor(ox / per), Math.floor(oz / per)))) list.push(ox, oz, n);
      }
      if (list.length) this.#send(s, { type: 'obst', list });
    }
  }

  // Ключ возвращения для ника: один на всё время работы сервера, хранится только в памяти
  #resumeKey(nick) {
    const k = nick.toLowerCase();
    if (!this.resumeKeys.has(k)) this.resumeKeys.set(k, crypto.randomBytes(16));
    return this.resumeKeys.get(k).toString('hex');
  }

  #resumeOk(nick, given) {
    const key = this.resumeKeys.get(nick.toLowerCase());
    if (!key || typeof given !== 'string' || !/^[0-9a-f]{32}$/.test(given)) return false;
    return crypto.timingSafeEqual(key, Buffer.from(given, 'hex'));
  }

  // Старая сессия уступает место новой: id, позиция и взгляд переходят к новой, старая закрывается
  #replace(old, s) {
    this.sessions.delete(s.id);
    this.homes.leave(old);s.bed=old.bed;s.food=old.food;
    s.id = old.id;
    Object.assign(s, { x: old.x, y: old.y, z: old.z, yaw: old.yaw, pitch: old.pitch, ping: old.ping, inv: old.inv, skin: old.skin });
    this.surv.replace(old, s); // жажда, отравление и здоровье — те же
    this.sessions.set(s.id, s);
    old.joined = false; // её закрытие не будет «выходом» для остальных
    this.#reject(old, 'replaced', 'Вы зашли в игру с другого подключения.');
    setTimeout(() => old.terminate?.(), 1000); // мёртвое подключение на close не ответит
  }

  // Скин игрока: PNG 64×64 от него — всем остальным, не чаще раза в 2 с
  #skin(s, m, now) {
    const data = cleanSkin(m.data);
    if (!data || data === s.skin || now - (s.lastSkin ?? 0) < 2000) return;
    s.lastSkin = now;
    s.skin = data;
    this.#broadcast({ type: 'skin', id: s.id, data }, s.id);
  }

  // Протокольный ping всем: браузер отвечает на него сам, даже если страница в фоне
  #pingAll() {
    for (const s of this.sessions.values()) {
      try { s.sendPing?.(); } catch { /* сокет уже закрывается */ }
    }
  }

  // Движение: проверяем числа, скорость (с запасом) и что игрок не в стене
  #move(s, m, now) {
    const { x, y, z, yaw, pitch } = m;
    if (![x, y, z, yaw, pitch].every(isNum)) return;
    if (Math.abs(x) > WORLD_LIMIT || Math.abs(z) > WORLD_LIMIT || y < -32 || y > HEIGHT + 64) return this.#correct(s);
    const dt = Math.min(1, Math.max(0, (now - s.lastMove) / 1000));
    s.lastMove = now;
    const gear = gearOf(s.inv);
    const hSpeed = s.fly ? FLY_H_SPEED : MAX_H_SPEED * Math.max(1, gear.speed), upSpeed = s.fly ? FLY_UP_SPEED : MAX_UP_SPEED;
    s.allowH = Math.min(s.allowH + hSpeed * dt, hSpeed * 0.5 + MOVE_SLACK);
    s.allowUp = Math.min(s.allowUp + upSpeed * dt, upSpeed * 0.5 + MOVE_SLACK);
    const dh = Math.hypot(x - s.x, z - s.z);
    const dy = y - s.y;
    if (dh > s.allowH || dy > s.allowUp || -dy > MAX_FALL_SPEED * dt + MOVE_SLACK) return this.#correct(s);
    // Присед: так говорит клиент (не в полёте); и если встать негде (над головой меньше 1.8) — присел, что бы ни прислал
    const crouch = (m.sn === 1 && !s.fly) || !boxFree(this.#solidAt, x, y, z, PLAYER_HEIGHT);
    // Сквозь стены нельзя (но если уже застрял — выбраться можно); рост — по приседу
    if (this.#insideSolid(x, y, z, crouch) && !this.#insideSolid(s.x, s.y, s.z, s.crouch === true)) return this.#correct(s);
    s.allowH -= dh;
    s.allowUp -= Math.max(0, dy);
    if(Number.isInteger(m.slot)&&m.slot>=0&&m.slot<9){s.held=m.slot;if(s.meal?.slot!==m.slot)s.meal=null}
    if(!s.fly && now>=(s.nextNoise??0)&&(dy>.14||s.sprint&&dh>.01)){
      this.enemies.noise(s,(dy>.14?enemyRules.jumpSound:enemyRules.runSound)*gear.noise);
      s.nextNoise=now+enemyRules.noiseEvery;
    }
    this.farm.move(s,x,y,z,dh,dy);this.surv.onMove(s, dh); // бежит ли — по пройденному за окно (жажда при беге быстрее)
    s.crouch = crouch;
    s.climb = !crouch && !s.fly && isPose(m.sn) && m.sn >= 2 ? m.sn : 0; // лезет на уступ — поза у других
    // Крадётся (овцы не пугаются): присел, и скорость по горизонтали — не больше шага крадущегося (с запасом)
    s.sneak = crouch && !s.fly && (dh < 0.05 || dh / Math.max(dt, 0.05) <= SPEED.sneak * 1.6 + 0.3);
    Object.assign(s, { x, y, z, yaw: yaw % (Math.PI * 2), pitch: Math.max(-1.6, Math.min(1.6, pitch)), moved: true });
  }

  // Возрождение после смерти — только на точку появления и не чаще раза в RESPAWN_EVERY.
  // Слишком ранний запрос не теряется, а выполняется позже: клиент ждёт ответа respawned и до него стоит.
  // Удар по игроку (бои): сервер проверяет, что удар возможен, считает урон и отбрасывание.
  // Здоровье считает сам игрок (как от кактуса): ему уходит hurt, остальным — hit (вспышка на модели).
  #attack(s, m, now) {
    const t = isInt(m.id) ? this.sessions.get(m.id) : null;
    if (!t || !t.joined || t === s || s.respawnTimer) return;
    if (!this.world.pvp) {
      if (now - (s.pvpNotice ?? -Infinity) > 5000) {
        s.pvpNotice = now;
        this.#send(s, { type: 'chat', system: true, text: 'Бои между игроками на этом сервере выключены.' });
      }
      return;
    }
    if (now - (s.lastAttack ?? -Infinity) < ATTACK_EVERY) return;
    const ex = s.x, ey = s.y + eyeHeight(s.crouch), ez = s.z;
    const cx = clampN(ex, t.x - HALF_W, t.x + HALF_W), cy = clampN(ey, t.y, t.y + bodyHeight(t.crouch)), cz = clampN(ez, t.z - HALF_W, t.z + HALF_W);
    if (Math.hypot(ex - cx, ey - cy, ez - cz) > ATTACK_REACH) return;
    if (now - (t.lastHurt ?? -Infinity) < HURT_PAUSE || t.respawnTimer || now - (t.lastRespawn ?? -Infinity) < SPAWN_SAFE) return;
    s.lastAttack = now;
    Object.assign(t, { lastHurt: now, lastHitBy: s.id, lastHitAt: now });
    const slot = isInt(m.slot) && m.slot >= 0 && m.slot < HOTBAR ? m.slot : -1;
    const held = slot >= 0 ? s.inv.slots[slot]?.id ?? null : null;
    if (this.survival && slot >= 0 && ITEMS[held]?.tool) {
      wear(s.inv, slot);
      this.#sendInv(s);
    }
    const dx = t.x - s.x, dz = t.z - s.z, l = Math.hypot(dx, dz) || 1;
    t.allowH += KNOCKBACK; // отбрасывание — не «слишком быстро»
    const gear = gearOf(t.inv); // панцирь: удар слабее и отбрасывает меньше
    this.#send(t, { type: 'hurt', amount: softened(attackDamage(held), gear), by: s.id, nick: s.nick, kx: (dx / l) * gear.push, kz: (dz / l) * gear.push });
    this.#broadcast({ type: 'hit', id: t.id }, t.id);
  }

  #difficulty(s,key){
    if(!s.host||!this.enemies.setLevel(key))return this.#send(s,{type:'chat',system:true,text:'Только хост: /difficulty peaceful | easy | normal | hard'});
    this.#broadcast({type:'difficulty',value:key});
    this.#system('Сложность мира — '+difficulty[key].name);
  }

  #enemyHurt(m,p,amount,kx,kz,power){
    const now=this.simClock.now();
    if(!this.survival||p.respawnTimer||now-(p.lastHurt??-Infinity)<HURT_PAUSE||now-(p.lastRespawn??-Infinity)<SPAWN_SAFE)return;
    const gear=gearOf(p.inv);
    power*=gear.push;
    p.lastHurt=now;
    p.nextHeal=now+REGEN_AFTER*1000;
    p.hp=Math.max(0,p.hp-softened(amount,gear));
    p.enemyRev=(p.enemyRev??0)+1;
    p.allowH+=KNOCKBACK*power;
    this.#send(p,{type:'enemyHurt',kind:m.kind,hp:p.hp,rev:p.enemyRev,kx:kx*power,kz:kz*power});
    this.#broadcast({type:'hit',id:p.id},p.id);
    if(!p.hp)this.#respawn(p,now);
  }

  #hitEnemy(s,msg,now){
    const m=this.enemies.list.get(msg.id);
    if(!m||s.respawnTimer||now-(s.lastAttack??-Infinity)<ATTACK_EVERY)return;
    const {r,h}=bodyOf(m),eye=eyeHeight(s.crouch);
    const q={x:clampN(s.x,m.x-r,m.x+r),y:clampN(s.y+eye,m.y,m.y+h-.001),z:clampN(s.z,m.z-r,m.z+r)};
    if(Math.hypot(s.x-q.x,s.y+eye-q.y,s.z-q.z)>ATTACK_REACH||!visible(this.world,s,q,eye,0))return;
    const slot=isInt(msg.slot)&&msg.slot>=0&&msg.slot<HOTBAR?msg.slot:-1;
    const held=s.inv.slots[slot]?.id;
    if(!this.enemies.hit(m,attackDamage(held),s))return;
    s.lastAttack=now;
    if(this.survival&&ITEMS[held]?.tool){wear(s.inv,slot);this.#sendInv(s)}
  }

  #tickEnemies(dt){
    const all=[...this.sessions.values()].filter(p=>p.joined);
    const active=all.filter(p=>!p.respawnTimer);
    if(!all.some(p=>p.host))this.enemies.aggressive=true;
    this.enemies.step(Math.min(dt,.25),active,this.sheep.natural);
    for(const p of all){
      if(!this.enemies.list.size&&!p.hadEnemies&&!p.enemyDebug)continue;
      const packet=this.enemies.packet(p,p.enemyDebug);
      if(packet.list.length||p.hadEnemies||p.enemyDebug)this.#send(p,packet);
      p.hadEnemies=!!packet.list.length;
    }
  }

  // Овцы: шаг поведения, съеденная трава, рассылка изменившихся тем, у кого загружен их чанк
  #tickSheep(dt) {
    const players = [];
    for (const s of this.sessions.values()) if (s.joined && !s.respawnTimer) players.push({ id: s.id, x: s.x, y: s.y, z: s.z, yaw: s.yaw, pitch: s.pitch, sneak: s.sneak === true,feed:s.inv?.slots[s.held]?.id });
    this.stock.step(dt,players);
    const { eaten, grown, fallen } = this.sheep.step(dt, players, this.world.time / DAY_LENGTH, this.clock);
    for (const { id, n } of fallen) {
      const sh = this.sheep.list.get(id);
      // Удар «из-под ног» спереди: овца отскочит назад, а не вбок
      if (sh) this.#damageSheep(sh, n, { x: sh.x - Math.sin(sh.yaw) * 0.1, z: sh.z - Math.cos(sh.yaw) * 0.1 });
    }
    for (const [list, b, name] of [[eaten, DIRT, 'dirt'], [grown, GRASS, 'grass']]) {
      for (const [x, y, z] of list) {
        if (!this.world.set(x, y, z, b)) continue;
        this.#broadcastAt(x, z, { type: 'block', x, y, z, b: name });
        this.physics.notify(x, y, z);
      }
    }
    const list = this.sheep.changed();
    if (!list.length) return;
    for (const s of this.sessions.values()) {
      if (!s.joined) continue;
      const mine = list.filter((e) => s.loaded.has(chunkKey(Math.floor(e[4] / CHUNK), Math.floor(e[6] / CHUNK))));
      if (mine.length) this.#send(s, { type: 'sheep', list: mine });
    }
  }

  // Удар по овце: те же проверки, что у удара по игроку (дальность, частота); погибла — шерсть
  #hitSheep(s, m, now, shear=false) {
    const sh = isInt(m.id) ? this.sheep.list.get(m.id) : null;
    if (!sh || s.respawnTimer || now - (s.lastAttack ?? -Infinity) < ATTACK_EVERY) return;
    // Хитбокс из модели овцы, повёрнут вместе с ней; запас — на задержку сети (у клиента овца чуть отстаёт)
    const B = SHEEP_BOX, SL = 0.15;
    const [lx, ly, lz] = toSheepLocal(s.x, s.y + eyeHeight(s.crouch), s.z, sh.x, sh.y, sh.z, sh.yaw);
    const cx = clampN(lx, B.x0 - SL, B.x1 + SL), cy = clampN(ly, B.y0, B.y1 + SL), cz = clampN(lz, B.z0 - SL, B.z1 + SL);
    if (Math.hypot(lx - cx, ly - cy, lz - cz) > ATTACK_REACH) return;
    s.lastAttack = now;
    const slot = isInt(m.slot) && m.slot >= 0 && m.slot < HOTBAR ? m.slot : -1;
    const held = slot >= 0 ? s.inv.slots[slot]?.id ?? null : null;
    if(shear){
      if(held!=='shears'||sh.kind||sh.young||sh.sheared||sh.hp<=0)return;
      if(this.survival){wear(s.inv,slot);this.#sendInv(s)}
      sh.sheared=true;sh.growth=0;this.sheep.setState(sh.id,'stretch');this.sheep.setFace(sh.id,'surprised',1.5);
      const p=[Math.floor(sh.x),Math.floor(sh.y),Math.floor(sh.z)];
      this.#dropAt(...p,[{id:'wool',n:1+Math.floor(this.random()*3)}]);this.homes.effect(p,'shear');
      this.world.levelDirty=true;return;
    }
    if (this.survival && slot >= 0 && ITEMS[held]?.tool) {
      wear(s.inv, slot);
      this.#sendInv(s);
    }
    this.#damageSheep(sh,attackDamage(held),s);
  }

  #damageSheep(sh,damage,s){
    const now2 = this.clock; // общее время: начало клипа удара и момент смерти — одинаковые у всех
    const res = this.sheep.hit(sh.id, damage, s.x, s.z, now2);
    this.#broadcastAt(sh.x, sh.z, { type: 'sheepHit', id: sh.id });
    if (res.dead) {
      this.sheep.sent.delete(sh.id);
      this.#broadcast({ type: 'sheepGone', id: sh.id, dead: true, t: Math.round(now2 * 100) / 100 }); // клиенты играют смерть с этого момента
      if(sh.young)return;
      const meat=['mutton','beef','chicken'][sh.kind||0],by=[null,'leather','feather'][sh.kind||0];
      this.#dropAt(Math.floor(sh.x),Math.floor(sh.y),Math.floor(sh.z),[{id:meat,n:1},...(by?[{id:by,n:1}]:[])]);
      if(sh.sheared||sh.kind)return;
      const n = 1 + (Math.random() < 0.5 ? 1 : 0);
      this.#dropAt(Math.floor(sh.x), Math.floor(sh.y), Math.floor(sh.z), [{ id: 'wool', n }]);
    }
  }

  // /sheep [1–8] — стадо овец рядом с хостом (творческий способ поставить овцу)
  #spawnSheep(s, arg) {
    const reply = (text) => this.#send(s, { type: 'chat', system: true, text });
    if (!s.host) return reply('Ставить овец может только хост.');
    const n = arg ? Number(arg) : 3;
    if (!Number.isInteger(n) || n < 1 || n > 8) return reply('Овцы: /sheep [сколько, 1–8] — стадо рядом с вами.');
    const x = s.x - Math.sin(s.yaw) * 4, z = s.z - Math.cos(s.yaw) * 4;
    const made = this.sheep.spawnHerd(x, z, n);
    reply(made.length ? `Появилось овец: ${made.length}.` : 'Здесь овцам негде встать (нужна ровная земля) или в мире уже слишком много овец.');
  }

  // /face имя [секунды] — лицо ближайшей к хосту овцы (видят все игроки); /face авто — снова по состоянию
  #sheepFace(s, name, secsText) {
    const reply = (text) => this.#send(s, { type: 'chat', system: true, text });
    const names = EXPRESSIONS.join(', ');
    if (!s.host) return reply('Менять лицо овцы может только хост.');
    if (!name) return reply(`Лицо овцы: /face имя [секунды] — ближайшей овце. Имена: ${names}; /face авто — как обычно.`);
    const sh = this.sheep.nearest(s.x, s.y, s.z, 16);
    if (!sh) return reply('Рядом нет овец (ближе 16 блоков).');
    const key = name.toLowerCase();
    if (['авто', 'auto'].includes(key)) {
      this.sheep.setFace(sh.id, null);
      return reply(`Овца ${sh.id}: лицо снова по настроению.`);
    }
    const secs = secsText === undefined ? 15 : Number(secsText);
    if (!Number.isFinite(secs) || secs < 1 || secs > 600) return reply('Секунды — от 1 до 600.');
    if (!this.sheep.setFace(sh.id, key, secs)) return reply(`Нет лица «${name}». Имена: ${names}.`);
    reply(`Овца ${sh.id}: лицо «${key}» на ${secs} с.`);
  }

  // /sheepstate [id] состояние — включить овце состояние (отладка, только хост); без id — ближайшей
  #sheepState(s, a, b) {
    const reply = (text) => this.#send(s, { type: 'chat', system: true, text });
    const names = STATE_NAMES.join(', ');
    if (!s.host) return reply('Менять состояние овцы может только хост.');
    const name = (b ?? a ?? '').toLowerCase();
    if (!name) return reply(`Состояние овцы: /sheepstate [id] имя. Имена: ${names}.`);
    const sh = b !== undefined ? this.sheep.list.get(Number(a)) : this.sheep.nearest(s.x, s.y, s.z, 16);
    if (!sh) return reply(b !== undefined ? `Нет овцы ${a}.` : 'Рядом нет овец (ближе 16 блоков).');
    if (!this.sheep.setState(sh.id, name, { x: s.x, y: s.y, z: s.z, id: s.id })) return reply(`Нет состояния «${name}». Имена: ${names}.`);
    reply(`Овца ${sh.id}: состояние «${name}».`);
  }

  // /pvp вкл | выкл — бои между игроками (только хост)
  #setPvp(s, arg) {
    const reply = (text) => this.#send(s, { type: 'chat', system: true, text });
    if (!s.host) return reply('Менять это может только хост.');
    const word = (arg ?? '').trim().toLowerCase();
    const on = ['вкл', 'включить', 'on', 'да'].includes(word), off = ['выкл', 'выключить', 'off', 'нет'].includes(word);
    if (!on && !off) return reply(`Бои: /pvp вкл | выкл. Сейчас: ${this.world.pvp ? 'включены' : 'выключены'}.`);
    this.world.pvp = on;
    this.world.levelDirty = true;
    this.#system(`${s.nick}: бои между игроками ${on ? 'включены' : 'выключены'}`);
  }

  // Возрождение. m.by — кто нанёс последний удар (игрок умер в бою): если это правда так — объявить
  #respawn(s, now, m = {}) {
    if (s.respawnTimer) return;
    if (isInt(m.by) && s.lastHitBy === m.by && now - (s.lastHitAt ?? 0) < 10_000) {
      const killer = this.sessions.get(m.by);
      if (killer?.joined) this.#system(`Победа в бою: ${killer.nick} (против ${s.nick})`);
    }
    s.lastHitBy = null;
    this.homes.wake(s);this.homes.close(s);
    this.#dropDeath(s);
    const run = () => {
      s.respawnTimer = null;
      if (!s.joined) return;
      s.lastRespawn = this.simClock.now();
      Object.assign(s, { ...this.homes.respawn(s), moved: true, lastMove: Date.now() });
      s.allowH = s.allowUp = MOVE_SLACK;
      this.#send(s, { type: 'respawned', x: s.x, y: s.y, z: s.z });
      s.food=[20,5];s.meal=null;this.farm.sync(s,true);this.surv.respawned(s); // полная шкала жажды, без отравления, 20 здоровья; кипячение и питьё — отменены
    };
    const wait = (s.lastRespawn ?? -Infinity) + RESPAWN_EVERY - now;
    if (wait <= 0) run();
    else s.respawnTimer = { at: now + wait, run };
  }

  #pause(s, on) {
    if (!s.local || !this.localOnly || !this.sessions.has(s.id)) {
      this.log('Отклонена команда паузы от нелокального подключения.');
      return;
    }
    if (on === true && this.playerCount !== 1) {
      this.log('Пауза отклонена: в мире есть другие игроки.');
      return;
    }
    this.paused = on === true;
    this.simClock.pause(this.paused, Date.now());
    if (this.paused) {
      this.world.levelDirty = true;
      this.world.save();
    }
    this.#send(s, { type: 'paused', on: this.paused, time: this.world.time, day: this.world.day });
  }

  // Ноги или голова (рост по приседу) в твёрдом блоке — по центру хитбокса, с запасом 0.1
  #insideSolid(x, y, z, crouch = false) {
    return !boxFree(this.#solidAt, x, y, z, bodyHeight(crouch));
  }

  #correct(s) {
    s.allowH = s.allowUp = MOVE_SLACK;
    this.#send(s, { type: 'correct', x: s.x, y: s.y, z: s.z });
  }

  get survival() {
    return this.world.mode === 'survival';
  }

  // Изменение блока: координаты, тип, дальность, частота, правила постановки.
  // Выживание: ставить можно только блок из своей ячейки (slot), ломать — не быстрее, чем позволяет
  // предмет в руке (по началу добычи — сообщение dig); сломанное выпадает предметами.
  // seq — номер действия клиента: после него клиент получает инвентарь (подтверждение или откат).
  #setBlock(s, m, now) {
    const { x, y, z, b } = m;
    if (isInt(m.seq) && m.seq > s.invAck) s.invAck = m.seq;
    const reply = () => { if (this.survival && isInt(m.seq)) this.#sendInv(s); };
    if (![x, y, z].every(isInt) || Math.abs(x) > WORLD_LIMIT || Math.abs(z) > WORLD_LIMIT || y < 1 || y >= HEIGHT) return reply();
    const id = typeof b === 'string' ? BLOCK_BY_NAME.get(b) : undefined;
    const cur = this.world.get(x, y, z);
    const deny = () => { this.#send(s, { type: 'block', x, y, z, b: BLOCKS[cur].name }); reply(); }; // вернуть как было
    const slot = isInt(m.slot) && m.slot >= 0 && m.slot < HOTBAR ? m.slot : -1;
    const held = slot >= 0 ? s.inv.slots[slot]?.id ?? null : null;
    if (id === undefined || (id !== AIR && !PLACEABLE.has(id) && !ROOTS.includes(id))) return deny();

    s.blockTokens = Math.min(BLOCK_RATE, s.blockTokens + ((now - (s.lastBlock ?? now)) / 1000) * BLOCK_RATE);
    s.lastBlock = now;
    if (s.blockTokens < 1) return deny();
    s.blockTokens--;

    const dist = Math.hypot(x + 0.5 - s.x, y + 0.5 - (s.y + eyeHeight(s.crouch)), z + 0.5 - s.z);
    if (dist > REACH + 1.5) return deny();

    let result = id;
    if (id === AIR) {
      if (cur === AIR || isLiquid(cur) || isLava(cur) || cur === BEDROCK) return deny();
      if (this.survival) {
        const need = breakTime(cur, held) * 1000;
        const d = s.dig;
        if (!Number.isFinite(need) || !d || d.x !== x || d.y !== y || d.z !== z || now - d.t < need * DIG_SLACK - DIG_LAG) return deny();
      }
      result = leftAfter(cur, this.world.get(x, y + 1, z), this.world.get(x, y - 1, z)); // вода сверху затечёт, лёд растает
    } else {
      if(SOLID[id])for(const m of this.enemies.list.values()){
        if(m.hp&&x+1>m.x-m.c.r&&x<m.x+m.c.r&&y+1>m.y&&y<m.y+m.c.h&&z+1>m.z-m.c.r&&z<m.z+m.c.r)return deny();
      }
      if (HOME[id]||F[id]) {
        if(this.survival&&held!==BLOCKS[id].name)return deny();
        if(!(F[id]?this.farm.place([x,y,z],id):this.homes.place(s,[x,y,z],id,m)))return deny();
        this.#broadcast({ type: 'gesture', id: s.id, place: true, item: held }, s.id);
        if(this.survival)take(s.inv,slot,1);
        return reply();
      }
      if (cur !== AIR && !isLiquid(cur)) return deny();
      if (id === CAMPFIRE && isLiquid(cur)) result = CAMPFIRE_WET;
      for (const o of this.sessions.values()) {
        if (o.joined && x + 1 > o.x - HALF_W && x < o.x + HALF_W && y + 1 > o.y && y < o.y + bodyHeight(o.crouch) && z + 1 > o.z - HALF_W && z < o.z + HALF_W) return deny();
      }
      const below = this.world.get(x, y - 1, z);
      if (id === CACTUS && !SAND_KIND[below] && below !== CACTUS) return deny(); // кактус — только на песок
      if (ROOTS.includes(id) && !rootsHeld(id, (...p) => this.world.get(...p), x, y, z)) return deny();
      if (this.survival && held !== itemOfBlock(id)) return deny(); // в руке нет такого блока
    }
    if (!(HOME[cur]?this.homes.break([x,y,z],cur,result):this.world.set(x, y, z, result))) {
      // Достигнут предел изменений мира: блок не сохранится — никому его не показываем
      this.#limitNotice(s, now);
      return deny();
    }
    if (id !== AIR) this.#broadcast({ type: 'gesture', id: s.id, place: true, item: held }, s.id);
    if(id===AIR)this.enemies.noise({x,y,z},enemyRules.breakSound);
    if (result === CAMPFIRE_WET) this.surv.markWetPlacement(x, y, z, this.simClock.now());
    if(!HOME[cur])this.#broadcastAt(x, z, { type: 'block', x, y, z, b: BLOCKS[result].name });
    this.homes.flush(); // всем, у кого чанк загружен, включая автора
    this.physics.notify(x, y, z);
    if (LOG_KIND[cur]) this.leafFall.logGone(x, y, z);
    // Первое срубленное дерево в мире — музыка начала игры (тому, кто срубил; в каждом мире — один раз)
    if (id === AIR && LOG_KIND[cur] && !this.world.firstWood) {
      this.world.firstWood = true;
      this.world.levelDirty = true;
      this.#send(s, { type: 'music', name: 'start' });
    }
    if (this.survival) {
      if (id === AIR) {
        s.cost=(s.cost||0)+.042;s.dig = null;
        this.#dropAt(x, y, z, dropsFor(cur, held));
        if (slot >= 0) wear(s.inv, slot); // инструмент изнашивается (сломался — ячейка пустеет)
      } else take(s.inv, slot, 1);
      reply();
    }
  }

  // Предел изменений мира достигнут — напомнить игроку (не чаще раза в LIMIT_NOTICE_EVERY)
  #limitNotice(s, now) {
    if (now - (s.limitNotice ?? -Infinity) <= LIMIT_NOTICE_EVERY) return;
    s.limitNotice = now;
    this.#send(s, { type: 'chat', system: true, text: 'В мире слишком много изменений — новые блоки не сохраняются. Сломайте ненужные постройки.' });
  }

  // Начало добычи блока (выживание): время считается от этого сообщения
  #dig(s, m, now) {
    if (![m.x, m.y, m.z].every(isInt)) return;
    s.dig = { x: m.x, y: m.y, z: m.z, t: now };
  }

  // Действие в окне инвентаря (щелчок, Shift, закрыть, каталог творческого режима, выбросить)
  #invAction(s, m) {
    if (isInt(m.seq) && m.seq > s.invAck) s.invAck = m.seq;
    if (!INV_OPS.has(m.op)) return this.#sendInv(s);
    if (m.op === 'stationCraft') {
      const { x, y, z } = m;
      const valid = [x, y, z].every(isInt) && Math.abs(x) <= WORLD_LIMIT && Math.abs(z) <= WORLD_LIMIT && y >= 0 && y < HEIGHT;
      const station = valid ? stationForBlock(this.world.get(x, y, z)) : null;
      const distance = valid ? Math.hypot(x + 0.5 - s.x, y + 0.5 - (s.y + eyeHeight(s.crouch)), z + 0.5 - s.z) : Infinity;
      const crafted = station && distance <= REACH + 1.5 && craftAtStation(s.inv, station, m.recipe, !this.survival);
      if (!crafted) this.#send(s, { type: 'chat', system: true, text: 'Не хватает материалов, места или рядом нет нужной станции.' });
      return this.#sendInv(s);
    }
    const slot = m.slot === 'cursor' ? 'cursor' : isInt(m.slot) && m.slot >= 0 && m.slot < SLOTS ? m.slot : null;
    if ((m.op === 'click' || m.op === 'shift' || m.op === 'drop' || m.op === 'equip' || m.op === 'creativeSet') && slot === null) return this.#sendInv(s);
    if ((m.op === 'creative' || m.op === 'creativeSet') && !isItem(m.id)) return this.#sendInv(s);
    const a = { op: m.op, slot, button: m.button === 'right' ? 'right' : 'left', id: m.id, all: m.all === true };
    applyInv(s.inv, a, !this.survival);
    if (a.out?.length) this.#throw(s, a.out);
    this.#sendInv(s);
  }

  #sendInv(s) {
    this.#send(s, { type: 'inv', ack: s.invAck, ...packInventory(s.inv) });
  }

  // В сохранение: позиция, инвентарь, жажда с отравлением и последнее здоровье от клиента
  #remember(s) {
    this.world.rememberPlayer(s.nick, s, packInventory(s.inv), s.needs ? { needs: packNeeds(s.needs), hp: s.hp } : null);
  }

  // Выпавшее из блока — в его середине, с небольшим разлётом
  #dropAt(x, y, z, stacks) {
    for (const st of stacks) {
      const e = this.items.spawn(st, x + 0.5, y + 0.4, z + 0.5, (Math.random() - 0.5) * 2, 3, (Math.random() - 0.5) * 2);
      this.#broadcastAt(x, z, { type: 'items', list: [ItemEntities.pack(e)] });
    }
  }

  // Выброшенное игроком — из глаз вперёд; подобрать можно не сразу (не вернётся тут же в руки)
  #throw(s, stacks) {
    const cp = Math.cos(s.pitch);
    const dx = -Math.sin(s.yaw) * cp, dy = Math.sin(s.pitch), dz = -Math.cos(s.yaw) * cp;
    for (const st of stacks) {
      const e = this.items.spawn(st, s.x + dx * 0.4, s.y + eyeHeight(s.crouch) - 0.3, s.z + dz * 0.4, dx * 4.5, dy * 4.5 + 1.5, dz * 4.5, { delay: 1.5 });
      this.#broadcastAt(e.x, e.z, { type: 'items', list: [ItemEntities.pack(e)] });
    }
  }

  // Смерть в выживании: всё, что было, остаётся на месте гибели (graves.mjs), в творчестве — при себе
  #dropDeath(s) {
    if (!this.survival) return;
    const stacks = takeAll(s.inv);
    if (!stacks.length) return;
    const made = this.graves.add(s.nick, s, stacks);
    this.#broadcast({ type: 'items', list: made.map(ItemEntities.pack) });
    this.#sendInv(s);
    this.#remember(s); // в сохранении вещи не должны оказаться и у игрока, и на земле
  }

  // Где лежат вещи игрока — ему самому; fresh — только что появившееся место
  #sendGraves(nick, fresh) {
    this.world.levelDirty = true;
    for (const s of this.sessions.values()) if (s.joined && s.nick === nick) this.#send(s, { type: 'graves', list: this.graves.pack(nick), ...(fresh ? { fresh } : {}) });
  }

  // Каждый тик: физика предметов, подбор, рассылка
  #tickItems(dt) {
    if (!this.items.list.size) return;
    const { moved, gone } = this.items.step(dt, (e) => {
      for (const s of this.sessions.values()) if (s.joined && Math.hypot(e.x - s.x, e.z - s.z) < 64) return true;
      return false;
    });
    const touched = new Set(); // места смерти, где вещей стало меньше
    this.graveTick = ((this.graveTick ?? 0) + 1) % TICK_RATE;
    for (const e of moved) if (e.grave && (e.rest || !this.graveTick)) touched.add(e.grave);
    if (gone.length) for (const id of this.graves.list.keys()) touched.add(id);
    const now = this.items.clock();
    const changed = new Set();
    for (const e of this.items.list.values()) {
      if (now < e.pickAt) continue;
      for (const s of this.sessions.values()) {
        if (!s.joined || s.respawnTimer || Math.hypot(e.x - s.x, e.y - (s.y + 0.9), e.z - s.z) > PICKUP) continue;
        if (roomFor(s.inv, e.st.id) <= 0) continue;
        const left = addItem(s.inv, e.st);
        this.#sendInv(s);
        if (e.grave) { touched.add(e.grave); this.#remember(s); }
        if (left) {
          e.st.n = left;
          changed.add(e);
        } else {
          this.items.remove(e.eid);
          this.#broadcast({ type: 'itemGone', eid: e.eid, to: s.id });
          changed.delete(e);
        }
        break;
      }
    }
    const list = [];
    for (const e of [...moved, ...changed]) if (this.items.list.has(e.eid)) list.push(ItemEntities.pack(e));
    if (list.length) this.#broadcast({ type: 'items', list });
    for (const eid of gone) this.#broadcast({ type: 'itemGone', eid });
    if (touched.size) this.graves.refresh(touched);
  }

  // /mode выживание | творчество — режим мира (только хост)
  #setMode(s, arg) {
    const reply = (text) => this.#send(s, { type: 'chat', system: true, text });
    const HELP = 'Режим: /mode выживание | творчество';
    if (!s.host) return reply('Менять режим может только хост.');
    const word = (arg ?? '').trim().toLowerCase();
    if (!word) return reply(`${HELP}. Сейчас: ${this.survival ? 'выживание' : 'творчество'}.`);
    const mode = MODES[word];
    if (!mode) return reply(`Не понял «${cleanText(arg, 20)}». ${HELP}`);
    this.world.mode = mode;
    this.world.levelDirty = true;
    this.#broadcast({ type: 'mode', mode });
    this.surv.refreshAll(); // жажда действует только в выживании
    if (mode === 'creative') {
      for (const o of this.sessions.values()) if (o.joined && fillCreativeBar(o.inv, DEFAULT_BAR.map((id) => BLOCKS[id].name))) this.#sendInv(o);
    }
    this.#system(`${s.nick}: режим — ${mode === 'survival' ? 'выживание (блоки добываются и тратятся)' : 'творчество (все блоки без счёта)'}`);
  }

  #chat(s, m, now) {
    const text = cleanText(m.text, CHAT_MAX);
    if (!text) return;
    if (now - s.lastChat < 1000) {
      return this.#send(s, { type: 'chat', system: true, text: 'Не чаще одного сообщения в секунду.' });
    }
    s.lastChat = now;
    const diff=/^\/difficulty(?:\s+(\S+))?$/i.exec(text);
    if(diff)return this.#difficulty(s,diff[1]?.toLowerCase());
    if(this.farm.command(s,text))return;
    const kick = /^\/kick\s+(.+)$/i.exec(text);
    if (kick) return this.#kick(s, kick[1]);
    const time = /^\/time(?:\s+(\S+))?$/i.exec(text);
    if (time) return this.#setTime(s, time[1]);
    const fly = /^\/fly(?:\s+(.+))?$/i.exec(text);
    if (fly) return this.#setFly(s, fly[1]);
    const clouds = /^\/clouds(?:\s+(.*))?$/i.exec(text);
    if (clouds) return this.#setClouds(s, clouds[1]);
    const wind = /^\/wind(?:\s+(.*))?$/i.exec(text);
    if (wind) return this.#setWind(s, wind[1]);
    const mode = /^\/mode(?:\s+(.*))?$/i.exec(text);
    if (mode) return this.#setMode(s, mode[1]);
    const pvp = /^\/pvp(?:\s+(.*))?$/i.exec(text);
    if (pvp) return this.#setPvp(s, pvp[1]);
    const thirst = /^\/thirst(?:\s+(.*))?$/i.exec(text);
    if (thirst) return this.surv.setThirst(s, thirst[1]);
    const locate = /^\/locate(?:\s+(.*))?$/i.exec(text);
    if (locate) return this.surv.locate(s, locate[1]);
    const sheepCmd = /^\/sheep(?:\s+(\S+))?$/i.exec(text);
    const faceCmd = /^\/face(?:\s+(\S+))?(?:\s+(\S+))?$/i.exec(text);
    const stateCmd = /^\/sheepstate(?:\s+(\S+))?(?:\s+(\S+))?$/i.exec(text);
    if (sheepCmd) return this.#spawnSheep(s, sheepCmd[1]);
    if (faceCmd) return this.#sheepFace(s, faceCmd[1], faceCmd[2]);
    if (stateCmd) return this.#sheepState(s, stateCmd[1], stateCmd[2]);
    this.#broadcast({ type: 'chat', id: s.id, nick: s.nick, text });
  }

  // /time день|ночь|полдень|полночь|ЧЧ — сменить время суток (только хост)
  #setTime(s, arg) {
    const HELP = 'Время: /time день | ночь | полдень | полночь | 0–23';
    if (!arg) return this.#send(s, { type: 'chat', system: true, text: HELP });
    if (!s.host) return this.#send(s, { type: 'chat', system: true, text: 'Менять время может только хост.' });
    const NAMES = { day: 7, 'день': 7, 'утро': 7, noon: 12, 'полдень': 12, night: 20, 'ночь': 21, 'вечер': 19, midnight: 0, 'полночь': 0 };
    let hour = NAMES[arg.toLowerCase()];
    if (hour === undefined && /^\d{1,2}$/.test(arg) && Number(arg) <= 23) hour = Number(arg);
    if (hour === undefined) return this.#send(s, { type: 'chat', system: true, text: HELP });
    // фаза 0 — 06:00, 0.25 — 12:00
    const time = ((((hour - 6) / 24) % 1 + 1) % 1) * DAY_LENGTH;
    if (time < this.world.time) this.world.day++; // время идёт только вперёд — до этого часа следующих суток
    this.world.time = time;
    this.world.levelDirty = true;
    this.#broadcast({ type: 'time', t: this.world.time, day: this.world.day });
    this.#system(`${s.nick} установил время ${String(hour).padStart(2, '0')}:00`);
  }

  // /fly [Ник] — разрешить или запретить полёт (только хост; без ника — себе)
  #setFly(s, nickText) {
    const reply = (text) => this.#send(s, { type: 'chat', system: true, text });
    if (!s.host) return reply('Разрешать полёт может только хост.');
    const nick = nickText === undefined ? s.nick : cleanNick(nickText);
    if (!nick) return reply('Полёт: /fly — себе, /fly Ник — другому игроку (ещё раз — запретить).');
    const key = nick.toLowerCase();
    const allowed = !this.flyAllowed.has(key);
    if (allowed) this.flyAllowed.add(key);
    else this.flyAllowed.delete(key);
    const target = [...this.sessions.values()].find((o) => o.joined && o.nick.toLowerCase() === key);
    if (target) {
      target.fly = allowed;
      target.allowH = target.allowUp = MOVE_SLACK;
      this.#send(target, { type: 'fly', allowed });
    }
    const who = target ? target.nick : nick;
    reply(`Полёт для ${who}: ${allowed ? 'разрешён' : 'запрещён'}${target ? '' : ' (игрок не в сети — подействует, когда зайдёт)'}.`);
  }

  // Время мира без скачка через полночь — по нему считаются облака
  get clock() {
    return worldClock(this.world.day, this.world.time);
  }

  // Небо изменилось (команда хоста) — сохранить и разослать
  #skyChanged(sky) {
    this.world.sky = sky;
    this.world.levelDirty = true;
    this.#broadcast({ type: 'sky', sky });
  }

  // /clouds ясно | мало | много | пасмурно | авто — облачность (только хост)
  #setClouds(s, arg) {
    const reply = (text) => this.#send(s, { type: 'chat', system: true, text });
    const HELP = 'Облака: /clouds ясно | мало | много | пасмурно | авто';
    if (!s.host) return reply('Менять облака может только хост.');
    const word = (arg ?? '').trim().toLowerCase();
    if (!word) return reply(`${HELP}. Сейчас: ${this.world.sky.cover.mode === 'auto' ? 'авто' : 'задано хостом'}, облачность ${Math.round(this.skyModel.cover(this.world.sky, this.clock) * 100)}%.`);
    const auto = word === 'авто' || word === 'auto';
    if (!auto && !(word in COVER_PRESETS)) return reply(`Не понял «${cleanText(arg, 20)}». ${HELP}`);
    this.#skyChanged(this.skyModel.setCover(this.world.sky, this.clock, auto ? 'auto' : COVER_PRESETS[word]));
    this.#system(`${s.nick}: облака — ${auto ? 'как пойдёт (авто)' : word}`);
  }

  // /wind N | E | S | W | авто [скорость] — ветер (только хост). N — северный: дует с севера, облака плывут на юг.
  #setWind(s, arg) {
    const reply = (text) => this.#send(s, { type: 'chat', system: true, text });
    const HELP = `Ветер: /wind N | E | S | W | авто [скорость 0–${WIND_MAX}] (N — северный, дует с севера)`;
    if (!s.host) return reply('Менять ветер может только хост.');
    const parts = (arg ?? '').trim().split(/\s+/).filter(Boolean);
    if (!parts.length) {
      const [vx, vz] = this.skyModel.wind(this.world.sky, this.clock);
      return reply(`${HELP}. Сейчас: ${windName(vx, vz)}, ${Math.hypot(vx, vz).toFixed(1)} блока/с${this.world.sky.wind.mode === 'auto' ? ' (авто)' : ''}.`);
    }
    const dir = parts[0].toUpperCase();
    const RU = { 'С': 'N', 'В': 'E', 'Ю': 'S', 'З': 'W' };
    if ((dir === 'АВТО' || dir === 'AUTO') && parts.length === 1) {
      this.#skyChanged(this.skyModel.setWind(this.world.sky, this.clock, 'auto'));
      return this.#system(`${s.nick}: ветер — как пойдёт (авто)`);
    }
    const vec = WIND_DIRS[RU[dir] ?? dir];
    const speed = parts.length > 1 ? Number(parts[1].replace(',', '.')) : 5;
    if (!vec || parts.length > 2 || !Number.isFinite(speed) || speed < 0 || speed > WIND_MAX) return reply(`Не понял «${cleanText(arg, 30)}». ${HELP}`);
    this.#skyChanged(this.skyModel.setWind(this.world.sky, this.clock, [vec[0] * speed, vec[1] * speed]));
    this.#system(`${s.nick}: ветер ${speed === 0 ? 'стих' : `${windName(vec[0], vec[1])}, ${speed} блока/с`}`);
  }

  // Кик по нику — только хост
  #kick(s, nickText) {
    if (!s.host) return this.#send(s, { type: 'chat', system: true, text: 'Выгонять игроков может только хост.' });
    const nick = cleanNick(nickText).toLowerCase();
    const target = [...this.sessions.values()].find((o) => o.joined && o.nick.toLowerCase() === nick);
    if (!target) return this.#send(s, { type: 'chat', system: true, text: 'Нет игрока с таким ником.' });
    if (target === s) return this.#send(s, { type: 'chat', system: true, text: 'Себя выгнать нельзя.' });
    this.#system(`${target.nick} выгнан хостом`);
    this.#reject(target, 'kicked', 'Хост выгнал вас с сервера.');
  }

  // --- Тик ---

  #tick(now, dt) {
    if (this.paused) return;
    const realNow = Date.now();
    const before=this.world.day*DAY_LENGTH+this.world.time;this.world.advanceTime(dt);
    this.homes.tick(dt);this.farm.tick(dt,Math.max(dt,this.world.day*DAY_LENGTH+this.world.time-before));
    // Молчит дольше timing.idle — связь потеряна: отключаем, остальные увидят «вышел (нет связи)»
    for (const s of this.sessions.values()) {
      if (!s.local && s.joined && !s.leaveReason && realNow - s.lastSeen > this.timing.idle) {
        s.leaveReason = 'нет связи';
        s.terminate?.();
      }
    }
    for (const s of this.sessions.values()) {
      if (s.joined && s.respawnTimer?.at <= now) s.respawnTimer.run();
    }
    this.physics.tick(now);
    this.leafFall.tick(dt);
    this.water.tick(dt);this.lava.tick(dt);
    this.#tickItems(dt);
    this.surv.tick(now, dt); // жажда, отравление, костры, кипячение
    this.sheepAccum += dt;
    if (this.sheepAccum >= 0.1) {
      const sheepDt = this.sheepAccum;
      this.sheepAccum = 0;
      this.#tickSheep(sheepDt);
    }
    this.#tickEnemies(dt); // каждый тик: при 100 мс и таймере Windows враги двигались рывками, 7 раз в секунду
    for (const s of this.sessions.values()) if (s.joined && s.chunkQueue.size) this.#serveChunks(s);
    const list = [];
    for (const s of this.sessions.values()) {
      if (!s.joined) continue;
      const item = s.inv?.slots[s.held ?? 0]?.id ?? null;
      if (s.shownItem !== item) {
        s.shownItem = item;
        this.#broadcast({ type: 'equip', id: s.id, item }, s.id);
      }
      const worn = wornItems(s.inv);
      if (s.shownWorn !== worn.join()) {
        s.shownWorn = worn.join();
        this.#broadcast({ type: 'worn', id: s.id, list: worn }, s.id);
      }
      if (!s.moved) continue;
      s.moved = false;
      const r = (v) => Math.round(v * 100) / 100;
      list.push([s.id, r(s.x), r(s.y), r(s.z), r(s.yaw), r(s.pitch), s.crouch ? 1 : s.climb || 0]);
    }
    if (list.length) this.#broadcast({ type: 'pos', list });
  }

  #broadcastPlayers() {
    const list = [];
    for (const s of this.sessions.values()) if (s.joined) list.push({ id: s.id, nick: s.nick, ping: s.ping, host: s.host });
    this.#broadcast({ type: 'players', list });
  }

  // Ищем кактусы рядом с игроками, чтобы они росли
  #scanAround(s) {
    const cx = Math.floor(s.x / CHUNK), cz = Math.floor(s.z / CHUNK), now = this.simClock.now();
    for (let dz = -2; dz <= 2; dz++) for (let dx = -2; dx <= 2; dx++) this.physics.scanChunk(cx + dx, cz + dz, now);
  }

  #scanAroundPlayers() {
    for (const s of this.sessions.values()) {
      if (!s.joined) continue;
      this.#scanAround(s);
      // Далёкие чанки клиент уже выгрузил (он держит не дальше радиуса прорисовки + 3) — изменения в них не шлём
      const pcx = Math.floor(s.x / CHUNK), pcz = Math.floor(s.z / CHUNK);
      for (const ck of s.loaded) {
        if (Math.max(Math.abs((ck >> 12) - 2048 - pcx), Math.abs((ck & 4095) - 2048 - pcz)) > CHUNK_KEEP) s.loaded.delete(ck);
      }
    }
  }
}
