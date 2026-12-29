// ПКМ в выживании (и касание на телефоне): набрать воду, подбросить топливо в костёр, кипятить, пить из
// бутылки и глотками прямо из воды. Чистая логика без three и DOM (проверяется в Node): что выбрать по
// предмету в руке и цели, что и когда послать серверу. Решает сервер — клиент только просит и показывает.
// Здесь же — лечение с учётом жажды и отправка своего здоровья серверу.

import { SURVIVAL } from './config.js';
import { CAMPFIRE_LIT, isCampfire, WORKBENCH, FURNACE } from './blocks.js';
import { drinkOf, fuelTime } from './items.js';
import { isGear } from './gear.js';
import { regenFactor, thirstIcons } from './survival.js';

// Подсказки над панелью, когда действие не получится
export const HINTS = {
  unlit: 'Костёр не горит — подбросьте топливо',
  noWater: 'Наведите прицел на воду, чтобы набрать её в бутылку',
};

// Кипячение сброшено (сообщение boil cancel): почему
export const BOIL_CANCEL = {
  fire: 'Костёр погас — кипячение сброшено',
  far: 'Отошли от костра — кипячение сброшено',
  item: 'Бутылки с грязной водой больше нет в ячейке — кипячение сброшено',
};
export const boilCancelText = (reason) => BOIL_CANCEL[reason] ?? 'Кипячение сброшено';

// Что сделает ПКМ. held — предмет в руке (id или null — пустая рука); target — блок под прицелом
// { x, y, z, block } или null (world.raycast); water — первый блок воды по лучу до твёрдого блока
// (world.raycastWater) или null. → { kind, … }:
//   'fuel' | 'boil' | 'fill' (+ x, y, z, block) — сразу по нажатию (только первому, не по повтору);
//   'drink' | 'sip' (+ x, y, z воды) — удержанием; 'hint' (+ text) — не получится, подсказать;
//   'equip' — надеть снаряжение из руки; 'place' — как раньше: поставить блок из руки (не блок — ничего)
export function chooseUse(held, target, water) {
  if (target?.block === WORKBENCH || target?.block === FURNACE) return { kind: 'station', station: target.block === WORKBENCH ? 'workbench' : 'furnace', x: target.x, y: target.y, z: target.z };
  if (target && isCampfire(target.block)) {
    const at = { x: target.x, y: target.y, z: target.z, block: target.block };
    if (fuelTime(held) > 0) return { kind: 'fuel', ...at };
    if (held === 'bottle_dirty') return target.block === CAMPFIRE_LIT ? { kind: 'boil', ...at } : { kind: 'hint', text: HINTS.unlit };
  }
  if (held === 'bottle') return water ? { kind: 'fill', x: water.x, y: water.y, z: water.z, block: water.block } : { kind: 'hint', text: HINTS.noWater };
  if (drinkOf(held)) return { kind: 'drink' };
  if (held === null && water) return { kind: 'sip', x: water.x, y: water.y, z: water.z, block: water.block };
  return { kind: isGear(held) ? 'equip' : 'place' };
}

const INSTANT = new Set(['fill', 'fuel', 'boil']);
const GULP_FIRST = 0.2;  // с от начала питья — первый глоток (звук), дальше…
const GULP_EVERY = 0.4;  // …через столько
const WAIT_ACK = 2;      // с: допил бутылку, а ответа сервера нет — дальше не ждём

// Нажатия и удержание ПКМ. send(msg) — серверу; seq() — следующий номер действия с инвентарём (общий
// счётчик игры: ack из ответа inv сверит всё сразу); on — что показать и сыграть:
//   place() — поставить блок (как раньше); hint(text); used(choice) — ушло fill | fuel | boil;
//   equip() — надеть вещь из руки; start(kind) — начал пить ('drink' | 'sip'); stop() — бросил; gulp() — глоток из бутылки (звук);
//   drank() — допил бутылку; sip(x, y, z) — глоток из воды
export class UseControl {
  constructor({ send, seq, on = {}, cfg = SURVIVAL }) {
    this.send = send;
    this.seq = seq;
    this.on = on;
    this.cfg = cfg;
    this.first = null; // что выбрало первое нажатие этого удержания
    this.cur = null;   // начатое: { kind: 'drink', slot, t, gulps } | { kind: 'sip', slot, x, y, z, t }
    this.wait = null;  // допил: { seq, t } — следующую бутылку только после ответа сервера
    this.acked = 0;    // номер последнего действия, учтённого сервером
  }

  // Нажатие (repeat — повтор при удержании, раз в 0.25 с). ctx — { held, slot, target, water }.
  // Повтор только ставит блоки, и то если удержание с этого и началось: подбросил дров — дальше не строит;
  // набрать, подбросить, кипятить — только первым нажатием
  press(ctx, repeat = false) {
    const c = chooseUse(ctx.held, ctx.target, ctx.water);
    if (repeat) {
      if (c.kind === 'place' && this.first === 'place') this.on.place?.();
      return c;
    }
    this.first = c.kind;
    if (INSTANT.has(c.kind)) {
      // Инвентарь не предсказываем: что получилось, скажет ответ сервера (inv с ack)
      this.send({ type: 'use', act: c.kind, x: c.x, y: c.y, z: c.z, slot: ctx.slot, seq: this.seq() });
      this.on.used?.(c);
    } else if (c.kind === 'station') this.on.station?.(c);
    else if (c.kind === 'hint') this.on.hint?.(c.text);
    else if (c.kind === 'equip') this.on.equip?.();
    else if (c.kind === 'place') this.on.place?.();
    return c;
  }

  // Каждый кадр: ctx — пока ПКМ (на телефоне — кнопка «Пить») зажата и игра идёт, иначе null.
  // Бутылка в руке — useStart drink, через holdTime — use drink; пустая рука и вода в прицеле —
  // useStart sip, каждые sipTime — use sip (другой блок воды — новый useStart); бросил — useStop
  hold(dt, ctx) {
    if (this.wait) {
      this.wait.t += dt;
      if (this.acked >= this.wait.seq || this.wait.t > WAIT_ACK) this.wait = null;
    }
    const c = ctx ? chooseUse(ctx.held, ctx.target, ctx.water) : null;
    if (!c || (c.kind !== 'drink' && c.kind !== 'sip') || (c.kind === 'drink' && this.wait)) return this.stop();
    const d = this.cfg.drink;
    let cur = this.cur;
    const same = cur && cur.kind === c.kind && cur.slot === ctx.slot
      && (c.kind === 'drink' || (cur.x === c.x && cur.y === c.y && cur.z === c.z));
    if (!same) {
      cur = this.cur = c.kind === 'drink'
        ? { kind: 'drink', slot: ctx.slot, t: 0, gulps: 0 }
        : { kind: 'sip', slot: ctx.slot, x: c.x, y: c.y, z: c.z, t: 0 };
      this.send(c.kind === 'drink'
        ? { type: 'useStart', act: 'drink', slot: ctx.slot }
        : { type: 'useStart', act: 'sip', x: c.x, y: c.y, z: c.z, slot: ctx.slot });
      this.on.start?.(cur.kind);
      return;
    }
    cur.t += dt;
    if (cur.kind === 'drink') {
      while (cur.t >= GULP_FIRST + cur.gulps * GULP_EVERY && GULP_FIRST + cur.gulps * GULP_EVERY < d.holdTime) {
        cur.gulps++;
        this.on.gulp?.();
      }
      if (cur.t < d.holdTime) return;
      const seq = this.seq();
      this.send({ type: 'use', act: 'drink', slot: cur.slot, seq });
      this.cur = null; // сервер сам забывает начатое после use
      this.wait = { seq, t: 0 };
      this.on.drank?.();
      return;
    }
    if (cur.t < d.sipTime) return;
    cur.t -= d.sipTime;
    this.send({ type: 'use', act: 'sip', x: cur.x, y: cur.y, z: cur.z });
    this.on.sip?.(cur.x, cur.y, cur.z);
  }

  // Отпустил, сменил ячейку, открыл инвентарь, пауза — сервер забывает начатое
  stop() {
    if (!this.cur) return;
    this.cur = null;
    this.send({ type: 'useStop' });
    this.on.stop?.();
  }

  // Ответ сервера (inv): учтены действия до номера ack включительно
  ack(n) {
    if (n > this.acked) this.acked = n;
  }

  // Переподключение: номера действий заново, начатое на сервере уже забыто
  reset() {
    const had = this.cur;
    this.cur = this.wait = this.first = null;
    this.acked = 0;
    if (had) this.on.stop?.();
  }

  get drinking() {
    return this.cur?.kind === 'drink';
  }
}

// --- Здоровье ---

export const REGEN_AFTER = 5; // с без урона — и здоровье начинает восстанавливаться…
export const REGEN_EVERY = 4; // …на половинку сердца раз в столько секунд (при жажде — медленнее)

// Шаг лечения. r — { t } накопитель (живёт между вызовами); o — { max, sinceHurt, thirst, active }:
// active — жажда действует (выживание и /thirst вкл), thirst — значение с сервера. → новое здоровье
export function regenStep(r, dt, hp, { max = 20, sinceHurt, thirst, active }, cfg = SURVIVAL) {
  if (hp >= max || !(sinceHurt > REGEN_AFTER)) return hp;
  r.t += dt * regenFactor(thirst, active, cfg);
  if (r.t < REGEN_EVERY) return hp;
  r.t = 0;
  return hp + 1;
}

export const HP_SEND_EVERY = 0.5; // с: своё здоровье серверу — не чаще (≈2 раза в секунду)

// Своё здоровье — серверу (он запоминает и сохраняет): после каждого изменения, но не чаще раза в every
// секунд; последнее значение уходит всегда. sent — что сервер уже знает (из welcome)
export class HpSync {
  constructor(sent = 20, every = HP_SEND_EVERY) {
    this.sent = sent;
    this.value = sent;
    this.every = every;
    this.wait = 0;
  }

  // now — отправить без ожидания (возрождение)
  set(v, now = false) {
    this.value = v;
    if (now) this.wait = 0;
  }

  // Каждый кадр: число, которое отправить сейчас, или null
  tick(dt) {
    if (this.wait > 0) this.wait -= dt;
    if (this.value === this.sent || this.wait > 0) return null;
    this.sent = this.value;
    this.wait = this.every;
    return this.sent;
  }
}

// Капли жажды слева направо: шкала справа от середины убывает к середине — зеркально сердцам
export const thirstRow = (thirst, cfg = SURVIVAL) => thirstIcons(thirst, cfg).reverse();
