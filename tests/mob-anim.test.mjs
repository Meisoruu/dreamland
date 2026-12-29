// Анимации мобов (game/js/mob-anim.js) и клипы овцы (game/js/sheep-clips.js): данные, слои, кроссфейд, события,
// пружины, детерминированное время; сервер — клип, его начало и скорость в состоянии овцы.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { Animator, compileClips, clipTime, ease, EASES } from '../game/js/mob-anim.js';
import { SHEEP_CLIPS, CLIP_NAMES, CLIP_INDEX, SHEEP_LAYERS, SHEEP_SPRINGS, IDLE_ACTS, SLEEP_Y } from '../game/js/sheep-clips.js';
import { PARTS, createPose, poseBounds } from '../game/js/sheep-rig.js';
import { FACE_INDEX } from '../game/js/sheep-faces.js';
import { PARTICLE_KINDS } from '../game/js/particles.js';
import { RECIPES } from '../game/js/sound-logic.js';
import { createSheep, sheepStep, herdCenters, hurtSheep, SHEEP } from '../game/js/sheep-logic.js';
import { GRASS, STONE } from '../game/js/blocks.js';
import { mulberry32 } from '../game/js/noise.js';
import { startServer, sleep } from './helpers.mjs';

const NAMES = PARTS.map((p) => p.name);
const near = (a, b, eps = 1e-4) => Math.abs(a - b) < eps;
const sheepAnimator = () => new Animator({ parts: NAMES, clips: compileClips(SHEEP_CLIPS, NAMES), layers: SHEEP_LAYERS, springs: SHEEP_SPRINGS });
const flat = (pose) => pose.list.flatMap((p) => [...p.pos, ...p.rot, ...p.scl]);
const samePose = (a, b, eps = 1e-4) => a.every((v, i) => near(v, b[i], eps));

// Маленькая модель и клипы для проверок движка
const PARTS2 = ['root', 'body', 'head', 'tail'];
const DEFS = {
  swing: { loop: true, duration: 1, tracks: { body: { rot: [[0, [0, 0, 0]], [0.5, [90, 0, 0]], [1, [0, 0, 0]]] } },
    events: [{ t: 0.25, type: 'sound', name: 'a' }, { t: 0.75, type: 'sound', name: 'b', once: true }] },
  hop: { duration: 0.5, tracks: { root: { pos: [[0, [0, 0, 0], 'step'], [0.25, [0, 4, 0]], [0.5, [0, 0, 0]]] } }, events: [{ t: 0, type: 'face', face: 'x' }] },
  big: { duration: 1, fullBody: true, look: 0, tracks: { head: { rot: [[0, [10, 0, 0]], [1, [10, 0, 0]]] } } },
  wag: { loop: true, duration: 1, layer: 'upper', tracks: { tail: { rot: [[0, [0, 30, 0]], [1, [0, 30, 0]]] }, head: { rot: [[0, [0, 0, 20]], [1, [0, 0, 20]]] }, body: { scl: [[0, [2, 2, 2]], [1, [2, 2, 2]]] } } },
  chance: { loop: true, duration: 0.1, events: [{ t: 0.05, type: 'sound', name: 'c', chance: 0.5 }] },
};
const pose2 = () => { const list = PARTS2.map(() => ({ pos: [0, 0, 0], rot: [0, 0, 0], scl: [1, 1, 1] })); return { list }; };
const tiny = () => new Animator({ parts: PARTS2, clips: compileClips(DEFS, PARTS2), layers: [{ name: 'base' }, { name: 'upper', mode: 'additive', mask: ['head', 'tail'] }] });

test('клипы — данные: компилируются, проверяются (части, дорожки, easing, время); после JSON — то же самое', () => {
  assert.throws(() => compileClips({ a: { duration: 1, tracks: { nope: { rot: [[0, [0, 0, 0]]] } } } }, PARTS2), /нет части «nope»/);
  assert.throws(() => compileClips({ a: { duration: 1, tracks: { body: { spin: [[0, [0, 0, 0]]] } } } }, PARTS2), /дорожка «spin»/);
  assert.throws(() => compileClips({ a: { duration: 1, tracks: { body: { rot: [[0, [0, 0, 0], 'zigzag']] } } } }, PARTS2), /нет easing/);
  assert.throws(() => compileClips({ a: { duration: 1, tracks: { body: { rot: [[2, [0, 0, 0]]] } } } }, PARTS2), /вне/);
  assert.throws(() => compileClips({ a: { duration: 1, upper: 'нет' } }, PARTS2), /нет верхнего клипа/);
  const a = compileClips(SHEEP_CLIPS, NAMES), b = compileClips(JSON.parse(JSON.stringify(SHEEP_CLIPS)), NAMES);
  assert.deepEqual(b.names, a.names);
  for (let i = 0; i < a.list.length; i++) assert.deepEqual([...b.list[i].channels.map((c) => [...c.values])], [...a.list[i].channels.map((c) => [...c.values])]);
  for (const e of EASES) assert.ok(near(ease(e, 1), e === 'step' ? 0 : 1) && near(ease(e, 0), 0), e);
});

test('ключевые кадры и easing; цикл повторяется, разовый держит последний кадр', () => {
  const A = tiny(), st = A.createState(1), p = pose2();
  A.play(st, 'swing', 10, 1, 10);
  A.evaluate(st, 10.5, p);
  assert.ok(near(p.list[1].rot[0], Math.PI / 2), 'в ключе — его значение');
  A.evaluate(st, 10.25, p);
  assert.ok(near(p.list[1].rot[0], Math.PI / 4), 'между ключами (linear) — середина');
  A.evaluate(st, 12.25, p);
  assert.ok(near(p.list[1].rot[0], Math.PI / 4), 'цикл: через 2 цикла — так же');
  A.play(st, 'hop', 20, 1, 20);
  A.evaluate(st, 20.2, p); // кроссфейд прошёл (0.15 с), ещё до ключа 0.25
  assert.equal(p.list[0].pos[1], 0, 'step — держит значение до следующего ключа');
  A.evaluate(st, 30, p);
  assert.equal(p.list[0].pos[1], 0, 'разовый — после конца стоит в последнем кадре');
  assert.equal(clipTime(A.clips.byName.get('hop'), 20, 1, 99), 0.5);
});

test('кроссфейд ~0.15 с: сразу после смены — прежний клип, через 0.15 с — новый, посередине — между ними', () => {
  const A = tiny(), st = A.createState(1), p = pose2();
  A.play(st, 'swing', 0, 1, 0);
  A.play(st, 'big', 0.5, 1, 0.5); // body в swing на 0.5 — 90°; в big body не анимирован (0)
  A.evaluate(st, 0.5, p);
  assert.ok(near(p.list[1].rot[0], Math.PI / 2), 'сразу — прежний');
  A.evaluate(st, 0.5 + 0.075, p);
  const mid = p.list[1].rot[0];
  assert.ok(mid > 0.1 && mid < Math.PI / 2 - 0.1, `посередине: ${mid.toFixed(2)}`);
  A.evaluate(st, 0.5 + 0.15, p);
  assert.ok(near(p.list[1].rot[0], 0), 'после — новый');
  assert.equal(A.fade, 0.15);
  // Начало перехода можно задать по общему времени (fadeAt): до него — прежний клип, у всех одинаково
  const s2 = A.createState(1);
  A.play(s2, 'swing', 0, 1, 0);
  A.play(s2, 'big', 0.5, 1, 0.52, 0.65);
  A.evaluate(s2, 0.6, p);
  assert.ok(near(p.list[1].rot[0], (Math.PI / 2) * (1 - 0.1 / 0.5) * 1, 0.05) || p.list[1].rot[0] > 1, 'до fadeAt — прежний клип');
  A.evaluate(s2, 0.65 + 0.15, p);
  assert.ok(near(p.list[1].rot[0], 0), 'после fadeAt + 0.15 — новый');
});

test('слои: верхний добавляется только к своим частям (маска); клип «на всё тело» его приглушает', () => {
  const A = tiny(), st = A.createState(1), p = pose2();
  A.play(st, 'swing', 0, 1, 0);
  A.play(st, 'wag', 0, 1, 0);
  A.evaluate(st, 0.5, p);
  assert.ok(near(p.list[3].rot[1], Math.PI / 6), 'хвост — от верхнего слоя');
  assert.ok(near(p.list[2].rot[2], Math.PI / 9), 'голова — тоже');
  assert.ok(near(p.list[1].scl[0], 1) && near(p.list[1].rot[0], Math.PI / 2), 'туловище — не в маске верхнего: только базовый');
  A.play(st, 'big', 1, 1, 1);
  A.evaluate(st, 1.5, p);
  assert.equal(A.upperWeight, 0);
  assert.ok(near(p.list[3].rot[1], 0) && near(p.list[2].rot[0], Math.PI / 18), 'верхний приглушён, голова — от базового');
  assert.equal(A.look, 0, 'клип не даёт поворачивать голову к цели');
});

test('события на кадрах: в нужный момент, в цикле — каждый раз, once — один раз; без залпа после паузы; chance — одинаково у всех', () => {
  const A = tiny(), st = A.createState(1), p = pose2(), ev = [];
  A.play(st, 'swing', 0, 1, 0);
  const fired = [];
  for (let t = 0; t <= 3.0001; t += 1 / 60) {
    ev.length = 0;
    A.evaluate(st, t, p, ev);
    for (const e of ev) fired.push([e.name, +t.toFixed(2)]);
  }
  assert.deepEqual(fired.filter(([n]) => n === 'a').map(([, t]) => Math.round(t * 4) / 4), [0.25, 1.25, 2.25]);
  assert.deepEqual(fired.filter(([n]) => n === 'b').length, 1, 'once');
  // Новый разовый клип: событие в t = 0 срабатывает
  ev.length = 0;
  A.play(st, 'hop', 3.1, 1, 3.1);
  A.evaluate(st, 3.12, p, ev);
  assert.ok(ev.some((e) => e.face === 'x'));
  // Пауза (моб был далеко) — не стреляем пачкой за всё пропущенное
  ev.length = 0;
  A.play(st, 'swing', 4, 1, 4);
  A.evaluate(st, 4.01, p, ev);
  ev.length = 0;
  A.evaluate(st, 9, p, ev);
  assert.equal(ev.length, 0);
  // chance: решение зависит только от (id, начало клипа, номер цикла) — у двух «клиентов» одинаково
  const runChance = (id, stepDt) => {
    const B = tiny(), s = B.createState(id), q = pose2(), out = [], got = [];
    B.play(s, 'chance', 50, 1, 50);
    for (let t = 50; t < 52; t += stepDt) {
      out.length = 0;
      B.evaluate(s, t, q, out);
      if (out.length) got.push(Math.floor((t - 50) / 0.1));
    }
    return got;
  };
  const one = runChance(7, 1 / 60), two = runChance(7, 1 / 45);
  assert.deepEqual(one, two);
  assert.ok(one.length > 4 && one.length < 16, `сработало ${one.length} из 20`);
});

test('время — от общего времени и начала клипа: два клиента с разной частотой кадров и пропусками видят одну позу', () => {
  const A1 = sheepAnimator(), A2 = sheepAnimator();
  const s1 = A1.createState(3), s2 = A2.createState(3), p1 = createPose(), p2 = createPose();
  // Клиент 1 видел овцу с начала, клиент 2 зашёл позже и пересчитывает реже (дальняя овца)
  A1.play(s1, 'idle', 100, 1, 100);
  A1.play(s1, 'walk', 101.3, SHEEP.WALK / 1.1, 101.3);
  for (let t = 101.3; t < 104; t += 1 / 60) A1.evaluate(s1, t, p1);
  A2.play(s2, 'walk', 101.3, SHEEP.WALK / 1.1, 102.9);
  for (let t = 102.9; t < 104; t += 4 / 60) A2.evaluate(s2, t, p2);
  A1.evaluate(s1, 104, p1);
  A2.evaluate(s2, 104, p2);
  assert.ok(samePose(flat(p1), flat(p2)));
});

test('скорость шага: ходьба быстрее — шаги чаще (фаза при скорости 2× — как при обычной через вдвое большее время)', () => {
  const A = sheepAnimator(), st = A.createState(1), p = createPose(), q = createPose();
  const walk = SHEEP_CLIPS.walk;
  A.play(st, 'walk', 0, (2 * walk.speedRef) / walk.speedRef, 0);
  A.evaluate(st, 0.3, p);
  const B = sheepAnimator(), s2 = B.createState(1);
  B.play(s2, 'walk', 0, 1, 0);
  B.evaluate(s2, 0.6, q);
  assert.ok(samePose(flat(p), flat(q)));
  assert.equal(SHEEP_CLIPS.panic_run.speedRef, SHEEP.FLEE, 'бег рассчитан на скорость бегства');
});

test('пружины: толчок — ухо отклоняется, качается и успокаивается; не больше предела', () => {
  const A = sheepAnimator(), st = A.createState(1);
  const acc = new Float32Array(A.sources.length * 4);
  const head = A.springs.findIndex((s) => NAMES[s.part] === 'earL');
  acc[A.springs[head].src * 4 + 1] = 40; // голову резко подбросило
  A.springStep(st, 0.05, acc);
  const kick = st.spring[head * 2];
  assert.ok(kick > 0.05, `ухо отклонилось: ${kick.toFixed(3)}`);
  acc.fill(0);
  let maxAbs = 0, crossed = false, prev = kick;
  for (let i = 0; i < 120; i++) {
    A.springStep(st, 1 / 60, acc);
    const x = st.spring[head * 2];
    maxAbs = Math.max(maxAbs, Math.abs(x));
    if (Math.sign(x) !== Math.sign(prev) && Math.abs(x) > 1e-4) crossed = true;
    prev = x;
  }
  assert.ok(crossed, 'качнулось в другую сторону');
  assert.ok(Math.abs(st.spring[head * 2]) < 0.01, 'успокоилось');
  acc[A.springs[head].src * 4 + 1] = 1e4;
  for (let i = 0; i < 30; i++) A.springStep(st, 1 / 60, acc);
  assert.ok(Math.abs(st.spring[head * 2]) <= A.springs[head].limit + 1e-6);
});

test('клипы овцы: все по листу (+ смерть и пробуждение); циклы бесшовные; события ссылаются на то, что есть', () => {
  for (const n of ['walk', 'graze', 'yawn', 'sleep', 'jump', 'scared', 'hurt', 'joy_hop', 'panic_run', 'headbutt', 'stretch', 'crouch', 'notice_player', 'idle', 'death', 'wake']) {
    assert.ok(CLIP_NAMES.includes(n), n);
  }
  const A = sheepAnimator();
  for (const c of A.clips.list) {
    if (c.loop) {
      // Бесшовный цикл: дорожка доходит до конца клипа, и конец = начало круга (0 или loopFrom)
      for (const ch of c.channels) {
        const n = ch.times.length;
        assert.ok(ch.times[0] === 0 && near(ch.times[n - 1], c.duration), `${c.name}: дорожка от 0 до конца`);
        const k = [...ch.times].findIndex((t) => near(t, c.loopFrom));
        assert.ok(k >= 0, `${c.name}: ключ в начале круга`);
        for (let i = 0; i < 3; i++) assert.ok(near(ch.values[k * 3 + i], ch.values[(n - 1) * 3 + i]), `${c.name}: конец круга = начало`);
      }
    }
    for (const e of c.events) {
      if (e.part) assert.ok(NAMES.includes(e.part), `${c.name}: часть ${e.part}`);
      if (e.type === 'particles') assert.ok(PARTICLE_KINDS[e.kind], `${c.name}: частицы ${e.kind}`);
      if (e.type === 'face') assert.ok(FACE_INDEX[e.face] !== undefined, `${c.name}: лицо ${e.face}`);
      if (e.type === 'sound') assert.ok(RECIPES[e.name] || RECIPES[e.name.split(':')[0]], `${c.name}: звук ${e.name}`);
    }
  }
});

// Поза одного клипа без верхнего слоя (чтобы проверять сам клип)
const baseOnlyDefs = Object.fromEntries(Object.entries(SHEEP_CLIPS).filter(([, d]) => (d.layer ?? 'base') === 'base').map(([n, d]) => [n, { ...d, upper: undefined }]));
const BASE = new Animator({ parts: NAMES, clips: compileClips(baseOnlyDefs, NAMES) });
function at(name, t) {
  const st = BASE.createState(1), p = createPose();
  BASE.play(st, name, 0, 1, -1);
  BASE.evaluate(st, t, p);
  return p.parts;
}
const deg = (r) => (r * 180) / Math.PI;
const evs = (name, type) => SHEEP_CLIPS[name].events?.filter((e) => !type || e.type === type) ?? [];
const range = (name, f, t0, t1, step = 0.01) => { let lo = Infinity, hi = -Infinity; for (let t = t0; t <= t1 + 1e-9; t += step) { const v = f(at(name, t)); lo = Math.min(lo, v); hi = Math.max(hi, v); } return [lo, hi]; };

test('клипы по листу: ходьба, жевание, зевок, сон — как в задании', () => {
  // walk: диагональ, крен до 5°, подпрыгивание, кивок, уши запаздывают за подскоком
  const roll = range('walk', (p) => deg(p.root.rot[2]), 0, 0.8);
  assert.ok(roll[1] <= 5.001 && roll[0] >= -5.001 && roll[1] > 4, `крен ${roll}`);
  assert.ok(range('walk', (p) => p.root.pos[1], 0, 0.8)[1] > 0.5, 'подпрыгивает');
  assert.ok(range('walk', (p) => deg(p.head.rot[0]), 0, 0.8).reduce((a, b) => b - a) > 4, 'кивает');
  const w = at('walk', 0.1);
  assert.ok(near(w.legFL.rot[0], w.legBR.rot[0]) && w.legFL.rot[0] * w.legFR.rot[0] < 0, 'диагональ');
  const bobPeak = 0.2, earPeak = [0, 0.1, 0.3].reduce((b, t) => (at('walk', t).earL.rot[2] > at('walk', b).earL.rot[2] ? t : b), 0);
  assert.ok(earPeak > 0 && earPeak < bobPeak, 'уши — со сдвигом от подскока');
  // graze: голова к земле, 3 жевка, травинки, happy, в конце — голова вверх и язык набок (base)
  const head = SHEEP_CLIPS.graze.tracks.head.rot;
  assert.equal(head.filter((k) => k[1][0] === -58).length, 4, 'вниз 4 раза = 3 жевка');
  assert.ok(evs('graze', 'particles').filter((e) => e.kind === 'grass').length >= 3);
  assert.ok(evs('graze', 'face').some((e) => e.face === 'happy') && evs('graze', 'face').some((e) => e.face === 'base' && e.t > 1.6));
  assert.ok(deg(at('graze', 1.95).head.rot[0]) > 0, 'в конце голова вверх');
  // yawn: замах вниз, голова запрокинута, туловище вытянуто вверх, лицо yawn, потом сонно
  assert.ok(deg(at('yawn', 0.2).head.rot[0]) < -3, 'замах');
  assert.ok(deg(at('yawn', 0.8).head.rot[0]) > 25 && at('yawn', 0.8).body.scl[1] > 1.05);
  assert.ok(evs('yawn', 'face').map((e) => e.face).join() === 'yawn,sleepy');
  // sleep: вход — веки (sleepy), голова вниз, ноги подогнуты, легла; цикл — дыхание ±2% за 3.2 с, Z вверх
  const s = SHEEP_CLIPS.sleep;
  assert.ok(s.loop && s.loopFrom > 1 && near(s.duration - s.loopFrom, 3.2));
  assert.ok(evs('sleep', 'face')[0].face === 'sleepy' && evs('sleep', 'face')[0].t === 0);
  const lying = at('sleep', s.loopFrom);
  assert.ok(near(lying.root.pos[1], SLEEP_Y) && deg(lying.legFL.rot[0]) < -80 && deg(lying.head.rot[0]) < -10);
  const breath = range('sleep', (p) => p.body.scl[1], s.loopFrom, s.duration);
  assert.ok(near(breath[0], 0.98, 1e-3) && near(breath[1], 1.02, 1e-3), `дыхание ${breath}`);
  assert.ok(evs('sleep', 'particles').every((e) => e.kind === 'z' && e.t >= s.loopFrom), 'Z — в цикле');
  // Ни один клип не уходит в землю: циклы — не глубже 0.7 пикселя, разовые — не глубже 1.7 и только на миг удара
  for (const [name, d] of Object.entries(baseOnlyDefs)) {
    for (let t = 0; t <= d.duration + 1e-9; t += 0.02) {
      const lo = poseBounds(createPoseFrom(at(name, t))).lo[1];
      assert.ok(lo > (d.loop ? -0.7 : -1.7), `${name} в земле: ${lo.toFixed(2)} при ${t.toFixed(2)}`);
      if (!d.loop && t > 0.15) assert.ok(lo > -1, `${name}: глубже 1 пикселя дольше мига удара (${t.toFixed(2)})`);
    }
  }
});

// Поза (parts) → объект позы для poseBounds
function createPoseFrom(parts) {
  const p = createPose();
  for (const [n, q] of Object.entries(parts)) Object.assign(p.parts[n], q);
  return p;
}

test('вход сна играет один раз, дальше — круг: события входа один раз, Z — каждый круг', () => {
  const A = sheepAnimator(), st = A.createState(2), p = createPose(), ev = [];
  A.play(st, 'sleep', 0, 1, 0);
  const got = [];
  for (let t = 0; t < 12; t += 1 / 30) {
    ev.length = 0;
    A.evaluate(st, t, p, ev);
    for (const e of ev) got.push([e.type, e.face ?? e.kind ?? e.name, +t.toFixed(2)]);
  }
  assert.equal(got.filter(([, n]) => n === 'sleepy').length, 1, 'веки тяжелеют — один раз');
  const z = got.filter(([, n]) => n === 'z').map(([, , t]) => t);
  assert.equal(z.length, Math.floor((12 - 2.4) / 3.2) + 1);
  for (let i = 1; i < z.length; i++) assert.ok(near(z[i] - z[i - 1], 3.2, 0.05));
  // Позиция на круге: через целое число кругов — та же поза
  A.evaluate(st, 2.5, p);
  const a = flat(p);
  A.evaluate(st, 2.5 + 3.2 * 3, p);
  assert.ok(samePose(a, flat(p), 1e-3));
});

test('клипы по листу: прыжок, испуг, удар, смерть, подскоки, паника', () => {
  // jump: присед — вытянулась — ноги поджаты — приземление со сжатием и пылью
  assert.ok(at('jump', 0.12).body.scl[1] < 0.85 && at('jump', 0.2).body.scl[1] > 1.15);
  assert.ok(deg(at('jump', 0.28).legFL.rot[0]) > 30 && deg(at('jump', 0.28).legBL.rot[0]) < -30 && at('jump', 0.28).root.pos[1] > 3);
  assert.ok(at('jump', 0.42).body.scl[1] < 0.85 && evs('jump', 'particles').some((e) => e.kind === 'dust' && near(e.t, 0.42)));
  // scared: подскок, ноги врозь, «!!», уши торчком, scared, потом дрожь
  const sc = at('scared', 0.15);
  assert.ok(sc.root.pos[1] > 3 && deg(sc.legFL.rot[0]) > 30 && deg(sc.legBL.rot[0]) < -30 && deg(sc.earL.rot[2]) < -30);
  assert.ok(evs('scared', 'particles').some((e) => e.kind === 'bang' && e.n === 2) && evs('scared', 'face')[0].face === 'scared');
  const shake = [0.4, 0.45, 0.5, 0.55].map((t) => Math.sign(at('scared', t).root.rot[2]));
  assert.ok(shake.some((v) => v > 0) && shake.some((v) => v < 0), 'дрожь');
  // hurt: наклон, knocked ~0.4 с, дрожь, зигзаги
  assert.ok(deg(at('hurt', 0.06).root.rot[2]) > 12);
  const kn = evs('hurt', 'face')[0];
  assert.ok(kn.face === 'knocked' && kn.dur >= 0.35 && kn.dur <= 0.45);
  assert.ok(evs('hurt', 'particles').some((e) => e.kind === 'hit'));
  // death: завалилась на бок, лежит над землёй, лицо knocked надолго
  const dead = at('death', SHEEP_CLIPS.death.duration);
  assert.ok(near(deg(dead.root.rot[2]), 90, 0.5), 'на боку');
  const db = poseBounds(createPoseFrom(dead));
  assert.ok(db.lo[1] > -1 && db.hi[1] < 20, `лежит на земле: ${db.lo[1].toFixed(1)}…${db.hi[1].toFixed(1)}`);
  assert.ok(evs('death', 'face')[0].face === 'knocked' && evs('death', 'face')[0].dur > 10);
  // joy_hop: три подскока, язык набок (wink), уши хлопают вверх
  let hops = 0, up = false;
  for (let t = 0; t <= 1.6; t += 0.02) {
    const y = at('joy_hop', t).root.pos[1];
    if (y > 2.5 && !up) { hops++; up = true; } else if (y < 0.5) up = false;
  }
  assert.equal(hops, 3);
  assert.ok(evs('joy_hop', 'face')[0].face === 'wink' && deg(at('joy_hop', 0.26).earL.rot[2]) < -20);
  // panic_run: быстрые ноги, корпус вперёд, голова чуть вверх, уши назад, пот, scared
  const pr = at('panic_run', 0.1);
  assert.ok(deg(pr.root.rot[0]) < -3 && deg(pr.head.rot[0]) > 5 && deg(pr.earL.rot[1]) > 30 && deg(pr.earR.rot[1]) < -30);
  assert.ok(SHEEP_CLIPS.panic_run.loop && SHEEP_CLIPS.panic_run.speedRef === SHEEP.FLEE && SHEEP_CLIPS.panic_run.duration < 0.5);
  assert.ok(evs('panic_run', 'particles').some((e) => e.kind === 'sweat') && evs('panic_run', 'face')[0].face === 'scared');
});

test('клипы по листу: тык головой, потягивание, приседание, заметила игрока, покой', () => {
  // headbutt: голова назад (замах) — выпад всем корпусом — звезда — возврат
  assert.ok(deg(at('headbutt', 0.35).head.rot[0]) > 10 && at('headbutt', 0.35).root.pos[2] > 2);
  assert.ok(deg(at('headbutt', 0.45).head.rot[0]) < -15 && at('headbutt', 0.45).root.pos[2] < -4);
  assert.ok(evs('headbutt', 'particles').some((e) => e.kind === 'star' && near(e.t, 0.45)));
  assert.ok(samePose(flat(createPoseFrom(at('headbutt', 1.0))), flat(createPose())), 'возврат');
  // stretch: передние вперёд, зад вверх (корпус наклонён вперёд), хвост вверх, yawn, покачивание
  const st = at('stretch', 1.0);
  assert.ok(deg(st.legFL.rot[0]) > 35 && deg(st.root.rot[0]) < -8 && deg(st.tail.rot[0]) < -25);
  assert.ok(evs('stretch', 'face')[0].face === 'yawn');
  assert.ok(Math.abs(at('stretch', 0.85).root.pos[2] - at('stretch', 1.1).root.pos[2]) > 1, 'покачивается');
  // crouch: присела и держит
  for (const t of [0.4, 0.7, 0.95]) assert.ok(at('crouch', t).body.scl[1] < 0.85 && deg(at('crouch', t).head.rot[0]) < -15, `держит (${t})`);
  // notice_player: разовый, держит позу; уши торчком, «!», surprised; голова — к игроку (вес взгляда 1)
  const np = SHEEP_CLIPS.notice_player;
  assert.ok(!np.loop && np.look === 1 && deg(at('notice_player', 3).earL.rot[2]) < -25);
  assert.ok(evs('notice_player', 'particles').some((e) => e.kind === 'bang') && evs('notice_player', 'face')[0].face === 'surprised');
  // idle: дышит; верхний слой — уши дёргаются, хвост взмахивает
  const br = range('idle', (p) => p.body.scl[1], 0, 4, 0.05);
  assert.ok(br[1] - br[0] > 0.015);
  const ui = SHEEP_CLIPS.upperIdle.tracks;
  assert.ok(ui.earL.rot.some((k) => k[1][2] < -20) && ui.earR.rot.some((k) => k[1][2] < -20) && ui.tail.rot.some((k) => Math.abs(k[1][1]) > 15));
});

// Луг для поведения
const meadow = () => {
  const over = new Map();
  return { get: (x, y, z) => over.get(`${x},${y},${z}`) ?? (y < 9 ? STONE : y === 9 ? GRASS : 0), set: (x, y, z, b) => over.set(`${x},${y},${z}`, b) };
};
function run(sheep, world, from, secs, { phase = 0.25, players = [] } = {}) {
  const rng = mulberry32(5);
  const seen = [];
  for (let t = 0; t < secs; t += 0.1) {
    const centers = herdCenters(sheep);
    for (const sh of sheep) sheepStep(sh, { world, dt: 0.1, phase, players, herd: centers.get(sh.herd), rng, events: [], clock: from + t });
    seen.push([+(from + t).toFixed(2), sheep[0].clip, sheep[0].clipStart, sheep[0].speed]);
  }
  return seen;
}

test('поведение → клип: ходьба и бег со скоростью, удар — «hurt» и потом бег, ступенька — прыжок, засыпание и сон, сама играет в покое', () => {
  const w = meadow();
  const sh = createSheep({ id: 2, x: 0.5, y: 10, z: 0.5 });
  const seen = run([sh], w, 1000, 150); // по весам разовые действия — в среднем раз в ~40 с
  const clips = new Set(seen.map((s) => s[1]));
  assert.ok(clips.has('walk') && clips.has('idle'), [...clips].join(','));
  assert.ok(seen.filter((s) => s[1] === 'walk').every((s) => s[3] === SHEEP.WALK));
  assert.ok([...clips].some((c) => IDLE_ACTS.includes(c)), 'в покое сама потягивается / подпрыгивает…');
  // Начало клипа меняется только при смене клипа
  for (let i = 1; i < seen.length; i++) if (seen[i][1] === seen[i - 1][1]) assert.equal(seen[i][2], seen[i - 1][2]);
  // Удар: «hurt» с момента удара, потом бег
  hurtSheep(sh, 1, sh.x + 1, sh.z, 2000);
  const after = run([sh], w, 2000, 2);
  assert.equal(after[0][1], 'hurt');
  assert.equal(after[0][2], 2000);
  assert.ok(after.some((s) => s[1] === 'panic_run' && s[3] === SHEEP.FLEE));
  // Ступенька — прыжок
  const s2 = createSheep({ id: 3, x: 0.5, y: 10, z: 0.5 });
  s2.state = 'walk'; s2.target = { x: 6.5, z: 0.5 }; s2.timer = 8;
  w.set(2, 10, 0, STONE);
  const jump = run([s2], w, 3000, 3);
  assert.ok(jump.some((s) => s[1] === 'jump'));
  // Ночь: засыпает (клип засыпания), потом сон
  const s3 = createSheep({ id: 4, x: 0.5, y: 10, z: 0.5 });
  const night = run([s3], w, 4000, 10, { phase: 0.75 });
  const order = night.map((s) => s[1]).filter((c, i, a) => c !== a[i - 1]);
  assert.equal(order.at(-1), 'sleep', 'засыпает клипом сна (вход — внутри клипа)');
  assert.ok(!order.includes('fallAsleep'));
});

test('сервер: в состоянии овцы — клип, его начало по общему времени и скорость; у двух игроков одинаково', async (t) => {
  const s = await startServer({ mode: 'creative' });
  t.after(() => s.stop());
  const a = await s.join('Пастух', { token: s.server.hostToken });
  const b = await s.join('Гость');
  const p = a.welcome.pos;
  const [sh] = s.server.sheep.spawnHerd(p.x + 8, p.z, 1);
  assert.ok(sh);
  sh.state = 'walk'; sh.target = { x: sh.x + 6, z: sh.z }; sh.timer = 8;
  const isWalk = (m) => m.list.some((e) => e[0] === sh.id && e[2] === CLIP_INDEX.walk);
  const [ma, mb] = await Promise.all([a.waitFor('sheep', isWalk, 3000), b.waitFor('sheep', isWalk, 3000)]);
  const ea = ma.list.find((e) => e[0] === sh.id), eb = mb.list.find((e) => e[0] === sh.id);
  assert.equal(ea.length, 15);
  assert.equal(ea[3], eb[3], 'одинаковое начало клипа');
  assert.equal(ea[11], SHEEP.WALK, 'скорость пути');
  assert.equal(ea[1], 1, 'состояние walk');
  const clock = s.server.clock;
  assert.ok(Math.abs(ea[3] - clock) < 2, `начало — по общему времени (${ea[3]} ≈ ${clock.toFixed(2)})`);
  await sleep(300);
});

test('заметила игрока: голова к нему — поворот до 60°, наклон до 25° (вверх, если игрок выше); испуг — клип scared, потом бег', () => {
  const w = meadow();
  const sh = createSheep({ id: 7, x: 0.5, y: 10, z: 0.5 });
  sh.state = 'idle'; sh.timer = 99;
  // Игрок сбоку-сзади и высоко: поворот упирается в 60°, наклон — в 25°
  run([sh], w, 500, 0.3, { players: [{ id: 1, x: 5.5, y: 13.5, z: 3, sneak: false }] }); // выше на 3.5 (дальше 4 — не замечает)
  assert.equal(sh.clip, 'notice_player');
  assert.ok(near(Math.abs(sh.headYaw), Math.PI / 3, 1e-6), `поворот ${(sh.headYaw * 57.3).toFixed(1)}°`);
  assert.ok(near(sh.headPitch, (25 * Math.PI) / 180, 1e-6), `наклон ${(sh.headPitch * 57.3).toFixed(1)}°`);
  // Игрок спереди и чуть ниже — меньше пределов, наклон вниз
  run([sh], w, 501, 0.3, { players: [{ id: 1, x: 0.5, y: 9, z: -4, sneak: false }] });
  assert.ok(Math.abs(sh.headYaw) < 0.2 && sh.headPitch < 0 && sh.headPitch > -(25 * Math.PI) / 180);
  // Подошёл вплотную — испуг (scared), потом паника
  const seen = run([sh], w, 502, 1.5, { players: [{ id: 1, x: 2, y: 10, z: 0.5, sneak: false }] });
  assert.equal(seen[0][1], 'scared');
  assert.ok(seen.some((s) => s[1] === 'panic_run'));
});

test('сервер: погибшая овца — всем «ушла» с отметкой смерти и моментом по общему времени (клиенты играют смерть с него)', async (t) => {
  const s = await startServer({ mode: 'creative' });
  t.after(() => s.stop());
  const a = await s.join('Охотник', { token: s.server.hostToken });
  const p = a.welcome.pos;
  const [sh] = s.server.sheep.spawnHerd(p.x + 2, p.z, 1);
  sh.hp = 1;
  Object.assign(sh, { x: p.x + 1.5, z: p.z, y: Math.floor(p.y) });
  a.send({ type: 'hitSheep', id: sh.id, slot: 0 });
  const gone = await a.waitFor('sheepGone', (m) => m.id === sh.id, 3000);
  assert.equal(gone.dead, true);
  assert.ok(Number.isFinite(gone.t) && Math.abs(gone.t - s.server.clock) < 2);
});

test('у каждого базового клипа — свой верхний слой: после сна испуг или прыжок не играют с «сонными» ушами', () => {
  for (const [name, d] of Object.entries(SHEEP_CLIPS)) {
    if ((d.layer ?? 'base') !== 'base') continue;
    assert.ok(d.upper && SHEEP_CLIPS[d.upper]?.layer === 'upper', `${name}: верхний слой`);
  }
  const A = sheepAnimator(), st = A.createState(1);
  A.play(st, 'sleep', 0, 1, 0);
  A.play(st, 'scared', 10, 1, 10, 10);
  assert.equal(A.clips.list[st.layers[1].clip].name, 'upperIdle');
});
