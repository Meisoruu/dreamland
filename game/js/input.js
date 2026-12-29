// Управление: клавиатура и мышь на компьютере, джойстик и кнопки на телефоне.
// Какая клавиша что делает, знает binds.js — здесь только действия.
// Наружу отдаёт состояние (forward, strafe, jump, sneak, sprint, attack — «копаю», use — «держу взаимодействие»: пить),
// повороты взгляда и действия. Взаимодействие: сразу 'place', при удержании — повтор 'placeRepeat' раз в 0.25 с.

import { Binds } from './binds.js';

const MOUSE_SENS = 0.0024; // радиан на пиксель
const DRAG_SENS = 0.005;   // при перетаскивании мышью без захвата курсора
const TOUCH_SENS = 0.006;
const JOY_RADIUS = 50;     // радиус джойстика в пикселях
const DOUBLE_TAP = 300;    // мс между двумя нажатиями: «вперёд» — бег, «прыжок» — взлёт и посадка
const REPEAT = 0.25;       // с: повтор установки при удержании
const HOLD = 0.35;         // с: удержание пальца, после которого начинается добыча
const TAP_TIME = 0.25;     // с: короче — это касание (ставим блок)
const ESC_COOLDOWN = 1300; // мс: столько после Esc браузер отказывает в захвате курсора (у Chromium — 1.25 с)
const TAP_MOVE = 12;       // px: палец сдвинулся больше — это поворот камеры, а не касание
const ESC = { type: 'keydown', code: 'Escape' };
// Действия мыши без захвата курсора: щелчок это или поворот камеры, видно только при отпускании
const TAPS = { attack: 'hit', use: 'place', pick: 'pick' };
const HOLD_ONLY = new Set(['back', 'left', 'right', 'sneak', 'sprint', 'players']); // их читает update(), разового действия нет

// Палец остаётся «привязан» к элементу, даже если ушёл за его край
function capture(el, e) {
  try {
    el.setPointerCapture(e.pointerId);
  } catch {
    // указатель уже отпущен — управление работает и без захвата
  }
}

export class Input {
  constructor({ canvas, isTouch, sensitivity = 1, binds = null }) {
    this.canvas = canvas;
    this.sens = sensitivity; // множитель чувствительности из настроек
    this.isTouch = isTouch;
    this.enabled = false;

    this.forward = 0;
    this.strafe = 0;
    this.jump = false;
    this.sneak = false;
    this.sprint = false;

    this.lookX = 0;
    this.lookY = 0;
    this.actions = [];

    this.locked = false;
    this.lockFails = 0;
    this.lockPending = false; // просьба о захвате ещё обрабатывается — не повторяем
    this.lockWorked = false;  // захват хоть раз удался
    this.wantLock = false;    // игре нужен курсор (между lock() и unlock())
    this.unlocking = false;   // курсор отпускаем сами (окно, чат), а не игрок клавишей Esc
    this.lockTimer = 0;       // отложенный захват после Esc
    this.lastEsc = -1e9;
    this.drag = null;    // перетаскивание мышью без захвата курсора
    this.held = null;    // зажатое взаимодействие: 'place' (повторяется)
    this.attack = false; // зажата атака (или палец удерживается) — добыча блока под прицелом
    this.use = false;    // зажато взаимодействие (на телефоне — кнопка «Пить»): пить из бутылки или из воды
    this.heldT = 0;
    this.runTap = -1e9;  // время прошлого нажатия «вперёд»
    this.doubleRun = false; // бег двойным нажатием «вперёд» — пока эта клавиша зажата

    this.joy = null;     // палец на джойстике
    this.look = null;    // палец, которым крутят камеру
    this.jumpBtn = false;
    this.downBtn = false; // кнопка «вниз» в полёте на телефоне
    this.jumpTap = -1e9;  // время прошлого нажатия прыжка (двойной — полёт)
    this.tab = false;    // список игроков: клавиша зажата (на телефоне — кнопка)

    this.el = {
      area: document.getElementById('touch-area'),
      joystick: document.getElementById('joystick'),
      knob: document.getElementById('joystick-knob'),
      jump: document.getElementById('btn-jump'),
      fly: document.getElementById('btn-fly'),
      down: document.getElementById('btn-down'),
      players: document.getElementById('btn-players'),
      pause: document.getElementById('btn-pause'),
      inv: document.getElementById('btn-inv'),
      sneak: document.getElementById('btn-sneak'),
      drink: document.getElementById('btn-drink'),
    };

    // Все обработчики снимаются одним abort() в dispose()
    this.ac = new AbortController();
    this.binds = binds ?? new Binds();
    if (!binds) this.binds.watch(window, { signal: this.ac.signal }); // общие назначения отслеживает main.js
    if (isTouch) this.#bindTouch();
    else this.#bindDesktop();
    window.addEventListener('blur', () => this.release(), { signal: this.ac.signal });
  }

  // Захват курсора здесь не работает вовсе — тогда камера крутится перетаскиванием мыши.
  // Если захват хоть раз сработал, запасной режим не включается никогда: отказы при частых
  // кликах или сразу после Esc (браузер ждёт ~1 с) — временные.
  get lockUnavailable() {
    if (!('requestPointerLock' in this.canvas)) return true;
    return !this.lockWorked && this.lockFails >= 3;
  }

  lock() {
    if (this.isTouch || this.lockUnavailable) return;
    this.wantLock = true;
    clearTimeout(this.lockTimer);
    // Курсор ещё отпускается или просьба уже в пути — дальше решит pointerlockchange
    if (this.locked || this.lockPending) return;
    // Пауза нужна только после Esc. Если курсор отпустила сама игра (инвентарь, чат), захват возможен сразу
    const wait = this.lastEsc + ESC_COOLDOWN - performance.now();
    if (wait > 0) {
      this.lockTimer = setTimeout(() => { if (this.wantLock && this.enabled) this.lock(); }, wait);
      return;
    }
    this.lockPending = true;
    const failed = () => {
      this.lockPending = false;
      if (!this.lockWorked) this.lockFails++;
    };
    try {
      const r = this.canvas.requestPointerLock();
      if (r && r.then) r.then(() => { this.lockPending = false; }, failed);
      else setTimeout(() => { this.lockPending = false; }, 1000); // старые версии без Promise
    } catch {
      failed();
    }
  }

  unlock() {
    this.wantLock = false;
    clearTimeout(this.lockTimer);
    if (document.pointerLockElement !== this.canvas) return;
    this.unlocking = true;
    document.exitPointerLock();
  }

  // Повороты взгляда с прошлого кадра (в радианах)
  consumeLook() {
    const r = [this.lookX, this.lookY];
    this.lookX = this.lookY = 0;
    return r;
  }

  consumeActions() {
    const a = this.actions;
    this.actions = [];
    return a;
  }

  // Сбрасывает зажатые клавиши и пальцы (пауза, потеря фокуса)
  release() {
    this.doubleRun = false;
    this.drag = null;
    this.held = null;
    this.jumpBtn = false;
    this.downBtn = false;
    this.tab = false;
    this.attack = false;
    this.use = false;
    this.runTap = this.jumpTap = -1e9;
    this.el.drink?.classList.remove('held');
    this.#endJoystick();
    this.look = null;
  }

  // Пересчёт состояния раз в кадр: движение и повтор действий при удержании
  update(dt = 0) {
    if (!this.enabled) {
      this.forward = this.strafe = 0;
      this.jump = this.sneak = this.sprint = false;
      return;
    }
    const on = (a) => !this.isTouch && this.binds.down(a);
    if (!this.isTouch) {
      if (!on('attack')) this.attack = false;
      if (!on('use')) {
        this.use = false;
        this.held = null;
      }
      this.tab = on('players');
    }
    if (this.held) {
      this.heldT += dt;
      if (this.heldT >= REPEAT) {
        this.heldT -= REPEAT;
        this.actions.push(`${this.held}Repeat`); // повтор: игра отличает его от нажатия (набрать воду — только нажатием)
      }
    }
    const look = this.look;
    if (look) {
      look.t += dt;
      if (!look.breaking && look.t >= HOLD && look.moved < TAP_MOVE) {
        look.breaking = true; // долгое касание — копаем, пока палец не отпустят
        this.attack = true;
      }
    }
    if (this.joy) {
      this.forward = this.joy.f;
      this.strafe = this.joy.s;
      this.sprint = this.joy.mag > 0.95; // джойстик до упора — бег
    } else {
      this.forward = Number(on('forward')) - Number(on('back'));
      this.strafe = Number(on('right')) - Number(on('left'));
      if (!on('forward')) this.doubleRun = false;
      // Бег — пока зажата его клавиша, в любую сторону; двойное «вперёд» — только вперёд
      this.sprint = (on('sprint') && (this.forward !== 0 || this.strafe !== 0)) || (this.doubleRun && this.forward > 0);
    }
    this.jump = on('jump') || this.jumpBtn;
    this.sneak = on('sneak') || this.downBtn || this.sneakToggle;
    if (this.sneak && !this.joy) this.doubleRun = false;
  }

  // Упёрся в стену: бег двойным нажатием кончается, а зажатой клавишей — продолжается
  cancelSprint() {
    this.doubleRun = false;
  }

  // --- Компьютер ---

  #bindDesktop() {
    const opt = { signal: this.ac.signal };
    const c = this.canvas;

    document.addEventListener('pointerlockchange', () => {
      const now = document.pointerLockElement === c;
      const own = this.unlocking;
      const lost = this.locked && !now && !own;
      if (!now) this.unlocking = false;
      this.locked = now;
      this.lockPending = false;
      if (now) {
        this.lockWorked = true;
        this.lockFails = 0;
        this.drag = null; // если до этого крутили перетаскиванием
        if (!this.wantLock) this.unlock(); // пока ждали захвата, открылось окно
      } else if (own && this.wantLock && this.enabled) this.lock(); // окно закрыли раньше, чем курсор отпустился
      if (lost) {
        this.lastEsc = performance.now();
        if (this.enabled) this.#escape();
      }
    }, opt);
    document.addEventListener('pointerlockerror', () => {
      this.lockPending = false;
      if (!this.lockWorked) this.lockFails++;
    }, opt);

    window.addEventListener('keydown', (e) => {
      if (!this.enabled) return;
      const acts = this.binds.match(e);
      if (!acts.length) return;
      // Иначе буква попадёт в строку чата, F5 обновит страницу, Tab уведёт фокус, а пробел её прокрутит
      e.preventDefault();
      if (!e.repeat) this.#press(acts);
    }, opt);

    c.addEventListener('mousedown', (e) => {
      if (!this.enabled) return;
      if (!this.locked && !this.lockUnavailable) {
        this.lock(); // первый клик захватывает курсор
        return;
      }
      if (e.button) e.preventDefault(); // средняя кнопка — без автопрокрутки
      const acts = this.binds.match(e);
      if (this.locked) {
        this.#press(acts);
        return;
      }
      this.#press(acts.filter((a) => !TAPS[a]));
      this.drag = { x: e.clientX, y: e.clientY, moved: 0, button: e.button, taps: acts.filter((a) => TAPS[a]) };
      this.attack = acts.includes('attack'); // без захвата: зажал и не двигаешь — копаешь
      this.use = acts.includes('use');       // …или пьёшь
    }, opt);

    window.addEventListener('wheel', (e) => {
      if (!this.enabled) return;
      if (this.locked || e.ctrlKey) e.preventDefault(); // Ctrl + колесо в браузере меняет масштаб страницы
      this.#press(this.binds.match(e), true);
    }, { ...opt, passive: false });

    window.addEventListener('mousemove', (e) => {
      if (!this.enabled) return;
      if (this.locked) {
        this.lookX += e.movementX * MOUSE_SENS * this.sens;
        this.lookY += e.movementY * MOUSE_SENS * this.sens;
      } else if (this.drag) {
        const dx = e.clientX - this.drag.x, dy = e.clientY - this.drag.y;
        this.lookX += dx * DRAG_SENS * this.sens;
        this.lookY += dy * DRAG_SENS * this.sens;
        this.drag.moved += Math.abs(dx) + Math.abs(dy);
        if (this.drag.moved >= 5) this.attack = this.use = false; // это поворот камеры
        this.drag.x = e.clientX;
        this.drag.y = e.clientY;
      }
    }, opt);

    window.addEventListener('mouseup', (e) => {
      if (this.enabled && e.button > 2) e.preventDefault(); // боковые кнопки в браузере листают историю
      const d = this.drag;
      if (d?.button !== e.button) return;
      // Без захвата курсора: клик без перетаскивания — сломать или поставить
      if (this.enabled && d.moved < 5) for (const a of d.taps) this.actions.push(TAPS[a]);
      this.drag = null;
      this.attack = this.use = false;
    }, opt);
  }

  // Нажатие: разовые действия — в очередь, а что зажато, каждый кадр читает update()
  #press(acts, wheel = false) {
    const now = performance.now();
    for (const a of acts) {
      if (a === 'attack') {
        this.attack = true; // копаем, пока зажато
        this.actions.push('hit'); // а если под прицелом игрок — это удар
      } else if (a === 'use') {
        this.actions.push('place'); // сразу, и повторяем, пока зажато
        this.held = 'place';
        this.heldT = 0;
        this.use = true; // и держим — пить
      } else if (a === 'forward') {
        if (!wheel && now - this.runTap < DOUBLE_TAP) this.doubleRun = true;
        this.runTap = now;
      } else if (a === 'jump') {
        if (!wheel && now - this.jumpTap < DOUBLE_TAP) this.actions.push('flyJump'); // двойной прыжок — взлёт и посадка
        this.jumpTap = now;
      } else if (/^slot\d$/.test(a)) this.actions.push(`slot:${a.slice(4) - 1}`);
      else if (!HOLD_ONLY.has(a)) this.actions.push(a);
    }
  }

  // По Esc браузер сам отпускает курсор и саму клавишу не присылает. Выполняем то, что на неё назначено (обычно — пауза)
  #escape() {
    const acts = document.hasFocus?.() === false ? [] : this.binds.match(ESC);
    this.#press(acts.length ? acts : ['pause']);
    if (acts.length && !acts.some((a) => ['pause', 'inventory', 'chat'].includes(a))) this.lock(); // вернётся, когда браузер разрешит
  }

  // --- Сенсорный экран ---

  #bindTouch() {
    const opt = { signal: this.ac.signal };
    const { area, jump, players, pause } = this.el;

    area.addEventListener('pointerdown', (e) => {
      if (!this.enabled) return;
      capture(area, e);
      if (!this.joy && e.clientX < window.innerWidth * 0.4) {
        // Левая часть экрана — джойстик появляется под пальцем
        this.joy = { id: e.pointerId, x0: e.clientX, y0: e.clientY, f: 0, s: 0, mag: 0 };
        const j = this.el.joystick;
        j.style.left = `${e.clientX}px`;
        j.style.top = `${e.clientY}px`;
        j.hidden = false;
        this.el.knob.style.transform = 'translate(-50%, -50%)';
      } else if (!this.look) {
        // Правая часть — поворот камеры; касание ставит блок, удержание ломает
        this.look = { id: e.pointerId, x: e.clientX, y: e.clientY, t: 0, moved: 0, breaking: false, rt: 0 };
      }
    }, opt);

    area.addEventListener('pointermove', (e) => {
      if (this.joy && e.pointerId === this.joy.id) {
        let dx = e.clientX - this.joy.x0, dy = e.clientY - this.joy.y0;
        const d = Math.hypot(dx, dy);
        if (d > JOY_RADIUS) { dx *= JOY_RADIUS / d; dy *= JOY_RADIUS / d; }
        this.joy.s = dx / JOY_RADIUS;
        this.joy.f = -dy / JOY_RADIUS;
        this.joy.mag = Math.min(1, d / JOY_RADIUS);
        this.el.knob.style.transform = `translate(calc(-50% + ${dx}px), calc(-50% + ${dy}px))`;
      } else if (this.look && e.pointerId === this.look.id) {
        const dx = e.clientX - this.look.x, dy = e.clientY - this.look.y;
        this.look.moved += Math.abs(dx) + Math.abs(dy);
        this.lookX += dx * TOUCH_SENS * this.sens;
        this.lookY += dy * TOUCH_SENS * this.sens;
        this.look.x = e.clientX;
        this.look.y = e.clientY;
      }
    }, opt);

    const end = (e) => {
      if (this.joy && e.pointerId === this.joy.id) this.#endJoystick();
      if (this.look && e.pointerId === this.look.id) {
        const l = this.look;
        // Короткое касание без сдвига — поставить блок
        if (e.type === 'pointerup' && this.enabled && !l.breaking && l.t < TAP_TIME && l.moved < TAP_MOVE) this.actions.push('place');
        if (l.breaking) this.attack = false;
        this.look = null;
      }
    };
    area.addEventListener('pointerup', end, opt);
    area.addEventListener('pointercancel', end, opt);

    // Кнопка удерживается, пока палец на ней
    const hold = (btn, prop) => {
      btn.addEventListener('pointerdown', (e) => {
        if (!this.enabled) return;
        capture(btn, e);
        this[prop] = true;
      }, opt);
      const off = () => { this[prop] = false; };
      btn.addEventListener('pointerup', off, opt);
      btn.addEventListener('pointercancel', off, opt);
    };
    hold(jump, 'jumpBtn');
    if (this.el.down) hold(this.el.down, 'downBtn');
    // «Пить»: удержание — как зажатая ПКМ. Палец мог «потерять» кнопку (её скрыли) — тоже отпустил
    const drink = this.el.drink;
    if (drink) {
      hold(drink, 'use');
      drink.addEventListener('pointerdown', () => { if (this.enabled) drink.classList.add('held'); }, opt);
      for (const type of ['pointerup', 'pointercancel', 'lostpointercapture']) {
        drink.addEventListener(type, () => { this.use = false; drink.classList.remove('held'); }, opt);
      }
    }
    this.el.fly?.addEventListener('pointerdown', (e) => { e.stopPropagation(); if (this.enabled) this.actions.push('fly'); }, opt);
    players.addEventListener('pointerdown', () => { if (this.enabled) this.tab = !this.tab; }, opt); // показать/скрыть список
    pause.addEventListener('pointerdown', () => { if (this.enabled) this.actions.push('pause'); }, opt);
    this.el.inv?.addEventListener('pointerdown', (e) => { e.stopPropagation(); if (this.enabled) this.actions.push('inventory'); }, opt);
    // Красться (подойти к овцам, не напугав): кнопка-переключатель
    this.el.sneak?.addEventListener('pointerdown', (e) => {
      e.stopPropagation();
      if (!this.enabled) return;
      this.sneakToggle = !this.sneakToggle;
      this.el.sneak.classList.toggle('on', this.sneakToggle);
    }, opt);
  }

  #endJoystick() {
    this.joy = null;
    if (this.el.joystick) this.el.joystick.hidden = true;
  }

  dispose() {
    this.ac.abort();
    this.release();
    this.unlock();
  }
}
