// Чат: журнал сообщений поверх игры и строка ввода. Клавиши (открыть, отправить, закрыть) — в binds.js.
// Текст других игроков — недоверенный: выводим только через textContent.

import { CHAT_MAX } from './config.js';
import { cleanText } from './protocol.js';
import { submitsForm } from './binds.js';

const KEEP = 60;          // строк в журнале
const FADE_AFTER = 10000; // мс: потом строка гаснет (пока чат закрыт)

export class Chat {
  constructor({ isTouch, binds, onSend, onOpen, onClose }) {
    this.isTouch = isTouch;
    this.onSend = onSend;
    this.onOpen = onOpen;
    this.onClose = onClose;
    this.isOpen = false;
    this.lastSent = 0;
    this.root = document.getElementById('chat');
    this.log = document.getElementById('chat-log');
    this.form = document.getElementById('chat-form');
    this.input = document.getElementById('chat-input');
    this.button = document.getElementById('btn-chat');
    this.input.maxLength = CHAT_MAX;
    this.log.replaceChildren();

    this.ac = new AbortController();
    const opt = { signal: this.ac.signal };
    this.form.addEventListener('submit', (e) => {
      e.preventDefault();
      this.#send();
    }, opt);
    this.input.addEventListener('keydown', (e) => {
      e.stopPropagation(); // клавиши набора не управляют игроком
      const send = binds.is(e, 'chatSend'), close = binds.is(e, 'chatClose');
      if (send || close || submitsForm(e)) e.preventDefault(); // Enter без назначения сообщение не отправляет
      if (send) this.#send();
      else if (close) this.close();
    }, opt);
    this.button.addEventListener('click', () => (this.isOpen ? this.close() : this.open()), opt);
  }

  #send() {
    const text = cleanText(this.input.value, CHAT_MAX);
    if (text && Date.now() - this.lastSent < 1000) {
      this.add(null, 'Не чаще одного сообщения в секунду.', { system: true });
      return; // текст остаётся в поле — можно отправить чуть позже
    }
    this.input.value = '';
    if (text) {
      this.lastSent = Date.now();
      this.onSend(text);
    }
    this.close();
  }

  show(visible) {
    this.root.hidden = !visible;
    this.button.hidden = !visible || !this.isTouch;
  }

  open() {
    if (this.isOpen) return;
    this.isOpen = true;
    this.root.classList.add('open');
    this.form.hidden = false;
    this.onOpen();
    this.input.focus();
  }

  close() {
    if (!this.isOpen) return;
    this.isOpen = false;
    this.root.classList.remove('open');
    this.form.hidden = true;
    this.input.blur();
    this.onClose();
  }

  // Строка «ник: текст»; system — служебное сообщение
  add(name, text, { mine = false, system = false } = {}) {
    const line = document.createElement('div');
    line.className = system ? 'chat-line system' : 'chat-line';
    if (name) {
      const who = document.createElement('b');
      if (mine) who.className = 'me';
      who.textContent = `${name}: `;
      line.append(who);
    }
    line.append(document.createTextNode(text));
    this.log.append(line);
    while (this.log.childElementCount > KEEP) this.log.firstElementChild.remove();
    setTimeout(() => line.classList.add('old'), FADE_AFTER);
  }

  dispose() {
    this.close();
    this.ac.abort();
    this.show(false);
    this.log.replaceChildren();
  }
}
