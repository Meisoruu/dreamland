// Игровые часы. Реальное время продвигает их только пока симуляция активна.
export class SimClock {
  constructor({ now = () => Date.now() } = {}) {
    this.realNow = now;
    this.lastReal = now();
    this.time = 0;
    this.paused = false;
    this.skipNext = false;
  }

  now() { return this.time; }

  reset(realNow = this.realNow()) {
    this.lastReal = realNow;
    this.skipNext = false;
  }

  step(realNow = this.realNow()) {
    const dt = this.paused || this.skipNext ? 0 : Math.max(0, realNow - this.lastReal);
    this.skipNext = false;
    this.lastReal = realNow;
    this.time += dt;
    return dt / 1000;
  }

  pause(on, realNow = this.realNow()) {
    const wasPaused = this.paused;
    this.lastReal = realNow;
    this.paused = on === true;
    if (wasPaused && !this.paused) this.skipNext = true;
    return this.paused;
  }
}
