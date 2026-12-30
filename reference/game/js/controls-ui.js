// Настройки → «Управление»: все действия и их клавиши (основная и запасная). Щелчок по действию — «Нажмите клавишу»,
// Esc — отмена. Клавиша занята — предупреждение и обмен местами. Сами назначения хранит binds.js.

import { GROUPS, ACTIONS, codeOf, comboOf, isModifier, keyLabel, refusal } from './binds.js';

const CANCEL = 'Escape';
const $ = (id) => document.getElementById(id);

function button(className, title = '') {
  const b = document.createElement('button');
  b.type = 'button';
  b.className = className;
  b.title = title;
  return b;
}

export class ControlsPanel {
  // onChange() — назначения изменились: сохранить и обновить подсказки на экране
  constructor({ binds, onChange }) {
    this.binds = binds;
    this.onChange = onChange;
    this.rows = new Map(); // действие → { keys: [кнопка, кнопка], undo }
    this.dialog = $('key-dialog');
    this.ac = null; // подписки на время ожидания клавиши
    this.#build($('controls-list'));
    $('key-swap').addEventListener('click', () => this.answer?.());
    $('key-cancel').addEventListener('click', () => this.cancel());
    $('key-clear').addEventListener('click', () => {
      const { id, slot } = this.wait;
      this.binds.clear(id, slot);
      this.#done();
    });
    this.render();
  }

  #build(root) {
    for (const g of GROUPS) {
      const group = document.createElement('section');
      group.className = 'bind-group';
      group.append(Object.assign(document.createElement('h3'), { textContent: g.title }));
      for (const { id, title } of g.actions) {
        const row = document.createElement('div');
        row.className = 'bind-row';
        const keys = [button('bind-key'), button('bind-key extra')];
        const undo = button('bind-undo', 'Вернуть обычную клавишу');
        undo.textContent = '↺';
        undo.setAttribute('aria-label', `${title}: вернуть обычную клавишу`);
        row.append(Object.assign(document.createElement('span'), { textContent: title }), ...keys, undo);
        // Щелчок по названию — то же, что по основной клавише
        row.addEventListener('click', (e) => {
          if (e.target === undo) this.#restore(id);
          else this.#ask(id, e.target === keys[1] ? 1 : 0);
        });
        this.rows.set(id, { title, keys, undo });
        group.append(row);
      }
      root.append(group);
    }
  }

  render() {
    for (const [id, { title, keys, undo }] of this.rows) {
      const set = this.binds.keys(id), changed = this.binds.changed(id);
      keys.forEach((b, slot) => {
        const label = set[slot] ? keyLabel(set[slot]) : slot ? '—' : this.binds.label(id);
        b.textContent = label;
        b.title = slot ? 'Запасная клавиша' : 'Основная клавиша';
        b.setAttribute('aria-label', `${title}, ${slot ? 'запасная' : 'основная'} клавиша: ${label}. Изменить`);
        b.classList.toggle('changed', changed);
        b.classList.toggle('none', !set[slot]);
      });
      undo.hidden = !changed;
    }
  }

  reset() {
    this.binds.reset();
    this.#done();
  }

  // --- Ожидание клавиши ---

  #ask(id, slot) {
    this.cancel();
    this.wait = { id, slot };
    this.#say(this.rows.get(id).title, 'Нажмите клавишу', 'Подойдёт и кнопка мыши, и колесо. Esc — отмена.');
    $('key-clear').hidden = !this.binds.keys(id)[slot];
    this.ac = new AbortController();
    const opt = { signal: this.ac.signal, capture: true, passive: false };
    let held = null; // зажатый Shift, Ctrl или Alt либо кнопка мыши — берём при отпускании
    const on = (types, fn) => {
      for (const type of types) window.addEventListener(type, (e) => {
        if (e.target?.id === 'key-clear') return; // «Убрать» нажимают мышью как обычную кнопку
        // Нажатие не должно дойти ни до игры, ни до браузера (отменённый pointerdown отменил бы и mousedown)
        if (!type.startsWith('pointer')) e.preventDefault();
        e.stopImmediatePropagation();
        fn?.(e);
      }, opt);
    };
    on(['keydown'], (e) => {
      const code = codeOf(e);
      if (!code || e.repeat) return;
      if (code === CANCEL) this.cancel();
      else if (isModifier(code)) held = code; // отпустят — назначим сам Shift, нажмут вторую — сочетание
      else this.#take(comboOf(e));
    });
    on(['keyup'], (e) => { if (held && codeOf(e) === held) this.#take(held); });
    on(['mousedown'], (e) => { held = comboOf(e); });
    on(['mouseup'], (e) => { if (held?.endsWith(codeOf(e))) this.#take(held); });
    on(['wheel'], (e) => { if (codeOf(e)) this.#take(comboOf(e)); });
    on(['click', 'auxclick', 'contextmenu', 'pointerdown', 'pointerup']);
    window.addEventListener('blur', (e) => { if (e.target === window) this.cancel(); }, opt);
  }

  // Клавишу нажали: назначить, а если занята — предложить обмен
  #take(key) {
    const { id, slot } = this.wait;
    const why = refusal(id, key);
    if (why) $('key-note').textContent = `${why} Esc — отмена.`; // ждём дальше
    else this.#offer(id, slot, key);
  }

  #offer(id, slot, key, then = () => {}) {
    const { binds } = this;
    const apply = () => {
      binds.assign(id, slot, key);
      then();
      this.#done();
    };
    const other = binds.owner(id, key);
    if (!other) return apply();
    this.cancel();
    // Что останется у прежнего владельца после обмена
    const left = binds.keys(other.id).map((k) => (k === key ? binds.keys(id)[slot] : k)).filter(Boolean).map((k) => `«${keyLabel(k)}»`);
    this.#say('Клавиша занята', `«${keyLabel(key)}» — это «${other.title}». Поменять местами?`,
      left.length ? `«${other.title}» будет на ${left.join(' и ')}.` : `«${other.title}» останется без клавиши.`);
    this.answer = apply;
    $('key-clear').hidden = true;
    $('key-buttons').hidden = false;
    this.ac = new AbortController();
    window.addEventListener('keydown', (e) => {
      if (codeOf(e) !== CANCEL) return;
      e.preventDefault();
      e.stopImmediatePropagation();
      this.cancel();
    }, { signal: this.ac.signal, capture: true });
    $('key-swap').focus();
  }

  // Вернуть одному действию обычные клавиши (Esc иначе не назначить: она отменяет ввод)
  #restore(id) {
    const [main, extra] = ACTIONS.find((a) => a.id === id).keys;
    const rest = () => {
      if (!extra) this.binds.clear(id, 1);
      else if (!this.binds.owner(id, extra)) this.binds.assign(id, 1, extra);
    };
    if (main) return this.#offer(id, 0, main, rest);
    this.binds.clear(id, 1);
    this.binds.clear(id, 0);
    this.#done();
  }

  #say(title, text, note) {
    $('key-title').textContent = title;
    $('key-text').textContent = text;
    $('key-note').textContent = note;
    $('key-buttons').hidden = true;
    this.dialog.hidden = false;
  }

  // Закрыть окно назначения, ничего не меняя
  cancel() {
    this.ac?.abort();
    this.ac = this.answer = null;
    this.dialog.hidden = true;
  }

  #done() {
    this.cancel();
    this.render();
    this.onChange();
  }
}
