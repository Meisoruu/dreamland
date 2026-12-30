// Анимации мобов данными — общее для любых мобов (сейчас — овца). Без three.js.
//
// Клип — объект (можно JSON): { loop, loopFrom?, duration, speedRef?, layer?, upper?, fullBody?, look?, tracks, events }.
//   loopFrom — у цикла с «входом»: 0…loopFrom играет один раз, дальше по кругу loopFrom…duration (например, сон:
//   улеглась — потом дышит). Разовый клип после конца держит последний кадр.
//   tracks: { часть: { pos | rot | scl: [[время, [x, y, z], easing?], …] } } — позиция в пикселях модели (сдвиг от
//   пивота), поворот в градусах (порядок YXZ), масштаб — множитель. easing ключа — переход от него к следующему.
//   events: [{ t, type: 'face' | 'particles' | 'sound', …, once?, chance? }] — события на кадрах клипа.
// Слои: базовый (ноги, туловище — всё тело) и сколько угодно верхних с маской частей; верхний слой либо заменяет
//   части (override), либо добавляется к ним (additive). Клип с fullBody на базовом слое на время приглушает верхние.
// Кроссфейд: при смене клипа на слое прежний доигрывает и плавно уходит за fade секунд (начало перехода — тоже по
//   общему времени, поэтому и переход у всех одинаковый).
// Время клипа: t = (clock − start) × rate, где clock — общее игровое время (одно у сервера и всех клиентов), start —
//   начало клипа (его присылает сервер), rate — скорость: для ходьбы = скорость моба / speedRef. Поэтому у всех
//   игроков моб в одной и той же фазе, кости по сети не ходят. Случайность событий (chance) — тоже от (id, start).
// Пружины: вторичное движение частей (уши, хвост) от ускорения «источника» (голова, туловище) в системе моба.
//
// В кадре ничего не создаётся: клипы один раз компилируются в типизированные массивы, рабочие буферы — общие на
// аниматор, у моба — маленькое состояние (createState), созданное один раз.

const D2R = Math.PI / 180;
export const EASES = ['linear', 'step', 'in', 'out', 'inOut', 'sine', 'outBack', 'inBack'];
const EASE_FN = [
  (x) => x,
  () => 0,
  (x) => x * x,
  (x) => 1 - (1 - x) * (1 - x),
  (x) => (x < 0.5 ? 4 * x * x * x : 1 - ((-2 * x + 2) ** 3) / 2),
  (x) => 0.5 - 0.5 * Math.cos(Math.PI * x),
  (x) => 1 + 2.70158 * (x - 1) ** 3 + 1.70158 * (x - 1) ** 2, // с перелётом за конечное значение
  (x) => 2.70158 * x * x * x - 1.70158 * x * x,             // с замахом назад
];
export const ease = (name, x) => EASE_FN[Math.max(0, EASES.indexOf(name))](x);

const CHANNELS = { pos: 0, rot: 1, scl: 2 };
const STRIDE = 9; // на часть: позиция (3), поворот (3), масштаб (3)

// Компиляция клипов (один раз): defs — { имя: клип }, partNames — части модели по порядку
export function compileClips(defs, partNames) {
  const partIndex = new Map(partNames.map((n, i) => [n, i]));
  const list = Object.entries(defs).map(([name, d], index) => {
    if (!(d.duration > 0)) throw new Error(`Клип «${name}»: нужна длительность`);
    const channels = [];
    const parts = new Uint8Array(partNames.length);
    for (const [part, tracks] of Object.entries(d.tracks ?? {})) {
      const pi = partIndex.get(part);
      if (pi === undefined) throw new Error(`Клип «${name}»: нет части «${part}»`);
      for (const [chName, keys] of Object.entries(tracks)) {
        const ch = CHANNELS[chName];
        if (ch === undefined) throw new Error(`Клип «${name}», ${part}: дорожка «${chName}» (есть pos, rot, scl)`);
        if (!Array.isArray(keys) || !keys.length) throw new Error(`Клип «${name}», ${part}.${chName}: нет ключей`);
        const sorted = [...keys].sort((a, b) => a[0] - b[0]);
        const n = sorted.length;
        const times = new Float32Array(n), values = new Float32Array(n * 3), eases = new Uint8Array(n);
        sorted.forEach(([t, v, e = 'linear'], k) => {
          if (!(t >= 0 && t <= d.duration + 1e-6)) throw new Error(`Клип «${name}», ${part}.${chName}: время ${t} вне 0…${d.duration}`);
          const ei = EASES.indexOf(e);
          if (ei < 0) throw new Error(`Клип «${name}»: нет easing «${e}» (есть ${EASES.join(', ')})`);
          times[k] = t;
          eases[k] = ei;
          for (let i = 0; i < 3; i++) values[k * 3 + i] = v[i] * (ch === 1 ? D2R : 1);
        });
        channels.push({ part: pi, ch, times, values, eases });
        parts[pi] = 1;
      }
    }
    const loopFrom = d.loop ? d.loopFrom ?? 0 : 0;
    if (!(loopFrom >= 0 && loopFrom < d.duration)) throw new Error(`Клип «${name}»: loopFrom ${loopFrom} вне 0…${d.duration}`);
    const events = (d.events ?? []).map((e, i) => ({ ...e, index: i })).sort((a, b) => a.t - b.t);
    for (const e of events) if (!(e.t >= 0 && e.t <= d.duration)) throw new Error(`Клип «${name}»: событие в ${e.t} вне клипа`);
    return {
      name, index, loop: !!d.loop, loopFrom, duration: d.duration, speedRef: d.speedRef ?? 0, layer: d.layer ?? 'base',
      upper: d.upper ?? null, upperIndex: -1, fullBody: !!d.fullBody, look: d.look ?? 1, channels, parts, events,
    };
  });
  const byName = new Map(list.map((c) => [c.name, c]));
  for (const c of list) {
    if (!c.upper) continue;
    const u = byName.get(c.upper);
    if (!u) throw new Error(`Клип «${c.name}»: нет верхнего клипа «${c.upper}»`);
    c.upperIndex = u.index;
  }
  return { names: list.map((c) => c.name), list, byName };
}

// Время внутри клипа
export function clipTime(c, start, rate, clock) {
  const t = (clock - start) * rate;
  if (c.loop) {
    if (c.loopFrom > 0 && t < c.loopFrom) return t < 0 ? 0 : t; // вход
    const L = c.duration - c.loopFrom;
    return c.loopFrom + (((t - c.loopFrom) % L) + L) % L;
  }
  return t < 0 ? 0 : t > c.duration ? c.duration : t;
}

// Детерминированное «случайное» 0…1 по набору целых (одинаково у всех клиентов)
export function hash01(a, b, c, d) {
  let h = Math.imul(a | 0, 0x9e3779b1) ^ Math.imul(b | 0, 0x85ebca77) ^ Math.imul(c | 0, 0xc2b2ae3d) ^ Math.imul(d | 0, 0x27d4eb2f);
  h = Math.imul(h ^ (h >>> 15), 0x2c1b3c6d);
  h = Math.imul(h ^ (h >>> 12), 0x297a2d39);
  return ((h ^ (h >>> 15)) >>> 0) / 4294967296;
}

function setIdentity(buf, n) {
  for (let p = 0; p < n; p++) {
    const o = p * STRIDE;
    buf[o] = buf[o + 1] = buf[o + 2] = buf[o + 3] = buf[o + 4] = buf[o + 5] = 0;
    buf[o + 6] = buf[o + 7] = buf[o + 8] = 1;
  }
}

// Значения клипа в момент t — в buf (части без дорожек не трогаются)
function sampleClip(c, t, buf) {
  const chs = c.channels;
  for (let ci = 0; ci < chs.length; ci++) {
    const chn = chs[ci], times = chn.times, values = chn.values, eases = chn.eases;
    const n = times.length;
    const o = chn.part * STRIDE + chn.ch * 3;
    let k = 0;
    while (k < n - 1 && times[k + 1] <= t) k++;
    if (k === n - 1 || t <= times[0]) {
      const j = t <= times[0] ? 0 : n - 1;
      buf[o] = values[j * 3]; buf[o + 1] = values[j * 3 + 1]; buf[o + 2] = values[j * 3 + 2];
      continue;
    }
    const span = times[k + 1] - times[k];
    const x = EASE_FN[eases[k]](span > 0 ? (t - times[k]) / span : 1);
    for (let i = 0; i < 3; i++) {
      const a = values[k * 3 + i], b = values[(k + 1) * 3 + i];
      buf[o + i] = a + (b - a) * x;
    }
  }
}

export class Animator {
  // parts — имена частей по порядку; clips — compileClips(); layers — [{ name, mask?: [части], mode?: 'override'|'additive' }]
  // springs — [{ part, axis 0|1|2, src: часть-источник, k, damp, gain: { ax, ay, az, yaw }, limit }]
  constructor({ parts, clips, layers = [{ name: 'base' }], springs = [], fade = 0.15, maxEventGap = 0.5 }) {
    this.parts = parts;
    this.n = parts.length;
    this.clips = clips;
    this.fade = fade;
    this.maxEventGap = maxEventGap;
    this.layers = layers.map((L) => ({
      name: L.name, mode: L.mode ?? 'override',
      mask: L.mask ? Uint8Array.from(parts, (p) => (L.mask.includes(p) ? 1 : 0)) : null,
    }));
    this.layerIndex = new Map(this.layers.map((L, i) => [L.name, i]));
    const N = this.n * STRIDE;
    this.buf = this.layers.map(() => new Float32Array(N));
    this.has = this.layers.map(() => new Uint8Array(this.n));
    this.tmp = new Float32Array(N);
    // Пружины и их источники
    const sources = [...new Set(springs.map((s) => s.src))];
    this.sources = sources.map((n) => parts.indexOf(n));
    this.springs = springs.map((s) => ({
      part: parts.indexOf(s.part), axis: s.axis, src: sources.indexOf(s.src), k: s.k, damp: s.damp, limit: s.limit ?? 1,
      gain: [s.gain?.ax ?? 0, s.gain?.ay ?? 0, s.gain?.az ?? 0, s.gain?.yaw ?? 0],
    }));
    for (const s of this.springs) if (s.part < 0) throw new Error('Пружина: нет части');
    this.look = 1;      // вес поворота головы к цели — из базового клипа (после evaluate)
    this.upperWeight = 1;
  }

  // Состояние моба (создаётся один раз)
  createState(id = 0) {
    return {
      id,
      layers: this.layers.map(() => ({ clip: -1, start: 0, rate: 1, prev: -1, prevStart: 0, prevRate: 1, switched: -1e9, evT: NaN })),
      spring: new Float32Array(this.springs.length * 2),
      accel: new Float32Array(this.sources.length * 4), // сглаженные ускорения источников: ax, ay, az, yaw
    };
  }

  clip(nameOrIndex) {
    return typeof nameOrIndex === 'number' ? this.clips.list[nameOrIndex] : this.clips.byName.get(nameOrIndex);
  }

  // Поставить клип на его слой; клип базового слоя ставит и свой верхний (upper) — с тем же началом и скоростью
  // (хвост — в такт шагам). clock — сейчас; fadeAt — когда начать кроссфейд по общему времени: если всем клиентам
  // передать одно и то же (например, начало клипа + небольшая задержка на доставку), переход тоже одинаков у всех
  play(st, nameOrIndex, start, rate = 1, clock = start, fadeAt = start) {
    const c = this.clip(nameOrIndex);
    if (!c) return false;
    this.#set(st, this.layerIndex.get(c.layer) ?? 0, c.index, start, rate, clock, fadeAt);
    if (c.upperIndex >= 0) {
      const u = this.clips.list[c.upperIndex];
      this.#set(st, this.layerIndex.get(u.layer) ?? 0, u.index, start, rate, clock, fadeAt);
    }
    return true;
  }

  #set(st, li, ci, start, rate, clock, fadeAt) {
    const L = st.layers[li];
    if (L.clip === ci && L.start === start && L.rate === rate) return;
    if (L.clip >= 0) {
      // Кроссфейд от того, что сейчас на экране (если прежний ещё не ушёл — от него и остаёмся)
      if (clock - L.switched >= this.fade || L.prev < 0) {
        L.prev = L.clip;
        L.prevStart = L.start;
        L.prevRate = L.rate;
      }
      L.switched = fadeAt;
    }
    L.clip = ci;
    L.start = start;
    L.rate = rate;
    L.evT = NaN;
  }

  // Поза в момент clock: pose.list[i] = { pos, rot, scl } (радианы). events — массив, куда добавляются сработавшие
  // события (ссылки на события клипов) — или null, если события не нужны (далёкий моб)
  evaluate(st, clock, pose, events = null) {
    const n = this.n;
    let baseFull = 0, look = 1;
    for (let li = 0; li < this.layers.length; li++) {
      const L = st.layers[li], buf = this.buf[li], has = this.has[li];
      setIdentity(buf, n);
      has.fill(0);
      if (L.clip < 0) continue;
      const c = this.clips.list[L.clip];
      sampleClip(c, clipTime(c, L.start, L.rate, clock), buf);
      for (let p = 0; p < n; p++) has[p] = c.parts[p];
      let w = 1;
      if (L.prev >= 0) {
        w = (clock - L.switched) / this.fade;
        if (w >= 1) { w = 1; L.prev = -1; } else if (w < 0) w = 0; // кроссфейд ещё не начался — прежний клип
      }
      if (w < 1) {
        const pc = this.clips.list[L.prev], tmp = this.tmp;
        setIdentity(tmp, n);
        sampleClip(pc, clipTime(pc, L.prevStart, L.prevRate, clock), tmp);
        for (let p = 0; p < n; p++) has[p] |= pc.parts[p];
        for (let i = 0; i < n * STRIDE; i++) buf[i] = tmp[i] + (buf[i] - tmp[i]) * w;
        if (li === 0) {
          baseFull = (pc.fullBody ? 1 : 0) * (1 - w) + (c.fullBody ? 1 : 0) * w;
          look = pc.look * (1 - w) + c.look * w;
        }
      } else if (li === 0) {
        baseFull = c.fullBody ? 1 : 0;
        look = c.look;
      }
      if (events) this.#events(st, L, c, clock, events);
    }
    // Слои → поза: базовый целиком, верхние по маске (приглушены, пока базовый клип — на всё тело)
    const base = this.buf[0];
    this.upperWeight = 1 - baseFull;
    this.look = look;
    for (let p = 0; p < n; p++) {
      const o = p * STRIDE;
      let px = base[o], py = base[o + 1], pz = base[o + 2], rx = base[o + 3], ry = base[o + 4], rz = base[o + 5];
      let sx = base[o + 6], sy = base[o + 7], sz = base[o + 8];
      for (let li = 1; li < this.layers.length; li++) {
        const Ld = this.layers[li];
        if ((Ld.mask && !Ld.mask[p]) || !this.has[li][p]) continue;
        const b = this.buf[li], u = this.upperWeight;
        if (Ld.mode === 'additive') {
          px += b[o] * u; py += b[o + 1] * u; pz += b[o + 2] * u;
          rx += b[o + 3] * u; ry += b[o + 4] * u; rz += b[o + 5] * u;
          sx *= 1 + (b[o + 6] - 1) * u; sy *= 1 + (b[o + 7] - 1) * u; sz *= 1 + (b[o + 8] - 1) * u;
        } else {
          px += (b[o] - px) * u; py += (b[o + 1] - py) * u; pz += (b[o + 2] - pz) * u;
          rx += (b[o + 3] - rx) * u; ry += (b[o + 4] - ry) * u; rz += (b[o + 5] - rz) * u;
          sx += (b[o + 6] - sx) * u; sy += (b[o + 7] - sy) * u; sz += (b[o + 8] - sz) * u;
        }
      }
      const q = pose.list[p];
      q.pos[0] = px; q.pos[1] = py; q.pos[2] = pz;
      q.rot[0] = rx; q.rot[1] = ry; q.rot[2] = rz;
      q.scl[0] = sx; q.scl[1] = sy; q.scl[2] = sz;
    }
    return pose;
  }

  // События клипа между прошлым и нынешним моментом (с учётом повторов цикла)
  #events(st, L, c, clock, out) {
    const t1 = (clock - L.start) * L.rate;
    let t0 = L.evT;
    L.evT = t1;
    if (!c.events.length) return;
    if (Number.isNaN(t0)) t0 = t1 > 0.25 ? t1 : Math.min(t1, 0) - 1e-6; // только что начался — с начала
    if (t1 - t0 > this.maxEventGap || t1 <= t0) return;           // большой скачок (моб был далеко) — без залпа
    // Цикл: события входа (раньше loopFrom) — один раз, остальные — каждый круг loopFrom…duration
    const from = c.loopFrom, span = c.duration - from;
    const k0 = c.loop ? Math.max(0, Math.floor((t0 - from) / span)) : 0, k1 = c.loop ? Math.max(0, Math.floor((t1 - from) / span)) : 0;
    const evs = c.events;
    for (let k = k0; k <= k1; k++) {
      for (let ei = 0; ei < evs.length; ei++) {
        const e = evs[ei];
        if (c.loop && e.t < from && k > 0) continue;
        const te = c.loop && e.t >= from ? from + k * span + (e.t - from) : e.t;
        if (te <= t0 || te > t1 || (e.once && k > 0)) continue;
        if (e.chance !== undefined && hash01(st.id, Math.round(L.start * 100), k, e.index) >= e.chance) continue;
        out.push(e);
      }
    }
  }

  // Пружины: шаг по ускорениям источников. acc — Float32Array(источники × 4): ax, ay, az (блоки/с², система моба), yaw (рад/с)
  springStep(st, dt, acc) {
    const s = st.spring;
    const steps = Math.min(8, Math.max(1, Math.ceil(dt * 60)));
    const h = dt / steps;
    for (let i = 0; i < this.springs.length; i++) {
      const sp = this.springs[i], g = sp.gain, o = sp.src * 4;
      const drive = g[0] * acc[o] + g[1] * acc[o + 1] + g[2] * acc[o + 2] + g[3] * acc[o + 3];
      let x = s[i * 2], v = s[i * 2 + 1];
      for (let j = 0; j < steps; j++) {
        v += (-sp.k * x - sp.damp * v + drive) * h;
        x += v * h;
        if (x > sp.limit) { x = sp.limit; v = 0; } else if (x < -sp.limit) { x = -sp.limit; v = 0; }
      }
      s[i * 2] = x;
      s[i * 2 + 1] = v;
    }
  }

  // Прибавить пружины к позе
  springApply(st, pose) {
    const s = st.spring;
    for (let i = 0; i < this.springs.length; i++) {
      const sp = this.springs[i];
      pose.list[sp.part].rot[sp.axis] += s[i * 2];
    }
  }

  springReset(st) {
    st.spring.fill(0);
    st.accel.fill(0);
  }
}
