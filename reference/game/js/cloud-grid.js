// Сетка облаков вокруг камеры (без three.js, работает и в Node): плотность в клетках считается «кадрами
// облаков» 10 раз в секунду времени мира, работа разнесена по кадрам игры (бюджет в мс), между кадрами
// облаков — интерполяция (её делает шейдер). Карта построек сглаживается по времени: постройку убрали —
// облака возвращаются плавно, за несколько секунд. Без аллокаций в горячем пути: всё в типизированных массивах.

import { OBST_CELL, OBST_FULL } from './cloud-field.js';

export const KEYFRAME = 0.1;   // с времени мира между кадрами облаков (10 Гц)
const OBST_TAU = 1.2;          // с: постоянная сглаживания карты построек (95% — за ≈3.6 с)
const PER_CHUNK = 16 / OBST_CELL;
const cellKey = (ox, oz) => (ox + 16384) * 32768 + (oz + 16384);

export class CloudGrid {
  // field — CloudField; cell — размер клетки (блоков); n — клеток по стороне
  constructor(field, { cell = 4, n = 64 } = {}) {
    this.field = field;
    this.obst = new Map(); // ключ клетки карты построек → { target, value }
    this.easeT = null;
    this.setLayout(cell, n);
  }

  setLayout(cell, n) {
    this.cell = cell;
    this.n = n;
    const nn = n * n;
    this.a = new Float32Array(nn);    // кадр облаков «был» (в сетке b)
    this.b = new Float32Array(nn);    // кадр «будет»
    this.c = new Float32Array(nn);    // считается сейчас
    this.tmp = new Float32Array(nn);
    this.blocked = new Float32Array(nn); // размытая карта построек для считаемого кадра
    this.rg = new Uint8Array(nn * 2);    // для текстуры: R — «был», G — «будет»
    this.tA = this.tB = this.tC = 0;
    this.oB = [0, 0];
    this.oC = [0, 0];
    this.row = -1;      // считаемая строка кадра c (−1 — не начат)
    this.ready = false; // есть пара кадров a, b
    this.frameC = null;
    this.pushersC = null;
  }

  // --- Карта построек (от сервера) ---

  // Ответ на чанк: все его клетки (плоский [ox, oz, число, …]). Уже стоящие постройки — сразу, без перехода.
  setChunkObstacles(cx, cz, flat) {
    const seen = new Set();
    for (let i = 0; i < flat.length; i += 3) {
      const k = cellKey(flat[i], flat[i + 1]);
      seen.add(k);
      const v = Math.min(OBST_FULL, flat[i + 2]); // больше порога — всё равно полное препятствие (и снос виден сразу)
      const o = this.obst.get(k);
      if (o) o.target = v;
      else this.obst.set(k, { target: v, value: v });
    }
    for (let i = 0; i < PER_CHUNK; i++) {
      for (let j = 0; j < PER_CHUNK; j++) {
        const k = cellKey(cx * PER_CHUNK + i, cz * PER_CHUNK + j);
        if (!seen.has(k) && this.obst.has(k)) this.obst.get(k).target = 0;
      }
    }
  }

  // Изменения (сообщение obst) — с плавным переходом
  updateObstacles(flat) {
    for (let i = 0; i < flat.length; i += 3) {
      const k = cellKey(flat[i], flat[i + 1]);
      const v = Math.min(OBST_FULL, flat[i + 2]);
      const o = this.obst.get(k);
      if (o) o.target = v;
      else if (v > 0) this.obst.set(k, { target: v, value: 0 });
    }
  }

  #ease(t) {
    const dt = this.easeT === null ? 0 : Math.min(5, Math.max(0, t - this.easeT));
    this.easeT = t;
    const k = 1 - Math.exp(-dt / OBST_TAU);
    for (const [key, o] of this.obst) {
      o.value += (o.target - o.value) * k;
      if (o.target === 0 && o.value < 0.05) this.obst.delete(key);
    }
  }

  // Размытая карта построек в сетке кадра c (0…1 в клетке)
  #buildBlocked() {
    const { n, cell, blocked, tmp } = this;
    blocked.fill(0);
    const [ox, oz] = this.oC;
    for (const [key, o] of this.obst) {
      if (o.value < 0.05) continue;
      const wx = (Math.floor(key / 32768) - 16384) * OBST_CELL + OBST_CELL / 2;
      const wz = ((key % 32768) - 16384) * OBST_CELL + OBST_CELL / 2;
      const i = Math.floor((wx - ox) / cell), j = Math.floor((wz - oz) / cell);
      if (i < 0 || j < 0 || i >= n || j >= n) continue;
      blocked[j * n + i] += o.value / OBST_FULL;
    }
    for (let k = 0; k < n * n; k++) if (blocked[k] > 1) blocked[k] = 1;
    this.raw ??= new Float32Array(n * n);
    if (this.raw.length !== n * n) this.raw = new Float32Array(n * n);
    this.raw.set(blocked);
    // Размытие: один проход «окно 3» по строкам и столбцам — мягкий край в клетку вокруг
    for (let pass = 0; pass < 1; pass++) {
      for (let j = 0; j < n; j++) {
        for (let i = 0; i < n; i++) {
          const k = j * n + i;
          tmp[k] = (blocked[k] * 2 + (i > 0 ? blocked[k - 1] : 0) + (i < n - 1 ? blocked[k + 1] : 0)) / 4;
        }
      }
      for (let j = 0; j < n; j++) {
        for (let i = 0; i < n; i++) {
          const k = j * n + i;
          blocked[k] = (tmp[k] * 2 + (j > 0 ? tmp[k - n] : 0) + (j < n - 1 ? tmp[k + n] : 0)) / 4;
        }
      }
    }
    // Сама постройка остаётся полной (не «размазывается» в полупрозрачное), край — мягкий
    for (let k = 0; k < n * n; k++) blocked[k] = Math.min(1, Math.max(this.raw[k], blocked[k] * 2));
  }

  // Плотность построек в мировой точке (билинейно по сетке кадра c); вне сетки — 0
  obstacleAt = (x, z) => {
    const { n, cell, blocked } = this;
    const fx = (x - this.oC[0]) / cell - 0.5, fz = (z - this.oC[1]) / cell - 0.5;
    const i = Math.floor(fx), j = Math.floor(fz);
    if (i < 0 || j < 0 || i >= n - 1 || j >= n - 1) return 0;
    const u = fx - i, v = fz - j, k = j * n + i;
    return (blocked[k] * (1 - u) + blocked[k + 1] * u) * (1 - v) + (blocked[k + n] * (1 - u) + blocked[k + n + 1] * u) * v;
  };

  // --- Кадры облаков ---

  #start(t, ctx) {
    const { cell, n } = this;
    // Сетка — с центром у камеры, по клеткам (сдвигается целыми клетками — облака не «плывут» вместе с камерой)
    this.oC[0] = (Math.floor(ctx.camX / cell) - (n >> 1)) * cell;
    this.oC[1] = (Math.floor(ctx.camZ / cell) - (n >> 1)) * cell;
    this.tC = t;
    this.frameC = this.field.frame(ctx.sky, t);
    this.pushersC = ctx.pushers?.length ? ctx.pushers : null;
    this.useObstacles = ctx.obstacles !== false;
    if (this.useObstacles) {
      this.#ease(t);
      this.#buildBlocked();
    }
    this.row = 0;
  }

  #rows(deadline, now) {
    const { n, cell, c, field } = this;
    const [ox, oz] = this.oC;
    const f = this.frameC, push = this.pushersC, obst = this.useObstacles && this.obst.size ? this.obstacleAt : null;
    while (this.row < n) {
      const j = this.row++;
      const z = oz + (j + 0.5) * cell;
      for (let i = 0; i < n; i++) {
        const d = field.density(ox + (i + 0.5) * cell, z, f, obst, push);
        c[j * n + i] = d < 0.08 ? 0 : (d - 0.08) / 0.92; // тонкие «плёнки» облака не рисуем
      }
      if (deadline !== null && now() > deadline) return false;
    }
    return true;
  }

  // Кадр c готов: a ← b (сдвинутый в сетку c), b ← c
  #rotate() {
    const { n, cell, a, b, c } = this;
    const di = Math.round((this.oC[0] - this.oB[0]) / cell), dj = Math.round((this.oC[1] - this.oB[1]) / cell);
    for (let j = 0; j < n; j++) {
      const sj = j + dj;
      for (let i = 0; i < n; i++) {
        const si = i + di;
        a[j * n + i] = si >= 0 && sj >= 0 && si < n && sj < n ? b[sj * n + si] : c[j * n + i];
      }
    }
    b.set(c);
    this.oB[0] = this.oC[0];
    this.oB[1] = this.oC[1];
    this.tA = this.tB;
    this.tB = this.tC;
    const rg = this.rg;
    for (let k = 0; k < n * n; k++) {
      rg[k * 2] = Math.round(a[k] * 255);
      rg[k * 2 + 1] = Math.round(b[k] * 255);
    }
  }

  // Каждый кадр игры. t — время мира (с); ctx: { sky, camX, camZ, pushers, obstacles (false — без построек) };
  // budgetMs — сколько можно считать в этом кадре; now() — часы в мс. true — пара кадров облаков обновилась.
  step(t, ctx, budgetMs = 0.8, now = () => performance.now()) {
    if (!this.ready) {
      // Первый раз — два кадра сразу (один раз при входе в мир)
      this.#start(t, ctx);
      this.#rows(null, now);
      this.oB[0] = this.oC[0];
      this.oB[1] = this.oC[1];
      this.b.set(this.c);
      this.tB = t;
      this.#start(t + KEYFRAME, ctx);
      this.#rows(null, now);
      this.#rotate();
      this.ready = true;
      this.row = -1;
      return true;
    }
    // Время мира прыгнуло (/time, переподключение) — догоняем, а не ползём через пропуск
    if (this.row < 0) this.#start(t > this.tB + 1 ? t + KEYFRAME : this.tB + KEYFRAME, ctx);
    const late = t >= this.tB; // пара кадров уже «доиграла» — досчитываем быстрее
    const done = this.#rows(now() + (late ? budgetMs * 3 : budgetMs), now);
    if (done && t >= this.tB) {
      this.#rotate();
      this.row = -1;
      return true;
    }
    return false;
  }

  // Доля перехода от кадра a к кадру b в момент t
  alpha(t) {
    const span = this.tB - this.tA;
    return span > 0 ? Math.min(1, Math.max(0, (t - this.tA) / span)) : 1;
  }

  get origin() {
    return this.oB;
  }
}
