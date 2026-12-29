// MessagePort transport used by local single-player sessions. Payloads remain objects.
export class LocalTransport {
  constructor(port) {
    this.port = port;
    this.onmessage = null;
    this.onclose = null;
    this.closed = false;
    const receive = (event) => this.onmessage?.(event?.data ?? event);
    if (port.addEventListener) {
      port.addEventListener('message', receive);
      port.addEventListener('messageerror', () => this.close());
      port.addEventListener('close', () => this.#closed());
      port.start?.();
    } else {
      port.onmessage = receive;
      port.onmessageerror = () => this.close();
      port.start?.();
    }
    this.receive = receive;
  }

  send(message) {
    if (!this.closed) this.port.postMessage(message);
  }

  close() {
    if (this.closed) return;
    try { this.port.close(); } catch { /* already closed */ }
    this.#closed();
  }

  #closed() {
    if (this.closed) return;
    this.closed = true;
    this.onclose?.();
  }
}
