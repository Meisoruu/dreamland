// Живые облака: чистые функции без three.js и DOM (работают в Node, на сервере и в тестах).
//  - состояние неба: ветер (дрейф облаков) и облачность — детерминированно от seed и времени мира;
//    хост может задать их командами, тогда меняется только «ветка» состояния, а положение облаков
//    остаётся непрерывным (без скачка);
//  - плотность облака в точке (x, z) в момент t с учётом препятствий (постройки) и игроков;
//  - цвет облаков по времени суток и облачности.
// Никакой пошаговой симуляции: те же seed, время и препятствия дают те же облака у всех клиентов.

import { createNoise2D, mulberry32 } from './noise.js';
import { DAY_LENGTH } from './config.js';

export const CLOUD_Y = 57;          // низ слоя облаков (рельеф — до 54, потолок постройки — 63)
export const CLOUD_THICK = 4;       // наибольшая толщина облака (блоков)
export const OBST_CELL = 4;         // клетка карты препятствий — 4×4 блока
export const OBST_Y0 = CLOUD_Y - 3; // полоса высот, где постройка мешает облакам (с запасом снизу)
export const OBST_Y1 = 63;
export const OBST_FULL = 8;         // столько твёрдых блоков в клетке — полное препятствие (столб 1×1 через полосу — уже стена)
export const WAKE = 40;             // блоков: просвет за препятствием по ветру (дальше облако снова смыкается)
export const COVER_FADE = 20;       // с: облачность, заданная хостом, наступает плавно

// Облачность словами (/clouds) и ветер по сторонам света (/wind). Как в прогнозе погоды: «северный»
// (N) дует С севера, облака плывут на юг. Север — к −Z, восток — к +X. Значение — куда несёт облака.
export const COVER_PRESETS = { 'ясно': 0.06, 'мало': 0.3, 'много': 0.62, 'пасмурно': 0.92 };
export const WIND_DIRS = { N: [0, 1], E: [-1, 0], S: [0, -1], W: [1, 0] };
export const WIND_MAX = 20;         // блоков/с

// Время мира без скачка через полночь: сутки × длина суток + время внутри суток
export const worldClock = (day, time) => day * DAY_LENGTH + time;

const clamp = (v, a, b) => (v < a ? a : v > b ? b : v);
const smooth = (a, b, v) => {
  const t = clamp((v - a) / (b - a), 0, 1);
  return t * t * (3 - 2 * t);
};
const num = (v, d = 0) => (Number.isFinite(v) ? v : d);

// --- Состояние неба ---
// { wind: { mode: 'auto' | 'fixed', t0, ox, oz, vx, vz }, cover: { mode: 'auto' | 'fixed', t0, from, value } }
//   wind.ox, oz — смещение облаков в момент t0 (дальше — авто-ветер или постоянный (vx, vz));
//   cover.from — облачность в момент t0 (переход к новой — за COVER_FADE секунд).
export function defaultSky() {
  return { wind: { mode: 'auto', t0: 0, ox: 0, oz: 0, vx: 0, vz: 0 }, cover: { mode: 'auto', t0: 0, from: null, value: 0.5 } };
}

// Сохранённое (или пришедшее по сети) состояние → проверенное; негодное — по умолчанию
export function normalizeSky(raw) {
  const d = defaultSky();
  if (!raw || typeof raw !== 'object') return d;
  const w = raw.wind ?? {}, c = raw.cover ?? {};
  const wmode = w.mode === 'fixed' ? 'fixed' : 'auto';
  const cmode = c.mode === 'fixed' ? 'fixed' : 'auto';
  return {
    wind: {
      mode: wmode, t0: num(w.t0), ox: num(w.ox), oz: num(w.oz),
      vx: wmode === 'fixed' ? clamp(num(w.vx), -WIND_MAX, WIND_MAX) : 0,
      vz: wmode === 'fixed' ? clamp(num(w.vz), -WIND_MAX, WIND_MAX) : 0,
    },
    cover: {
      mode: cmode, t0: num(c.t0),
      from: Number.isFinite(c.from) ? clamp(c.from, 0, 1) : null,
      value: clamp(num(c.value, 0.5), 0, 1),
    },
  };
}

// Авто-погода мира по seed: базовый ветер + два вращающихся порыва (интегрируются точно, без накопления),
// облачность медленно гуляет за минуты
export class SkyModel {
  constructor(seed) {
    const r = mulberry32((seed ^ 0x51c1d) >>> 0);
    const a = r() * Math.PI * 2, s = 2.5 + r() * 2.5;
    this.base = [Math.cos(a) * s, Math.sin(a) * s];
    this.gusts = [
      { amp: 1.2 + r(), w: (Math.PI * 2) / (70 + r() * 50), ph: r() * Math.PI * 2 },
      { amp: 0.5 + r() * 0.6, w: (Math.PI * 2) / (25 + r() * 20), ph: r() * Math.PI * 2 },
    ];
    this.coverPhase = [r() * Math.PI * 2, r() * Math.PI * 2];
  }

  // ∫ ветра от 0 до t
  #autoOffset(t) {
    let x = this.base[0] * t, z = this.base[1] * t;
    for (const g of this.gusts) {
      x += (g.amp / g.w) * (Math.sin(g.w * t + g.ph) - Math.sin(g.ph));
      z += (g.amp / g.w) * (Math.cos(g.ph) - Math.cos(g.w * t + g.ph));
    }
    return [x, z];
  }

  #autoWind(t) {
    let x = this.base[0], z = this.base[1];
    for (const g of this.gusts) {
      x += g.amp * Math.cos(g.w * t + g.ph);
      z += g.amp * Math.sin(g.w * t + g.ph);
    }
    return [x, z];
  }

  #autoCover(t) {
    const [p1, p2] = this.coverPhase;
    return clamp(0.5 + 0.28 * Math.sin((Math.PI * 2 * t) / 900 + p1) + 0.12 * Math.sin((Math.PI * 2 * t) / 240 + p2), 0.08, 0.9);
  }

  // Смещение облаков (сколько их унёс ветер) к моменту t
  offset(sky, t) {
    const w = sky.wind;
    if (w.mode === 'fixed') return [w.ox + w.vx * (t - w.t0), w.oz + w.vz * (t - w.t0)];
    const a = this.#autoOffset(t), b = this.#autoOffset(w.t0);
    return [w.ox + a[0] - b[0], w.oz + a[1] - b[1]];
  }

  wind(sky, t) {
    return sky.wind.mode === 'fixed' ? [sky.wind.vx, sky.wind.vz] : this.#autoWind(t);
  }

  cover(sky, t) {
    const c = sky.cover;
    const target = c.mode === 'fixed' ? c.value : this.#autoCover(t);
    if (c.from === null || t - c.t0 >= COVER_FADE) return target;
    return c.from + (target - c.from) * smooth(0, COVER_FADE, t - c.t0);
  }

  // Команда /wind: 'auto' или [vx, vz]. Положение облаков в момент t сохраняется — без скачка.
  setWind(sky, t, wind) {
    const [ox, oz] = this.offset(sky, t);
    const next = structuredClone(sky);
    next.wind = wind === 'auto'
      ? { mode: 'auto', t0: t, ox, oz, vx: 0, vz: 0 }
      : { mode: 'fixed', t0: t, ox, oz, vx: clamp(wind[0], -WIND_MAX, WIND_MAX), vz: clamp(wind[1], -WIND_MAX, WIND_MAX) };
    return next;
  }

  // Команда /clouds: 'auto' или 0…1. Переход от текущей облачности — плавный.
  setCover(sky, t, value) {
    const next = structuredClone(sky);
    next.cover = { mode: value === 'auto' ? 'auto' : 'fixed', t0: t, from: this.cover(sky, t), value: value === 'auto' ? 0.5 : clamp(value, 0, 1) };
    return next;
  }
}

// --- Плотность облаков ---

export class CloudField {
  constructor(seed) {
    this.seed = seed | 0;
    this.sky = new SkyModel(this.seed);
    this.n1 = createNoise2D(mulberry32((this.seed ^ 0xc10d5) >>> 0)); // форма
    this.n2 = createNoise2D(mulberry32((this.seed ^ 0x7a11) >>> 0));  // медленно «переливается» поверх формы
  }

  // Состояние неба на момент t — один раз на кадр (дальше density для многих точек)
  frame(sky, t) {
    const [ox, oz] = this.sky.offset(sky, t);
    const [wx, wz] = this.sky.wind(sky, t);
    const cover = this.sky.cover(sky, t);
    const wl = Math.hypot(wx, wz) || 1;
    // Порог шума по облачности: 0 — облаков почти нет, 1 — сплошь
    return { t, ox, oz, wx, wz, dx: wx / wl, dz: wz / wl, windy: Math.hypot(wx, wz) > 0.05, cover, thr: 0.62 - cover * 1.2 };
  }

  // Плотность без построек и игроков (шум облаков) — её же берём «с наветренной стороны» для обтекания
  #base(x, z, f) {
    const u = (x - f.ox) / 96, v = (z - f.oz) / 96;
    let n = 0.65 * this.n1(u, v) + 0.25 * this.n1(u * 2.3 + 17.1, v * 2.3 - 5.7);
    // Второй слой едет чуть медленнее основного — форма медленно меняется
    n += 0.22 * this.n2((x - f.ox * 0.85) / 48 + f.t * 0.004, (z - f.oz * 0.85) / 48);
    return smooth(f.thr - 0.14, f.thr + 0.14, n);
  }

  // Плотность 0…1 в точке (x, z).
  //   obstacle(x, z) → 0…1 — размытая карта построек в полосе облаков (что известно клиенту);
  //   pushers — [{ x, z, r, s }]: игроки на высоте облаков и их след (раздвигают облака).
  density(x, z, f, obstacle = null, pushers = null) {
    let d = this.#base(x, z, f);
    if (obstacle) {
      // Обтекание постройки ветром:
      //  - сквозь постройку облако не проходит (near);
      //  - за ней по ветру — «тень»: просвет до WAKE блоков, к концу плавно затягивается (wake);
      //  - облако, упёршееся в постройку, уходит в стороны — по бокам от неё гуще (side), но только если
      //    с наветренной стороны и правда шло облако (плотность там — base).
      const near = obstacle(x, z);
      let wake = 0;
      if (f.windy) {
        // Шаг 2 блока (клетка карты — 4): не проскакиваем мимо постройки; заметная постройка — полная тень
        for (let s = 2; s <= WAKE; s += 2) {
          const o = obstacle(x - f.dx * s, z - f.dz * s);
          if (o > 0.02) wake = Math.max(wake, smooth(0.1, 0.6, o) * (1 - smooth(WAKE * 0.55, WAKE, s)));
        }
      }
      const free = (1 - near) * (1 - wake);
      let side = 0;
      if (f.windy) {
        const px = -f.dz, pz = f.dx; // поперёк ветра
        for (const s of [5, 9]) {
          for (const a of [0, 6]) {
            side = Math.max(side,
              obstacle(x + px * s - f.dx * a, z + pz * s - f.dz * a),
              obstacle(x - px * s - f.dx * a, z - pz * s - f.dz * a));
          }
        }
      }
      d *= free;
      if (side > 0.02 && free > 0.02) d = Math.max(d, 0.85 * side * free * this.#base(x - f.dx * 8, z - f.dz * 8, f));
    }
    if (pushers) {
      for (const p of pushers) {
        const q = ((x - p.x) ** 2 + (z - p.z) ** 2) / (p.r * p.r);
        if (q < 9) d *= 1 - p.s * Math.exp(-q);
      }
    }
    return clamp(d, 0, 1);
  }
}

// --- Цвет облаков ---
// phase — доля суток (0 — восход, 0.25 — полдень, 0.5 — закат, 0.75 — полночь), cover — облачность.
// Без скачков: все веса — гладкие функции высоты солнца.
// Этап 11: цвет облаков считается из той же палитры, что небо и свет мира (sky-model.js) — согласован с ними
export { cloudColor } from './sky-model.js';

// Направление ветра словами для сообщений хосту — откуда дует (обратно направлению движения облаков)
export function windName(vx, vz) {
  if (Math.hypot(vx, vz) < 0.05) return 'штиль';
  const a = Math.atan2(-vz, -vx);
  const names = ['восточный', 'юго-восточный', 'южный', 'юго-западный', 'западный', 'северо-западный', 'северный', 'северо-восточный'];
  return names[(Math.round(a / (Math.PI / 4)) + 8) % 8];
}

