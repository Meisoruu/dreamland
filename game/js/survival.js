// Жажда, отравление, вода и костёр — чистые правила без three и DOM (проверяются в Node).
// Считает их сервер (он же сохраняет), клиент только показывает шкалы и применяет урон к своему здоровью.
// Все числа — в config.js (SURVIVAL); cfg — тот же объект или его копия с изменениями (для проверок).
//
// Состояние игрока (needs): { thirst — жажда 0…max (дробная, убывает плавно), poison — секунд отравления
// осталось (0 — здоров), thirstT / poisonT — сколько секунд накоплено до следующего урона }.
// Урон (harm) — { cause: 'thirst' | 'poison', amount, floor }: снять amount половинок сердца, но не ниже floor.

import { SURVIVAL } from './config.js';
import { WATER, SPRING_WATER, isLiquid } from './blocks.js';

const clamp = (v, a, b) => (v < a ? a : v > b ? b : v);
const round1 = (v) => Math.round(v * 10) / 10;

// Копия настроек с изменениями: survivalConfig({ thirst: { secondsPerUnit: 1 } }) — для проверок и сервера
export function survivalConfig(over = {}, base = SURVIVAL) {
  const out = {};
  for (const [k, v] of Object.entries(base)) {
    const o = over?.[k];
    if (v && typeof v === 'object' && !Array.isArray(v)) out[k] = survivalConfig(o ?? {}, v);
    else out[k] = o !== undefined ? o : v;
  }
  return out;
}

export function createNeeds(cfg = SURVIVAL) {
  return { thirst: cfg.thirst.max, poison: 0, thirstT: 0, poisonT: 0 };
}

// Сколько единиц жажды уходит в секунду
export function thirstRate({ sprint = false, desert = false, poisoned = false } = {}, cfg = SURVIVAL) {
  let k = 1;
  if (sprint) k *= cfg.thirst.sprint;
  if (desert) k *= cfg.thirst.desert;
  if (poisoned) k *= cfg.thirst.poisoned;
  return k / cfg.thirst.secondsPerUnit;
}

// Шаг времени dt (с). ctx: { sprint, desert } — бежит ли игрок, в пустыне ли он.
// Возвращает уроны, которые надо нанести за этот шаг (обычно пусто).
export function stepNeeds(n, dt, ctx = {}, cfg = SURVIVAL) {
  const out = [];
  if (!(dt > 0)) return out;
  const poisoned = n.poison > 0;
  n.thirst = Math.max(0, n.thirst - thirstRate({ ...ctx, poisoned }, cfg) * dt);
  if (n.thirst <= 0) {
    n.thirstT += dt;
    while (n.thirstT >= cfg.thirst.damageEvery) {
      n.thirstT -= cfg.thirst.damageEvery;
      out.push({ cause: 'thirst', amount: cfg.thirst.damage, floor: cfg.thirst.damageFloor });
    }
  } else n.thirstT = 0;
  if (poisoned) {
    const step = Math.min(dt, n.poison); // урон — только пока отравление действует
    n.poison = Math.max(0, n.poison - dt);
    n.poisonT += step;
    while (n.poisonT >= cfg.poison.damageEvery - 1e-9) {
      n.poisonT -= cfg.poison.damageEvery;
      out.push({ cause: 'poison', amount: cfg.poison.damage, floor: cfg.poison.damageFloor });
    }
    if (n.poison <= 0) n.poisonT = 0;
  }
  return out;
}

// Отравиться: действие — снова полное (не складывается); ритм урона не сбивается
export function poisonNeeds(n, cfg = SURVIVAL) {
  if (n.poison <= 0) n.poisonT = 0;
  n.poison = cfg.poison.duration;
}

function gain(n, units, cfg) {
  n.thirst = clamp(n.thirst + units, 0, cfg.thirst.max);
  if (n.thirst > 0) n.thirstT = 0;
}

// Выпить бутылку: kind — 'clean' | 'dirty'. random() — 0…1 (сервер передаёт свой). → { poisoned }
export function drinkBottle(n, kind, random = Math.random, cfg = SURVIVAL) {
  gain(n, cfg.drink.bottleGain, cfg);
  if (kind === 'dirty' && random() < cfg.poison.chanceBottle) {
    poisonNeeds(n, cfg);
    return { poisoned: true };
  }
  return { poisoned: false };
}

// Глоток прямо из воды: water — 'spring' (безопасно), 'fresh' (может отравить), 'salt' (сушит). → { poisoned }
export function sipWater(n, water, random = Math.random, cfg = SURVIVAL) {
  if (water === 'salt') {
    gain(n, cfg.drink.saltSipGain, cfg);
    return { poisoned: false };
  }
  gain(n, cfg.drink.sipGain, cfg);
  if (water === 'fresh' && random() < cfg.poison.chanceSip) {
    poisonNeeds(n, cfg);
    return { poisoned: true };
  }
  return { poisoned: false };
}

// Какая вода в блоке: 'spring' | 'fresh' | 'salt' | null (не вода). col — столбец генератора (worldgen
// column(x, z)): обычная вода над океанским дном материка (cont < 0) — морская.
export function waterKind(blockId, col = null) {
  if (blockId === SPRING_WATER) return 'spring';
  if (!isLiquid(blockId)) return null;
  return blockId === WATER && col && col.cont < 0 ? 'salt' : 'fresh';
}
// Что окажется в бутылке, набранной из этой воды: родник — чистая, любая другая — грязная
export const bottleFrom = (blockId) => (blockId === SPRING_WATER ? 'bottle_clean' : isLiquid(blockId) ? 'bottle_dirty' : null);

// Урон без смерти: снять amount, но не ниже floor (уже ниже — не трогать)
export function applyHarm(hp, amount, floor) {
  if (hp <= floor) return hp;
  return Math.max(floor, hp - amount);
}

// Восстановление здоровья: множитель скорости (1 — как обычно, 0 — не восстанавливается).
// active — жажда включена (выживание и /thirst вкл); thirst — значение с сервера
// Урон от падения с высоты blocks: с cfg.fall.height блоков и дальше растёт с каждым блоком.
// 0.01 — запас: ноги стоят на 0.0001 выше блока
export function fallDamage(blocks, cfg = SURVIVAL) {
  return Math.max(0, Math.floor(blocks + 0.01) - cfg.fall.height + 1) * cfg.fall.damage;
}

export function regenFactor(thirst, active, cfg = SURVIVAL) {
  if (!active) return 1;
  if (thirst <= 0) return 0;
  return thirst / cfg.thirst.max > cfg.thirst.regenFull ? 1 : cfg.thirst.regenSlow;
}

// Шкала жажды: 10 капель 'full' | 'half' | 'empty' (половинка = 1 единица). Показываем с округлением вверх:
// первая половинка пропадает, когда ушла целая единица.
export function thirstIcons(thirst, cfg = SURVIVAL) {
  const units = Math.ceil(clamp(thirst, 0, cfg.thirst.max) - 1e-6);
  return Array.from({ length: cfg.thirst.max / 2 }, (_, i) => {
    const v = units - i * 2;
    return v >= 2 ? 'full' : v === 1 ? 'half' : 'empty';
  });
}

// Сохранение и сеть: { th, ps } с одним знаком после запятой
export function packNeeds(n) {
  return { th: round1(n.thirst), ps: round1(n.poison) };
}
// Из сохранения или сети → проверенное состояние (в старых сохранениях нет — полная шкала, здоров)
export function unpackNeeds(raw, cfg = SURVIVAL) {
  const n = createNeeds(cfg);
  if (raw && typeof raw === 'object') {
    if (Number.isFinite(raw.th)) n.thirst = clamp(raw.th, 0, cfg.thirst.max);
    if (Number.isFinite(raw.ps)) n.poison = clamp(raw.ps, 0, cfg.poison.duration);
  }
  return n;
}

// --- Костёр ---
// fire: { until } — когда погаснет (мс, часы сервера). Подбросить топливо на seconds секунд:
// горит — запас прибавляется, нет — начинается с now; всего не больше maxBurn.
export function addFuel(fire, now, seconds, cfg = SURVIVAL) {
  const from = Math.max(now, fire.until ?? 0);
  fire.until = Math.min(now + cfg.fire.maxBurn * 1000, from + seconds * 1000);
  return fire;
}

// Кипячение: job { start (мс) }; lit — костёр ещё горит; dist — от игрока до середины костра (блоки).
// → 'done' | 'wait' | 'fire' (погас — сброс) | 'far' (отошёл — сброс)
export function boilState(job, now, { lit, dist }, cfg = SURVIVAL) {
  if (!lit) return 'fire';
  if (!(dist <= cfg.fire.boilRange)) return 'far';
  return now - job.start >= cfg.fire.boilTime * 1000 ? 'done' : 'wait';
}

// Удерживание принято сервером? started — когда началось (мс), need — сколько нужно (с)
export function heldLongEnough(started, now, need, cfg = SURVIVAL) {
  return now - started >= need * 1000 * cfg.drink.slack - cfg.drink.lag;
}
