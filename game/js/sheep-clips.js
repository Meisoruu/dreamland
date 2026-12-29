// Клипы овцы — данные для mob-anim.js (по листу анимаций, docs/sheep-concept-anims.webp). Характер: ленивая,
// наглая, любопытная — мультяшно: ожидание (замах), пик и возврат, сжатие и растяжение, уши запаздывают.
// Объект целиком можно сохранить в JSON (JSON.stringify) — вспомогательные функции ниже только строят ключи.
//
// Единицы: pos — пиксели модели (сдвиг от пивота части), rot — градусы, scl — множитель. Части — из sheep-rig.js.
// Знаки: голова rot.x < 0 — нос вниз, rot.z — наклон набок; нога rot.x > 0 — копыто вперёд; ухо rot.z > 0 — вниз,
// < 0 — торчком, rot.y — назад (левое +, правое −); хвост rot.x < 0 — вверх, rot.y — вбок; root — всё тело (rot.z —
// крен, rot.x > 0 — нос вверх); body — пивот внизу, его масштаб — сжатие и растяжение туловища вместе с головой.
// Лица — события face (sheep-faces.js), частицы — события particles (particles.js), звук — sound (sound-logic.js).
//
// Порядок клипов = номер клипа в сети (PROTOCOL): менять — только вместе с версией протокола.

// Качание между a и b: n полных качаний за dur
function osc(dur, a, b, n = 1, e = 'sine') {
  const keys = [];
  for (let i = 0; i <= 2 * n; i++) keys.push([(dur * i) / (2 * n), i % 2 ? b : a, e]);
  return keys;
}
const hold = (dur, v) => [[0, v], [dur, v]];
// Дрожь: около base с размахом amp, затухает от t0 к t1
function tremble(t0, t1, base, amp, step = 0.05) {
  const keys = [];
  for (let i = 0, t = t0; t < t1 - 1e-6; i++, t = t0 + i * step) {
    const k = 1 - (t - t0) / (t1 - t0), s = i % 2 ? -1 : 1;
    keys.push([+t.toFixed(3), base.map((v, j) => +(v + amp[j] * s * k).toFixed(2))]);
  }
  return keys;
}
const R0 = [0, 0, 0], S1 = [1, 1, 1];
const X = (deg) => [deg, 0, 0], Z = (deg) => [0, 0, deg];
// Ноги парами: перед (FL, FR) и зад (BL, BR); по диагонали (шаг): FL с BR и FR с BL
const legsFB = (front, back) => ({ legFL: { rot: front }, legFR: { rot: front }, legBL: { rot: back }, legBR: { rot: back } });
const legsDiag = (a, b) => ({ legFL: { rot: a }, legBR: { rot: a }, legFR: { rot: b }, legBL: { rot: b } });
const ears = (keys) => ({ earL: { rot: keys }, earR: { rot: keys } });
export const SLEEP_Y = -3; // лёжа: на сколько пикселей ниже (ноги подогнуты под туловище)
const FOLD = 83;           // подогнутые ноги, градусы

// Подскок радости, начиная с t0: присела — толчок — вверх (ноги поджаты) — приземлилась; уши хлопают с опозданием
function hop(t0) {
  return {
    root: [[t0, R0, 'out'], [t0 + 0.08, [0, 0.3, 0], 'out'], [t0 + 0.22, [0, 3.5, 0], 'in'], [t0 + 0.4, R0]],
    body: [[t0, [1.14, 0.82, 1.14], 'out'], [t0 + 0.08, [0.86, 1.2, 0.86], 'inOut'], [t0 + 0.3, [1, 1.02, 1], 'in'], [t0 + 0.4, [1.16, 0.82, 1.16], 'outBack']],
    front: [[t0, X(-8)], [t0 + 0.1, X(36), 'inOut'], [t0 + 0.34, X(36), 'in'], [t0 + 0.4, R0]],
    back: [[t0, X(8)], [t0 + 0.1, X(-36), 'inOut'], [t0 + 0.34, X(-36), 'in'], [t0 + 0.4, R0]],
    ears: [[t0 + 0.04, Z(18)], [t0 + 0.16, Z(-38), 'out'], [t0 + 0.34, Z(-20)], [t0 + 0.44, Z(22), 'out']],
  };
}
const HOPS = [0.1, 0.6, 1.1].map(hop);
const series = (key, first, last) => [first, ...HOPS.flatMap((h) => h[key]), last];

export const SHEEP_CLIPS = {
  // 14. Покой (фон): дышит, лениво кивает; уши, хвост и наклон головы — верхний слой; моргает — система лиц
  idle: {
    loop: true, duration: 4, upper: 'upperIdle', look: 0.6,
    tracks: {
      body: { scl: osc(4, S1, [1.01, 1.02, 1.01], 2) },
      head: { rot: osc(4, R0, X(-3), 1) },
    },
  },

  // 1. Ходьба вразвалку: шаг по диагонали, крен до 5°, подпрыгивает дважды за шаг, голова кивает, уши запаздывают.
  //    Лицо — base (от сервера)
  walk: {
    loop: true, duration: 0.8, speedRef: 1.1, upper: 'upperWalk', look: 0.5,
    tracks: {
      root: { pos: osc(0.8, [0, 0.35, 0], [0, 1.05, 0], 2), rot: osc(0.8, Z(5), Z(-5), 1, 'inOut') },
      body: { scl: osc(0.8, [1.03, 0.96, 1.03], [0.99, 1.02, 0.99], 2) },
      head: { rot: [[0, X(-2), 'sine'], [0.05, X(-4), 'sine'], [0.25, X(2), 'sine'], [0.45, X(-4), 'sine'], [0.65, X(2), 'sine'], [0.8, X(-2)]] },
      // уши — на 0.1 с позже подскока
      ...ears([[0, Z(4), 'sine'], [0.1, Z(9), 'sine'], [0.3, Z(-2), 'sine'], [0.5, Z(9), 'sine'], [0.7, Z(-2), 'sine'], [0.8, Z(4)]]),
      ...legsDiag(osc(0.8, X(26), X(-26), 1, 'inOut'), osc(0.8, X(-26), X(26), 1, 'inOut')),
    },
    events: [
      { t: 0.02, type: 'sound', name: 'step:grass', gain: 0.3, near: 10 },
      { t: 0.42, type: 'sound', name: 'step:grass', gain: 0.3, near: 10 },
      { t: 0.02, type: 'particles', kind: 'dust', part: 'legFL', n: 1, chance: 0.35 },
      { t: 0.42, type: 'particles', kind: 'dust', part: 'legFR', n: 1, chance: 0.35 },
    ],
  },

  // 2. Жевание травы: замах вверх — голова к земле — 3 жевка (травинки у рта, лицо happy) — голова вверх, язык набок
  graze: {
    loop: true, duration: 2.4, upper: 'upperIdle', look: 0,
    tracks: {
      head: {
        rot: [[0, R0, 'inOut'], [0.15, X(6), 'inOut'], [0.45, X(-58), 'out'],
          [0.65, X(-50), 'inOut'], [0.85, X(-58), 'inOut'], [1.05, X(-50), 'inOut'], [1.25, X(-58), 'inOut'], [1.45, X(-50), 'inOut'], [1.65, X(-58), 'inOut'],
          [1.95, [6, 0, 5], 'outBack'], [2.4, R0]],
      },
      root: { rot: [[0, R0, 'inOut'], [0.45, X(-5)], [1.65, X(-5), 'inOut'], [1.95, R0], [2.4, R0]] },
      body: { scl: [[0, S1], [0.45, [1.02, 0.98, 1.02]], [1.65, [1.02, 0.98, 1.02], 'inOut'], [1.95, [0.98, 1.03, 0.98], 'inOut'], [2.4, S1]] },
      ...ears([[0, R0], [0.5, Z(14)], [1.65, Z(14), 'out'], [1.85, Z(-10), 'out'], [2.4, R0]]),
      ...legsFB([[0, R0], [0.45, X(6)], [1.65, X(6)], [1.95, R0], [2.4, R0]], [[0, R0], [0.45, X(-3)], [1.65, X(-3)], [1.95, R0], [2.4, R0]]),
    },
    events: [
      { t: 0.4, type: 'face', face: 'happy', dur: 1.4 },
      { t: 0.65, type: 'particles', kind: 'grass', part: 'face', at: [0, -4, -1], n: 2 },
      { t: 1.05, type: 'particles', kind: 'grass', part: 'face', at: [0, -4, -1], n: 1 },
      { t: 1.45, type: 'particles', kind: 'grass', part: 'face', at: [0, -4, -1], n: 2 },
      { t: 0.65, type: 'sound', name: 'break:grass', gain: 0.25, near: 10 },
      { t: 1.45, type: 'sound', name: 'break:grass', gain: 0.2, near: 10 },
      { t: 1.8, type: 'face', face: 'base', dur: 0.6 },
    ],
  },

  // 3. Зевок: голова вниз (замах) — запрокинулась, туловище вытянулось, лицо yawn — сонно возвращается
  yawn: {
    duration: 1.8, fullBody: true, look: 0, upper: 'upperIdle',
    tracks: {
      head: { rot: [[0, R0, 'inOut'], [0.2, X(-6), 'inOut'], [0.6, [30, 0, -6], 'out'], [1.1, [28, 0, -6], 'inOut'], [1.8, X(-4)]] },
      body: { scl: [[0, S1, 'inOut'], [0.2, [1.03, 0.96, 1.03], 'inOut'], [0.6, [0.97, 1.07, 0.98], 'out'], [1.1, [0.97, 1.06, 0.98], 'inOut'], [1.8, S1]] },
      root: { rot: [[0, R0], [0.6, X(4), 'inOut'], [1.1, X(4), 'inOut'], [1.8, R0]] },
      ...ears([[0, R0], [0.6, [0, 0, 24], 'inOut'], [1.2, [0, 0, 22], 'inOut'], [1.8, Z(10)]]),
      ...legsFB([[0, R0], [0.6, X(-6)], [1.1, X(-6)], [1.8, R0]], hold(1.8, R0)),
    },
    events: [
      { t: 0.4, type: 'face', face: 'yawn', dur: 0.9 },
      { t: 1.3, type: 'face', face: 'sleepy', dur: 0.5 },
    ],
  },

  // 4. Сон: вход (веки тяжелеют, клюёт носом, ноги подгибаются, ложится) — потом цикл: дышит ±2% за 3.2 с, Z вверх
  sleep: {
    loop: true, loopFrom: 1.8, duration: 5, upper: 'upperSleep', look: 0,
    tracks: {
      root: { pos: [[0, R0, 'inOut'], [0.9, [0, -0.3, 0], 'inOut'], [1.5, [0, SLEEP_Y - 0.4, 0], 'out'], [1.8, [0, SLEEP_Y, 0]], [5, [0, SLEEP_Y, 0]]] },
      body: { scl: [[0, S1], [0.8, S1, 'inOut'], [1.45, [1.05, 0.94, 1.05], 'out'], [1.8, [0.99, 0.98, 0.99], 'sine'], [3.4, [1.01, 1.02, 1.01], 'sine'], [5, [0.99, 0.98, 0.99]]] },
      // клюёт носом и вздрагивает — потом голова опускается
      head: { rot: [[0, R0, 'inOut'], [0.6, X(-5), 'in'], [0.72, X(-1), 'out'], [1.3, X(-16), 'inOut'], [1.8, X(-15), 'sine'], [3.4, X(-17), 'sine'], [5, X(-15)]] },
      ...ears([[0, R0], [1.3, Z(28), 'inOut'], [1.8, Z(28)], [5, Z(28)]]),
      ...legsFB([[0, R0], [0.55, R0, 'inOut'], [1.3, X(-FOLD)], [1.8, X(-FOLD)], [5, X(-FOLD)]], [[0, R0], [0.55, R0, 'inOut'], [1.3, X(FOLD)], [1.8, X(FOLD)], [5, X(FOLD)]]),
    },
    events: [
      { t: 0, type: 'face', face: 'sleepy', dur: 1.9 },
      { t: 2.4, type: 'particles', kind: 'z', part: 'head', at: [3, 10, -2], n: 1 },
      { t: 2.6, type: 'sound', name: 'snore', gain: 0.8, near: 12 },
    ],
  },

  // 5. Прыжок: присела (сжатие) — толчок с вытягиванием — ноги поджаты — приземлилась со сжатием и пылью — возврат
  jump: {
    duration: 0.55, look: 0.3, upper: 'upperIdle',
    tracks: {
      root: { pos: [[0, R0, 'out'], [0.12, [0, -0.3, 0], 'out'], [0.28, [0, 3.2, 0], 'in'], [0.42, R0], [0.55, R0]] },
      body: { scl: [[0, S1, 'out'], [0.12, [1.15, 0.8, 1.15], 'in'], [0.2, [0.86, 1.2, 0.86], 'out'], [0.32, [0.98, 1.03, 0.98], 'in'], [0.42, [1.17, 0.8, 1.17], 'outBack'], [0.55, S1]] },
      head: { rot: [[0, R0], [0.12, X(-8)], [0.24, X(10)], [0.42, X(-10), 'outBack'], [0.55, R0]] },
      tuft: { scl: [[0, S1], [0.2, [0.9, 1.25, 0.9], 'out'], [0.42, [1.15, 0.8, 1.15], 'outBack'], [0.55, S1]] },
      ...ears([[0, R0], [0.15, Z(-10)], [0.24, Z(28), 'out'], [0.4, Z(-15)], [0.48, Z(20), 'out'], [0.55, R0]]),
      ...legsFB([[0, R0], [0.12, X(-10)], [0.2, X(38), 'out'], [0.36, X(38), 'in'], [0.42, R0], [0.55, R0]],
        [[0, R0], [0.12, X(10)], [0.2, X(-38), 'out'], [0.36, X(-38), 'in'], [0.42, R0], [0.55, R0]]),
    },
    events: [
      { t: 0.12, type: 'face', face: 'blink', dur: 0.32 },
      { t: 0.42, type: 'particles', kind: 'dust', part: 'legBL', n: 3 },
      { t: 0.42, type: 'particles', kind: 'dust', part: 'legFR', n: 2 },
      { t: 0.42, type: 'sound', name: 'step:grass', gain: 0.35, near: 10 },
    ],
  },

  // 6. Испуг: резкий подскок, ноги врозь, «!!», уши торчком, лицо scared — затем дрожь
  scared: {
    duration: 0.95, fullBody: true, look: 0.5, upper: 'upperIdle',
    tracks: {
      root: {
        pos: [[0, R0, 'out'], [0.04, [0, -0.8, 0], 'out'], [0.18, [0, 4.5, 1.5], 'in'], [0.32, [0, 0, 2], 'out'], [0.95, R0]],
        rot: [[0, R0], [0.32, R0], ...tremble(0.35, 0.9, R0, Z(3)), [0.95, R0]],
      },
      body: { scl: [[0, S1], [0.04, [1.12, 0.85, 1.12], 'out'], [0.12, [0.86, 1.2, 0.86], 'inOut'], [0.32, [1.14, 0.85, 1.14], 'outBack'], [0.45, S1], [0.95, S1]] },
      head: { rot: [[0, R0], [0.08, X(18), 'out'], [0.4, X(10)], [0.95, R0]] },
      ...ears([[0, R0], [0.06, Z(-48), 'outBack'], [0.6, Z(-40)], [0.95, Z(-20)]]),
      ...legsFB([[0, R0], [0.06, X(45), 'out'], [0.28, X(45), 'in'], [0.34, X(8)], [0.95, R0]],
        [[0, R0], [0.06, X(-45), 'out'], [0.28, X(-45), 'in'], [0.34, X(-8)], [0.95, R0]]),
    },
    events: [
      { t: 0, type: 'face', face: 'scared', dur: 1.0 },
      { t: 0, type: 'particles', kind: 'bang', part: 'head', at: [0, 13, -3], n: 2 },
      { t: 0.45, type: 'particles', kind: 'sweat', part: 'head', at: [7, 6, -2], n: 2 },
    ],
  },

  // 7. Удар: наклон от удара, сплющило, лицо knocked ~0.4 с, дрожь, зигзаги удара
  hurt: {
    duration: 0.75, fullBody: true, look: 0, upper: 'upperIdle',
    tracks: {
      root: {
        pos: [[0, R0], [0.08, [0, 1.5, 0], 'out'], [0.25, R0], [0.75, R0]],
        rot: [[0, R0], [0.06, [-6, 0, 16], 'out'], [0.18, [-2, 0, 6]], ...tremble(0.22, 0.65, Z(2), Z(4)), [0.75, R0]],
      },
      body: { scl: [[0, [1.2, 0.78, 1.2], 'outBack'], [0.25, S1], [0.75, S1]] },
      head: { rot: [[0, R0], [0.06, [14, 0, 12], 'out'], [0.4, X(-3), 'inOut'], [0.75, R0]] },
      ...ears([[0, R0], [0.06, Z(45), 'out'], [0.3, Z(-10)], [0.75, R0]]),
    },
    events: [
      { t: 0, type: 'face', face: 'knocked', dur: 0.4 },
      { t: 0.02, type: 'particles', kind: 'hit', part: 'head', at: [0, 9, -4], n: 3 },
    ],
  },
  // 7б. Смерть: удар — качнулась — завалилась на бок (отскок), ноги торчат и дёргаются, лицо knocked, лежит
  death: {
    duration: 2.4, fullBody: true, look: 0, upper: 'upperIdle',
    tracks: {
      root: {
        rot: [[0, R0], [0.06, [-4, 0, 12], 'out'], [0.2, Z(4), 'inOut'], [0.32, Z(-6), 'in'], [0.75, Z(92), 'in'], [0.88, Z(84), 'out'], [1.0, Z(90), 'inOut'], [2.4, Z(90)]],
        pos: [[0, R0], [0.32, R0], [0.75, [0, 9.5, 0]], [2.4, [0, 9.5, 0]]],
      },
      body: { scl: [[0, [1.18, 0.8, 1.18], 'outBack'], [0.25, S1], [0.75, S1], [0.85, [1.08, 0.92, 1.08], 'out'], [1.0, S1], [2.4, S1]] },
      head: { rot: [[0, R0], [0.06, [14, 0, 12], 'out'], [0.75, X(-6)], [2.4, X(-6)]] },
      tail: { rot: [[0, R0], [0.8, X(20)], [2.4, X(20)]] },
      ...ears([[0, R0], [0.06, Z(45), 'out'], [0.8, Z(30)], [2.4, Z(30)]]),
      ...legsFB([[0, R0], [0.75, X(12)], [1.3, X(12)], [1.4, X(24)], [1.5, X(12)], [2.4, X(12)]],
        [[0, R0], [0.75, X(-12)], [1.3, X(-12)], [1.4, X(-24)], [1.5, X(-12)], [2.4, X(-12)]]),
    },
    events: [
      { t: 0, type: 'face', face: 'knocked', dur: 30 },
      { t: 0.02, type: 'particles', kind: 'hit', part: 'head', at: [0, 9, -4], n: 3 },
      { t: 0.75, type: 'particles', kind: 'dust', part: 'body', at: [-8, 0, 0], n: 5 },
      { t: 0.75, type: 'sound', name: 'step:grass', gain: 0.5, near: 12 },
    ],
  },

  // 8. Радостные подскоки: три упругих подскока, язык набок, уши хлопают вверх, хвост виляет
  joy_hop: {
    duration: 1.6, fullBody: true, look: 0.4, upper: 'upperIdle',
    tracks: {
      root: { pos: series('root', [0, R0], [1.6, R0]) },
      body: { scl: series('body', [0, S1], [1.6, S1]) },
      head: { rot: [[0, R0], [0.32, X(10)], [0.5, R0], [0.82, X(10)], [1.0, R0], [1.32, X(10)], [1.5, R0], [1.6, R0]] },
      tail: { rot: osc(1.6, [0, 25, 0], [0, -25, 0], 4) },
      ...legsFB(series('front', [0, R0], [1.6, R0]), series('back', [0, R0], [1.6, R0])),
      ...ears(series('ears', [0, R0], [1.6, R0])),
    },
    events: [
      { t: 0, type: 'face', face: 'wink', dur: 1.6 },
      { t: 0.5, type: 'particles', kind: 'dust', part: 'legBL', n: 2 },
      { t: 1.0, type: 'particles', kind: 'dust', part: 'legBL', n: 2 },
      { t: 1.5, type: 'particles', kind: 'dust', part: 'legBL', n: 2 },
    ],
  },

  // 9. Паника: галоп, корпус наклонён вперёд, голова чуть поднята, уши назад, капли пота, лицо scared
  panic_run: {
    loop: true, duration: 0.42, speedRef: 3.6, look: 0, upper: 'upperRun',
    tracks: {
      root: { pos: osc(0.42, [0, 0.9, 0], [0, 2.7, 0]), rot: osc(0.42, X(-10), X(-4)) },
      body: { scl: osc(0.42, [1.06, 0.92, 1.04], [0.95, 1.06, 0.97]) },
      head: { rot: osc(0.42, X(14), X(8)) },
      earL: { rot: hold(0.42, [0, 45, 12]) },
      earR: { rot: hold(0.42, [0, -45, 12]) },
      tail: { rot: hold(0.42, X(-25)) },
      ...legsFB(osc(0.42, X(40), X(-35), 1, 'inOut'), osc(0.42, X(-35), X(40), 1, 'inOut')),
    },
    events: [
      { t: 0, type: 'face', face: 'scared', dur: 0.45 },
      { t: 0.04, type: 'sound', name: 'step:grass', gain: 0.35, near: 12 },
      { t: 0.25, type: 'sound', name: 'step:grass', gain: 0.3, near: 12 },
      { t: 0.04, type: 'particles', kind: 'dust', part: 'legBL', n: 2, chance: 0.7 },
      { t: 0.1, type: 'particles', kind: 'sweat', part: 'head', at: [7, 6, -3], n: 1, once: true },
      { t: 0.1, type: 'particles', kind: 'sweat', part: 'head', at: [-7, 6, -3], n: 1, chance: 0.35 },
    ],
  },

  // 10. Тык головой: голову назад, отклонилась (замах) — резкий выпад всем корпусом — звезда удара — возврат
  headbutt: {
    duration: 1.0, look: 0, upper: 'upperIdle',
    tracks: {
      root: { pos: [[0, R0, 'inOut'], [0.35, [0, 0, 2.5], 'in'], [0.45, [0, 0, -4.5], 'out'], [0.6, [0, 0, -3.5], 'inOut'], [1.0, R0]] },
      head: { rot: [[0, R0, 'inOut'], [0.35, X(16), 'in'], [0.45, X(-24), 'outBack'], [0.7, X(-14), 'inOut'], [1.0, R0]] },
      body: { scl: [[0, S1], [0.35, [1.05, 0.97, 0.9], 'in'], [0.45, [0.94, 1.02, 1.12], 'out'], [0.6, S1], [1.0, S1]] },
      ...ears([[0, R0], [0.35, Z(-15)], [0.45, Z(35), 'out'], [0.75, R0], [1.0, R0]]),
      ...legsFB([[0, R0], [0.35, X(-14)], [0.45, X(16), 'out'], [1.0, R0]], [[0, R0], [0.35, X(14)], [0.45, X(-18), 'out'], [1.0, R0]]),
    },
    events: [
      { t: 0.25, type: 'face', face: 'blink', dur: 0.4 },
      { t: 0.45, type: 'particles', kind: 'star', part: 'face', at: [0, 0, -3], n: 4 },
      { t: 0.45, type: 'sound', name: 'step:grass', gain: 0.4, near: 10 },
    ],
  },

  // 11. Потягивание (как кошка): передние ноги вперёд, грудь вниз, зад вверх, хвост вверх, зевок, покачивание
  stretch: {
    duration: 2.2, fullBody: true, look: 0, upper: 'upperIdle',
    tracks: {
      root: {
        rot: [[0, R0, 'inOut'], [0.6, X(-10), 'inOut'], [1.6, X(-10), 'inOut'], [2.2, R0]],
        pos: [[0, R0, 'inOut'], [0.6, [0, 0.7, -0.5], 'inOut'], [0.85, [0, 0.7, -1.3], 'inOut'], [1.1, [0, 0.7, 0], 'inOut'], [1.35, [0, 0.7, -1.3], 'inOut'], [1.6, [0, 0.7, -0.5], 'inOut'], [2.2, R0]],
      },
      body: { scl: [[0, S1, 'inOut'], [0.6, [0.97, 0.96, 1.1], 'inOut'], [1.6, [0.97, 0.96, 1.1], 'inOut'], [1.9, [1.02, 1.03, 0.98], 'inOut'], [2.2, S1]] },
      head: { rot: [[0, R0, 'inOut'], [0.7, X(22), 'inOut'], [1.5, X(22), 'inOut'], [2.2, R0]] },
      tail: { rot: [[0, R0], [0.6, X(-35), 'outBack'], [1.6, X(-35)], [2.2, R0]] },
      ...ears([[0, R0], [0.7, Z(20)], [1.5, Z(20)], [2.2, R0]]),
      ...legsFB([[0, R0, 'inOut'], [0.6, X(42), 'inOut'], [1.6, X(42), 'inOut'], [2.2, R0]], [[0, R0, 'inOut'], [0.6, X(-12), 'inOut'], [1.6, X(-12), 'inOut'], [2.2, R0]]),
    },
    events: [
      { t: 0.6, type: 'face', face: 'yawn', dur: 0.9 },
      { t: 1.5, type: 'face', face: 'sleepy', dur: 0.5 },
    ],
  },

  // 12. Приседание с удержанием: чуть вверх (замах) — присела, голова низко, держит (лениво жмурится) — встала с отскоком
  crouch: {
    duration: 1.4, look: 0.3, upper: 'upperIdle',
    tracks: {
      root: { pos: [[0, R0], [0.1, [0, 0.3, 0]], [0.35, [0, -0.6, 0], 'out'], [1.0, [0, -0.6, 0], 'in'], [1.2, [0, 0.4, 0]], [1.4, R0]] },
      body: { scl: [[0, S1, 'out'], [0.1, [0.97, 1.04, 0.97], 'in'], [0.35, [1.12, 0.8, 1.06], 'outBack'], [1.0, [1.12, 0.8, 1.06], 'in'], [1.2, [0.96, 1.07, 0.97], 'out'], [1.4, S1]] },
      head: { rot: [[0, R0], [0.35, X(-20), 'out'], [1.0, X(-20), 'in'], [1.2, X(6)], [1.4, R0]] },
      ...ears([[0, R0], [0.35, Z(25)], [1.0, Z(25)], [1.25, Z(-12), 'out'], [1.4, R0]]),
      ...legsFB([[0, R0], [0.35, X(20)], [1.0, X(20)], [1.2, R0], [1.4, R0]], [[0, R0], [0.35, X(-20)], [1.0, X(-20)], [1.2, R0], [1.4, R0]]),
    },
    events: [{ t: 0.4, type: 'face', face: 'sleepy', dur: 0.55 }],
  },

  // 13. Заметила игрока: вздрогнула (замах) — выпрямилась, уши торчком, «!» над головой; голова — к игроку
  //     (поворот и наклон присылает сервер: до 60° и 25°, сглаживается). Разовый — дальше держит позу
  notice_player: {
    duration: 1.0, upper: 'upperCurious', look: 1,
    tracks: {
      head: { rot: [[0, R0], [0.12, X(-6), 'out'], [0.35, X(8), 'outBack'], [1.0, X(6)]] },
      body: { scl: [[0, S1], [0.12, [1.04, 0.95, 1.04], 'out'], [0.35, [0.97, 1.05, 0.97], 'outBack'], [1.0, [0.98, 1.03, 0.98]]] },
      tail: { rot: [[0, R0], [0.35, X(-15)], [1.0, X(-12)]] },
      ...ears([[0, R0], [0.12, Z(10)], [0.32, Z(-38), 'outBack'], [1.0, Z(-30)]]),
    },
    events: [
      { t: 0.1, type: 'face', face: 'surprised', dur: 1.0 },
      { t: 0.15, type: 'particles', kind: 'bang', part: 'head', at: [0, 13, -3], n: 1 },
    ],
  },

  // Пробуждение (после сна): встаёт, потягивается, зевает
  wake: {
    duration: 1.6, fullBody: true, look: 0.3, upper: 'upperIdle',
    tracks: {
      root: { pos: [[0, [0, SLEEP_Y, 0], 'out'], [0.7, R0, 'outBack'], [1.6, R0]] },
      body: { scl: [[0, S1], [0.7, S1, 'inOut'], [1.0, [0.95, 1.07, 1.02], 'inOut'], [1.4, S1], [1.6, S1]] },
      head: { rot: [[0, X(-14), 'inOut'], [0.7, R0, 'inOut'], [1.0, X(18), 'inOut'], [1.4, R0], [1.6, R0]] },
      ...ears([[0, Z(28), 'inOut'], [0.8, R0], [1.6, R0]]),
      ...legsFB([[0, X(-FOLD), 'in'], [0.7, R0], [1.6, R0]], [[0, X(FOLD), 'in'], [0.7, R0], [1.6, R0]]),
    },
    events: [{ t: 0.75, type: 'face', face: 'yawn', dur: 0.7 }],
  },

  // ===== Верхний слой (голова, уши, хвост) — добавляется к базовому =====
  // Покой: уши изредка дёргаются (с перелётом), хвост взмахивает, голова любопытно склоняется
  upperIdle: {
    loop: true, duration: 4, layer: 'upper',
    tracks: {
      earL: { rot: [[0, R0], [1.25, R0, 'out'], [1.32, [0, -8, -30], 'in'], [1.42, Z(6), 'out'], [1.55, R0], [4, R0]] },
      earR: { rot: [[0, R0], [2.85, R0, 'out'], [2.92, [0, 8, -30], 'in'], [3.02, Z(6), 'out'], [3.15, R0], [4, R0]] },
      tail: { rot: [[0, R0, 'sine'], [0.35, [0, 22, 0], 'sine'], [0.65, [0, -22, 0], 'sine'], [0.95, [0, 14, 0], 'sine'], [1.2, R0], [3.2, R0, 'out'], [3.35, X(-12), 'in'], [3.6, R0], [4, R0]] },
      head: { rot: osc(4, R0, Z(5)) },
    },
  },
  upperWalk: {
    loop: true, duration: 0.8, layer: 'upper',
    tracks: { tail: { rot: osc(0.8, [0, 18, 0], [0, -18, 0]) } },
  },
  // Заметила: любопытно склоняет голову, хвостик подрагивает
  upperCurious: {
    loop: true, duration: 2.4, layer: 'upper',
    tracks: {
      head: { rot: osc(2.4, Z(-6), Z(6)) },
      tail: { rot: osc(2.4, [0, 8, 0], [0, -8, 0], 2) },
    },
  },
  upperSleep: {
    loop: true, duration: 3.2, layer: 'upper',
    tracks: {
      ...ears(osc(3.2, R0, Z(4))),
      tail: { rot: hold(3.2, X(10)) },
    },
  },
  // Бег в панике: хвостик мелко дрожит (уши прижаты — в самом клипе)
  upperRun: {
    loop: true, duration: 0.42, layer: 'upper',
    tracks: { tail: { rot: osc(0.42, [0, 8, 0], [0, -8, 0], 2) } },
  },
};

export const CLIP_NAMES = Object.keys(SHEEP_CLIPS);
export const CLIP_INDEX = Object.fromEntries(CLIP_NAMES.map((n, i) => [n, i]));
export const CLIP_DURATION = Object.fromEntries(CLIP_NAMES.map((n) => [n, SHEEP_CLIPS[n].duration]));
// Разовые клипы, которые овца играет сама в покое (сервер выбирает, все видят одно и то же). Ленивая — зевает чаще
export const IDLE_ACTS = ['yawn', 'yawn', 'stretch', 'crouch', 'joy_hop', 'headbutt'];

// Слои и пружины овцы
export const SHEEP_LAYERS = [
  { name: 'base' },
  { name: 'upper', mode: 'additive', mask: ['head', 'earL', 'earR', 'tail', 'tuft', 'tuftTop'] },
];
// Вторичное движение: уши отстают от головы (подпрыгнула — уши вниз, повернула — качнулись), хвост — от туловища
export const SHEEP_SPRINGS = [
  { part: 'earL', axis: 2, src: 'head', k: 140, damp: 9, gain: { ay: 1.6, yaw: 6 }, limit: 0.8 },
  { part: 'earR', axis: 2, src: 'head', k: 140, damp: 9, gain: { ay: 1.6, yaw: -6 }, limit: 0.8 },
  { part: 'tail', axis: 0, src: 'body', k: 110, damp: 8, gain: { az: 3, ay: 1.5 }, limit: 0.7 },
  { part: 'tail', axis: 1, src: 'body', k: 110, damp: 8, gain: { ax: -3, yaw: 5 }, limit: 0.7 },
];
