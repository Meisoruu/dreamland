// Связь с сервером: приветствие с версией и ником, автопереподключение, пинг.
// Сообщения сервера тоже проверяем: числа в границах, строки обрезаны, лишнее отброшено.

import {difficulty,species,skeletons,rules as enemyRules} from './enemy-config.js'
import { cleanSkin } from './skin-file.js';
import { PROTOCOL, WORLD_LIMIT, HEIGHT, CHAT_MAX, CHUNK, SURVIVAL } from './config.js';
import { FACE_NAMES } from './sheep-faces.js';
import { CLIP_NAMES } from './sheep-clips.js';
const MUSIC = ['start']; // музыка, которую может включить сервер (файлы game/music/*.mp3)
import { STATE_NAMES } from './sheep-logic.js';
import { cleanText, cleanNick, isNum, isInt } from './protocol.js';
import { BLOCK_BY_NAME, BLOCKS, BEDROCK } from './blocks.js';
import { loadResume, saveResume } from './settings.js';
import { normalizeSky } from './cloud-field.js';
import { isItem } from './items.js';
import { isPose } from './climb.js';
import { cleanWorn } from './gear.js';
import { cleanStack, unpackInventory, packInventory } from './inventory.js';

// Паузы между попытками переподключения (мс): всего ≈ 1.5 минуты — успевает перезагрузиться роутер
const RETRY = [1000, 2000, 3000, 5000, 8000, 10_000, 10_000, 12_000, 15_000, 15_000, 15_000];
// После этих ошибок не переподключаемся. «Ник занят» при переподключении не фатален:
// это может быть наше же старое подключение, которое сервер ещё не отпустил.
const FATAL = new Set(['version', 'full', 'kicked', 'flood', 'replaced']);
const PING_EVERY = 2000;
const PONG_TIMEOUT = 8000;  // мс без ответа на ping — связи нет
const TIMER_LATE = 4000;    // таймер опоздал больше — страница была в фоне, время ожидания не считаем

const coord = (v) => isNum(v) && Math.abs(v) <= WORLD_LIMIT + 64;
const height = (v) => isNum(v) && v >= -64 && v <= HEIGHT + 128;
const blockPos = (x, y, z) => [x, y, z].every(isInt) && Math.abs(x) <= WORLD_LIMIT && Math.abs(z) <= WORLD_LIMIT && y >= 0 && y < HEIGHT;
const blockId = (name) => (typeof name === 'string' ? BLOCK_BY_NAME.get(name) : undefined);
const angle = (v) => (isNum(v) ? v % (Math.PI * 2) : 0);
const LIMIT_CHUNKS = Math.ceil(WORLD_LIMIT / CHUNK);
const MAX_HP = 20; // 10 сердец (половинками)
const clamp = (v, a, b) => Math.max(a, Math.min(b, v));
const BOIL_REASONS = ['fire', 'far', 'item']; // кипячение сброшено: костёр погас, отошли, бутылки нет
const BOIL_MAX = 120; // с: дольше кипячение не длится (сейчас 8)

function player(p) {
  if (!p || !isInt(p.id) || !coord(p.x) || !height(p.y) || !coord(p.z)) return null;
  const nick = cleanNick(p.nick);
  return nick ? { id: p.id, nick, item: isItem(p.item) ? p.item : null, worn: cleanWorn(p.worn), x: p.x, y: p.y, z: p.z, yaw: angle(p.yaw), pitch: angle(p.pitch), crouch: p.crouch === true, poison: p.poison === true } : null;
}

// Жажда и отравление { th: 0…максимум шкалы, ps: секунд отравления 0…длительность }; не числа — null
function needsOf(raw) {
  if (!raw || !isNum(raw.th) || !isNum(raw.ps)) return null;
  return { th: clamp(raw.th, 0, SURVIVAL.thirst.max), ps: clamp(raw.ps, 0, SURVIVAL.poison.duration) };
}

// Клетки карты построек [ox, oz, число, …]: целые в границах мира, число 0…(клетка × полоса высот)
function obstList(list, max) {
  if (!Array.isArray(list) || list.length % 3 || list.length > max) return null;
  const lim = Math.ceil(WORLD_LIMIT / 4) + 4;
  for (let i = 0; i < list.length; i += 3) {
    const ox = list[i], oz = list[i + 1], n = list[i + 2];
    if (!isInt(ox) || !isInt(oz) || !isInt(n) || Math.abs(ox) > lim || Math.abs(oz) > lim || n < 0 || n > 4096) return null;
  }
  return list;
}

// Сообщение сервера → проверенная копия или null
export function sanitize(m) {
  if (!m || typeof m !== 'object' || typeof m.type !== 'string') return null;
  switch (m.type) {
    case 'welcome': {
      if (!isInt(m.id) || !isInt(m.seed) || !isNum(m.time) || !isNum(m.dayLength) || m.dayLength <= 0) return null;
      if (!m.pos || !coord(m.pos.x) || !height(m.pos.y) || !coord(m.pos.z)) return null;
      const players = (Array.isArray(m.players) ? m.players.slice(0, 64) : []).map(player).filter(Boolean);
      const resume = typeof m.resume === 'string' && /^[0-9a-f]{32}$/.test(m.resume) ? m.resume : null;
      return { type: 'welcome', difficulty:Object.hasOwn(difficulty,m.difficulty)?m.difficulty:'normal', caves:m.caves===3?3:m.caves===2?2:1, flora:m.flora===true, trees:m.trees===true, land:m.land===2?2:1, id: m.id, nick: cleanNick(m.nick), host: m.host === true, local: m.local === true, seed: m.seed, time: m.time, dayLength: m.dayLength, pos: { x: m.pos.x, y: m.pos.y, z: m.pos.z }, players, resume, fly: m.fly === true, skins: m.skins === true, gestures: m.gestures === true,
        day: isInt(m.day) && m.day >= 0 ? m.day : 0, sky: normalizeSky(m.sky),
        mode: m.mode === 'creative' ? 'creative' : 'survival', inv: packInventory(unpackInventory(m.inv)),
        // Выживание: жажда и отравление (нет — полная шкала), действует ли жажда, сохранённое здоровье (нет — 10 сердец)
        needs: needsOf(m.needs) ?? { th: SURVIVAL.thirst.max, ps: 0 }, thirst: m.thirst === true,
        hp: isInt(m.hp) && m.hp >= 1 && m.hp <= MAX_HP ? m.hp : MAX_HP };
    }
    // Жажда: значение, секунд отравления, действует ли (выживание и /thirst вкл)
    case 'needs': { const n = needsOf(m); return n && { type: 'needs', ...n, on: m.on === true }; }
    // Урон без смерти (жажда, отравление): снять amount половинок, но не ниже floor
    case 'harm': return isInt(m.amount) && m.amount > 0 && m.amount <= MAX_HP && (m.cause === 'thirst' || m.cause === 'poison'||m.cause==='hunger')
      && isInt(m.floor) && m.floor >= 0 && m.floor <= MAX_HP ? { type: 'harm', amount: m.amount, cause: m.cause, floor: m.floor } : null;
    // Кипячение на костре: началось (где и сколько секунд), вскипело, сброшено (почему)
    case 'boil':
      if (m.state === 'start') {
        return blockPos(m.x, m.y, m.z) && isNum(m.dur) && m.dur > 0 && m.dur <= BOIL_MAX ? { type: 'boil', state: 'start', x: m.x, y: m.y, z: m.z, dur: m.dur } : null;
      }
      if (m.state === 'done') return { type: 'boil', state: 'done' };
      if (m.state === 'cancel') return { type: 'boil', state: 'cancel', reason: BOIL_REASONS.includes(m.reason) ? m.reason : null };
      return null;
    // Другой игрок отравлен / выздоровел; пьёт (поднял руку) / перестал
    case 'fx': return isInt(m.id) ? { type: 'fx', id: m.id, poison: m.poison === true } : null;
    case 'equip': return isInt(m.id) ? { type: 'equip', id: m.id, item: isItem(m.item) ? m.item : null } : null;
    // Что надето на другом игроке: [голова, тело, ноги, ступни]
    case 'worn': return isInt(m.id) ? { type: 'worn', id: m.id, list: cleanWorn(m.list) } : null;
    case 'gesture': return isInt(m.id) ? { type: 'gesture', id: m.id, place: m.place === true, item: isItem(m.item) ? m.item : null } : null;
    case 'act': return isInt(m.id) && (m.a === 'drink' || m.a === null || m.a === undefined) ? { type: 'act', id: m.id, a: m.a === 'drink' ? 'drink' : null } : null;
    case 'fly': return { type: 'fly', allowed: m.allowed === true };
    // Инвентарь: стопки проверяет unpackInventory (неизвестное отбрасывается); ack — номер учтённого действия
    case 'chest': return isInt(m.token)&&Array.isArray(m.slots)&&[27,18,3].includes(m.slots.length)?{type:m.type,token:m.token,heat:isNum(m.heat)?clamp(m.heat,0,90):0,progress:isNum(m.progress)?clamp(m.progress,0,8):0,slots:m.slots.map(cleanStack)}:null;
    case 'chestClose':return {type:m.type};
    case 'sleep':return isInt(m.total)&&Array.isArray(m.list)?{type:m.type,total:m.total,list:m.list.slice(0,64).filter(a=>Array.isArray(a)&&a.length===5&&a.every(isInt)&&blockPos(a[1],a[2],a[3])&&a[4]>=0&&a[4]<4)}:null;
    case 'egg':return [m.x,m.y,m.z,m.vx,m.vy,m.vz].every(isNum)&&coord(m.x)&&height(m.y)&&coord(m.z)?{type:'egg',x:m.x,y:m.y,z:m.z,vx:m.vx,vy:m.vy,vz:m.vz,t:0}:null;
    case 'season':return isInt(m.weather)&&m.weather>=0&&m.weather<=5&&isInt(m.n)?{type:m.type,n:clamp(m.n,0,20),on:m.on===true,weather:m.weather}:null;
    case 'farmFx':case 'roast':return Array.isArray(m.p)&&m.p.length===3&&blockPos(...m.p)&& (m.type==='farmFx'?['grow','hoe','water','love','shell','thunder'].includes(m.name):[null,'chicken','potato','mutton','beef'].includes(m.id)&&isNum(m.t))?{type:m.type,p:m.p,name:m.name,id:m.id,t:m.t}:null;
    case 'homeFx':return ['door','gate','open','close','shear','transfer','barrel'].includes(m.name)&&Array.isArray(m.p)&&m.p.length===3&&blockPos(...m.p)?{type:m.type,p:m.p,name:m.name}:null;
    case 'inv': return isInt(m.ack) ? { type: 'inv', ack: m.ack, ...packInventory(unpackInventory(m)) } : null;
    case 'mode': return { type: 'mode', mode: m.mode === 'creative' ? 'creative' : 'survival' };
    case 'items': {
      if (!Array.isArray(m.list)) return null;
      const list = m.list.slice(0, 512).filter((e) => Array.isArray(e) && isInt(e[0]) && isItem(e[1]) && isInt(e[2]) && e[2] > 0 && coord(e[3]) && height(e[4]) && coord(e[5]));
      return { type: 'items', list };
    }
    // Места смерти: где лежат мои вещи [номер, x, y, z, стопок]; fresh — номер только что появившегося
    case 'graves': return Array.isArray(m.list) ? { type: 'graves', fresh: isInt(m.fresh) ? m.fresh : null,
      list: m.list.slice(0, 16).filter((g) => Array.isArray(g) && isInt(g[0]) && coord(g[1]) && height(g[2]) && coord(g[3]) && isInt(g[4]) && g[4] > 0) } : null;
    // Бои: по мне попали (урон, кто, куда отбросить) / попали по другому игроку (вспышка)
    case 'hurt': return isInt(m.amount) && m.amount > 0 && m.amount <= 20 && isInt(m.by) && isNum(m.kx) && isNum(m.kz)
      ? { type: 'hurt', amount: m.amount, by: m.by, nick: cleanNick(m.nick) || '?', kx: Math.max(-1, Math.min(1, m.kx)), kz: Math.max(-1, Math.min(1, m.kz)) } : null;
    case 'hit': return isInt(m.id) ? { type: 'hit', id: m.id } : null;
    case 'difficulty':
      return typeof m.value === 'string' && Object.hasOwn(difficulty, m.value) ? { type: m.type, value: m.value } : null;
    case 'enemyHurt':
      return typeof m.kind === 'string' && Object.hasOwn(species,m.kind) && isInt(m.rev) && isInt(m.hp) &&
        m.hp >= 0 && m.hp <= MAX_HP && isNum(m.kx) && isNum(m.kz) && Math.hypot(m.kx,m.kz) <= 2 ? m : null;
    case 'enemies': {
      if (!Array.isArray(m.list) || !isNum(m.ms) || !isInt(m.count) || !Object.hasOwn(difficulty,m.difficulty)) return null;
      // Full snapshot in range. The optional route is only sent with F9 open.
      const list = m.list.slice(0,enemyRules.limit+skeletons.limit).filter(e => Array.isArray(e) && e.length === 14 &&
        isInt(e[0]) && typeof e[1] === 'string' && Object.hasOwn(species,e[1]) &&
        coord(e[2]) && height(e[3]) && coord(e[4]) && isNum(e[5]) &&
        typeof e[6] === 'string' && e[6].length <= 16 && isNum(e[7]) && e[7] >= 0 &&
        isInt(e[8]) && isInt(e[9]) && typeof e[10] === 'boolean' && isInt(e[11]) &&
        isNum(e[12]) && e[12] >= 0 && e[12] <= 1 &&
        (e[13] == null || Array.isArray(e[13]) && e[13].length <= 24 &&
          e[13].every(q => q && coord(q.x) && height(q.y) && coord(q.z))));
      const armed = Array.isArray(m.armed) ? m.armed.slice(0, skeletons.limit).filter(isInt) : [];
      return { type:m.type, list, armed, t:isNum(m.t)?m.t:performance.now()/1000, ms:m.ms, count:m.count, aggressive:m.aggressive===true, difficulty:m.difficulty };
    }
    case 'sheep': {
      if (!Array.isArray(m.list)) return null;
      // [id, состояние, клип, начало клипа, x, y, z, yaw, цель x, цель z, начало пути, скорость, лицо, флаги, взгляд]
      const list = m.list.slice(0, 512).filter((e) => Array.isArray(e) && e.length === 15 && isInt(e[0])
        && isInt(e[1]) && e[1] >= 0 && e[1] < STATE_NAMES.length && isInt(e[2]) && e[2] >= 0 && e[2] < CLIP_NAMES.length && isNum(e[3]) && e[3] >= 0
        && coord(e[4]) && height(e[5]) && coord(e[6]) && isNum(e[7]) && coord(e[8]) && coord(e[9]) && isNum(e[10]) && e[10] >= 0
        && isNum(e[11]) && e[11] >= 0 && e[11] <= 20 && isInt(e[12]) && e[12] >= 0 && e[12] < FACE_NAMES.length && isInt(e[13]) && isInt(e[14]) && e[14] >= 0);
      return { type: 'sheep', list };
    }
    case 'music': return MUSIC.includes(m.name) ? { type: 'music', name: m.name } : null;
    case 'sheepGone': return isInt(m.id) ? { type: 'sheepGone', id: m.id, dead: m.dead === true, t: isNum(m.t) && m.t >= 0 ? m.t : null } : null;
    case 'sheepHit': return isInt(m.id) ? { type: 'sheepHit', id: m.id } : null;
    case 'itemGone': return isInt(m.eid) ? { type: 'itemGone', eid: m.eid, to: isInt(m.to) ? m.to : null } : null;
    case 'chunk': {
      // Изменения чанка: m — плоский массив [индекс блока, id, …]. Битый ответ целиком отбрасываем.
      if (!isInt(m.cx) || !isInt(m.cz) || Math.abs(m.cx) > LIMIT_CHUNKS + 1 || Math.abs(m.cz) > LIMIT_CHUNKS + 1) return null;
      if (!Array.isArray(m.m) || m.m.length % 2 || m.m.length > CHUNK * CHUNK * HEIGHT * 2) return null;
      for (let i = 0; i < m.m.length; i += 2) {
        const index = m.m[i], id = m.m[i + 1];
        if (!isInt(index) || index < 256 || index >= CHUNK * CHUNK * HEIGHT || !isInt(id) || !BLOCKS[id] || id === BEDROCK) return null;
      }
      return { type: 'chunk', cx: m.cx, cz: m.cz, mods: m.m, obst: obstList(m.o, 16 * 3) ?? [] };
    }
    case 'join': { const p = player(m); return p && { type: 'join', ...p }; }
    case 'skin': { const data = cleanSkin(m.data); return isInt(m.id) && data ? { type: 'skin', id: m.id, data } : null; }
    case 'leave': return isInt(m.id) ? { type: 'leave', id: m.id } : null;
    case 'pos': {
      if (!Array.isArray(m.list)) return null;
      // [id, x, y, z, yaw, pitch, поза: 0 | 1 — присел | 2…4 — лезет на уступ, см. climb.js]
      const list = m.list.slice(0, 64).filter((e) => Array.isArray(e) && isInt(e[0]) && coord(e[1]) && height(e[2]) && coord(e[3]) && isNum(e[4]) && isNum(e[5]))
        .map((e) => [e[0], e[1], e[2], e[3], e[4], e[5], isPose(e[6]) ? e[6] : 0]);
      return { type: 'pos', list };
    }
    case 'block': {
      const id = blockId(m.b);
      return blockPos(m.x, m.y, m.z) && id !== undefined ? { type: 'block', x: m.x, y: m.y, z: m.z, id } : null;
    }
    case 'blocks': {
      if (!Array.isArray(m.list) || m.list.length > 320 || m.list.length % 4) return null;
      const list = [];
      for (let i = 0; i < m.list.length; i += 4) {
        const [x, y, z, id] = m.list.slice(i, i + 4);
        if (!blockPos(x, y, z) || !isInt(id) || !BLOCKS[id] || id === BEDROCK) return null;
        list.push(x, y, z, id);
      }
      return { type: 'blocks', list };
    }
    case 'fall': {
      const id = blockId(m.b), origin = blockId(m.o);
      if (!blockPos(m.x, m.y, m.z) || !isInt(m.to) || m.to < 0 || m.to >= m.y || id === undefined || origin === undefined) return null;
      return { type: 'fall', x: m.x, y: m.y, z: m.z, to: m.to, id, origin };
    }
    case 'chat': {
      const text = cleanText(m.text, CHAT_MAX + 40);
      if (!text) return null;
      return m.system === true ? { type: 'chat', system: true, text } : { type: 'chat', nick: cleanNick(m.nick) || '?', text };
    }
    case 'players': {
      if (!Array.isArray(m.list)) return null;
      const list = m.list.slice(0, 64)
        .filter((p) => p && isInt(p.id))
        .map((p) => ({ id: p.id, nick: cleanNick(p.nick) || '?', ping: isInt(p.ping) ? Math.max(0, Math.min(9999, p.ping)) : 0, host: p.host === true }));
      return { type: 'players', list };
    }
    case 'pong': return isNum(m.t) ? { type: 'pong', t: m.t } : null;
    case 'time': return isNum(m.t) ? { type: 'time', t: m.t, day: isInt(m.day) && m.day >= 0 ? m.day : null } : null;
    case 'paused': return typeof m.on === 'boolean' && isNum(m.time) && isInt(m.day) && m.day >= 0 ? { type: 'paused', on: m.on, time: m.time, day: m.day } : null;
    case 'sky': return { type: 'sky', sky: normalizeSky(m.sky) };
    case 'obst': { const list = obstList(m.list, 3 * 50_000); return list ? { type: 'obst', list } : null; }
    case 'correct': return coord(m.x) && height(m.y) && coord(m.z) ? { type: 'correct', x: m.x, y: m.y, z: m.z } : null;
    case 'respawned': return coord(m.x) && height(m.y) && coord(m.z) ? { type: 'respawned', x: m.x, y: m.y, z: m.z } : null;
    case 'error': return { type: 'error', code: cleanText(m.code, 20), message: cleanText(m.message, 240) || 'Сервер отказал в подключении.' };
    default: return null;
  }
}

function wsUrl(host, port) {
  return `ws://${host.includes(':') ? `[${host}]` : host}:${port}`;
}

export class NetClient {
  // address — { host, port, label } из parseAddress
  constructor({ address = null, nick, token = null, transport = null }) {
    this.address = address ?? { label: 'local' };
    this.transport = transport;
    this.local = !!transport;
    this.nick = nick;
    this.token = token;
    this.resume = this.local ? null : loadResume(this.address.label, nick); // ключ возвращения от прошлого входа на этот сервер
    this.ws = null;
    this._handler = null;   // (сообщение) — после welcome
    this.queue = [];        // пришло раньше, чем игра начала слушать
    // ({ state: 'online' | 'reconnecting' | 'lost', attempt, max, reason: 'timeout' | 'closed', message, fatal })
    this.onStatus = null;
    this.closedByUs = false;
    this.reconnecting = false;
    this.rtt = 0;
    this.pingTimer = null;
    this.waitingSince = null; // когда ушёл самый старый ping без ответа
    this.lastTick = null;
  }

  // Игра начинает слушать — отдаём накопленное
  set handler(fn) {
    this._handler = fn;
    if (fn) for (const m of this.queue.splice(0)) fn(m);
  }

  get handler() {
    return this._handler;
  }

  #deliver(m) {
    if (this._handler) this._handler(m);
    else if (this.queue.length < 500) this.queue.push(m);
  }

  // Первое подключение: welcome или ошибка с понятным текстом
  async connect(timeoutMs = 7000) {
    if (this.local) return this.#connectLocal();
    const welcome = await this.#open(timeoutMs);
    this.#startPing();
    return welcome;
  }

  #connectLocal() {
    return new Promise((resolve, reject) => {
      let settled = false;
      this.transport.onmessage = (raw) => {
        const m = sanitize(raw);
        if (!m) return;
        if (m.type === 'error' && !settled) {
          settled = true;
          reject(Object.assign(new Error(m.message), { code: m.code }));
          return;
        }
        if (m.type === 'welcome' && !settled) {
          settled = true;
          this.localActive = true;
          resolve(m);
          return;
        }
        this.#deliver(m);
      };
      this.transport.onclose = () => {
        if (!settled) {
          settled = true;
          reject(Object.assign(new Error('Ошибка игры: локальное соединение завершилось.'), { code: 'local' }));
        } else if (this.localActive && !this.closedByUs) {
          this.localActive = false;
          this.onStatus?.({ state: 'lost', fatal: true, message: 'Ошибка игры. Мир можно перезапустить.' });
        }
      };
      this.transport.send({ type: 'hello', v: PROTOCOL, nick: this.nick });
    });
  }

  #open(timeoutMs) {
    return new Promise((resolve, reject) => {
      let ws;
      try {
        ws = new WebSocket(wsUrl(this.address.host, this.address.port));
      } catch {
        reject(Object.assign(new Error(`Неверный адрес: ${this.address.label}.`), { code: 'address' }));
        return;
      }
      let done = false;
      const fail = (code, message) => {
        if (done) return;
        done = true;
        clearTimeout(timer);
        try { ws.close(); } catch { /* уже закрыт */ }
        reject(Object.assign(new Error(message), { code }));
      };
      const timer = setTimeout(() => fail('timeout', `Сервер ${this.address.label} не отвечает. Проверьте адрес, порт и подключение к общей локальной сети.`), timeoutMs);

      ws.onopen = () => ws.send(JSON.stringify({ type: 'hello', v: PROTOCOL, nick: this.nick, token: this.token, resume: this.resume }));
      ws.onmessage = (e) => {
        let m;
        try { m = sanitize(JSON.parse(e.data)); } catch { return; }
        if (!m) return;
        if (m.type === 'error') return fail(m.code, m.message);
        if (m.type !== 'welcome' || done) return;
        done = true;
        clearTimeout(timer);
        if (m.resume) {
          this.resume = m.resume;
          saveResume(this.address.label, this.nick, m.resume);
        }
        this.ws = ws;
        this.waitingSince = null;
        this.#attach(ws);
        resolve(m);
      };
      ws.onclose = () => fail('unreachable', `Не удалось подключиться к ${this.address.label}. Проверьте адрес, порт и подключение к общей локальной сети.`);
    });
  }

  #attach(ws) {
    let fatal = null;
    ws.onmessage = (e) => {
      let m;
      try { m = sanitize(JSON.parse(e.data)); } catch { return; }
      if (!m) return;
      if (m.type === 'pong') {
        this.rtt = Math.max(0, Math.round(performance.now() - m.t));
        this.waitingSince = null;
        return;
      }
      if (m.type === 'error') {
        fatal = m;
        return;
      }
      this.#deliver(m);
    };
    ws.onclose = () => {
      if (this.ws !== ws || this.closedByUs) return;
      this.ws = null;
      if (fatal && FATAL.has(fatal.code)) {
        this.#stopPing();
        this.onStatus?.({ state: 'lost', message: fatal.message, fatal: true });
      } else {
        this.#reconnect('closed');
      }
    };
  }

  // Сервер перестал отвечать, а сокет «висит»: бросаем его сами, не дожидаясь, пока это заметит система
  #dropSilent() {
    const ws = this.ws;
    this.ws = null;
    ws.onmessage = ws.onclose = null;
    try { ws.close(); } catch { /* уже закрыт */ }
    this.#reconnect('timeout');
  }

  // Автопереподключение: попытки с растущей паузой
  async #reconnect(reason) {
    if (this.reconnecting) return;
    this.reconnecting = true;
    try {
      for (let i = 0; i < RETRY.length && !this.closedByUs; i++) {
        this.onStatus?.({ state: 'reconnecting', attempt: i + 1, max: RETRY.length, reason });
        await new Promise((r) => setTimeout(r, RETRY[i]));
        if (this.closedByUs) return;
        try {
          const welcome = await this.#open(6000);
          this.onStatus?.({ state: 'online' });
          this.#deliver({ ...welcome, reconnect: true });
          return;
        } catch (err) {
          if (FATAL.has(err.code)) {
            this.#stopPing();
            this.onStatus?.({ state: 'lost', message: err.message, fatal: true });
            return;
          }
          // 'nick' — сервер ещё держит наше старое подключение: пробуем снова
        }
      }
      if (!this.closedByUs) {
        this.#stopPing();
        this.onStatus?.({ state: 'lost', message: `Связь с сервером ${this.address.label} потеряна и не восстановилась.` });
      }
    } finally {
      this.reconnecting = false;
    }
  }

  #startPing() {
    this.#stopPing();
    this.lastTick = null;
    this.pingTimer = setInterval(() => this.#pingTick(), PING_EVERY);
  }

  #pingTick() {
    const now = performance.now();
    const late = this.lastTick !== null && now - this.lastTick > PING_EVERY + TIMER_LATE;
    this.lastTick = now;
    if (!this.online) return;
    // Таймер сильно опоздал — страница была в фоне и ping не уходили: ждать ответа начинаем заново
    if (late) this.waitingSince = null;
    if (this.waitingSince !== null && now - this.waitingSince > PONG_TIMEOUT) {
      this.#dropSilent();
      return;
    }
    this.waitingSince ??= now;
    this.send({ type: 'ping', t: now, rtt: this.rtt });
  }

  #stopPing() {
    clearInterval(this.pingTimer);
    this.pingTimer = null;
  }

  get online() {
    if (this.local) return this.localActive === true && !this.transport.closed;
    return this.ws?.readyState === WebSocket.OPEN;
  }

  send(msg) {
    if (this.local) { if (this.online) this.transport.send(msg); return; }
    if (this.ws?.readyState === WebSocket.OPEN) this.ws.send(JSON.stringify(msg));
  }

  close() {
    this.closedByUs = true;
    if (this.local) { this.transport.close(); return; }
    this.#stopPing();
    try { this.ws?.close(); } catch { /* уже закрыт */ }
  }
}

