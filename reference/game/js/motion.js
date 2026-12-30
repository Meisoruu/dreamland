// Плавное движение существ между снимками сервера. Снимки приходят неровно (таймер, загрузка мира, сеть), поэтому
// каждый подписан временем сервера, а игра показывает мир с небольшой постоянной задержкой и ведёт существо по
// этим отметкам. Так скорость на экране — та же, что на сервере, когда бы ни пришёл снимок. Без three и DOM.

const clamp = (v, a, b) => Math.max(a, Math.min(b, v));
const AHEAD = 0.12;  // с: снимок опоздал — столько существо идёт дальше с той же скоростью
const REST = 0.6;    // с: дольше без движения — стояло, а не «сервер двигает его через снимок»

// Время показа: чуть позади сервера, ровно на столько, чтобы следующий снимок обычно успевал прийти
export class Playback {
  constructor() {
    this.now = 0;       // время окна игры, с
    this.at = null;     // какой момент сервера показываем
    this.base = null;   // время сервера − время окна у самых быстрых снимков
    this.last = null;
    this.gap = 0.06;    // обычный промежуток между снимками
    this.late = 0.01;   // насколько снимки обычно опаздывают
  }

  get delay() {
    return clamp(this.gap * 1.1 + this.late * 2, 0.05, 0.35);
  }

  // Снимок с отметкой времени t
  receive(t) {
    const d = t - this.now;
    if (this.last === null || t < this.last || Math.abs(d - this.base) > 1) { // первый снимок или другой мир
      this.base = d;
      this.at = t - this.delay;
    } else {
      const gap = t - this.last;
      if (gap > 0.005 && gap < 0.4) this.gap += (gap - this.gap) * 0.1;
      this.base = Math.max(this.base - gap * 0.02, d);
      this.late += (Math.min(0.15, this.base - d) - this.late) * 0.1;
    }
    this.last = t;
  }

  step(dt) {
    this.now += dt;
    if (this.at === null) return;
    const err = this.now + this.base - this.delay - this.at;
    // Расхождение убираем незаметно: чуть быстрее или медленнее; большое — сразу
    this.at += Math.abs(err) > 0.4 ? err : dt * (1 + clamp(err * 1.5, -0.12, 0.12));
  }
}

// Путь одного существа
export class Track {
  constructor() {
    this.list = [];               // { t, x, y, z }
    this.off = { x: 0, y: 0, z: 0 }; // поправка, чтобы новый снимок не сдвинул уже показанное рывком; гаснет
    this.pos = { x: 0, y: 0, z: 0 };
    this.lag = 0;                 // далёких сервер двигает раз в 0,4 с: их показываем ещё чуть позже, зато ровно
    this.want = 0;
  }

  // at — момент, который сейчас на экране
  push(t, x, y, z, at) {
    at -= this.lag;
    const l = this.list, last = l.at(-1);
    if (last && Math.hypot(x - last.x, y - last.y, z - last.z) > 6) { // перенесли
      l.length = 0;
      this.off.x = this.off.y = this.off.z = 0;
    }
    if (l.length) {
      const p = l.at(-1);
      this.#sample(at);
      const { x: sx, y: sy, z: sz } = this.pos;
      if (p.x === x && p.y === y && p.z === z) {
        // Стоит. Далёких сервер двигает не каждый снимок: ждём REST, прежде чем считать, что остановилось
        if (t - p.t > REST || p.rest) this.#add({ t, x, y, z, rest: true });
        else return;
      } else {
        const step = t - p.t;
        if (!p.rest) this.want = step > 0.2 ? step : 0;
        this.#add({ t, x, y, z });
      }
      this.#sample(at);
      this.off.x += sx - this.pos.x;
      this.off.y += sy - this.pos.y;
      this.off.z += sz - this.pos.z;
    } else l.push({ t, x, y, z });
  }

  #add(p) {
    const l = this.list;
    if (p.rest && l.at(-1).rest && l.at(-2)?.rest) l.at(-1).t = p.t;
    else l.push(p);
    if (l.length > 12) l.shift();
  }

  #sample(at) {
    const l = this.list;
    while (l.length > 2 && l[1].t <= at) l.shift();
    const a = l[0], b = l[1] ?? a, o = this.pos;
    const span = b.t - a.t, k = span > 0 ? clamp((at - a.t) / span, 0, 1 + AHEAD / span) : 1;
    // Дальше последнего снимка — только вперёд по земле: вниз продолжать нельзя, провалится под пол
    const ky = Math.min(1, k);
    o.x = a.x + (b.x - a.x) * k;
    o.y = a.y + (b.y - a.y) * ky;
    o.z = a.z + (b.z - a.z) * k;
  }

  // Где существо в момент at; пишет в out
  read(at, dt, out) {
    this.lag += clamp(this.want - this.lag, -dt * 0.3, dt * 0.3);
    this.#sample(at - this.lag);
    const f = Math.exp(-dt * 12), { off, pos } = this;
    off.x *= f;
    off.y *= f;
    off.z *= f;
    out.x = pos.x + off.x;
    out.y = pos.y + off.y;
    out.z = pos.z + off.z;
  }
}
