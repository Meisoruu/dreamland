// Игрок: ходьба, прыжки, подъём на уступ, плавание, полёт и столкновения с блоками

import * as THREE from 'three';
import { HEIGHT, WORLD_LIMIT, SPEED, PLAYER_HALF_W, PLAYER_HEIGHT, EDGE_DROP, bodyHeight, boxFree } from './config.js';
import { liquidContainsPoint, liquidHeight, isLiquid, AIR, WATER, CACTUS } from './blocks.js';
import { CLIMB, climbCurve, ledgeAt, wallFace, handSpots } from './climb.js';
import { HOME } from './home-models.js';
import { blockIntersectsAabb, blockCollisionBoxes } from './block-shapes.js';
import { SURVIVAL } from './config.js';

const HALF_W = PLAYER_HALF_W; // половина ширины хитбокса (рост — this.height: стоя 1.8, в приседе 1.5)
const EDGE_STEP = 0.05;  // в приседе у края шаг укорачивается по 0.05, пока под ногами не найдётся опора
const shrink = (d) => (Math.abs(d) <= EDGE_STEP ? 0 : d - Math.sign(d) * EDGE_STEP);
const GRAVITY = 28;
const JUMP_SPEED = 8.6;
const CLING_SPEED = 1.8; // быстрее этого игрок у края движется не сам (толкнули) — край его не держит
const CLING_TIME = 0.15; // с: столько без упора в край — и он больше не держит
const STEP = 0.4;       // максимальный шаг за подшаг — чтобы не проскакивать сквозь блоки

export class Player {
  constructor(world) {
    this.world = world;
    this.blockAt = (x, y, z) => this.world.getBlock(x, y, z);
    this.pos = new THREE.Vector3(); // ноги, по центру хитбокса
    this.vel = new THREE.Vector3();
    this.yaw = 0;
    this.pitch = 0;
    this.onGround = false;
    this.inWater = false;
    this.floatTime = 0;
    this.hitWall = false;
    this.targetSpeed = SPEED.walk;
    this.pace = 1;            // снаряжение: во сколько раз быстрее шаг и бег (сапоги, панцирь)
    this.fly = false;         // летит сейчас
    this.flyAllowed = false;  // хост разрешил полёт (/fly)
    this.autoJump = false;
    this.crouch = false;      // присел: хитбокс 1.5, глаза 1.27 (держится сам, пока над головой нет места встать)
    this.cling = null;        // отпустил Shift у края и ещё не сделал нового шага: { f, s, t } — см. #clinging
    this.fell = 0;            // сколько блоков пролетел до приземления (игра забирает и сбрасывает)
    this.top = 0;             // самая высокая точка с тех пор, как стоял на земле
    this.stood = 0;           // высота, на которой стоял последний раз: выше неё на два блока ещё можно залезть
    this.climb = null;        // лезет на уступ: { top, dx, dz, face, from, t, hang, time, block, hands } — см. #grab
    this.spent = false;       // пробел всё ещё зажат после подъёма: наверху от него не подпрыгивает
    this.grabbed = false;     // только что схватился за край — для звука (игра сбрасывает)
    this.mounted = 0;         // блок, на край которого только что влез, — для звука (игра сбрасывает)
    this.solidAt = (x, y, z, aabb = null) => this.#solid(x, y, z, aabb); // для boxFree — общий хитбокс блока
  }

  // Рост сейчас: стоя 1.8, в приседе 1.5
  get height() {
    return bodyHeight(this.crouch);
  }

  // Хватит ли места встать (рост 1.8) там, где стоит игрок
  canStand() {
    return boxFree(this.solidAt, this.pos.x, this.pos.y, this.pos.z, PLAYER_HEIGHT);
  }

  // Твёрдый ли блок; незагруженные чанки считаем стеной
  #solid(x, y, z, aabb = null) {
    const b = this.world.getBlock(x, y, z);
    return b < 0 || blockIntersectsAabb(b, x, y, z, aabb);
  }

  // Готов ли мир под игроком (чанк загружен)
  #ready() {
    return this.world.getBlock(Math.floor(this.pos.x), 0, Math.floor(this.pos.z)) >= 0;
  }

  update(dt, input) {
    if (!this.#ready()) return; // ждём, пока догрузится чанк

    const p = this.pos, v = this.vel, wasGround = this.onGround;
    if (p.y !== this.lastY) { // перенёс кто-то другой (сервер, возрождение, выталкивание) — это не падение
      this.top = this.stood = p.y;
      this.climb = null;
    }
    this.inWater = liquidContainsPoint(this.blockAt, p.x, p.y + 0.12, p.z)
      || liquidContainsPoint(this.blockAt, p.x, p.y + this.height * 0.55, p.z);

    // Направление движения относительно взгляда (камера смотрит вдоль -Z)
    let f = input.forward, s = input.strafe;
    const len = Math.hypot(f, s);
    if (len > 1) { f /= len; s /= len; }
    const sin = Math.sin(this.yaw), cos = Math.cos(this.yaw);
    const wx = -sin * f + cos * s;
    const wz = -cos * f - sin * s;

    if (this.fly && !this.flyAllowed) this.fly = false; // хост запретил полёт — падаем
    // Присед: Shift (не в полёте и не в воде). Отпустили — встаём, только если над головой есть место
    const wantCrouch = input.sneak && !this.fly && !this.inWater;
    if (wantCrouch) this.crouch = true;
    else if (this.crouch && this.canStand()) this.crouch = false;
    // Подкрадывание: в приседе на земле — медленный шаг; с Shift ещё и с края блока не упасть
    const sneaking = this.crouch && !this.fly && !this.inWater && this.onGround;
    const speed = this.fly ? (input.sprint ? SPEED.flySprint : SPEED.fly)
      : this.inWater ? SPEED.swim * Math.min(1, this.pace) // в воде сапоги не помогают, а панцирь тянет
      : (sneaking ? SPEED.sneak
      : input.sprint&&!this.exhausted ? SPEED.sprint : SPEED.walk) * this.pace;
    this.targetSpeed = speed;
    const accel = this.fly ? 10 : this.onGround ? 14 : this.inWater ? 6 : 4;
    const k = 1 - Math.exp(-accel * dt);
    v.x += (wx * speed - v.x) * k;
    v.z += (wz * speed - v.z) * k;

    if (!input.jump) this.spent = false;
    if (this.climb && (this.fly || this.inWater || wantCrouch || input.forward < 0 || this.#climbed(speed))) this.climb = null;
    if (this.onGround) this.#grab(input, wx, wz);
    if (this.climb) this.#pull(dt);
    else if (this.fly) {
      const target = ((input.jump ? 1 : 0) - (input.sneak ? 1 : 0)) * (input.sprint ? SPEED.flyUpSprint : SPEED.flyUp);
      v.y += (target - v.y) * k;
    } else if (this.inWater) {
      if (input.jump) {
        const x = Math.floor(p.x), z = Math.floor(p.z);
        let y = Math.floor(p.y + (liquidContainsPoint(this.blockAt, p.x, p.y + 0.12, p.z) ? 0.12 : this.height * 0.55));
        while (y < p.y + 2 && isLiquid(this.blockAt(x, y + 1, z))) y++;
        const b = this.blockAt(x, y, z);
        const surface = y + (HOME[b]?.up ? 0.5 : liquidHeight(HOME[b]?.wet ? WATER : b));
        this.floatTime += dt;
        const depth = surface - p.y;
        // Ноги на 0.75 ниже поверхности: голова и плечи над водой, а блок на клетку глубже проходит под ногами
        const target = 0.75 + 0.05 * Math.sin(this.floatTime * 3.5);
        v.y += (Math.min(3, (depth - target) * 4) - v.y) * (1 - Math.exp(-dt * 10));
        // Упёрлись в берег или в блок под водой: подтягиваемся на него, если там есть место
        if (this.hitWall && (wx || wz) && this.#ledge(wx, wz, surface)) v.y = 6;
      } else {
        v.y = Math.max(-3.5, (v.y - 9 * dt) * Math.exp(-3 * dt));
      }
    } else {
      v.y = Math.max(v.y - GRAVITY * dt, -55);
      if (input.jump && this.onGround && (!this.spent || this.hitWall)) { // дальше ступенька — прыгает и так
        v.y = JUMP_SPEED - GRAVITY*Math.max(0,dt-1/60)*.5;
        this.jumped = true; // для звука прыжка (игра сбрасывает)
      }
      // Автопрыжок на ступеньку в 1 блок (для сенсорного управления)
      if (this.autoJump && this.onGround && this.hitWall && (wx || wz)) {
        const fx = Math.floor(p.x + wx * 0.7), fz = Math.floor(p.z + wz * 0.7), fy = Math.floor(p.y + 0.01);
        if (this.#solid(fx, fy, fz) && !this.#solid(fx, fy + 1, fz) && !this.#solid(fx, fy + 2, fz)) v.y = JUMP_SPEED - GRAVITY*Math.max(0,dt-1/60)*.5;
      }
    }

    // Двигаемся подшагами: сначала по Y, затем по X и Z
    const steps = Math.max(1, Math.ceil((Math.max(Math.abs(v.x), Math.abs(v.y), Math.abs(v.z)) * dt) / STEP));
    const sdt = dt / steps;
    const edgeGuard = (sneaking && wantCrouch && v.y <= 0) || this.#clinging(dt, input, wasGround); // подпрыгнул — край уже не держит
    if (sneaking && wantCrouch) this.cling = { f: input.forward, s: input.strafe, t: this.cling?.t ?? 0 };
    let blocked = false;
    this.onGround = false;
    this.hitWall = false;
    for (let i = 0; i < steps; i++) {
      this.#move(1, v.y * sdt);
      let dx = v.x * sdt, dz = v.z * sdt;
      if (edgeGuard && this.onGround) {
        this.#backOff(dx, dz);
        // Упёрся в край — и скорость туда гаснет, иначе после Shift она вынесла бы за край
        if (dx !== this.edgeX) { v.x = 0; blocked = true; }
        if (dz !== this.edgeZ) { v.z = 0; blocked = true; }
        dx = this.edgeX;
        dz = this.edgeZ;
      }
      this.#move(0, dx);
      this.#move(2, dz);
    }

    if (this.cling) this.cling.t = blocked ? 0 : this.cling.t + dt;
    this.#fall();
    if (this.hitWall && !this.climb && !this.onGround) this.#grab(input, wx, wz); // упёрся в прыжке

    if (this.fly && this.onGround && input.sneak) this.fly = false; // спустился до земли — посадка
    if (this.hitWall && !this.climb) input.cancelSprint?.(); // влезает на бегу — после подъёма бежит дальше

    // Невидимая стена на краю мира
    p.x = Math.min(Math.max(p.x, -WORLD_LIMIT), WORLD_LIMIT);
    p.z = Math.min(Math.max(p.z, -WORLD_LIMIT), WORLD_LIMIT);
    if (p.y > HEIGHT + 20) { p.y = HEIGHT + 20; v.y = 0; }
    this.lastY = p.y;
  }

  // Высота падения — от самой высокой точки до земли. Полёт и вода его обрывают
  #fall() {
    const p = this.pos;
    const wet = this.inWater || liquidContainsPoint(this.blockAt, p.x, p.y + 0.12, p.z);
    if (this.fly || wet) this.top = this.stood = p.y;
    else if (this.onGround) {
      this.fell = Math.max(this.fell, this.top - p.y);
      this.top = this.stood = p.y;
    } else this.top = Math.max(this.top, p.y);
  }

  // Ухватиться за край: идёт в стену с зажатым прыжком, а самому прыжку до верха не хватает.
  // С земли — сразу, в воздухе — когда упёрся; падая слишком быстро, не удержаться. За кактус не берётся
  #grab(input, wx, wz) {
    const p = this.pos, v = this.vel, push = Math.hypot(wx, wz);
    if (this.climb || !input.jump || !(input.forward > 0) || push < 0.3 || this.crouch || this.fly || this.inWater || v.y < -CLIMB.fall) return;
    const rise = this.onGround ? JUMP_SPEED : Math.max(0, v.y);
    const jump = p.y + rise * rise / (2 * GRAVITY) - 0.02; // докуда ноги поднимутся сами
    const max = Math.min(p.y, this.stood) + CLIMB.height;
    const axes = [[Math.sign(wx), 0, Math.abs(wx) / push], [0, Math.sign(wz), Math.abs(wz) / push]].sort((a, b) => b[2] - a[2]);
    for (const [dx, dz, straight] of axes) {
      if (straight < CLIMB.press) continue;
      const top = ledgeAt(this.solidAt, p, this.height, dx, dz, max);
      if (top === null) continue;
      if (top <= jump) return; // ступенька — хватит прыжка
      const x = Math.floor(p.x + dx * 0.5), y = Math.ceil(top - 1e-3) - 1, z = Math.floor(p.z + dz * 0.5);
      const block = this.blockAt(x, y, z) || this.blockAt(x, y - 1, z) || AIR; // забор выше своей клетки
      if (block === CACTUS) continue;
      const c = this.climb = {
        top, dx, dz, block, from: p.y, t: 0, hands: null,
        face: wallFace(this.solidAt, p, this.height, dx, dz),
        hang: Math.min(0.09, Math.max(0, -v.y) * 0.0075), // поймал край на лету — миг висит
        time: (CLIMB.base + CLIMB.perBlock * (top - p.y)) / Math.min(1, this.pace),
      };
      c.hands = handSpots(this.solidAt, p, c);
      this.cling = null;
      this.top = p.y; // повис — падение кончилось
      this.grabbed = true; // для звука (игра сбрасывает)
      return;
    }
  }

  // Подтягивается: вверх — по кривой, к стене — прижимаясь. Над краем стена кончается, и та же скорость делает шаг вперёд
  #pull(dt) {
    const c = this.climb, v = this.vel;
    c.t += dt;
    v.y = dt && Math.max(0, c.from + (c.top + 0.002 - c.from) * climbCurve((c.t - c.hang) / c.time) - this.pos.y) / dt;
    v.x = c.dx * CLIMB.push;
    v.z = c.dz * CLIMB.push;
  }

  // Влез: ноги на высоте края, и середина тела над ним — дальше идёт с обычной скоростью. Или что-то помешало
  #climbed(speed) {
    const c = this.climb, p = this.pos, v = this.vel;
    const past = c.dx ? (p.x - c.face) * c.dx : (p.z - c.face) * c.dz;
    if (past >= 0 && p.y >= c.top - 1e-3) {
      v.set(c.dx * speed, 0, c.dz * speed);
      this.mounted = c.block; // для звука шага на край
      this.spent = true;
      return true;
    }
    return c.t > c.hang + c.time + 0.3;
  }

  // Shift отпущен, а край ещё держит: пока игрок стоит, и пока не отпущена клавиша, с которой он в край упирался.
  // Нажал её заново, пошёл в другую сторону, прыгнул или его толкнули — обычная ходьба
  #clinging(dt, input, wasGround) {
    const c = this.cling, v = this.vel;
    if (!c) return false;
    const moving = input.forward || input.strafe;
    const same = Math.sign(input.forward) === Math.sign(c.f) && Math.sign(input.strafe) === Math.sign(c.s);
    const holds = wasGround && !this.fly && !this.inWater && v.y <= 0
      && (moving ? same && c.t < CLING_TIME : Math.hypot(v.x, v.z) < CLING_SPEED);
    if (!holds) this.cling = null;
    else if (!moving) c.f = c.s = 0; // клавишу отпустил — следующее нажатие уже новый шаг
    return holds;
  }

  // Можно ли влезть из воды на то, во что упёрлись: верх не выше клетки над поверхностью воды и не выше 1.3 от ног,
  // над ним и над головой игрока — свободно. Проверяем и по одной оси: вдоль стены плывут наискосок
  #ledge(wx, wz, surface) {
    const p = this.pos, top = Math.min(p.y + 1.3, Math.floor(surface) + 1);
    for (const [dx, dz] of [[wx, wz], [Math.sign(wx), 0], [0, Math.sign(wz)]]) {
      if (!dx && !dz) continue;
      const x = p.x + dx * 0.2, z = p.z + dz * 0.2;
      if (boxFree(this.solidAt, x, p.y, z, this.height)) continue; // сюда и так можно плыть
      for (let y = Math.floor(p.y * 2 + 1) / 2; y <= top + 1e-6; y += 0.5) {
        if (boxFree(this.solidAt, x, y + 0.001, z, this.height) && boxFree(this.solidAt, p.x, y + 0.001, p.z, this.height)) return true;
      }
    }
    return false;
  }

  // Будет ли опора, если ноги окажутся в (x, p.y, z): твёрдый блок под хитбоксом не глубже EDGE_DROP
  #supportedAt(x, z) {
    const y = this.pos.y, y0 = Math.floor(y - EDGE_DROP), y1 = Math.floor(y - 1e-3);
    for (let by = y0; by <= y1; by++) {
      for (let bz = Math.floor(z - HALF_W + 1e-6); bz <= Math.floor(z + HALF_W - 1e-6); bz++) {
        for (let bx = Math.floor(x - HALF_W + 1e-6); bx <= Math.floor(x + HALF_W - 1e-6); bx++) {
          const aabb = [x - HALF_W, by, z - HALF_W, x + HALF_W, by + 1, z + HALF_W];
          if (this.#solid(bx, by, bz, aabb)) return true;
        }
      }
    }
    return false;
  }

  // Присед у края: смещение по X, по Z и по обеим сразу укорачивается шагами EDGE_STEP, пока опора
  // не найдётся (как в песочницах: вдоль края скользишь, за край не выходишь). Итог — в edgeX, edgeZ.
  #backOff(dx, dz) {
    const p = this.pos;
    while (dx && !this.#supportedAt(p.x + dx, p.z)) dx = shrink(dx);
    while (dz && !this.#supportedAt(p.x, p.z + dz)) dz = shrink(dz);
    while (dx && dz && !this.#supportedAt(p.x + dx, p.z + dz)) {
      dx = shrink(dx);
      dz = shrink(dz);
    }
    this.edgeX = dx;
    this.edgeZ = dz;
  }

  // Сдвиг по одной оси с остановкой у ближайшего твёрдого блока
  #move(axis, d) {
    if (!d) return;
    const p = this.pos;
    const start = p.getComponent(axis);
    p.setComponent(axis, start + d);
    const BODY_H = this.height;

    const x0 = Math.floor(p.x - HALF_W), x1 = Math.floor(p.x + HALF_W - 1e-6);
    const y0 = Math.floor(p.y-.5), y1 = Math.floor(p.y + BODY_H - 1e-6);
    const z0 = Math.floor(p.z - HALF_W), z1 = Math.floor(p.z + HALF_W - 1e-6);

    let hit = null, step = 0;
    const a = [p.x - HALF_W, p.y, p.z - HALF_W];
    const b = [p.x + HALF_W, p.y + BODY_H, p.z + HALF_W];
    const lo = axis === 1 ? 0 : HALF_W;
    const hi = axis === 1 ? BODY_H : HALF_W;
    for (let y = y0; y <= y1; y++) {
      for (let z = z0; z <= z1; z++) {
        for (let x = x0; x <= x1; x++) {
          const id = this.world.getBlock(x, y, z);
          if(y<Math.floor(p.y)&&!HOME[id]?.barrier)continue;
          for (const box of blockCollisionBoxes(id, x, y, z)) {
            const min = box[axis], max = box[axis + 3];
            let crosses = false;
            if (d > 0) crosses = start + hi <= min + 1e-8 && p.getComponent(axis) + hi > min;
            else crosses = start - lo >= max - 1e-8 && p.getComponent(axis) - lo < max;
            if (!crosses) continue;
            let sideOverlap = true;
            for (let other = 0; other < 3; other++) {
              if (other === axis) continue;
              if (!(a[other] < box[other + 3] - 1e-8 && b[other] > box[other] + 1e-8)) { sideOverlap = false; break; }
            }
            if (!sideOverlap) continue;
            if(axis!==1)step=Math.max(step,box[4]-p.y);
            const plane = d > 0 ? min - hi : max + lo;
            if (hit === null || (d > 0 ? plane < hit : plane > hit)) hit = plane;
          }
        }
      }
    }
    if (hit === null) return;
    if(axis!==1&&this.onGround&&step>0&&step<=.501&&boxFree(this.solidAt,p.x,p.y+step+.0001,p.z,BODY_H)){
      p.y+=step+.0001;this.stepLift=Math.min(.65,(this.stepLift||0)+step);return;
    }

    p.setComponent(axis, hit + (d > 0 ? -1e-4 : 1e-4));
    this.vel.setComponent(axis, 0);
    if (axis === 1 && d < 0) this.onGround = true;
    if (axis !== 1) this.hitWall = true;
  }

  // Двойной пробел (или кнопка на телефоне): взлёт и посадка. false — полёт не разрешён.
  toggleFly() {
    if (!this.flyAllowed) return false;
    this.fly = !this.fly;
    if (this.fly) this.vel.y = Math.max(this.vel.y, 5); // небольшой подъём с земли
    return true;
  }

  // Касается ли игрок блока такого типа (бока и низ, с зазором 0.05) — для кактуса
  touching(id) {
    const p = this.pos, e = 0.05, BODY_H = this.height;
    for (let y = Math.floor(p.y - e); y <= Math.floor(p.y + BODY_H - 1e-6); y++) {
      for (let z = Math.floor(p.z - HALF_W - e); z <= Math.floor(p.z + HALF_W + e); z++) {
        for (let x = Math.floor(p.x - HALF_W - e); x <= Math.floor(p.x + HALF_W + e); x++) {
          if (this.world.getBlock(x, y, z) === id) return { x, y, z };
        }
      }
    }
    return null;
  }

  // Контакт с неглубокой многобоксовой моделью; учитываем небольшое касание верхней грани.
  touchingModel(id) {
    const p = this.pos, e = SURVIVAL.fire.touchEpsilon;
    const aabb = [p.x - HALF_W - e, p.y - e, p.z - HALF_W - e, p.x + HALF_W + e, p.y + this.height + e, p.z + HALF_W + e];
    for (let y = Math.floor(aabb[1]); y <= Math.floor(aabb[4]); y++) {
      for (let z = Math.floor(aabb[2]); z <= Math.floor(aabb[5]); z++) {
        for (let x = Math.floor(aabb[0]); x <= Math.floor(aabb[3]); x++) {
          if (this.world.getBlock(x, y, z) === id && blockIntersectsAabb(id, x, y, z, aabb)) return { x, y, z };
        }
      }
    }
    return null;
  }

  // Пересекается ли хитбокс игрока с блоком (x, y, z) — туда нельзя ставить блок
  intersects(x, y, z) {
    const p = this.pos, BODY_H = this.height;
    return x + 1 > p.x - HALF_W && x < p.x + HALF_W
      && y + 1 > p.y && y < p.y + BODY_H
      && z + 1 > p.z - HALF_W && z < p.z + HALF_W;
  }

  // Если игрок застрял в блоках (например, после изменений мира) — поднимаем вверх
  unstuck() {
    const p = this.pos, startY = p.y;
    if (boxFree(this.solidAt, p.x, p.y, p.z, this.height)) return false;
    const step = 0.05;
    for (let y = p.y + step; y < HEIGHT; y += step) {
      if (!boxFree(this.solidAt, p.x, y, p.z, this.height)) continue;
      p.y = y;
      this.vel.y = 0;
      this.onGround = false;
      return true;
    }
    p.y = startY;
    return false;
  }
}
