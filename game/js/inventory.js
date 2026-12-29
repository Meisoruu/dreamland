// Инвентарь игрока — чистая логика (сервер решает, клиент применяет то же самое сразу, чтобы окно
// отзывалось без задержки, а потом сверяется с ответом сервера).
//
// Ячейки: 0–8 — панель быстрого доступа, 9–35 — рюкзак (3 ряда по 9), 36–39 — сетка создания 2×2,
// 40 — результат создания, 41–44 — снаряжение (голова, тело, ноги, ступни; gear.js), 45–53 — карманы: они есть,
// только пока надеты штаны с карманами.
// cursor — стопка «в руке» (взята из ячейки и ещё не положена).

import { ITEMS, isItem, maxStack, craftResult, RECIPES } from './items.js';
import { abilities, POCKETS } from './gear.js';

export const HOTBAR = 9;
export const MAIN_START = 9, MAIN_END = 36;
export const CRAFT_START = 36, CRAFT_END = 40;
export const RESULT = 40;
export const ARMOR_START = 41, ARMOR_END = 45;
export const POCKET_START = 45, POCKET_END = POCKET_START + POCKETS;
export const SLOTS = POCKET_END;
export const CHEST_POCKETS = 64; // в окне сундука с 36 идут ячейки сундука, поэтому карманы — отсюда

export const isCraft = (i) => i >= CRAFT_START && i < CRAFT_END;
export const isArmor = (i) => i >= ARMOR_START && i < ARMOR_END;
export const isPocket = (i) => i >= POCKET_START && i < POCKET_END;
const range = (a, b) => Array.from({ length: b - a }, (_, k) => a + k);
const MAIN = range(0, MAIN_END), WITH_POCKETS = [...MAIN, ...range(POCKET_START, POCKET_END)];

// Надетое — [голова, тело, ноги, ступни], id или null — и что оно даёт (gear.js)
export const wornItems = (inv) => [0, 1, 2, 3].map((k) => inv?.slots[ARMOR_START + k]?.id ?? null);
export const gearOf = (inv) => abilities(wornItems(inv));
// Ячейки, где лежат вещи: панель, рюкзак и карманы, если они есть
export const bagCells = (inv) => (gearOf(inv).pockets ? WITH_POCKETS : MAIN);
export const countItem = (inv, id) => bagCells(inv).reduce((n, i) => n + (inv.slots[i]?.id === id ? inv.slots[i].n : 0), 0);

export function createInventory() {
  return { slots: new Array(SLOTS).fill(null), cursor: null };
}

const clone = (st) => (st ? { id: st.id, n: st.n, ...(st.d ? { d: st.d } : {}) } : null);
const sameKind = (a, b) => a && b && a.id === b.id && maxStack(a.id) > 1;

// Стопка из сохранения или сети → проверенная (или null)
export function cleanStack(raw) {
  if (Array.isArray(raw)) raw = { id: raw[0], n: raw[1], d: raw[2] };
  if (!raw || !isItem(raw.id)) return null;
  const n = Math.floor(Number(raw.n));
  if (!(n >= 1)) return null;
  const st = { id: raw.id, n: Math.min(n, maxStack(raw.id)) };
  const uses = ITEMS[raw.id].tool?.uses;
  const d = Math.floor(Number(raw.d) || 0);
  if (uses && d > 0) st.d = Math.min(d, uses - 1);
  return st;
}

// Сохранение/сеть: компактно — [[id, n, d?] | 0, …] и cursor
export function packInventory(inv) {
  const pack = (st) => (st ? (st.d ? [st.id, st.n, st.d] : [st.id, st.n]) : 0);
  return { s: inv.slots.map(pack), c: pack(inv.cursor) };
}
export function unpackInventory(raw) {
  const inv = createInventory();
  if (!raw || !Array.isArray(raw.s)) return inv;
  for (let i = 0; i < SLOTS && i < raw.s.length; i++) {
    const st = i === RESULT ? null : cleanStack(raw.s[i]);
    if (!isArmor(i) || fits(st, i)) inv.slots[i] = st;
  }
  inv.cursor = cleanStack(raw.c);
  updateResult(inv);
  return inv;
}

export function updateResult(inv) {
  inv.slots[RESULT] = craftResult(inv.slots.slice(CRAFT_START, CRAFT_END));
}

// --- Снаряжение ---

const fits = (st, i) => !!st && ITEMS[st.id].wear === i - ARMOR_START;

// Место i займёт next (null — вещь сняли). Карманы пропадают — всё из них уходит в рюкзак; не помещается —
// false, и ничего не меняется. extra — снятая вещь, если она тоже должна лечь в рюкзак
function changeWorn(inv, i, next, extra = null) {
  const worn = wornItems(inv);
  worn[i - ARMOR_START] = next?.id ?? null;
  const moving = extra ? [extra] : [];
  const lose = gearOf(inv).pockets && !abilities(worn).pockets;
  if (lose) for (let k = POCKET_START; k < POCKET_END; k++) if (inv.slots[k]) moving.push(inv.slots[k]);
  const test = { slots: inv.slots.map(clone) };
  for (const st of moving) if (addItem(test, st, MAIN)) return false;
  test.slots[i] = next;
  if (lose) test.slots.fill(null, POCKET_START, POCKET_END);
  test.slots.forEach((st, k) => { inv.slots[k] = st; });
  return true;
}

// Надеть вещь из ячейки from (из панели — взаимодействием); что было надето — на её место
export function equip(inv, from) {
  const st = inv.slots[from];
  if (!(from >= 0 && (from < MAIN_END || isPocket(from))) || !st || ITEMS[st.id].wear === undefined) return false;
  const i = ARMOR_START + ITEMS[st.id].wear, old = inv.slots[i];
  if (!changeWorn(inv, i, st)) return false;
  inv.slots[from] = old;
  return true;
}

// Положить стопку в рюкзак: сначала дополнить такие же, потом пустые (панель, рюкзак, карманы).
// Возвращает, сколько не влезло. Стопка st не меняется.
export function addItem(inv, st, order = null) {
  let left = st.n;
  const max = maxStack(st.id);
  const cells = order ?? bagCells(inv);
  if (max > 1) {
    for (const i of cells) {
      const s = inv.slots[i];
      if (left && s && s.id === st.id && s.n < max) {
        const k = Math.min(left, max - s.n);
        s.n += k;
        left -= k;
      }
    }
  }
  for (const i of cells) {
    if (left && !inv.slots[i]) {
      const k = Math.min(left, max);
      inv.slots[i] = { ...clone(st), n: k };
      left -= k;
    }
  }
  return left;
}

// Сколько такой стопки поместится (без изменений)
export function roomFor(inv, id) {
  const max = maxStack(id);
  let room = 0;
  for (const i of bagCells(inv)) {
    const s = inv.slots[i];
    if (!s) room += max;
    else if (s.id === id && max > 1) room += max - s.n;
  }
  return room;
}

// Забрать из создания: результат уходит, из каждой занятой клетки сетки — по одной штуке
function consumeCraft(inv) {
  for (let i = CRAFT_START; i < CRAFT_END; i++) {
    const s = inv.slots[i];
    if (s && --s.n <= 0) inv.slots[i] = null;
  }
  updateResult(inv);
}

// Щелчок по ячейке. button: 'left' — вся стопка, 'right' — половина / по одной.
// Возвращает true, если что-то изменилось.
export function click(inv, i, button = 'left') {
  if (!(Number.isInteger(i) && i >= 0 && i < SLOTS)) return false;
  const cur = inv.cursor;
  if (i === RESULT) {
    const r = inv.slots[RESULT];
    if (!r) return false;
    if (!cur) inv.cursor = { ...r };
    else if (sameKind(cur, r) && cur.n + r.n <= maxStack(r.id)) cur.n += r.n;
    else return false;
    consumeCraft(inv);
    return true;
  }
  if (isPocket(i) && !gearOf(inv).pockets) return false;
  const s = inv.slots[i];
  if (isArmor(i)) { // снять, надеть или поменять на такую же
    if ((!cur && !s) || (cur && !fits(cur, i)) || !changeWorn(inv, i, cur)) return false;
    inv.cursor = s;
    return true;
  }
  let changed = true;
  if (button === 'right') {
    if (!cur && s) {
      const half = Math.ceil(s.n / 2);
      inv.cursor = { ...clone(s), n: half };
      s.n -= half;
      if (!s.n) inv.slots[i] = null;
    } else if (cur && !s) {
      inv.slots[i] = { ...clone(cur), n: 1 };
      if (--cur.n <= 0) inv.cursor = null;
    } else if (cur && sameKind(cur, s) && s.n < maxStack(s.id)) {
      s.n++;
      if (--cur.n <= 0) inv.cursor = null;
    } else if (cur && s && !sameKind(cur, s)) {
      inv.slots[i] = cur;
      inv.cursor = s;
    } else changed = false;
  } else if (!cur && s) {
    inv.cursor = s;
    inv.slots[i] = null;
  } else if (cur && !s) {
    inv.slots[i] = cur;
    inv.cursor = null;
  } else if (cur && sameKind(cur, s)) {
    const k = Math.min(cur.n, maxStack(s.id) - s.n);
    if (!k) changed = false;
    s.n += k;
    cur.n -= k;
    if (!cur.n) inv.cursor = null;
  } else if (cur && s) {
    inv.slots[i] = cur;
    inv.cursor = s;
  } else changed = false;
  if (changed && isCraft(i)) updateResult(inv);
  return changed;
}

// Shift + щелчок: быстро перенести. Панель ↔ рюкзак, сетка → рюкзак, результат → создать сколько влезет;
// снаряжение — на свободное место на персонаже, надетое — в рюкзак.
export function quickMove(inv, i) {
  if (!(Number.isInteger(i) && i >= 0 && i < SLOTS)) return false;
  if (i === RESULT) {
    let made = 0;
    for (let guard = 0; guard < 64; guard++) {
      const r = inv.slots[RESULT];
      if (!r || roomFor(inv, r.id) < r.n) break;
      addItem(inv, r);
      consumeCraft(inv);
      made++;
    }
    return made > 0;
  }
  const s = inv.slots[i];
  if (!s) return false;
  if (isArmor(i)) return changeWorn(inv, i, null, s);
  const all = bagCells(inv);
  if (isPocket(i) && !gearOf(inv).pockets) return false;
  if (!isCraft(i) && ITEMS[s.id].wear !== undefined && !inv.slots[ARMOR_START + ITEMS[s.id].wear]) return equip(inv, i);
  const order = i < HOTBAR ? all.filter((k) => k >= HOTBAR) : i < MAIN_END ? MAIN.slice(0, HOTBAR) : isPocket(i) ? MAIN : all;
  inv.slots[i] = null;
  const left = addItem(inv, s, order);
  if (left) inv.slots[i] = { ...s, n: left };
  if (isCraft(i)) updateResult(inv);
  return left !== s.n;
}

// Окно закрыто: сетка создания и «рука» — обратно в рюкзак. Возвращает то, что не влезло (выбросить).
export function closeWindow(inv) {
  const out = [];
  const back = (st) => {
    if (!st) return;
    const left = addItem(inv, st);
    if (left) out.push({ ...st, n: left });
  };
  back(inv.cursor);
  inv.cursor = null;
  for (let i = CRAFT_START; i < CRAFT_END; i++) {
    const s = inv.slots[i];
    inv.slots[i] = null;
    back(s);
  }
  updateResult(inv);
  return out;
}

// Взять count штук из ячейки (или из «руки», i = 'cursor'). Возвращает стопку или null.
export function take(inv, i, count) {
  const s = i === 'cursor' ? inv.cursor : inv.slots[i];
  if (!s || i === RESULT || count < 1) return null;
  const k = Math.min(count, s.n);
  const out = { ...clone(s), n: k };
  s.n -= k;
  if (!s.n) {
    if (i === 'cursor') inv.cursor = null;
    else inv.slots[i] = null;
  }
  if (isCraft(i)) updateResult(inv);
  return out;
}

// Износ инструмента в ячейке: true — инструмент сломался (ячейка опустела)
export function wear(inv, i) {
  const s = inv.slots[i];
  const uses = s && ITEMS[s.id]?.tool?.uses;
  if (!uses) return false;
  s.d = (s.d ?? 0) + 1;
  if (s.d >= uses) {
    inv.slots[i] = null;
    return true;
  }
  return false;
}

// Творческий режим: в «руку» — полная стопка предмета
export function creativePick(inv, id) {
  if (!isItem(id)) return false;
  inv.cursor = { id, n: maxStack(id) };
  return true;
}

// Творческий режим: в ячейку slot (панель или рюкзак) — полная стопка предмета
export function creativeSet(inv, slot, id) {
  if (!isItem(id) || !(Number.isInteger(slot) && slot >= 0 && slot < MAIN_END)) return false;
  inv.slots[slot] = { id, n: maxStack(id) };
  return true;
}

// Творческий режим и пустая панель — заполнить её блоками (как было до инвентаря). true — заполнили.
export function fillCreativeBar(inv, ids) {
  if (inv.slots.slice(0, HOTBAR).some(Boolean)) return false;
  ids.slice(0, HOTBAR).forEach((id, i) => { inv.slots[i] = { id, n: maxStack(id) }; });
  return true;
}

// Одно действие игрока над инвентарём (его же применяет сервер) → true, если изменилось.
// a: { op: 'click', slot, button } | { op: 'shift', slot } | { op: 'close' } | { op: 'creative', id }
//    | { op: 'creativeSet', slot, id } | { op: 'use', slot } (поставил блок) | { op: 'wear', slot } (износ)
//    | { op: 'equip', slot } (надеть) | { op: 'drop', slot, all }
// creative — разрешён ли творческий режим. Для 'close' и 'drop' то, что надо выбросить, кладётся в a.out.
export function apply(inv, a, creative = false) {
  switch (a?.op) {
    case 'click': return click(inv, a.slot, a.button === 'right' ? 'right' : 'left');
    case 'shift': return quickMove(inv, a.slot);
    case 'close': a.out = closeWindow(inv); return true;
    case 'creative': return creative && creativePick(inv, a.id);
    case 'creativeSet': return creative && creativeSet(inv, a.slot, a.id);
    case 'use': {
      if (creative) return false; // в творческом блоки не тратятся
      return !!take(inv, a.slot, 1);
    }
    case 'wear': return !creative && wear(inv, a.slot);
    case 'equip': return equip(inv, a.slot);
    case 'drop': {
      const from = a.slot === 'cursor' ? 'cursor' : a.slot;
      const st = from === 'cursor' ? inv.cursor : inv.slots[from];
      if (!st || (isArmor(from) && !changeWorn(inv, from, null))) return false;
      if (isArmor(from)) a.out = [st];
      else a.out = [take(inv, from, a.all ? st.n : 1)];
      return true;
    }
    default: return false;
  }
}

export { RECIPES };
