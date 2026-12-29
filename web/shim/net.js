// Сеть внутри страницы: заглушки node:http и ws для сервера игры и «локальный WebSocket» для клиента.
// Клиент (NetClient) открывает ws://127.0.0.1:порт — сообщения идут к серверу в этой же странице.

export const servers = new Map(); // порт → { wss }
const later = (fn) => setTimeout(fn, 0);

class Emitter {
  constructor() { this.handlers = new Map(); }
  on(ev, fn) { (this.handlers.get(ev) ?? this.handlers.set(ev, []).get(ev)).push(fn); return this; }
  once(ev, fn) { const w = (...a) => { this.off(ev, w); fn(...a); }; return this.on(ev, w); }
  off(ev, fn) { const l = this.handlers.get(ev); if (l) l.splice(l.indexOf(fn), 1); return this; }
  emit(ev, ...a) { for (const fn of [...(this.handlers.get(ev) ?? [])]) fn(...a); }
}

// --- node:http ---
let nextPort = 25565;
export const http = {
  createServer() {
    const s = new Emitter();
    s.listening = false;
    s.listen = (port, host, cb) => {
      s.port = port || nextPort++;
      while (servers.has(s.port)) s.port++;
      servers.set(s.port, s);
      s.listening = true;
      later(cb);
    };
    s.address = () => ({ port: s.port });
    s.close = (cb) => { servers.delete(s.port); s.listening = false; later(() => cb?.()); };
    s.closeAllConnections = () => {};
    return s;
  },
};

// --- ws: сервер ---
const OPEN = 1, CLOSED = 3;

class ServerSocket extends Emitter {
  constructor(client) {
    super();
    this.client = client;
    this.readyState = OPEN;
  }
  send(data) {
    if (this.readyState !== OPEN) return;
    later(() => this.client._receive(String(data)));
  }
  ping() { later(() => this.emit('pong')); }
  close() { this.#shut(); }
  terminate() { this.#shut(); }
  #shut() {
    if (this.readyState === CLOSED) return;
    this.readyState = CLOSED;
    this.wss?.clients.delete(this);
    later(() => { this.emit('close'); this.client._closed(); });
  }
}

export class WebSocketServer extends Emitter {
  constructor({ server }) {
    super();
    this.clients = new Set();
    server.wss = this;
  }
  close(cb) { later(() => cb?.()); }
}
export const WebSocket = { OPEN, CLOSED };

// --- Клиент: подменяет window.WebSocket для адресов этой страницы ---
export class LocalWebSocket {
  static CONNECTING = 0;
  static OPEN = 1;
  static CLOSING = 2;
  static CLOSED = 3;

  constructor(url) {
    this.url = url;
    this.readyState = 0;
    this.onopen = this.onmessage = this.onclose = this.onerror = null;
    const port = Number(new URL(url).port);
    later(() => {
      const srv = servers.get(port);
      if (!srv?.wss) {
        this.readyState = 3;
        this.onerror?.({});
        this.onclose?.({ code: 1006 });
        return;
      }
      this.peer = new ServerSocket(this);
      this.peer.wss = srv.wss;
      srv.wss.clients.add(this.peer);
      this.readyState = 1;
      srv.wss.emit('connection', this.peer, { socket: { remoteAddress: '127.0.0.1' }, headers: {} });
      this.onopen?.({});
    });
  }
  send(data) {
    if (this.readyState !== 1) return;
    later(() => this.peer.emit('message', String(data)));
  }
  close() {
    if (this.readyState >= 2) return;
    this.readyState = 2;
    this.peer?.close();
  }
  _receive(data) { if (this.readyState === 1) this.onmessage?.({ data }); }
  _closed() {
    if (this.readyState === 3) return;
    this.readyState = 3;
    this.onclose?.({ code: 1000 });
  }
}

export default { WebSocketServer, WebSocket };
