// Единая система управления: какая клавиша или кнопка мыши за что отвечает. Клавиши по умолчанию записаны только
// здесь. Остальной код спрашивает действия по имени — match(событие), is(событие, действие), down(действие) —
// и берёт подписи для подсказок из label() и text().
//
// Клавиша — KeyboardEvent.code («KeyW», «F5»): место на клавиатуре, раскладка не важна. Кнопки мыши — «Mouse0»…«Mouse4»,
// колесо — «WheelUp» и «WheelDown». Левый и правый Shift (Ctrl, Alt) — одна клавиша. Сочетание — «Ctrl+KeyQ».

// Где действует клавиша: play — в мире, window — в окне инвентаря, text — в строке чата и полях меню.
// В разных местах одна и та же клавиша может значить разное, это не конфликт.
const action = (id, title, main = null, extra = null, ctx = 'play') => ({ id, title, keys: [main, extra], ctx });

export const GROUPS = [
  { title: 'Движение', actions: [
    action('forward', 'Вперёд', 'KeyW', 'ArrowUp'),
    action('back', 'Назад', 'KeyS', 'ArrowDown'),
    action('left', 'Влево', 'KeyA', 'ArrowLeft'),
    action('right', 'Вправо', 'KeyD', 'ArrowRight'),
    action('jump', 'Прыжок, подъём на уступ, полёт вверх', 'Space'),
    action('sneak', 'Присесть, в полёте — вниз', 'Shift'),
    action('sprint', 'Бег (держать)', 'Ctrl'),
    { ...action('fly', 'Взлёт и посадка'), empty: '2 × {jump}' }, // без своей клавиши — двойной прыжок
  ] },
  { title: 'Действия', actions: [
    action('attack', 'Атака, добыча блока', 'Mouse0'),
    action('use', 'Взаимодействие, поставить блок', 'Mouse2'),
    action('pick', 'Взять блок под прицелом', 'Mouse1'),
    action('drop', 'Выбросить предмет', 'KeyQ'),
    action('dropAll', 'Выбросить всю стопку', 'Ctrl+KeyQ'),
  ] },
  { title: 'Предметы', actions: [
    action('inventory', 'Инвентарь', 'KeyE'),
    ...Array.from({ length: 9 }, (_, i) => action(`slot${i + 1}`, `Ячейка ${i + 1}`, `Digit${i + 1}`)),
    action('slotNext', 'Следующая ячейка', 'WheelDown'),
    action('slotPrev', 'Предыдущая ячейка', 'WheelUp'),
  ] },
  { title: 'В окне инвентаря', actions: [
    action('invTake', 'Взять или положить стопку', 'Mouse0', null, 'window'),
    action('invHalf', 'Взять половину, положить одну штуку', 'Mouse2', null, 'window'),
    action('invMove', 'Быстро перенести (вместе с «взять»)', 'Shift', null, 'window'),
  ] },
  { title: 'Вид и меню', actions: [
    action('camera', 'Смена камеры', 'F5'),
    action('pause', 'Пауза, закрыть окно', 'Escape'),
    action('players', 'Список игроков (держать)', 'Tab'),
    action('map', 'Мини-карта', 'KeyM'),
    action('mapZoomIn', 'Карта ближе', 'Equal', 'NumpadAdd'),
    action('mapZoomOut', 'Карта дальше', 'Minus', 'NumpadSubtract'),
  ] },
  { title: 'Чат', actions: [
    action('chat', 'Открыть чат', 'KeyT', 'Enter'),
    action('chatSend', 'Отправить, подтвердить ввод', 'Enter', 'NumpadEnter', 'text'),
    action('chatClose', 'Закрыть чат', 'Escape', null, 'text'),
  ] },
  { title: 'Отладка', actions: [
    action('debug', 'Отладочный экран', 'F3'),
    action('caves', 'Пещеры на отладочном экране', 'F4'),
    action('caveKind', 'Пещеры: что искать', 'Alt+KeyB'),
    action('caveFind', 'Пещеры: найти', 'Alt+KeyN'),
    action('caveGo', 'Пещеры: перейти', 'Alt+KeyT'),
    action('mobs', 'Панель овец и врагов', 'F9'),
    action('sheepFace', 'Лицо ближайшей овцы', 'F7'),
    action('sheepFaceOff', 'Вернуть лицо овцы', 'Shift+F7'),
    action('sheepAnim', 'Анимация ближайшей овцы', 'F8'),
    action('sheepAnimOff', 'Вернуть анимацию овцы', 'Shift+F8'),
  ] },
];
export const ACTIONS = GROUPS.flatMap((g) => g.actions);
const BY_ID = new Map(ACTIONS.map((a) => [a.id, a]));

// --- Клавиши ---

const MODS = { Ctrl: 'ctrlKey', Alt: 'altKey', Shift: 'shiftKey' };
const SIDES = { Ctrl: ['ControlLeft', 'ControlRight'], Alt: ['AltLeft', 'AltRight'], Shift: ['ShiftLeft', 'ShiftRight'] };
const PULSE = 120; // мс: у колеса нет «зажато» — щелчок держит действие столько

const plain = (code) => code.replace(/^(Control|Alt|Shift|Meta)(Left|Right)$/, '$1').replace(/^Control$/, 'Ctrl');

// Клавиша или кнопка из события; null — событие без клавиши. У экранной клавиатуры телефона code пустой, есть только key
export function codeOf(e) {
  if (e.type === 'wheel') {
    const d = e.deltaY || e.deltaX; // с Shift Chrome прокручивает вбок
    return d > 0 ? 'WheelDown' : d < 0 ? 'WheelUp' : null;
  }
  if (/^(mouse|pointer|auxclick)/.test(e.type)) return e.button >= 0 ? `Mouse${e.button}` : null;
  const code = e.code || (e.key?.length > 1 ? e.key : '');
  return code && code !== 'Unidentified' ? plain(code) : null;
}

export const isModifier = (code) => code in MODS;

// Нажатие целиком, вместе с зажатыми Ctrl, Alt, Shift: «Ctrl+KeyQ»
export function comboOf(e) {
  const code = codeOf(e);
  return code && [...Object.keys(MODS).filter((m) => m !== code && e[MODS[m]]), code].join('+');
}

// Клавиша набирает или правит текст: в поле ввода она не должна управлять игрой
export const typesText = (code) =>
  !/^(Escape|Enter|NumpadEnter|Tab|F\d+|Insert|Page(Up|Down)|Pause|ScrollLock|ContextMenu|Mouse[1-4])$/.test(code ?? '');
// Этой клавишей браузер сам отправляет форму
export const submitsForm = (e) => /^(Numpad)?Enter$/.test(codeOf(e) ?? '');

const LABELS = {
  Space: 'Пробел', Escape: 'Esc', Delete: 'Del', Insert: 'Ins', PageUp: 'Page Up', PageDown: 'Page Down',
  CapsLock: 'Caps Lock', NumLock: 'Num Lock', ScrollLock: 'Scroll Lock', ContextMenu: 'Меню',
  ArrowUp: '↑', ArrowDown: '↓', ArrowLeft: '←', ArrowRight: '→',
  Minus: '−', Equal: '=', BracketLeft: '[', BracketRight: ']', Backslash: '\\', IntlBackslash: '\\', Semicolon: ';',
  Quote: "'", Backquote: '`', Comma: ',', Period: '.', Slash: '/',
  NumpadAdd: 'Num +', NumpadSubtract: 'Num −', NumpadMultiply: 'Num *', NumpadDivide: 'Num /', NumpadDecimal: 'Num .',
  NumpadEnter: 'Num Enter',
  Mouse0: 'ЛКМ', Mouse1: 'СКМ', Mouse2: 'ПКМ', Mouse3: 'Мышь 4', Mouse4: 'Мышь 5',
  WheelUp: 'Колесо вверх', WheelDown: 'Колесо вниз',
};
// На ячейках панели место есть только для двух-трёх знаков
const SHORT = { Space: 'Пр', Shift: '⇧', Mouse3: 'М4', Mouse4: 'М5', WheelUp: 'К↑', WheelDown: 'К↓' };

// Подпись клавиши: «Ctrl + Q», «Пробел», «ПКМ»
export function keyLabel(key, short = false) {
  return key.split('+').map((code) => {
    const name = LABELS[code] ?? code.replace(/^(Key|Digit)/, '').replace(/^Numpad/, 'Num ');
    return short ? (SHORT[code] ?? name.replace(/^Num /, 'N')) : name;
  }).join(short ? '+' : ' + ');
}

// Почему эту клавишу нельзя назначить действию; null — можно
export function refusal(id, key) {
  if (/Meta/.test(key)) return 'Клавишу Windows занимает сама система. Выберите другую.';
  const code = key.split('+').at(-1);
  if (BY_ID.get(id).ctx === 'text' && (/^(Mouse|Wheel)/.test(code) || (typesText(code) && !/^(Ctrl|Alt)\+/.test(key)))) {
    return 'Здесь набирают текст. Подойдёт клавиша, которая его не вводит: Enter, Esc, Tab, F1–F12.';
  }
  return null;
}

// --- Назначения ---

const same = (a, b) => a[0] === b[0] && a[1] === b[1];
// Ровно две клавиши — основная и запасная, без повторов; пустое место — в конце
const pair = (keys) => {
  const list = [...new Set(keys.filter(Boolean))];
  return [list[0] ?? null, list[1] ?? null];
};
const KEY = /^((Ctrl|Alt|Shift)\+){0,3}[A-Z][A-Za-z0-9]{0,23}$/;

// Сохранённые назначения (из настроек, возможно, испорченные) → только верные и отличные от обычных
export function normalizeBinds(raw) {
  const out = {};
  if (!raw || typeof raw !== 'object') return out;
  for (const a of ACTIONS) {
    if (!Object.hasOwn(raw, a.id) || !Array.isArray(raw[a.id])) continue;
    const keys = pair(raw[a.id].slice(0, 2).map((k) => (typeof k === 'string' && KEY.test(k) && !refusal(a.id, k) ? k : null)));
    if (!same(keys, a.keys)) out[a.id] = keys;
  }
  return out;
}

export class Binds {
  constructor(saved = null) {
    this.pressed = new Set(); // зажатые сейчас клавиши и кнопки (физические: ShiftLeft и ShiftRight — разные)
    this.pulses = new Map();  // щелчок колеса → до какого времени он «зажат»
    this.load(saved);
  }

  load(saved) {
    const own = normalizeBinds(saved);
    // Своё назначение важнее чужого обычного: новая версия игры могла занять эту клавишу под новое действие
    const taken = new Set(Object.entries(own).flatMap(([id, keys]) => keys.filter(Boolean).map((k) => `${BY_ID.get(id).ctx} ${k}`)));
    this.map = new Map(ACTIONS.map((a) => [a.id, own[a.id] ?? pair(a.keys.filter((k) => !taken.has(`${a.ctx} ${k}`)))]));
  }

  // Для настроек: только то, что отличается от обычного
  save() {
    return Object.fromEntries(ACTIONS.filter((a) => this.changed(a.id)).map((a) => [a.id, [...this.map.get(a.id)]]));
  }

  keys(id) {
    return this.map.get(id);
  }

  changed(id) {
    return !same(this.map.get(id), BY_ID.get(id).keys);
  }

  // Действия этого нажатия. Точное сочетание важнее одиночной клавиши (Ctrl+Q — вся стопка, а не один предмет),
  // но одиночная работает и с зажатым Ctrl: на бегу можно прыгать, бить и менять предмет
  match(e, ctx = 'play') {
    const code = codeOf(e);
    if (!code) return [];
    let best = [], most = -1;
    for (const a of ACTIONS) {
      if (a.ctx !== ctx) continue;
      for (const key of this.map.get(a.id)) {
        const parts = key?.split('+');
        if (parts?.pop() !== code || !parts.every((m) => e[MODS[m]])) continue;
        if (parts.length > most) [best, most] = [[], parts.length];
        if (parts.length === most) best.push(a.id);
      }
    }
    return best;
  }

  is(e, id) {
    return this.match(e, BY_ID.get(id).ctx).includes(id);
  }

  // Подписаться на нажатия: клавиши, кнопки мыши, колесо. fn(действия, событие)
  listen(target, fn, { ctx = 'play', ...opt } = {}) {
    const on = (e) => {
      const acts = e.repeat ? [] : this.match(e, ctx);
      if (acts.length) fn(acts, e);
    };
    for (const type of ['keydown', 'mousedown', 'wheel']) target.addEventListener(type, on, { ...opt, passive: false });
  }

  // Следить за зажатыми клавишами — по ним отвечает down()
  watch(target, opt = {}) {
    const on = { ...opt, capture: true, passive: true };
    // Отпускание Shift, Ctrl и Alt система иногда теряет, но в каждом событии есть их настоящее состояние
    const sync = (e) => { for (const m in MODS) if (!e[MODS[m]]) for (const side of SIDES[m]) this.pressed.delete(side); };
    const down = (code) => (e) => { sync(e); this.pressed.add(code(e)); };
    const up = (code) => (e) => { sync(e); this.pressed.delete(code(e)); };
    const key = (e) => e.code, button = (e) => `Mouse${e.button}`;
    target.addEventListener('keydown', down(key), on);
    target.addEventListener('keyup', up(key), on);
    target.addEventListener('mousedown', down(button), on);
    target.addEventListener('mouseup', up(button), on);
    target.addEventListener('wheel', (e) => { const code = codeOf(e); if (code) this.pulses.set(code, performance.now() + PULSE); }, on);
    target.addEventListener('blur', (e) => { if (e.target === target) this.pressed.clear(); }, on); // ушёл фокус окна, а не поля
  }

  // Зажата ли сейчас клавиша действия
  down(id) {
    const on = (code) => (SIDES[code] ?? [code]).some((c) => this.pressed.has(c)) || this.pulses.get(code) > performance.now();
    return this.map.get(id).some((key) => key?.split('+').every(on));
  }

  // --- Подписи ---

  label(id, short = false) {
    const key = this.map.get(id)[0];
    if (key) return keyLabel(key, short);
    const { empty } = BY_ID.get(id);
    return empty ? this.text(empty) : short ? '' : 'не назначено';
  }

  // Подсказка с текущими клавишами: «{use} пустой бутылкой по воде» → «ПКМ пустой бутылкой по воде»
  text(template) {
    return template.replace(/\{(\w+)(:short)?\}/g, (_, id, short) => this.label(id, !!short));
  }

  // Обновить подсказки на странице: у элементов с data-keys="шаблон"
  fill(root) {
    for (const el of root.querySelectorAll('[data-keys]')) el.textContent = this.text(el.dataset.keys);
  }

  // --- Переназначение ---

  // У какого другого действия (в том же месте игры) уже стоит эта клавиша
  owner(id, key) {
    const { ctx } = BY_ID.get(id);
    return ACTIONS.find((a) => a.id !== id && a.ctx === ctx && this.map.get(a.id).includes(key)) ?? null;
  }

  // Назначить клавишу. Занятая меняется местами: прежний владелец получает то, что стояло здесь
  assign(id, slot, key) {
    const mine = this.map.get(id);
    const old = mine[slot];
    if (old === key) return;
    const other = this.owner(id, key);
    if (other) this.map.set(other.id, pair(this.map.get(other.id).map((k) => (k === key ? old : k))));
    // Клавиша уже стоит у этого же действия — просто меняем основную и запасную
    this.map.set(id, pair(mine.map((k, i) => (i === slot ? key : k === key ? old : k))));
  }

  clear(id, slot) {
    this.map.set(id, pair(this.map.get(id).map((k, i) => (i === slot ? null : k))));
  }

  reset() {
    this.load(null);
  }
}
