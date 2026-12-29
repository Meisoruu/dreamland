// Выживание на сервере: жажда и отравление каждого игрока, вода (набрать бутылкой, выпить, глоток пустой рукой),
// костры (горение) и кипячение. Правила и числа — в game/js/survival.js и config.js (SURVIVAL), здесь — кто, когда
// и что получает. Сервер главный: действия проверяются по его миру и его инвентарю игрока, клиент только показывает
// шкалу и сам снимает себе здоровье по сообщениям harm.
//
// Жажда «действует» — режим выживание И /thirst вкл (world.thirst !== false). Не действует — не убывает,
// отравления нет, клиент получает on: false. Бутылки при этом набираются, пьются и кипятятся как обычно.
//
// Поля сессии игрока (кладёт join / replace): needs — { thirst, poison, thirstT, poisonT } (survival.js), hp — последнее
// здоровье от клиента; use — начатое питьё { act: 'drink' | 'sip', slot, start, last?, x?, y?, z? }; boil — кипячение
// { x, y, z, start, slot }; sentNeeds — что последним ушло игроку в needs; fxPoison — что знают остальные (fx);
// actSent — поднята ли у него рука у остальных (act); sprint, desert — бежит ли и в пустыне ли (для скорости жажды).

import { REACH, WORLD_LIMIT, HEIGHT, SPEED, eyeHeight, bodyHeight } from '../game/js/config.js';
import { WATER, CAMPFIRE, CAMPFIRE_LIT, CAMPFIRE_WET, isLiquid, isWaterSource, isCampfire } from '../game/js/blocks.js';
import { BIOME, BIOMES, BIOME_NAMES } from '../game/js/biomes.js';
import { drinkOf } from '../game/js/items.js';
import { take, addItem, bagCells, gearOf, isCraft, HOTBAR, MAIN_END } from '../game/js/inventory.js';
import {
  createNeeds, stepNeeds, drinkBottle, sipWater, waterKind, bottleFrom, packNeeds, unpackNeeds, addFuel, boilState, heldLongEnough,
} from '../game/js/survival.js';
import { isInt } from '../game/js/protocol.js';

export const MAX_HP = 20;
const RUN_WINDOW = 1;                                // с: по этому окну видно, бежит ли игрок (сообщения move неровные)
const SPRINT_FROM = (SPEED.walk + SPEED.sprint) / 2; // блоков/с за окно: быстрее шага — бег
const FLY_FROM = SPEED.fly * 0.75;                   // ещё быстрее — уже полёт (у кого он разрешён), это не бег
const DESERT_EVERY = 1;                              // с: как часто смотреть биом под игроком
const USE_STALE = 3000;                              // мс: начатое питьё без продолжения дольше положенного — забыто
const LIMIT_NOTICE_EVERY = 10_000;                   // мс: не чаще напоминаем о пределе изменений мира
const ON_WORDS = ['вкл', 'включить', 'on', 'да'], OFF_WORDS = ['выкл', 'выключить', 'off', 'нет'];
const LOCATE_KINDS = { 'родник': 'spring', 'родники': 'spring', spring: 'spring', 'шахта': 'mine', 'шахту': 'mine', 'шахты': 'mine', mine: 'mine' };

// Биом по названию или его началу: «болото», «тайга», «красная»
const plain = (text) => text.toLowerCase().replaceAll('ё', 'е');
const findBiome = (text) => {
  const q = plain(text), exact = BIOME_NAMES.findIndex((n) => plain(n) === q);
  return exact >= 0 || q.length < 3 ? exact : BIOME_NAMES.findIndex((n) => plain(n).startsWith(q));
};

const inWorld = (x, y, z) => [x, y, z].every(isInt) && Math.abs(x) <= WORLD_LIMIT && Math.abs(z) <= WORLD_LIMIT && y >= 0 && y < HEIGHT;
const hotbarSlot = (v) => (isInt(v) && v >= 0 && v < HOTBAR ? v : -1);
// От глаз до середины блока (как у постройки) и от середины тела до середины блока (кипячение)
const eyeDist = (s, x, y, z) => Math.hypot(x + 0.5 - s.x, y + 0.5 - (s.y + eyeHeight(s.crouch)), z + 0.5 - s.z);
const bodyDist = (s, x, y, z) => Math.hypot(x + 0.5 - s.x, y + 0.5 - (s.y + bodyHeight(s.crouch) / 2), z + 0.5 - s.z);
const reachable = (s, x, y, z) => inWorld(x, y, z) && eyeDist(s, x, y, z) <= REACH + 1.5;
const fuelSeconds = (id, cfg) => (typeof id === 'string' && Object.hasOwn(cfg.fire.fuel, id) ? cfg.fire.fuel[id] : 0);
const plural = (n, one, few, many) => {
  const a = Math.abs(n) % 100, b = a % 10;
  return a > 10 && a < 20 ? many : b === 1 ? one : b >= 2 && b <= 4 ? few : many;
};

// Горящие костры: "x,y,z" → { x, y, z, until } (until — мс, часы сервера). Только в памяти: после перезапуска
// сервера все костры не горят (горящие в сохранении гасит world-store при загрузке).
export class Campfires {
  constructor() {
    this.list = new Map();
  }

  static key(x, y, z) {
    return `${x},${y},${z}`;
  }

  get(x, y, z) {
    return this.list.get(Campfires.key(x, y, z)) ?? null;
  }

  // Подбросить топлива на seconds секунд (не больше maxBurn запаса) → запись костра
  fuel(x, y, z, now, seconds, cfg) {
    const key = Campfires.key(x, y, z);
    let f = this.list.get(key);
    if (!f) this.list.set(key, (f = { x, y, z, until: 0 }));
    return addFuel(f, now, seconds, cfg);
  }

  // Сколько мс горения ещё влезет
  room(x, y, z, now, cfg) {
    const f = this.get(x, y, z);
    return now + cfg.fire.maxBurn * 1000 - Math.max(now, f?.until ?? 0);
  }

  forget(x, y, z) {
    return this.list.delete(Campfires.key(x, y, z));
  }

  get size() {
    return this.list.size;
  }
}

export class SurvivalSystem {
  // world — WorldStore; sessions — Map сессий сервера (та же, что у него); cfg — survivalConfig(…); random() — 0…1
  // для шансов отравления. io — что умеет сервер: send(s, msg), broadcast(msg, exceptId), broadcastAt(x, z, msg, exceptId),
  // sendInv(s), throwItems(s, stacks), system(text), limitNotice(s, now), survival() → режим выживание.
  constructor({ world, sessions, cfg, random = Math.random, io }) {
    this.world = world;
    this.sessions = sessions;
    this.cfg = cfg;
    this.random = random;
    this.io = io;
    this.fires = new Campfires();
    this.dampUntil = new Map();
  }

  // Жажда действует: выживание и /thirst вкл
  get active() {
    return this.io.survival() && this.world.thirst !== false;
  }

  // --- Вход, переподключение, возрождение ---

  // Новый вход: шкала и здоровье из сохранения (нет — полная шкала и 20)
  join(s, saved) {
    s.needs = unpackNeeds(saved?.needs, this.cfg);
    s.hp = isInt(saved?.hp) && saved.hp >= 1 && saved.hp <= MAX_HP ? saved.hp : MAX_HP; // 0 — умер и вышел: заново
    this.#fresh(s);
    if (!this.active) this.#cure(s);
    s.fxPoison = s.needs.poison > 0; // остальным — в сообщении join
  }

  // Вход с нового подключения на место старого: шкала и здоровье — те же; начатое питьё и кипячение пропадают
  // (новый клиент о них не знает), а то, что видят остальные (fx, act), остаётся до следующей рассылки
  replace(old, s) {
    s.needs = old.needs ?? createNeeds(this.cfg);
    s.hp = old.hp ?? MAX_HP;
    this.#fresh(s);
    Object.assign(s, { fxPoison: old.fxPoison === true, actSent: old.actSent ?? null, sprint: old.sprint === true, desert: old.desert === true });
    old.use = old.boil = null;
  }

  #fresh(s) {
    Object.assign(s, {
      use: null, boil: null, actSent: null, sentNeeds: null,
      runDist: 0, runT: 0, sprint: false, desertT: 0, desert: false,
      useTokens: this.cfg.useRate, lastUseAt: null,
    });
  }

  // Поля для welcome: { needs: { th, ps }, thirst, hp }
  welcome(s) {
    const p = packNeeds(s.needs), on = this.active;
    s.sentNeeds = { th: Math.ceil(p.th), on, poison: s.needs.poison > 0 };
    return { needs: p, thirst: on, hp: s.hp };
  }

  // Возродился: полная шкала, без отравления, 20 здоровья; начатое питьё и кипячение — отменены
  respawned(s) {
    s.needs = createNeeds(this.cfg);
    s.hp = MAX_HP;
    s.use = null;
    if (s.boil) {
      s.boil = null;
      this.io.send(s, { type: 'boil', state: 'cancel', reason: 'far' }); // перенесён на точку появления — далеко от костра
    }
    this.#sync(s, true);
  }

  // Принятое сервером движение: dh — сколько прошёл по горизонтали (для «бежит ли»)
  onMove(s, dh) {
    s.runDist = (s.runDist ?? 0) + dh;
  }

  // Изменился блок мира (world.onChange): горящий костёр сломали или заменили — его горения больше нет
  onBlockChange(x, y, z, before, after) {
    if (after !== CAMPFIRE_WET) this.dampUntil.delete(Campfires.key(x, y, z));
    if (before === CAMPFIRE_LIT && after !== CAMPFIRE_LIT) this.fires.forget(x, y, z);
    if (after === CAMPFIRE_LIT && this.#wetFireCell(x, y, z)) this.#extinguish(x, y, z);
    if (isLiquid(after)) {
      for (const [dx, dy, dz] of [[0, -1, 0], [1, 0, 0], [-1, 0, 0], [0, 0, 1], [0, 0, -1]]) {
        const fx = x + dx, fy = y + dy, fz = z + dz;
        if (this.world.get(fx, fy, fz) === CAMPFIRE_LIT) this.#extinguish(fx, fy, fz);
      }
    }
  }

  #wetFireCell(x, y, z) {
    return isLiquid(this.world.get(x, y + 1, z))
      || isLiquid(this.world.get(x + 1, y, z)) || isLiquid(this.world.get(x - 1, y, z))
      || isLiquid(this.world.get(x, y, z + 1)) || isLiquid(this.world.get(x, y, z - 1));
  }

  #extinguish(x, y, z) {
    const next = this.#wetFireCell(x, y, z) ? CAMPFIRE_WET : CAMPFIRE;
    if (this.world.get(x, y, z) !== CAMPFIRE_LIT || !this.world.set(x, y, z, next, { simulation: true })) return false;
    this.fires.forget(x, y, z);
    for (const s of this.sessions.values()) {
      if (s.boil?.x !== x || s.boil?.y !== y || s.boil?.z !== z) continue;
      s.boil = null;
      this.io.send(s, { type: 'boil', state: 'cancel', reason: 'fire' });
    }
    this.io.broadcastAt(x, z, { type: 'block', x, y, z, b: next === CAMPFIRE_WET ? 'campfire_wet' : 'campfire' });
    return true;
  }

  markWetPlacement(x, y, z, now) {
    this.dampUntil.set(Campfires.key(x, y, z), now + this.cfg.fire.wetPlacementDrySeconds * 1000);
  }

  // Режим мира или /thirst поменялись — всем новое on (и снять отравление, если жажда больше не действует)
  refreshAll() {
    const active = this.active;
    for (const s of this.sessions.values()) {
      if (!s.joined || !s.needs) continue;
      if (!active) this.#cure(s);
      this.#sync(s);
    }
  }

  // --- Сообщения игрока ---

  // { type: 'hp', v } — своё здоровье 0–20 после каждого изменения: запоминаем и сохраняем
  hp(s, m) {
    if (isInt(m.v) && m.v >= 0 && m.v <= MAX_HP) s.hp = m.v;
  }

  // Начал пить: из бутылки в ячейке slot или пустой рукой из блока воды (x, y, z).
  // Негодное начало — начатое забывается (рука у остальных опускается).
  useStart(s, m, now) {
    if (s.respawnTimer) return;
    const slot = hotbarSlot(m.slot), prev = s.use;
    let use = null;
    if (slot >= 0 && m.act === 'drink' && drinkOf(s.inv.slots[slot]?.id)) {
      use = { act: 'drink', slot, start: now };
    } else if (slot >= 0 && m.act === 'sip' && !s.inv.slots[slot] && reachable(s, m.x, m.y, m.z) && isLiquid(this.world.get(m.x, m.y, m.z))) {
      // Перевёл взгляд на другой блок воды — ритм глотков прежний (не чаще sipTime)
      use = { act: 'sip', slot, x: m.x, y: m.y, z: m.z, start: now, last: prev?.act === 'sip' ? prev.last : now };
    }
    s.use = use;
  }

  useStop(s) {
    s.use = null;
  }

  // Действие: drink (допил), sip (глоток), fill (набрать), fuel (подбросить), boil (кипятить).
  // На fill/fuel/boil/drink — всегда ответ inv с ack (подтверждение или откат у клиента).
  use(s, m, now) {
    const answers = m.act === 'fill' || m.act === 'fuel' || m.act === 'boil' || m.act === 'drink';
    if (answers && isInt(m.seq) && m.seq > s.invAck) s.invAck = m.seq;
    if (!s.respawnTimer && this.#spend(s, now)) {
      switch (m.act) {
        case 'drink': this.#drink(s, m, now); break;
        case 'sip': this.#sip(s, m, now); break;
        case 'fill': this.#fill(s, m); break;
        case 'fuel': this.#fuel(s, m, now); break;
        case 'boil': this.#boil(s, m, now); break;
        default:
      }
    }
    if (answers) this.io.sendInv(s);
  }

  // Частота действий: не больше useRate в секунду («токены», как у изменений блоков)
  #spend(s, now) {
    const rate = this.cfg.useRate;
    s.useTokens = Math.min(rate, (s.useTokens ?? rate) + ((now - (s.lastUseAt ?? now)) / 1000) * rate);
    s.lastUseAt = now;
    if (s.useTokens < 1) return false;
    s.useTokens--;
    return true;
  }

  // Допил бутылку: начатое drink с той же ячейкой, удерживал не меньше holdTime, в ячейке бутылка с водой
  #drink(s, m, now) {
    const slot = hotbarSlot(m.slot), u = s.use;
    if (slot < 0 || u?.act !== 'drink' || u.slot !== slot || !heldLongEnough(u.start, now, this.cfg.drink.holdTime, this.cfg)) return;
    const kind = drinkOf(s.inv.slots[slot]?.id);
    if (!kind) return;
    take(s.inv, slot, 1);
    this.#give(s, slot, 'bottle');
    s.use = null; // выпил — начатое сброшено (рука у остальных опустится в тике)
    if (this.active) drinkBottle(s.needs, kind, this.random, this.cfg);
    this.#sync(s, true);
  }

  // Глоток прямо из воды: начатое sip на этом же блоке, с прошлого глотка прошло sipTime, рука всё ещё пуста
  #sip(s, m, now) {
    const u = s.use, { x, y, z } = m;
    if (u?.act !== 'sip' || u.x !== x || u.y !== y || u.z !== z) return;
    if (!heldLongEnough(u.last, now, this.cfg.drink.sipTime, this.cfg) || s.inv.slots[u.slot]) return;
    const block = this.world.get(x, y, z);
    if (!isLiquid(block) || !reachable(s, x, y, z)) return;
    u.last = now;
    // Какая вода — по своему миру: родник, обычная или морская (над океанским дном)
    const kind = waterKind(block, isWaterSource(block) && block === WATER ? this.world.gen.column(x, z) : null);
    if (this.active && kind) sipWater(s.needs, kind, this.random, this.cfg);
    this.#sync(s, true);
  }

  // Набрать воду пустой бутылкой: родник — чистая, любая другая вода — грязная
  #fill(s, m) {
    const { x, y, z } = m, slot = hotbarSlot(m.slot);
    if (slot < 0 || !reachable(s, x, y, z)) return;
    const out = bottleFrom(this.world.get(x, y, z));
    if (!out || s.inv.slots[slot]?.id !== 'bottle') return;
    take(s.inv, slot, 1);
    this.#give(s, slot, out);
  }

  // Подбросить топливо: не горит — разгорается; горит — запас прибавляется (не больше maxBurn).
  // Почти полный костёр (не влезает и половины порции) топливо не берёт — чтобы не сгорело зря.
  #fuel(s, m, now) {
    const { x, y, z } = m, slot = hotbarSlot(m.slot);
    if (slot < 0 || !reachable(s, x, y, z)) return;
    let block = this.world.get(x, y, z);
    const secs = fuelSeconds(s.inv.slots[slot]?.id, this.cfg);
    if (!isCampfire(block) || !(secs > 0)) return;
    const dampKey = Campfires.key(x, y, z);
    const newlyWet = block === CAMPFIRE_WET && now < (this.dampUntil.get(dampKey) ?? -Infinity);
    if (this.#wetFireCell(x, y, z) || newlyWet) {
      if (block === CAMPFIRE_LIT) this.#extinguish(x, y, z);
      this.io.send(s, { type: 'chat', system: true, text: 'Костёр залит водой.' });
      return;
    }
    if (block === CAMPFIRE_WET) {
      if (!this.world.set(x, y, z, CAMPFIRE)) return;
      this.dampUntil.delete(dampKey);
      this.io.broadcastAt(x, z, { type: 'block', x, y, z, b: 'campfire' });
      block = CAMPFIRE;
    }
    const lit = block === CAMPFIRE_LIT;
    if (lit && this.fires.room(x, y, z, now, this.cfg) < secs * 500) return;
    if (!lit) {
      if (!this.world.set(x, y, z, CAMPFIRE_LIT)) return this.io.limitNotice(s, now); // предел изменений мира
      this.fires.forget(x, y, z);
      this.io.broadcastAt(x, z, { type: 'block', x, y, z, b: 'campfire_lit' });
    }
    this.fires.fuel(x, y, z, now, secs, this.cfg);
    if (this.io.survival()) take(s.inv, slot, 1); // в творческом топливо не тратится
  }

  // Начать кипятить бутылку грязной воды на горящем костре (новое кипячение заменяет прежнее)
  #boil(s, m, now) {
    const { x, y, z } = m, slot = hotbarSlot(m.slot);
    if (slot < 0 || !reachable(s, x, y, z) || this.world.get(x, y, z) !== CAMPFIRE_LIT) return;
    if (s.inv.slots[slot]?.id !== 'bottle_dirty') return;
    if (!(bodyDist(s, x, y, z) <= this.cfg.fire.boilRange)) return; // отсюда кипячение сразу бы сбросилось
    s.boil = { x, y, z, start: now, slot };
    this.io.send(s, { type: 'boil', state: 'start', x, y, z, dur: this.cfg.fire.boilTime });
  }

  // Получить бутылку: опустевшая ячейка (панель или рюкзак) — туда же, иначе куда влезет, не влезло — выпадает
  #give(s, slot, id) {
    if (isInt(slot) && slot >= 0 && slot < MAIN_END && !s.inv.slots[slot]) {
      s.inv.slots[slot] = { id, n: 1 };
      return;
    }
    if (addItem(s.inv, { id, n: 1 })) this.io.throwItems(s, [{ id, n: 1 }]);
  }

  // Где грязная бутылка: сначала prefer, потом любая ячейка (и сетка создания), потом «рука»; null — нет
  #findDirty(s, prefer) {
    const inv = s.inv;
    if (inv.slots[prefer]?.id === 'bottle_dirty') return prefer;
    const bag = bagCells(inv), i = inv.slots.findIndex((st, k) => st?.id === 'bottle_dirty' && (isCraft(k) || bag.includes(k)));
    if (i >= 0) return i;
    return inv.cursor?.id === 'bottle_dirty' ? 'cursor' : null;
  }

  // --- Команды хоста ---

  // /thirst вкл | выкл — жажда в выживании (хранится в level.json полем thirst)
  setThirst(s, arg) {
    const reply = (text) => this.io.send(s, { type: 'chat', system: true, text });
    if (!s.host) return reply('Менять это может только хост.');
    const word = (arg ?? '').trim().toLowerCase();
    const on = ON_WORDS.includes(word), off = OFF_WORDS.includes(word);
    if (!on && !off) {
      const now = this.world.thirst !== false ? 'включена' : 'выключена';
      return reply(`Жажда: /thirst вкл | выкл. Сейчас: ${now}${this.io.survival() ? '' : ' (в творчестве жажды нет)'}.`);
    }
    this.world.thirst = on;
    this.world.levelDirty = true;
    this.refreshAll();
    this.io.system(`${s.nick}: жажда ${on ? 'включена' : 'выключена'}`);
  }

  // /locate родник | шахта | биом — координаты ближайшего (ищет генератор мира: gen.locate(kind, x, z), gen.locateBiome)
  locate(s, arg) {
    const reply = (text) => this.io.send(s, { type: 'chat', system: true, text });
    if (!s.host) return reply('Искать может только хост.');
    const what = (arg ?? '').trim(), kind = LOCATE_KINDS[what.toLowerCase()], biome = kind ? -1 : findBiome(what);
    if (!kind && biome < 0) return reply('Поиск: /locate родник | шахта | название биома — ближайший к вам.');
    const gen = this.world.gen;
    if (typeof gen.locate !== 'function') return reply('Поиск недоступен.');
    if (biome > BIOME.HILLS && gen.land !== 2) return reply(`Биом «${BIOME_NAMES[biome]}» есть только в новых мирах, а этот создан раньше.`);
    const title = biome >= 0 ? `Биом «${BIOME_NAMES[biome]}»` : kind === 'spring' ? 'Ближайший родник' : 'Ближайшая заброшенная шахта';
    const none = biome >= 0 ? `Биом «${BIOME_NAMES[biome]}» поблизости не найден.` : kind === 'spring' ? 'Родник поблизости не найден.' : 'Заброшенная шахта поблизости не найдена.';
    const show = (r) => {
      // { x, y?, z } или [x, z] / [x, y, z]
      const p = Array.isArray(r) ? (r.length >= 3 ? { x: r[0], y: r[1], z: r[2] } : { x: r[0], z: r[1] }) : r;
      if (!p || !Number.isFinite(p.x) || !Number.isFinite(p.z)) return reply(none);
      const d = Math.round(Math.hypot(p.x - s.x, p.z - s.z));
      reply(`${title}: x ${Math.round(p.x)}${Number.isFinite(p.y) ? `, y ${Math.round(p.y)}` : ''}, z ${Math.round(p.z)} — ${d} ${plural(d, 'блок', 'блока', 'блоков')} от вас.`);
    };
    let r;
    try {
      r = biome >= 0 ? gen.locateBiome(biome, Math.floor(s.x), Math.floor(s.z)) : gen.locate(kind, Math.floor(s.x), Math.floor(s.z));
    } catch {
      return reply('Поиск не удался.');
    }
    if (r && typeof r.then === 'function') r.then(show, () => reply('Поиск не удался.'));
    else show(r);
  }

  // --- Тик ---

  tick(now, dt) {
    const step = Math.min(Math.max(dt, 0), 1); // после долгой паузы (сон компьютера) — не больше секунды разом
    const active = this.active;
    for (const s of this.sessions.values()) {
      if (!s.joined || !s.needs) continue;
      this.#motion(s, step);
      if (!active) this.#cure(s);
      else if (!s.respawnTimer) {
        for (const h of stepNeeds(s.needs, step, { sprint: s.sprint, desert: s.desert }, this.cfg)) {
          this.io.send(s, { type: 'harm', amount: h.amount, cause: h.cause, floor: h.floor });
        }
      }
      this.#sync(s);
      this.#tickUse(s, now);
      if (s.boil) this.#tickBoil(s, now);
    }
    this.#tickFires(now);
  }

  // Бег — по пройденному за окно (не в полёте); пустыня — по биому под ногами, раз в секунду
  #motion(s, dt) {
    s.runT += dt;
    if (s.runT >= RUN_WINDOW) {
      const v = s.runDist / s.runT;
      s.sprint = v > SPRINT_FROM * gearOf(s.inv).speed && (!s.fly || v < FLY_FROM); // сапоги и панцирь меняют и шаг, и бег
      s.runDist = s.runT = 0;
    }
    s.desertT -= dt;
    if (s.desertT <= 0) {
      s.desertT = DESERT_EVERY;
      s.desert = !!BIOMES[this.world.gen.column(Math.floor(s.x), Math.floor(s.z)).biome].dry;
    }
  }

  // Жажда не действует — отравления нет
  #cure(s) {
    s.needs.poison = 0;
    s.needs.poisonT = 0;
  }

  // needs — игроку, когда изменилось показанное (Math.ceil(th)), отравление началось/кончилось, сменилось on;
  // force — после питья и возрождения. fx — остальным, когда отравление началось или кончилось.
  #sync(s, force = false) {
    const p = packNeeds(s.needs), on = this.active, poison = s.needs.poison > 0, th = Math.ceil(p.th);
    const was = s.sentNeeds;
    if (force || !was || was.th !== th || was.on !== on || was.poison !== poison) {
      s.sentNeeds = { th, on, poison };
      this.io.send(s, { type: 'needs', th: p.th, ps: p.ps, on });
    }
    if (poison !== s.fxPoison) {
      s.fxPoison = poison;
      this.io.broadcast({ type: 'fx', id: s.id, poison }, s.id);
    }
  }

  // Поднята ли рука (пьёт) — тем, у кого загружен чанк игрока; не чаще раза в тик, сколько бы ни пришло
  // useStart/useStop. Начатое и брошенное на полпути (клиент замолчал) забываем.
  #tickUse(s, now) {
    const u = s.use;
    if (u) {
      const limit = (u.act === 'sip' ? this.cfg.drink.sipTime : this.cfg.drink.holdTime) * 1000 + USE_STALE;
      if (now - (u.act === 'sip' ? u.last : u.start) > limit) s.use = null;
    }
    const a = s.use ? 'drink' : null;
    if (a !== (s.actSent ?? null)) {
      s.actSent = a;
      this.io.broadcastAt(s.x, s.z, { type: 'act', id: s.id, a }, s.id);
    }
  }

  // Кипячение: вскипело — одна грязная бутылка становится чистой; погас, отошёл, бутылки нет — сброс
  #tickBoil(s, now) {
    const j = s.boil;
    const lit = this.world.get(j.x, j.y, j.z) === CAMPFIRE_LIT;
    let state = boilState(j, now, { lit, dist: bodyDist(s, j.x, j.y, j.z) }, this.cfg);
    if ((state === 'wait' || state === 'done') && this.#findDirty(s, j.slot) === null) state = 'item';
    if (state === 'wait') return;
    s.boil = null;
    if (state !== 'done') {
      this.io.send(s, { type: 'boil', state: 'cancel', reason: state });
      return;
    }
    const from = this.#findDirty(s, j.slot);
    take(s.inv, from, 1);
    this.#give(s, from, 'bottle_clean');
    this.io.sendInv(s);
    this.io.send(s, { type: 'boil', state: 'done' });
  }

  // Костры: время вышло — гаснет (блок campfire всем, у кого чанк загружен); сломанный или заменённый — забываем
  #tickFires(now) {
    for (const [key, f] of this.fires.list) {
      if (this.world.get(f.x, f.y, f.z) !== CAMPFIRE_LIT) {
        this.fires.list.delete(key);
        continue;
      }
      if (now < f.until || !this.world.set(f.x, f.y, f.z, CAMPFIRE)) continue;
      this.fires.list.delete(key);
      this.io.broadcastAt(f.x, f.z, { type: 'block', x: f.x, y: f.y, z: f.z, b: 'campfire' });
    }
  }
}

export { LIMIT_NOTICE_EVERY };
