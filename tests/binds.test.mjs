// Управление: все клавиши — в binds.js, их можно поменять, занятые меняются местами, назначения переживают перезапуск.
/* global window, document */
import { test, beforeEach, afterEach } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { ACTIONS, Binds, codeOf, comboOf, keyLabel, normalizeBinds, refusal, typesText } from '../game/js/binds.js';
import { normalizeSettings } from '../game/js/settings.js';
import { Input } from '../game/js/input.js';

const key = (code, mods = {}) => ({ type: 'keydown', code, ...mods });
const ctrl = { ctrlKey: true }, shift = { shiftKey: true }, alt = { altKey: true };
const mouse = (button, mods = {}) => ({ type: 'mousedown', button, ...mods });

test('у каждого действия своё имя, и в одном месте игры клавиши по умолчанию не повторяются', () => {
  assert.equal(new Set(ACTIONS.map((a) => a.id)).size, ACTIONS.length);
  const seen = new Set();
  for (const a of ACTIONS) for (const k of a.keys.filter(Boolean)) {
    assert.ok(!seen.has(`${a.ctx} ${k}`), `${a.id}: ${k} уже занята`);
    seen.add(`${a.ctx} ${k}`);
  }
  for (const id of ['forward', 'back', 'left', 'right', 'jump', 'sneak', 'sprint', 'attack', 'use', 'inventory', 'camera', 'chat', 'pause'])
    assert.ok(ACTIONS.some((a) => a.id === id), id);
  const b = new Binds();
  assert.deepEqual([b.keys('sprint')[0], b.keys('camera')[0], b.keys('attack')[0], b.keys('use')[0]], ['Ctrl', 'F5', 'Mouse0', 'Mouse2']);
});

test('нажатие → действие: точное сочетание важнее одиночной клавиши, а на бегу с Ctrl остальные клавиши работают', () => {
  const b = new Binds();
  assert.deepEqual(b.match(key('KeyQ')), ['drop']);
  assert.deepEqual(b.match(key('KeyQ', ctrl)), ['dropAll']);
  assert.deepEqual(b.match(key('KeyW', ctrl)), ['forward']);
  assert.deepEqual(b.match(key('Space', ctrl)), ['jump']);
  assert.deepEqual(b.match(mouse(0, ctrl)), ['attack']);
  assert.deepEqual(b.match(key('F7')), ['sheepFace']);
  assert.deepEqual(b.match(key('F7', shift)), ['sheepFaceOff']);
  assert.deepEqual(b.match(key('KeyT', alt)), ['caveGo']);
  assert.deepEqual(b.match(key('ControlRight', ctrl)), ['sprint']);
  assert.deepEqual(b.match(key('ShiftLeft', shift)), ['sneak']);
  assert.deepEqual(b.match({ type: 'wheel', deltaY: 100 }), ['slotNext']);
  assert.deepEqual(b.match({ type: 'wheel', deltaY: 0, deltaX: -100, ...shift }), ['slotPrev'], 'с Shift Chrome прокручивает вбок');
  assert.deepEqual(b.match(key('KeyZ')), []);
  // Окно инвентаря и строка чата — отдельные места: там те же клавиши значат своё
  assert.deepEqual(b.match(mouse(2), 'window'), ['invHalf']);
  assert.ok(b.is(key('Enter'), 'chatSend') && b.is(key('Enter'), 'chat'));
  // Экранная клавиатура телефона присылает только key
  assert.ok(b.is({ type: 'keydown', code: '', key: 'Enter' }, 'chatSend'));
  assert.equal(codeOf({ type: 'keydown', code: '', key: 'ц' }), null);
});

test('занятая клавиша меняется местами, основная и запасная — тоже; сброс возвращает обычные', () => {
  const b = new Binds();
  assert.equal(b.owner('camera', 'KeyE').id, 'inventory');
  b.assign('camera', 0, 'KeyE');
  assert.deepEqual([b.keys('camera')[0], b.keys('inventory')[0]], ['KeyE', 'F5']);
  assert.deepEqual(b.match(key('F5')), ['inventory']);
  b.assign('forward', 0, 'ArrowUp'); // запасная того же действия
  assert.deepEqual(b.keys('forward'), ['ArrowUp', 'KeyW']);
  b.assign('jump', 1, 'KeyQ'); // пустое место: прежний владелец остаётся без клавиши
  assert.deepEqual([b.keys('jump'), b.keys('drop')], [['Space', 'KeyQ'], [null, null]]);
  assert.equal(b.label('drop'), 'не назначено');
  assert.deepEqual(b.keys('dropAll'), ['Ctrl+KeyQ', null], 'сочетание — другая клавиша');
  assert.equal(b.owner('invTake', 'Mouse0'), null, 'атака в мире не мешает окну инвентаря');
  b.clear('jump', 0);
  assert.deepEqual(b.keys('jump'), ['KeyQ', null], 'запасная становится основной');
  b.reset();
  assert.deepEqual(b.save(), {});
  assert.deepEqual(b.keys('camera'), ['F5', null]);
});

test('назначения сохраняются в настройках: только изменённые, испорченные отбрасываются', () => {
  const b = new Binds();
  b.assign('attack', 0, 'KeyF');
  b.assign('sprint', 0, 'Mouse4');
  const stored = JSON.parse(JSON.stringify(normalizeSettings({ nick: 'А', binds: b.save() }, false))).binds;
  assert.deepEqual(stored, { attack: ['KeyF', null], sprint: ['Mouse4', null] });
  const again = new Binds(stored);
  assert.deepEqual(again.match(key('KeyF')), ['attack']);
  assert.deepEqual(again.match(mouse(0)), []);
  assert.deepEqual(normalizeSettings({ nick: 'А' }, false).binds, {}, 'настройки прежних версий');
  assert.deepEqual(normalizeBinds({ jump: 'KeyX', use: [1, {}], нет: ['KeyA'], sneak: ['Shift', null], chatSend: ['KeyA'], map: ['MetaLeft'] }),
    { use: [null, null], chatSend: [null, null], map: [null, null] });
  for (const bad of [null, 5, 'x', []]) assert.deepEqual(normalizeBinds(bad), {});
  // Своя клавиша важнее обычной у другого действия
  assert.deepEqual(new Binds({ jump: ['F5', null] }).keys('camera'), [null, null]);
});

test('подписи клавиш и подсказки меняются вместе с назначением', () => {
  assert.deepEqual(['Mouse0', 'Mouse2', 'Ctrl+KeyQ', 'Digit5', 'Numpad5', 'Space', 'WheelUp', 'F5'].map((k) => keyLabel(k)),
    ['ЛКМ', 'ПКМ', 'Ctrl + Q', '5', 'Num 5', 'Пробел', 'Колесо вверх', 'F5']);
  assert.deepEqual(['Digit5', 'Numpad5', 'Space', 'Shift+Digit1'].map((k) => keyLabel(k, true)), ['5', 'N5', 'Пр', '⇧+1']);
  const b = new Binds();
  assert.equal(b.text('{use} по костру'), 'ПКМ по костру');
  assert.equal(b.text('{fly} — взлёт, {sneak} — вниз'), '2 × Пробел — взлёт, Shift — вниз');
  b.assign('use', 0, 'KeyR');
  b.assign('fly', 0, 'KeyG');
  assert.equal(b.text('{use} по костру, {fly}'), 'R по костру, G');
  const el = { dataset: { keys: '{slot1:short}' } };
  b.assign('slot1', 0, 'Numpad1');
  b.fill({ querySelectorAll: () => [el] });
  assert.equal(el.textContent, 'N1');
});

test('в чате не назначить буквы и мышь, нигде — клавишу Windows', () => {
  assert.ok(refusal('chatSend', 'KeyA') && refusal('chatClose', 'Mouse1') && refusal('jump', 'Meta'));
  assert.equal(refusal('chatSend', 'Ctrl+KeyS'), null);
  assert.equal(refusal('chatClose', 'F2'), null);
  assert.equal(refusal('jump', 'KeyA'), null);
  assert.ok(typesText('KeyE') && typesText('Backspace') && !typesText('Escape') && !typesText('F3'));
  assert.equal(comboOf(key('KeyQ', { ...ctrl, ...shift })), 'Ctrl+Shift+KeyQ');
  assert.equal(comboOf(key('ShiftRight', shift)), 'Shift');
});

// --- Весь ввод — через назначения ---

test('в коде игры нет прописанных клавиш, кроме binds.js', () => {
  const dir = path.join(path.dirname(fileURLToPath(import.meta.url)), '../game/js');
  // Esc: отпускание курсора браузером (input.js) и отмена ввода клавиши (controls-ui.js)
  const allowed = { 'input.js': ["'Escape'"], 'controls-ui.js': ["'Escape'"] };
  for (const f of fs.readdirSync(dir).filter((f) => f.endsWith('.js') && f !== 'binds.js')) {
    const code = fs.readFileSync(path.join(dir, f), 'utf8').replace(/^\s*\/\/.*$|\s\/\/ .*$/gm, '');
    const found = code.match(/'(Key[A-Z]|Digit\d|F\d{1,2}|Escape|Enter|Space|Tab|(Shift|Control|Alt)(Left|Right)|Arrow\w+)'|\be\w*\.(ctrlKey|shiftKey|altKey|keyCode|key ===)|\.button === [0-4]|[«> '](F[3-9]|ПКМ|ЛКМ|СКМ)\b/g) ?? [];
    const extra = found.filter((x) => !allowed[f]?.includes(x) && !(f === 'input.js' && x === 'e.ctrlKey')); // Ctrl + колесо — масштаб страницы
    assert.deepEqual(extra, [], f);
  }
});

// --- Input: клавиши → движение и действия ---

let canvas, input, binds;
const saved = {};
const send = (type, props, target = window) => {
  const e = Object.assign(new Event(type, { cancelable: true }), { ctrlKey: down.has('ControlLeft'), shiftKey: down.has('ShiftLeft'), ...props });
  if (target !== window) window.dispatchEvent(Object.assign(new Event(type), props)); // захват на окне видит событие раньше
  target.dispatchEvent(e);
  return e;
};
const down = new Set();
const press = (code, props = {}) => { down.add(code); return send('keydown', { code, ...props }); };
const lift = (code) => { down.delete(code); return send('keyup', { code }); };
const state = () => { input.update(1 / 60); return [input.forward, input.strafe, input.sprint]; };

beforeEach(() => {
  for (const k of ['document', 'window']) saved[k] = globalThis[k];
  const doc = new EventTarget();
  doc.pointerLockElement = null;
  doc.getElementById = () => null;
  doc.exitPointerLock = () => {};
  globalThis.document = doc;
  globalThis.window = new EventTarget();
  down.clear();
  canvas = new EventTarget();
  canvas.requestPointerLock = () => {};
  binds = new Binds();
  binds.watch(window);
  input = new Input({ canvas, isTouch: false, binds });
  input.enabled = true;
  input.lock();
  doc.pointerLockElement = canvas;
  doc.dispatchEvent(new Event('pointerlockchange'));
});
afterEach(() => {
  input.dispose();
  Object.assign(globalThis, saved);
});

test('бег: пока зажат Ctrl и игрок идёт — в любую сторону; отпустил — снова шаг', () => {
  press('ControlLeft');
  assert.deepEqual(state(), [0, 0, false], 'стоит на месте');
  press('KeyW');
  assert.deepEqual(state(), [1, 0, true]);
  input.cancelSprint(); // упёрся в стену
  assert.deepEqual(state(), [1, 0, true], 'Ctrl всё ещё зажат');
  press('KeyD');
  lift('KeyW');
  assert.deepEqual(state(), [0, 1, true]);
  lift('ControlLeft');
  assert.deepEqual(state(), [0, 1, false]);
});

test('двойное «вперёд» тоже бег — пока клавиша зажата и до первой стены', () => {
  press('KeyW');
  lift('KeyW');
  press('KeyW');
  assert.deepEqual(state(), [1, 0, true]);
  input.cancelSprint();
  assert.deepEqual(state(), [1, 0, false]);
});

test('переназначенные клавиши и кнопки мыши работают, старые — нет', () => {
  binds.assign('sprint', 0, 'Mouse4');
  binds.assign('forward', 0, 'KeyI');
  binds.assign('attack', 0, 'KeyF');
  binds.assign('jump', 0, 'WheelUp');
  press('KeyI');
  send('mousedown', { button: 4 }, canvas);
  assert.deepEqual(state(), [1, 0, true]);
  send('mouseup', { button: 4 });
  assert.deepEqual(state(), [1, 0, false]);
  lift('KeyI');
  press('KeyW');
  assert.deepEqual(state(), [0, 0, false]);
  input.consumeActions();
  press('KeyF');
  assert.deepEqual(input.consumeActions(), ['hit']);
  state();
  assert.equal(input.attack, true);
  lift('KeyF');
  state();
  assert.equal(input.attack, false);
  send('mousedown', { button: 0 }, canvas);
  assert.deepEqual(input.consumeActions(), []);
  send('wheel', { deltaY: -100 });
  state();
  assert.equal(input.jump, true, 'щелчок колеса — короткое нажатие');
});

test('мышь: атака и взаимодействие держатся, пока зажата своя кнопка; взаимодействие повторяется', () => {
  send('mousedown', { button: 0 }, canvas);
  send('mousedown', { button: 2 }, canvas);
  assert.deepEqual(input.consumeActions(), ['hit', 'place']);
  send('mouseup', { button: 0 });
  for (let t = 0; t < 0.3; t += 0.05) input.update(0.05);
  assert.deepEqual([input.attack, input.use], [false, true], 'отпустили только левую');
  assert.deepEqual(input.consumeActions(), ['placeRepeat']);
  send('mouseup', { button: 2 });
  input.update(0.3);
  assert.deepEqual([input.use, input.consumeActions()], [false, []]);
});

test('игровые клавиши не доходят до браузера, повтор удержания не повторяет действие', () => {
  assert.equal(press('F5').defaultPrevented, true); // иначе браузер обновил бы страницу
  assert.deepEqual(input.consumeActions(), ['camera']);
  press('F5', { repeat: true });
  assert.deepEqual(input.consumeActions(), []);
  assert.equal(press('F12').defaultPrevented, false);
  assert.equal(send('wheel', { deltaY: 100, ctrlKey: true }).defaultPrevented, true);
  assert.deepEqual(input.consumeActions(), ['slotNext']);
  // Окно открыли с зажатой W: после закрытия игрок идёт дальше, а в самом окне — стоит
  press('KeyW');
  input.enabled = false;
  assert.deepEqual(state(), [0, 0, false]);
  input.enabled = true;
  assert.deepEqual(state(), [1, 0, false]);
  window.dispatchEvent(new Event('blur'));
  assert.deepEqual(state(), [0, 0, false], 'окно потеряло фокус');
});

test('Esc, назначенный другому действию, выполняет его, а не паузу', () => {
  binds.assign('inventory', 0, 'Escape');
  document.pointerLockElement = null;
  document.dispatchEvent(new Event('pointerlockchange'));
  assert.deepEqual(input.consumeActions(), ['inventory']);
  press('KeyE'); // досталась паузе при обмене
  assert.deepEqual(input.consumeActions(), ['pause']);
});
