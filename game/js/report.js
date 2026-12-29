// Что происходило в окне игры — для кнопки «Скопировать лог»: подключения, обрывы, ошибки. Хранятся последние LIMIT строк.

const LIMIT = 150;

export class Journal {
  constructor(now = () => new Date()) {
    this.now = now;
    this.lines = [];
  }

  add(text) {
    const s = String(text).slice(0, 1500);
    const last = this.lines.at(-1);
    if (last?.s === s) { last.n++; return; } // одна и та же ошибка каждый кадр
    this.lines.push({ at: this.now().toISOString(), s, n: 1 });
    if (this.lines.length > LIMIT) this.lines.shift();
  }

  text(message = '') {
    return [
      ...(message ? [`Ошибка: ${message}`, ''] : []),
      '--- окно игры ---',
      ...this.lines.map((l) => `[${l.at}] ${l.s}${l.n > 1 ? ` (×${l.n})` : ''}`),
    ].join('\n');
  }

  // Ошибки и предупреждения из консоли и необработанные исключения
  listen(win, con) {
    const str = (a) => (a instanceof Error ? a.stack ?? a.message : typeof a === 'object' ? JSON.stringify(a) : String(a));
    for (const kind of ['error', 'warn']) {
      const was = con[kind];
      con[kind] = (...args) => {
        try { this.add(`${kind}: ${args.map(str).join(' ')}`); } catch { /* не превращается в текст */ }
        was.apply(con, args);
      };
    }
    win.addEventListener('error', (e) => this.add(`ошибка: ${e.error?.stack ?? e.message}`));
    win.addEventListener('unhandledrejection', (e) => this.add(`ошибка (promise): ${e.reason?.stack ?? e.reason}`));
  }
}

// Текст в буфер обмена. На телефоне страница открыта по http, там navigator.clipboard нет — копируем через поле ввода
export async function copyText(text) {
  try {
    await navigator.clipboard.writeText(text);
    return true;
  } catch {
    const area = Object.assign(document.createElement('textarea'), { value: text });
    area.style.cssText = 'position:fixed;left:0;top:0;opacity:0';
    document.body.append(area);
    area.select();
    const ok = document.execCommand('copy');
    area.remove();
    return ok;
  }
}
