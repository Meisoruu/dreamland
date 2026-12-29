// Овца: поведение без three.js и сети (его запускает сервер, проверяют тесты в Node).
//
// Конечный автомат: idle (стоит), walk (бредёт к цели — «wander»), eat (жуёт траву — «graze»), yawn (зевает),
// stretch (потягивается), act (приседает, радостно подпрыгивает, «бодается»), sleep (спит: ночью — стадом, днём —
// изредка дремлет), alert (заметила игрока, который на неё смотрит), flee (убегает от удара или испуга подальше
// от источника), gather (вечером идёт к своему стаду). В покое следующее состояние выбирается по весам
// (STATE_WEIGHTS) со случайными таймерами (STATE_TIMERS). Лицо и анимация выводятся из состояния — их видят клиенты.
//
// Мир для овцы — объект world: get(x, y, z) → id блока (целые координаты). Игроки — [{ id, x, y, z, sneak }].
// Числа (скорости, радиусы) — свои, под темп Кубомира.

import { HOME } from './home-models.js';
import { isLiquid, TUFT } from './blocks.js';
import { blockContainsPoint } from './block-shapes.js';
import { HITBOX } from './sheep-rig.js';
import { landing } from './fall.js';
import { FACE_NAMES } from './sheep-faces.js';
import { CLIP_DURATION, IDLE_ACTS } from './sheep-clips.js';

export const SHEEP = {
  // Размер — из модели (sheep-rig.js): ширина, высота с пучками на макушке, длина от носа до хвоста
  W: HITBOX.x1 - HITBOX.x0, H: HITBOX.y1, L: HITBOX.z1 - HITBOX.z0,
  HP: 8,                   // 4 сердца
  WALK: 1.1, FLEE: 3.6,    // блоков/с
  HERD_R: 9,               // днём не дальше этого от середины стада
  ALERT_R: 6, SCARE_R: 3,  // игрок ближе — насторожилась; ещё ближе — убегает (если не крадётся)
  SPREAD_R: 5,             // испуг передаётся соседям в этом радиусе
  FLEE_TIME: 4,            // с
  SLEEP_GAP: 0.9,          // спящие овцы — не ближе друг к другу (центр к центру)
  MAX_DROP: 2,             // не спускается с обрыва глубже
};
// Лица — имена из sheep-faces.js (по сети идёт номер имени). Овца сама выбирает: base, happy (жуёт), surprised
// (насторожилась), sleepy, scared, knocked (удар), wink (к ней крадутся), yawn (засыпает и просыпается)
export const EXPRESSIONS = FACE_NAMES;
// Номер состояния в сети — индекс в этом списке
export const STATE_NAMES = ['idle', 'walk', 'eat', 'yawn', 'stretch', 'act', 'sleep', 'alert', 'flee', 'gather'];
export const STATE_INDEX = Object.fromEntries(STATE_NAMES.map((n, i) => [n, i]));
// Что делать дальше в покое (днём): веса выбора. Ленивая — постоять и зевнуть любит; дремать днём — редко.
// eat — только если под ногами трава; crouch, joy_hop, headbutt — разовые клипы (состояние act)
export const STATE_WEIGHTS = { walk: 4, eat: 3, idle: 2, yawn: 0.8, stretch: 0.5, crouch: 0.3, joy_hop: 0.25, headbutt: 0.25, nap: 0.12 };
// Случайные таймеры, с: [от, до]; eat — сколько кругов жевания (по 2.4 с)
export const STATE_TIMERS = { idle: [1.5, 5.5], walk: [4, 8], eat: [1, 2], nap: [8, 16] };
export const GAZE_COS = Math.cos((30 * Math.PI) / 180); // игрок «смотрит на овцу» — она в пределах 30° от взгляда
export const FLEE_DIST = 9;                             // убегает к точке на столько блоков от источника
export const FACE_HOLD = { wink: 1.2, yawn: 1.3 }; // сколько секунд держится короткое лицо

const TAU = Math.PI * 2;
const solidAt = (w, x, y, z) => {
  const bx = Math.floor(x), by = Math.floor(y), bz = Math.floor(z), id = w.get(bx, by, bz);
  return blockContainsPoint(id, bx, by, bz, x, y, z);
};
const waterAt = (w, x, y, z) => isLiquid(w.get(Math.floor(x), Math.floor(y), Math.floor(z)));

// Время суток → что делает стадо. phase: 0 — восход, 0.25 — полдень, 0.5 — закат, 0.75 — полночь
export function dayPart(phase) {
  const h = Math.sin(phase * TAU);
  if (h < 0.02) return 'night';                                     // спят
  if (phase > 0.25 && phase < 0.75 && h < 0.2) return 'evening';    // солнце садится — собираются
  return 'day';
}

export function createSheep({ id, x, y, z, herd = id, yaw = 0, hp = SHEEP.HP, sheared = false, sleeping = false }) {
  return {
    id, x, y, z, yaw, herd, hp, sheared,
    headYaw: 0, headPitch: 0,
    state: sleeping ? 'sleep' : 'idle', timer: 1 + (id % 5) * 0.4,
    target: null, fleeFrom: null, vy: 0,
    expr: sleeping ? 'sleepy' : 'base', faceT: 0, winked: false, hurtT: 0,
    // Анимация для клиентов: клип (sheep-clips.js), его начало по общему времени, скорость шага (блоки/с)
    clip: sleeping ? 'sleep' : 'idle', clipStart: 0, speed: 0, act: null, actStart: 0, actEnd: 0, now: 0, nextAct: 6 + (id % 5) * 2,
    lookId: 0, nap: false, napT: 0, actName: null, alertHold: 0,
    wakeDelay: (id % 7) * 0.6,  // по одной: каждая со своей задержкой
    sleepDelay: (id % 7) * 0.6,
  };
}

// Где можно встать: (x, z) рядом с высотой y → новая высота ног или null (стена, обрыв, вода)
export function standAt(world, x, z, y) {
  const fy = Math.floor(y);
  if(HOME[world.get(Math.floor(x),fy,Math.floor(z))]?.barrier)return null;
  if (solidAt(world, x, fy, z)) {
    // Ступенька в 1 блок — запрыгнуть (если над ней свободно на высоту овцы)
    if (solidAt(world, x, fy + 1, z) || solidAt(world, x, fy + 2, z)) return null;
    return fy + 1;
  }
  if (solidAt(world, x, fy + 1, z)) return null; // голова упрётся
  for (let k = 0; k <= SHEEP.MAX_DROP; k++) {
    const gy = fy - k;
    if (waterAt(world, x, gy, z)) return null;
    if (solidAt(world, x, gy - 1, z)) return waterAt(world, x, gy - 1, z) ? null : gy;
  }
  return null; // обрыв глубже MAX_DROP
}

// Голова — к точке (игроку): поворот до 60°, наклон до 25° (y — ноги игрока; глаза на 1.62 выше)
export const LOOK_YAW = Math.PI / 3, LOOK_PITCH = (25 * Math.PI) / 180;
function lookAt(sh, x, z, y = null, id = 0) {
  sh.lookId = id;
  const want = Math.atan2(-(x - sh.x), -(z - sh.z));
  let d = ((want - sh.yaw + Math.PI) % TAU + TAU) % TAU - Math.PI;
  sh.headYaw = Math.max(-LOOK_YAW, Math.min(LOOK_YAW, d));
  if (y !== null) {
    const pitch = Math.atan2(y + 1.62 - (sh.y + 0.9), Math.max(0.5, Math.hypot(x - sh.x, z - sh.z)));
    sh.headPitch = Math.max(-LOOK_PITCH, Math.min(LOOK_PITCH, pitch));
  }
}

// Шаг к точке (tx, tz) со скоростью speed. false — дальше не пройти
function stepToward(sh, tx, tz, speed, dt, world) {
  sh.goalX = tx; // цель движения — уходит клиентам (они сами ведут овцу к ней)
  sh.goalZ = tz;
  sh.goalSpeed = speed;
  const dx = tx - sh.x, dz = tz - sh.z;
  const d = Math.hypot(dx, dz);
  if (d < 0.05) return true;
  const ux = dx / d, uz = dz / d;
  sh.yaw = Math.atan2(-ux, -uz);
  const s = Math.min(d, speed * dt);
  const nx = sh.x + ux * s, nz = sh.z + uz * s;
  // Проверяем край тела в сторону движения
  const ny = standAt(world, nx + ux * 0.45, nz + uz * 0.45, sh.y);
  if (ny === null) return false;
  if (ny > sh.y + 0.5) sh.jumped = true; // запрыгнула на ступеньку
  sh.x = nx;
  sh.z = nz;
  if (ny > sh.y) sh.y = ny; // вверх — сразу, вниз — падением
  return true;
}

// Отодвинуться от соседей ближе gap (спящие и собирающиеся не залезают друг в друга)
function separate(sh, others, gap, world) {
  for (const o of others) {
    if (o === sh) continue;
    const dx = sh.x - o.x, dz = sh.z - o.z, d = Math.hypot(dx, dz);
    if (d >= gap || Math.abs(sh.y - o.y) > 1.5) continue;
    const push = (gap - d) * 0.5 + 0.01;
    const ux = d > 1e-4 ? dx / d : Math.cos(sh.id), uz = d > 1e-4 ? dz / d : Math.sin(sh.id);
    const ny = standAt(world, sh.x + ux * push, sh.z + uz * push, sh.y);
    if (ny !== null && Math.abs(ny - sh.y) < 0.6) {
      sh.x += ux * push;
      sh.z += uz * push;
    }
  }
}

// Испугаться: убегать от (fx, fz) — спящая просыпается
export function scare(sh, fx, fz, time = SHEEP.FLEE_TIME, clock = sh.now) {
  if (sh.hurtT <= 0) playAct(sh, 'scared', clock);
  sh.state = 'flee';
  sh.nap = false;
  sh.fleeFrom = { x: fx, z: fz };
  sh.target = fleeTarget(sh, fx, fz, 0);
  sh.timer = time;
  sh.faceT = 0;
  sh.expr = sh.hurtT > 0 ? 'knocked' : 'scared';
}

// Куда бежать: на FLEE_DIST блоков прочь от (fx, fz); side — отклонение (рад), если прямо не пробежать
function fleeTarget(sh, fx, fz, side) {
  const dx = sh.x - fx, dz = sh.z - fz, d = Math.hypot(dx, dz) || 1;
  const a = Math.atan2(dz / d, dx / d) + side;
  return { x: sh.x + Math.cos(a) * FLEE_DIST, z: sh.z + Math.sin(a) * FLEE_DIST };
}

// Игрок смотрит на овцу? (нет данных о взгляде — считаем, что смотрит)
export function looksAt(p, sh) {
  if (p.yaw === undefined) return true;
  const pitch = p.pitch ?? 0, cp = Math.cos(pitch);
  const dx = -Math.sin(p.yaw) * cp, dy = Math.sin(pitch), dz = -Math.cos(p.yaw) * cp;
  const tx = sh.x - p.x, ty = sh.y + 0.7 - (p.y + 1.62), tz = sh.z - p.z, tl = Math.hypot(tx, ty, tz) || 1;
  return (dx * tx + dy * ty + dz * tz) / tl > GAZE_COS;
}

// Отладка (команда хоста): включить состояние name. from — откуда «опасность» для flee (игрок)
export function forceState(sh, name, clock, from = null, rng = Math.random) {
  if (name==='crouch'||name==='joy_hop') { startAct(sh,'act',name,clock); return true; }
  if (!STATE_NAMES.includes(name)) return false;
  sh.act = null;
  sh.nap = false;
  sh.alertHold = 0;
  sh.faceT = 0;
  const fx = from?.x ?? sh.x + 1, fz = from?.z ?? sh.z;
  switch (name) {
    case 'flee': scare(sh, fx, fz, SHEEP.FLEE_TIME, clock); return true;
    case 'sleep': sh.state = 'sleep'; sh.nap = true; sh.napT = 12; sh.expr = 'sleepy'; return true;
    case 'alert': sh.state = 'alert'; sh.alertHold = 5; sh.expr = 'surprised'; if (from) lookAt(sh, from.x, from.z, from.y, from.id ?? 0); return true;
    case 'eat': sh.state = 'eat'; sh.timer = 4.8; sh.expr = 'happy'; return true;
    case 'walk': {
      const a = rng() * TAU;
      sh.target = { x: sh.x + Math.cos(a) * 5, z: sh.z + Math.sin(a) * 5 };
      sh.state = 'walk'; sh.timer = 8; sh.expr = 'base'; return true;
    }
    case 'yawn': case 'stretch': startAct(sh, name, name, clock); return true;
    case 'act': startAct(sh, 'act', 'joy_hop', clock); return true;
    case 'gather': sh.state = 'gather'; sh.gatherHold = 6; sh.expr = 'base'; return true;
    default: sh.state = 'idle'; sh.timer = 3; sh.expr = 'base'; return true;
  }
}
// Разовое действие в покое: состояние state, клип clip, стоит, пока клип играет
function startAct(sh, state, clip, clock) {
  sh.state = state;
  sh.actName = clip;
  playAct(sh, clip, clock);
  sh.timer = CLIP_DURATION[clip] + 0.2;
  sh.expr = 'base';
}

// Удар: урон, отскок, испуг. Возвращает true, если овца погибла
export function hurtSheep(sh, dmg, fx, fz, clock = sh.now) {
  sh.hp -= dmg;
  sh.hurtT = 0.6;
  playAct(sh, 'hurt', clock);
  const dx = sh.x - fx, dz = sh.z - fz, d = Math.hypot(dx, dz) || 1;
  sh.knock = { x: (dx / d) * 4, z: (dz / d) * 4, t: 0.25 };
  sh.vy = 4;
  scare(sh, fx, fz, SHEEP.FLEE_TIME, clock);
  sh.expr = 'knocked';
  return sh.hp <= 0;
}

// Анимация для клиентов
// Лицо по состоянию (когда короткое лицо прошло)
function restFace(sh) {
  if (sh.state === 'sleep') return 'sleepy';
  if (sh.state === 'eat') return 'happy';
  if (sh.state === 'flee') return sh.hurtT > 0 ? 'knocked' : 'scared';
  if (sh.state === 'alert') return 'surprised';
  return 'base';
}
function tempFace(sh, name) {
  sh.expr = name;
  sh.faceT = FACE_HOLD[name] ?? 1;
}

// --- Анимация: клип по состоянию; разовый клип (прыжок, удар, испуг, засыпание…) — поверх на свою длительность ---
// Начало клипа — по общему игровому времени (clock): клиенты считают от него фазу, и у всех одинаково
export function loopClip(sh) {
  if (sh.state === 'sleep') return 'sleep';
  if (sh.state === 'eat') return 'graze';
  if (sh.state === 'flee') return 'panic_run';
  if (sh.state === 'alert') return 'notice_player'; // разовый: заметила и держит позу, пока смотрит
  if (ACTING.has(sh.state) && sh.actName) return sh.actName;
  if (sh.state === 'walk') return 'walk'; // бредёт — шагает с первого же шага
  return sh.moving ? 'walk' : 'idle';
}
export function playAct(sh, name, clock = sh.now) {
  sh.act = name;
  sh.actStart = clock;
  sh.actEnd = clock + CLIP_DURATION[name];
}
function updateClip(sh, clock) {
  const acting = sh.act !== null && clock < sh.actEnd;
  if (!acting) sh.act = null;
  const want = acting ? sh.act : loopClip(sh);
  if (want !== sh.clip || (acting && sh.clipStart !== sh.actStart)) {
    sh.clip = want;
    sh.clipStart = acting ? sh.actStart : clock;
  }
  sh.speed = want === 'panic_run' ? SHEEP.FLEE : want === 'walk' ? SHEEP.WALK : 0;
}

// Шаг поведения. ctx: { world, dt, phase, players, herd: { x, z, n, members } | null, rng, events, clock? }
// events — сюда кладётся { type: 'eat', x, y, z } (сервер превратит траву в землю) и { type: 'scare', … }
// clock — общее игровое время (с); без него — своё время овцы
export function sheepStep(sh, ctx) {
  const clock = ctx.clock ?? sh.now + ctx.dt;
  sh.now = clock;
  behave(sh, ctx, clock);
  if (sh.jumped && sh.act === null) playAct(sh, 'jump', clock);
  updateClip(sh, clock);
}

function behave(sh, ctx, clock) {
  const { world, dt, players, herd, rng, events } = ctx;
  const part = dayPart(ctx.phase);
  sh.moving = false;
  sh.jumped = false;
  sh.goalSpeed = 0;
  if (sh.hurtT > 0) sh.hurtT -= dt;
  // Короткое лицо (подмигнула, зевнула) прошло — лицо по состоянию
  if (sh.faceT > 0) {
    sh.faceT -= dt;
    if (sh.faceT <= 0) sh.expr = restFace(sh);
  }

  // Падение и отскок от удара
  sh.top ??= sh.y;
  if (sh.knock) {
    const ny = standAt(world, sh.x + sh.knock.x * dt, sh.z + sh.knock.z * dt, sh.y + 0.5);
    if (ny !== null) { sh.x += sh.knock.x * dt; sh.z += sh.knock.z * dt; }
    sh.knock.t -= dt;
    if (sh.knock.t <= 0) sh.knock = null;
  }
  const supported = solidAt(world, sh.x, sh.y - 0.05, sh.z);
  if (!supported || sh.vy > 0) {
    sh.vy = Math.max(sh.kind===2?-2.4:-50,sh.vy-20*dt);
    let ny = sh.y + sh.vy * dt;
    if (sh.vy < 0 && solidAt(world, sh.x, ny, sh.z)) { ny = Math.floor(ny) + 1; sh.vy = 0; }
    sh.y = ny;
  } else sh.vy = 0;
  if (waterAt(world, sh.x, sh.y + 0.3, sh.z)) sh.y += 1.5 * dt; // в воде всплывает
  const fell = landing(world, sh, solidAt(world, sh.x, sh.y - 0.05, sh.z) && sh.vy <= 0);
  if (fell && sh.kind !== 2) events.push({ type: 'fall', id: sh.id, n: fell }); // курица слетает, хлопая крыльями

  if(sh.lead&&sh.hurtT<=0&&sh.state!=='act'&&sh.state!=='flee'){
   const {x,z}=sh.lead;sh.lookId=sh.lead.feed?sh.lead.id:0;sh.expr='happy';
   sh.moving=Math.hypot(x-sh.x,z-sh.z)>1.2&&stepToward(sh,x,z,SHEEP.WALK*(sh.young?1.35:1.15),dt,world);
   sh.state=sh.moving?'walk':'idle';sh.target={x,z};sh.timer=.4;return
  }
  if(sh.storm&&herd&&sh.state==='idle'&&Math.hypot(sh.x-herd.x,sh.z-herd.z)>2){sh.target={x:herd.x,z:herd.z};sh.state='walk';sh.timer=2}
  // Ближний игрок
  let near = null, nd = Infinity;
  for (const p of players) {
    if (Math.abs(p.y - sh.y) > 4) continue;
    const d = Math.hypot(p.x - sh.x, p.z - sh.z);
    if (d < nd) { nd = d; near = p; }
  }
  const sneaky = near?.sneak === true;

  // Испуг: не крадущийся игрок совсем рядом — убегаем (и будим)
  if (near && nd < SHEEP.SCARE_R && !sneaky && sh.state !== 'flee') {
    scare(sh, near.x, near.z, SHEEP.FLEE_TIME, clock);
    events.push({ type: 'scare', herd: sh.herd, x: sh.x, z: sh.z, fx: near.x, fz: near.z });
  }

  if (sh.state === 'flee') {
    sh.timer -= dt;
    const fx = sh.fleeFrom.x, fz = sh.fleeFrom.z;
    if (!sh.target) sh.target = fleeTarget(sh, fx, fz, 0);
    if (!stepToward(sh, sh.target.x, sh.target.z, SHEEP.FLEE, dt, world)) {
      // Упёрлась — новая цель вбок (то в одну, то в другую сторону)
      sh.fleeSide = ((sh.fleeSide ?? 0) + 1) % 4;
      sh.target = fleeTarget(sh, fx, fz, (sh.fleeSide % 2 ? 1 : -1) * (Math.PI / 2.5) * (sh.fleeSide > 1 ? 1.6 : 1));
    } else if (Math.hypot(sh.target.x - sh.x, sh.target.z - sh.z) < 0.3) sh.target = fleeTarget(sh, fx, fz, 0);
    sh.moving = true;
    if (sh.timer <= 0) {
      sh.state = 'idle';
      sh.timer = 1 + rng() * 2;
      sh.expr = 'base';
    }
    return;
  }

  // Ночь: спим (стадом — рядом друг с другом)
  if (part !== 'day' || sh.state === 'sleep') {
    if (sh.state === 'sleep') {
      if (sh.nap) {
        // Дрёма (днём или по команде): по таймеру
        sh.napT -= dt;
        if (sh.napT <= 0) {
          sh.nap = false;
          sh.state = 'idle';
          playAct(sh, 'wake', clock);
          sh.timer = CLIP_DURATION.wake + rng() * 2;
          tempFace(sh, 'yawn');
        } else if (near && nd < SHEEP.ALERT_R) lookAt(sh, near.x, near.z, near.y, near.id ?? 0);
        return;
      }
      if (part === 'day') {
        // Рассвет: просыпаемся по одной
        sh.wakeDelay -= dt;
        if (sh.wakeDelay <= 0) {
          sh.state = 'idle';
          playAct(sh, 'wake', clock);
          sh.timer = CLIP_DURATION.wake + rng() * 3;
          tempFace(sh, 'yawn');
          sh.wakeDelay = (sh.id % 7) * 0.6;
        }
      } else if (near && nd < SHEEP.ALERT_R) lookAt(sh, near.x, near.z, near.y, near.id ?? 0); // к крадущемуся только поворачивает голову
      if (herd?.members) separate(sh, herd.members, SHEEP.SLEEP_GAP, world);
      return;
    }
    // Вечер или ночь: идём к своим и ложимся (одиночка — где застало)
    const alone = !herd || herd.n < 2;
    const dist = alone ? 0 : Math.hypot(herd.x - sh.x, herd.z - sh.z);
    const close = alone || dist < 0.6 + 0.3 * herd.n; // стадо ложится кучкой (4 овцы — в круге ≈ 1.8 блока)
    if (!close) {
      sh.state = 'gather';
      sh.expr = 'base';
      if (!stepToward(sh, herd.x, herd.z, SHEEP.WALK, dt, world)) sh.timer = 0;
      sh.moving = true;
      if (herd.members) separate(sh, herd.members, SHEEP.SLEEP_GAP, world);
      return;
    }
    if (herd?.members) separate(sh, herd.members, SHEEP.SLEEP_GAP, world);
    if (part === 'night') sh.sleepDelay -= dt; // засыпают по одной — отсчёт с наступления ночи
    if (part === 'night' && sh.sleepDelay <= 0) {
      sh.state = 'sleep';
      sh.faceT = 0;
      sh.expr = 'sleepy';
      sh.sleepDelay = (sh.id % 7) * 0.6;
    } else sh.state = 'gather';
    return;
  }
  sh.sleepDelay = (sh.id % 7) * 0.6;

  // День: насторожилась, если рядом не крадущийся игрок; к крадущемуся — только поворачивает голову
  if (sh.alertHold > 0) sh.alertHold -= dt;
  if (sh.state === 'alert' && sh.alertHold > 0) return; // включено командой — держит
  if (near && nd < SHEEP.ALERT_R) {
    lookAt(sh, near.x, near.z, near.y, near.id ?? 0);
    if (sneaky && !sh.winked && sh.state !== 'eat') {
      sh.winked = true;
      tempFace(sh, 'wink');
    }
    if (!sneaky && looksAt(near, sh) && !ACTING.has(sh.state)) {
      sh.state = 'alert';
      sh.expr = 'surprised';
      return;
    }
  } else {
    sh.headYaw *= Math.max(0, 1 - dt * 3);
    sh.headPitch *= Math.max(0, 1 - dt * 3);
    if (Math.abs(sh.headYaw) < 0.02) sh.lookId = 0;
    sh.winked = false; // ушёл — в следующий раз снова подмигнёт
  }
  if (sh.state === 'alert') {
    sh.state = 'idle';
    sh.timer = 0.5 + rng();
    sh.expr = 'base';
  }
  if (sh.state === 'gather' && sh.gatherHold > 0 && herd && herd.n > 1) {
    // Включено командой днём: идёт к своим, пока не дойдёт (или 6 с)
    sh.gatherHold -= dt;
    if (Math.hypot(herd.x - sh.x, herd.z - sh.z) > 0.6 + 0.3 * herd.n && stepToward(sh, herd.x, herd.z, SHEEP.WALK, dt, world)) {
      sh.moving = true;
      if (herd.members) separate(sh, herd.members, SHEEP.SLEEP_GAP, world);
      return;
    }
    sh.gatherHold = 0;
  }
  if (sh.state === 'gather') sh.state = 'idle';
  if (ACTING.has(sh.state)) {
    sh.timer -= dt;
    if (sh.timer <= 0) {
      sh.state = 'idle';
      sh.timer = rand(rng, STATE_TIMERS.idle);
      sh.actName = null;
    }
    return;
  }

  if (sh.state === 'eat') {
    sh.timer -= dt;
    if (sh.timer <= 0) {
      events.push({ type: 'eat', x: Math.floor(sh.x), y: Math.floor(sh.y) - 1, z: Math.floor(sh.z), id: sh.id });
      // Отрастание подтверждает сервер после проверки травы.
      sh.state = 'idle';
      sh.timer = 2 + rng() * 3;
      sh.expr = 'base';
    }
    return;
  }
  if (sh.state === 'walk') {
    const t = sh.target;
    const ok = stepToward(sh, t.x, t.z, SHEEP.WALK, dt, world);
    sh.moving = true;
    sh.timer -= dt;
    if (!ok || sh.timer <= 0 || Math.hypot(t.x - sh.x, t.z - sh.z) < 0.15) {
      sh.state = 'idle';
      sh.timer = 1.5 + rng() * 4;
    }
    return;
  }
  // idle: постоять (таймер), потом — следующее состояние по весам
  sh.timer -= dt;
  if (sh.timer > 0) return;
  const cx = herd && herd.n > 1 ? herd.x : sh.x, cz = herd && herd.n > 1 ? herd.z : sh.z;
  const far = herd && herd.n > 1 && Math.hypot(sh.x - cx, sh.z - cz) > SHEEP.HERD_R;
  const onGrass = TUFT[world.get(Math.floor(sh.x), Math.floor(sh.y) - 1, Math.floor(sh.z))] > 0;
  const next = far ? 'walk' : pickWeighted(rng, onGrass);
  if (next === 'idle') { sh.timer = rand(rng, STATE_TIMERS.idle); return; }
  if (next === 'eat') {
    sh.state = 'eat';
    sh.timer = 2.4 * Math.round(rand(rng, STATE_TIMERS.eat)); // целыми кругами жевания
    sh.expr = 'happy';
    return;
  }
  if (next === 'nap') {
    sh.state = 'sleep';
    sh.nap = true;
    sh.napT = rand(rng, STATE_TIMERS.nap);
    sh.faceT = 0;
    sh.expr = 'sleepy';
    return;
  }
  if (next === 'yawn' || next === 'stretch') { startAct(sh, next, next, clock); return; }
  if (next !== 'walk') { startAct(sh, 'act', next, clock); return; }
  // wander: новая цель рядом со стадом (отставшая — сначала к своим)
  const r = far ? 2 : 3 + rng() * 5;
  const a = rng() * TAU;
  const bx = far ? cx : sh.x, bz = far ? cz : sh.z;
  let tx = bx + Math.cos(a) * r, tz = bz + Math.sin(a) * r;
  // Не уходить от стада дальше HERD_R
  const k = Math.hypot(tx - cx, tz - cz);
  if (herd && herd.n > 1 && k > SHEEP.HERD_R) { tx = cx + (tx - cx) * SHEEP.HERD_R / k; tz = cz + (tz - cz) * SHEEP.HERD_R / k; }
  sh.target = { x: tx, z: tz };
  sh.state = 'walk';
  sh.timer = rand(rng, STATE_TIMERS.walk);
}

const ACTING = new Set(['yawn', 'stretch', 'act']);
const rand = (rng, [a, b]) => a + rng() * (b - a);
// Следующее состояние в покое — по весам STATE_WEIGHTS (трава под ногами — можно есть)
function pickWeighted(rng, onGrass) {
  let sum = 0;
  for (const [k, w] of Object.entries(STATE_WEIGHTS)) if (k !== 'eat' || onGrass) sum += w;
  let r = rng() * sum;
  for (const [k, w] of Object.entries(STATE_WEIGHTS)) {
    if (k === 'eat' && !onGrass) continue;
    r -= w;
    if (r <= 0) return k;
  }
  return 'idle';
}

// --- Сеть: отрезок пути «с точки (x, y, z) в момент t0 — к цели (tx, tz) со скоростью speed» ---
// Клиенты сами ведут овцу по отрезку; новый отрезок — только когда меняется цель или скорость, или настоящее
// положение ушло от предсказанного (ступенька, отскок, упёрлась).
export const SEG_TOLERANCE = 0.35; // блоки по горизонтали (по высоте — 0.3)
export function segmentPos(seg, clock, out = { x: 0, y: 0, z: 0 }) {
  const dx = seg.tx - seg.x, dz = seg.tz - seg.z, d = Math.hypot(dx, dz);
  const s = d > 1e-6 ? Math.min(d, Math.max(0, seg.speed * (clock - seg.t0))) : 0;
  out.x = d > 1e-6 ? seg.x + (dx / d) * s : seg.x;
  out.y = seg.y;
  out.z = d > 1e-6 ? seg.z + (dz / d) * s : seg.z;
  return out;
}
const segTmp = { x: 0, y: 0, z: 0 };
// После шага: нужен ли новый отрезок? Возвращает true, если отрезок обновлён
export function updateSegment(sh, clock) {
  const moving = sh.goalSpeed > 0;
  const seg = sh.seg;
  let renew = !seg;
  if (seg) {
    const p = segmentPos(seg, clock, segTmp);
    if (moving !== seg.speed > 0) renew = true;
    else if (moving && (Math.hypot(sh.goalX - seg.tx, sh.goalZ - seg.tz) > 0.5 || sh.goalSpeed !== seg.speed)) renew = true;
    else if (Math.hypot(p.x - sh.x, p.z - sh.z) > SEG_TOLERANCE || Math.abs(p.y - sh.y) > 0.3) renew = true;
    else if (!moving && Math.abs(((sh.yaw - seg.yaw + Math.PI * 3) % TAU) - Math.PI) > 0.3) renew = true;
  }
  if (!renew) return false;
  sh.seg = { x: sh.x, y: sh.y, z: sh.z, yaw: sh.yaw, tx: moving ? sh.goalX : sh.x, tz: moving ? sh.goalZ : sh.z, t0: clock, speed: moving ? sh.goalSpeed : 0 };
  return true;
}

// Середина стада для сбора: овца стада, ближайшая к среднему положению (она стоит на земле — не в воде и
// не над обрывом). groups: Map herd → [овцы]
export function herdCenters(list) {
  const groups = new Map();
  for (const sh of list) {
    if (!groups.has(sh.herd)) groups.set(sh.herd, []);
    groups.get(sh.herd).push(sh);
  }
  const out = new Map();
  for (const [herd, members] of groups) {
    let mx = 0, mz = 0;
    for (const m of members) { mx += m.x; mz += m.z; }
    mx /= members.length;
    mz /= members.length;
    let best = members[0], bd = Infinity;
    for (const m of members) {
      const d = Math.hypot(m.x - mx, m.z - mz);
      if (d < bd || (d === bd && m.id < best.id)) { bd = d; best = m; }
    }
    out.set(herd, { x: best.x, z: best.z, n: members.length, members });
  }
  return out;
}
