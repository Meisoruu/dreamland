// Захват курсора: окно закрыли — мышь сразу управляет камерой; пауза — только по Esc.
import { test, beforeEach, afterEach, mock } from 'node:test';
import assert from 'node:assert/strict';
import { Input } from '../game/js/input.js';

let doc, canvas, input, requests;
const saved = {};

function change(el) {
  doc.pointerLockElement = el;
  doc.dispatchEvent(new Event('pointerlockchange'));
}

beforeEach(() => {
  mock.timers.enable({ apis: ['setTimeout'] });
  for (const k of ['document', 'window']) saved[k] = globalThis[k];
  requests = 0;
  doc = new EventTarget();
  doc.pointerLockElement = null;
  doc.getElementById = () => null;
  doc.exitPointerLock = () => {}; // событие придёт позже — его шлёт сам тест
  globalThis.document = doc;
  globalThis.window = new EventTarget();
  canvas = new EventTarget();
  canvas.requestPointerLock = () => { requests++; };
  input = new Input({ canvas, isTouch: false });
  input.enabled = true;
  input.lock();
  change(canvas);
  assert.equal(input.locked, true);
  requests = 0;
});

afterEach(() => {
  input.dispose();
  mock.timers.reset();
  Object.assign(globalThis, saved);
});

const openWindow = () => { input.enabled = false; input.release(); input.unlock(); };
const closeWindow = () => { input.enabled = true; input.lock(); };

test('окно открыли и сразу закрыли: захват просим без задержки и без паузы', () => {
  openWindow();
  change(null);
  closeWindow();
  assert.equal(requests, 1);
  change(canvas);
  assert.equal(input.locked, true);
  assert.deepEqual(input.consumeActions(), []);
});

test('окно закрыли раньше, чем курсор отпустился: захват возвращается, паузы нет', () => {
  openWindow();
  closeWindow();
  assert.equal(requests, 0);
  change(null);
  assert.equal(requests, 1);
  assert.deepEqual(input.consumeActions(), []);
});

test('окно открыли, пока захват был в пути: курсор снова свободен', () => {
  openWindow();
  change(null);
  closeWindow();
  openWindow();
  let exits = 0;
  doc.exitPointerLock = () => { exits++; };
  change(canvas);
  assert.equal(exits, 1);
});

test('Esc: пауза, а захват после «Продолжить» ждёт, пока браузер его разрешит', () => {
  change(null);
  assert.deepEqual(input.consumeActions(), ['pause']);
  openWindow();
  closeWindow();
  assert.equal(requests, 0);
  mock.timers.tick(1301);
  // performance.now() настоящий: таймер сработал раньше срока и должен перезавестись, а не потеряться
  assert.equal(requests, 0);
  input.lastEsc = -1e9;
  mock.timers.tick(1301);
  assert.equal(requests, 1);
});
