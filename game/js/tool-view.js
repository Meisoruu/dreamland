import * as THREE from 'three';
import { Gesture } from './gesture.js';
import { Avatar } from './avatar.js';
import { skinCanvas, nickColor } from './skin.js';
import { TOSS_DRAW, TOSS_SECONDS, tossPose } from './axe-toss.js';
import { carveWood, likeStone, woodTwin } from './wood-tools.js';
import { itemLight } from './hand-light.js';
import { bakeModel } from './tool-icons.js';

// Деревянные инструменты берут позы, длительности и анимации каменных — через likeStone(id).
// Scale, yaw, roll and optional pitch around the exported grip.
const poses = {
  stone_axe: [1.12, -0.76, -0.51],
  stone_pickaxe: [0.99, -1.12, -0.27],
  stone_shovel: [0.79, -0.86, -0.44],
  blunt_stone_sword: [0.94, Math.PI - 1.19, -0.64, -0.25], // тот же меч, только потрёпанный
  stone_sword: [0.94, Math.PI - 1.19, -0.64, -0.25],
  stone_hoe: [0.65, -2.25, -0.44],
};
// Поворот модели на иконке вокруг рукояти: чтобы головка была видна целиком
// short — во столько раз короче рукоять: у длинных инструментов иначе не разглядеть головку
const ICON_VIEW = { stone_hoe: { yaw: -0.95, short: 0.5 }, stone_shovel: { short: 0.72 }, stone_sword: { short: 0.88 } };
const DRAW_SECONDS = 0.36;
// Кирка, топор, лопата и мотыга: доставание складывается со взмахом, поэтому не мешает сразу копать и бить
const heavyDraw = { stone_pickaxe: 0.5, stone_axe: 0.55, stone_shovel: 0.45, stone_hoe: 0.5 };
const HOE_SECONDS = 0.55;  // взмах мотыгой по ПКМ
const HOE_NEXT = 0.6;      // доля взмаха: удар закончен, можно начинать следующий
const HOE_REST = [0, 0, 0]; // замах, удар, протяжка на себя
const strikeSeconds = { fang_knife: 0.32, stone_axe: 0.45 };
const SPIN_SECONDS = 1;
const SPIN_CHANCE = 0.2;
const TOSS_CHANCE = 0.2;    // топор: доставание с подкидыванием (axe-toss.js)
const TOSS_CANCEL = 0.12;   // с: ударили или копаем — топор быстро возвращается в руку
const axeCentre = new THREE.Vector3(-0.05, 0.36, 0); // центр тяжести в модели топора
const tossAxis = new THREE.Vector3(0, 0, 1);
const tossTurn = new THREE.Quaternion();
const tossCentre = new THREE.Vector3();
const tossShift = new THREE.Vector3();
const strikeRotation = new THREE.Quaternion();
const strikeAngles = new THREE.Euler(0, 0, 0, 'ZXY');
const sideAngles = new THREE.Euler(0, 0, 0, 'YXZ');
const blades = new Set(['iron_sword', 'blunt_stone_sword', 'stone_sword', 'fang_knife', 'dusk_blade']);
const spinPlane = new THREE.Quaternion().setFromEuler(new THREE.Euler(0.77, 0.16, -0.26, 'YXZ'));
const drawPose = new THREE.Quaternion().setFromEuler(new THREE.Euler(-0.48, -0.82, -0.48, 'ZXY'));

// Лопата в двух руках: черенок идёт от правой ладони к прицелу, левая держит его ближе к полотну
const UP = new THREE.Vector3(0, 1, 0);
const digAim = new THREE.Vector3(-0.27, 0.28, -0.6).normalize();
const digPose = new THREE.Quaternion().setFromUnitVectors(UP, digAim).multiply(new THREE.Quaternion().setFromAxisAngle(UP, 0.35));
const LEFT_HAND = 0.27;                                    // место левой ладони на черенке (в модели)
const leftShoulder = new THREE.Vector3(-0.95, -0.55, 0.55); // относительно правой ладони
const leftFist = new THREE.Vector3();
const leftDir = new THREE.Vector3();
const DIG_HOLD = 0.45; // с: столько вторая рука ещё держит лопату после последнего взмаха

// Подъём на уступ: за сколько секунд предмет убирается и возвращается, ладони ложатся на край и отпускают его
const STOW_IN = 0.07, STOW_OUT = 0.24, HOLD_IN = 0.08, HOLD_OUT = 0.13;
const palm = new THREE.Vector3();
const toShoulder = new THREE.Vector3();

// Рука от кулака fist по направлению dir (к плечу), вытянутая
function stretchArm(arm, fist, dir) {
  arm.scale.set(0.58, 1.25, 0.58);
  arm.quaternion.setFromUnitVectors(UP, dir);
  arm.position.copy(fist).addScaledVector(dir, 0.265 + (1.25 - 0.58) * 10 * (1.8 / 32));
}

export class ToolView {
  constructor(nick, sounds = null, skin = null) {
    this.gesture = new Gesture();
    this.sounds = sounds;
    this.models = new Map();
    this.scene = new THREE.Scene();
    this.camera = new THREE.PerspectiveCamera(50, 1, 0.01, 4);
    this.grip = new THREE.Group();
    this.avatar = new Avatar(skin?.canvas ?? skinCanvas(nickColor(nick)), skin?.slim ?? false);
    this.setArm(0, 0);
    this.grip.add(this.avatar.rArm, this.avatar.lArm);
    this.avatar.lArm.visible = false;
    this.both = 0;     // 0 — лопата в одной руке, 1 — в двух
    this.digHold = 0;
    this.drawProgress = 1;
    this.strike = 1;
    this.mineWind = this.mineHit = 0;
    this.toss = null; // секунды подкидывания или null
    this.hoe = { t: 1, pose: HOE_REST, from: HOE_REST, again: false };
    this.tossHold = 1; // 1 — играет, к 0 — прерываем
    this.climbing = false; // лезет на уступ: ставит игра
    this.palms = [new THREE.Vector3(), new THREE.Vector3()]; // левая и правая ладони на краю — в пространстве этой камеры
    this.stow = 0;     // 0 — предмет на месте, 1 — убран вниз
    this.hold = 0;     // 0 — ладони под экраном, 1 — на краю
    const sun = new THREE.DirectionalLight(0xfff1db, 2.1);
    sun.position.set(-3, 5, 3);
    this.scene.add(this.grip, sun, new THREE.HemisphereLight(0xf0f7ff, 0xffddca, 2.1));
    this.ready = Promise.all(Object.keys(poses).map((id) => this.load(id).catch((err) => console.warn(id, err))));
  }

  async load(id) {
    const file = id === 'stone_hoe' ? 'iron_hoe' : id;
    const url = new URL('../models/'+file, import.meta.url).href;
    const geo = await new THREE.BufferGeometryLoader().loadAsync(url+'.json');
    const map = await new THREE.TextureLoader().loadAsync(url+'.png');
    if (this.disposed) {
      geo.dispose();
      map.dispose();
      return;
    }
    map.flipY = false;
    map.colorSpace = THREE.SRGBColorSpace;
    map.magFilter = THREE.NearestFilter;
    map.minFilter = THREE.NearestMipmapLinearFilter;
    this.install(id, geo, map);
    if (id === 'blunt_stone_sword') return; // железного и деревянного тупого меча нет
    this.install(id.replace('stone_', 'iron_'), geo.clone(), this.repaint(map, (data) => {
      for (let i = 0; i < data.length; i += 4) {
        if (data[i] - data[i + 2] > 26) continue;
        const v = data[i + 1] * 1.24 + 22;
        data[i] = v * 0.9;
        data[i + 1] = v;
        data[i + 2] = v * 1.08;
      }
    }));
    const wooden = woodTwin(id);
    if (wooden) this.install(wooden, geo.clone(), this.repaint(map, (data, width) => carveWood(data, width, id)));
    if (id === 'stone_sword') {
      for (const variant of ['fang_knife', 'dusk_blade']) {
        const blade = geo.clone();
        const bone = variant === 'fang_knife';
        if (bone) blade.scale(0.83, 0.7, 0.83);
        this.install(variant, blade, this.repaint(map, (data) => {
          for (let i = 0; i < data.length; i += 4) {
            const r = data[i], g = data[i+1], b = data[i+2];
            if (r - b > 32) continue; // оставить кожу рукояти
            const v = (r+g+b)/3;
            data[i] = bone ? v*1.23 : v*0.84;
            data[i+1] = bone ? v*1.06 : v*0.77;
            data[i+2] = bone ? v*0.78 : v*1.27;
          }
        }));
      }
    }
  }

  // Копия текстуры, точки которой изменила paint(data, width)
  repaint(map, paint) {
    const canvas = document.createElement('canvas');
    canvas.width = map.image.width;
    canvas.height = map.image.height;
    const ctx = canvas.getContext('2d');
    ctx.drawImage(map.image, 0, 0);
    const pixels = ctx.getImageData(0, 0, canvas.width, canvas.height);
    paint(pixels.data, canvas.width);
    ctx.putImageData(pixels, 0, 0);
    const texture = new THREE.CanvasTexture(canvas);
    texture.flipY = false;
    texture.colorSpace = map.colorSpace;
    texture.magFilter = map.magFilter;
    texture.minFilter = map.minFilter;
    return texture;
  }

  install(id, geo, map) {
    const mesh = new THREE.Mesh(geo, new THREE.MeshLambertMaterial({ map }));
    const [scale, yaw, roll, pitch = -0.48] = poses[likeStone(id)] ?? poses.stone_sword;
    mesh.scale.setScalar(scale);
    mesh.rotation.set(pitch, yaw, roll, 'ZXY');
    // Centre a separate pickup geometry, keeping the hand pivot intact.
    const drop = geo.clone();
    if (likeStone(id) === 'stone_hoe') drop.rotateY(-0.65).rotateX(0.78);
    else drop.rotateY(-0.35);
    drop.rotateZ(-1.05).center();
    drop.computeBoundingBox();
    const span = drop.boundingBox.getSize(new THREE.Vector3());
    const size = 0.68 / Math.max(span.x, span.y);
    drop.scale(size,size,size);
    drop.translate(0, span.y*size/2, 0);
    this.models.set(id, { mesh, drop, map, rest: mesh.quaternion.clone() });
    bakeModel(id, geo, map.image, ICON_VIEW[likeStone(id)]);
  }

  attack(id, slot) {
    const axe = likeStone(id) === 'stone_axe';
    if (!axe && !blades.has(id)) return;
    this.stopSpinSound?.();
    this.stopSpinSound = null;
    if (!axe) this.drawProgress = 1;
    else if (id !== this.held || slot !== this.slot) {
      this.drawProgress = 0; // выбрали и ударили в одном кадре
      this.toss = null;
    }
    this.held = id;
    this.slot = slot;
    this.spin = false;
    this.strike = 0;
  }

  // ПКМ мотыгой. Нажали снова — новый взмах плавно начинается из того положения, где она сейчас.
  // Нажали, пока удар ещё не дошёл до земли, — он закончится и сразу перейдёт в следующий.
  till(id, slot) {
    if (likeStone(id) !== 'stone_hoe') return;
    if (id !== this.held || slot !== this.slot) this.update(0, id, slot); // выбрали и нажали в одном кадре
    if (this.hoe.t < HOE_NEXT) this.hoe.again = true;
    else this.hoe = { t: 0, pose: this.hoe.pose, from: this.hoe.pose, again: false };
  }

  swingHoe(dt) {
    const h = this.hoe, smooth = THREE.MathUtils.smoothstep;
    if (h.t >= 1) return;
    h.t = Math.min(1, h.t + dt / HOE_SECONDS);
    const t = h.t, blend = smooth(t, 0, 0.3);
    const now = [
      smooth(t, 0, 0.28) * (1 - smooth(t, 0.28, 0.46)),
      smooth(t, 0.28, 0.47) * (1 - smooth(t, 0.64, 1)),
      smooth(t, 0.45, 0.64) * (1 - smooth(t, 0.7, 1)),
    ];
    h.pose = now.map((v, i) => h.from[i] + (v - h.from[i]) * blend);
    if (h.again && t >= HOE_NEXT) this.hoe = { t: 0, pose: h.pose, from: h.pose, again: false };
  }

  // hidden — третье лицо: руки не видно, поэтому без трюков, у которых есть звук
  update(dt, id, slot, hidden = false) {
    this.gesture?.update(dt, id);
    this.reachLedge(dt);
    const recover = Math.exp(-dt * 19);
    this.mineWind *= recover;
    this.mineHit *= recover;
    this.digHold -= dt;
    this.both = Math.max(0, Math.min(1, this.both + (this.digHold > 0 ? dt / 0.1 : -dt / 0.2)));
    if (id !== this.held || slot !== this.slot) {
      this.mineWind = this.mineHit = this.both = this.digHold = 0;
      this.strike = 1;
      this.hoe = { t: 1, pose: HOE_REST, from: HOE_REST, again: false };
      this.stopSpinSound?.();
      this.stopSpinSound = null;
      this.held = id;
      this.slot = slot;
      const kind = likeStone(id);
      const sword = blades.has(id);
      this.spin = sword && !hidden && Math.random() < SPIN_CHANCE;
      this.drawProgress = sword || heavyDraw[kind] ? 0 : 1;
      this.toss = kind === 'stone_axe' && !hidden && Math.random() < TOSS_CHANCE ? 0 : null;
      this.tossHold = 1;
      return;
    }
    this.swingHoe(dt);
    const heavy = heavyDraw[likeStone(id)];
    // Уже копаем или бьём — достаём вдвое быстрее, чтобы взмах не спорил с подъёмом
    const hurry = this.strike < 1 || this.hoe.t < 1 || this.mineWind + this.mineHit > 0.05;
    const striking = this.strike < 1;
    if (this.toss !== null && this.models.has(id)) this.playToss(dt, hurry);
    if (striking) this.strike = Math.min(1, this.strike + dt / (strikeSeconds[likeStone(id)] ?? 0.44));
    if (striking && !heavy) return;
    if (this.drawProgress < 1 && this.models.has(id)) {
      const duration = heavy ? (this.toss === null ? heavy : TOSS_DRAW) / (hurry ? 2 : 1) : this.spin ? SPIN_SECONDS : DRAW_SECONDS;
      if (this.spin && this.drawProgress === 0 && dt > 0) {
        this.stopSpinSound = this.sounds?.playSwordSpin?.(duration);
      }
      this.drawProgress = Math.min(1, this.drawProgress + dt / duration);
    }
  }

  // Сначала предмет уходит вниз, потом ладони ложатся на край; влез — в обратном порядке
  reachLedge(dt) {
    const step = (v, d) => Math.max(0, Math.min(1, v + d));
    if (!this.climbing) this.hold = step(this.hold, -dt / HOLD_OUT);
    else if (this.stow >= 1) this.hold = step(this.hold, dt / HOLD_IN);
    this.stow = step(this.stow, this.climbing || this.hold > 0.3 ? dt / STOW_IN : -dt / STOW_OUT);
  }

  ledgePose() {
    const k = THREE.MathUtils.smoothstep(this.hold, 0, 1), { lArm, rArm } = this.avatar;
    this.grip.position.set(0, 0, 0);
    this.grip.rotation.z = 0;
    this.grip.scale.setScalar(1);
    lArm.visible = true;
    [lArm, rArm].forEach((arm, i) => {
      palm.copy(this.palms[i]);
      palm.y -= 0.8 * (1 - k); // приходят снизу и уходят вниз
      toShoulder.set(i ? 0.46 : -0.46, palm.y - 0.62, 0.12).sub(palm).normalize();
      stretchArm(arm, palm, toShoulder);
    });
  }

  playToss(dt, stop) {
    if (stop || this.tossHold < 1) this.tossHold -= dt / TOSS_CANCEL;
    const before = tossPose(this.toss);
    this.toss += dt;
    if (this.tossHold <= 0 || this.toss >= TOSS_SECONDS) {
      this.toss = null;
      return;
    }
    const now = tossPose(this.toss);
    if (!before.air && now.air) this.sounds?.play?.('toss', 0.65); // бросок
    else if (before.air && !now.air) this.sounds?.play?.('catch', 0.8); // поймал
  }

  // Подкидывание: ладонь двигает руку, топор летит отдельно и крутится вокруг своей тяжёлой головы
  tossAxe({ mesh, rest }) {
    const pose = tossPose(this.toss), k = Math.max(0, this.tossHold);
    const p = this.grip.position;
    p.y += pose.palm * k;
    tossTurn.setFromAxisAngle(tossAxis, pose.angle);
    if (pose.air) {
      tossCentre.copy(axeCentre).applyQuaternion(rest).multiplyScalar(mesh.scale.x);
      tossShift.copy(tossCentre).applyQuaternion(tossTurn);
      mesh.position.copy(tossCentre).sub(tossShift);
      mesh.position.y += pose.lift / this.grip.scale.x;
      mesh.position.multiplyScalar(k);
    }
    mesh.quaternion.premultiply(strikeRotation.identity().slerp(tossTurn, k));
  }

  setArm(reach, twist, out = 0) {
    const arm = this.avatar.rArm;
    arm.rotation.set(2.17 + 0.29 * reach, 0.76 - 0.13 * reach + out, 0, 'YXZ');
    arm.rotateY(twist);
    arm.scale.set(0.58, 0.58 + 0.44 * reach, 0.58);
    arm.position.set(0, 0, 0);
    // The skin's arm starts ten pixels below its shoulder. Anchor the fist at the grip.
    arm.translateY(0.265 + (arm.scale.y - 0.58) * 10 * (1.8 / 32));
  }

  drawSword(t) {
    const lift = THREE.MathUtils.smoothstep(t, 0, 0.78);
    const settle = THREE.MathUtils.smoothstep(t, 0.78, 1);
    const low = 1 - lift;
    this.grip.position.x += 0.08 * low;
    this.grip.position.y += 0.025 * (lift - settle) - 0.86 * low;
    this.grip.position.z -= 0.09 * low;
    this.grip.rotation.z = 0.22 * (1 - THREE.MathUtils.smoothstep(t, 0.12, 1));
  }

  // Кирка и мотыга поднимаются снизу; тяжёлый боёк отстаёт, по инерции проходит вперёд и оседает
  drawPick(mesh, t) {
    const smooth = THREE.MathUtils.smoothstep;
    const low = (1 - Math.min(1, t / 0.55)) ** 3;
    const sway = Math.exp(-3.6 * t) * Math.cos(5.2 * t) * (1 - smooth(t, 0.75, 1));
    const p = this.grip.position;
    p.x += 0.1 * low;
    p.y += 0.035 * smooth(t, 0.15, 0.45) * (1 - smooth(t, 0.45, 0.9)) - 0.95 * low;
    p.z += 0.08 * low;
    this.grip.rotation.z = -0.2 * sway;
    strikeAngles.set(0.75 * sway, 0, -0.6 * sway);
    mesh.quaternion.premultiply(strikeRotation.setFromEuler(strikeAngles));
  }

  // Лопата поднимается снизу почти прямо и доворачивается черенком в ладони
  drawShovel(mesh, t) {
    const smooth = THREE.MathUtils.smoothstep;
    const low = (1 - Math.min(1, t / 0.65)) ** 3;
    const turn = 1 - smooth(t, 0.1, 0.9);
    const p = this.grip.position;
    p.x += 0.05 * low;
    p.y += 0.03 * smooth(t, 0.3, 0.6) * (1 - smooth(t, 0.6, 1)) - 0.95 * low;
    this.grip.rotation.z = 0.12 * turn;
    strikeAngles.set(0.3 * turn, 0, -0.2 * turn);
    mesh.quaternion.premultiply(strikeRotation.setFromEuler(strikeAngles));
    mesh.rotateY(1.1 * turn);
  }

  // Копание двумя руками: оттянуть лопату на себя и вогнать полотно вперёд, в прицел
  dig({ mesh }) {
    const left = this.avatar.lArm, k = THREE.MathUtils.smoothstep(this.both, 0, 1);
    left.visible = k > 0;
    if (!k) return;
    const wind = this.mineWind, hit = this.mineHit;
    const p = this.grip.position;
    p.x += (-0.1 + 0.05 * wind) * k - 0.09 * hit;
    p.y += (-0.02 + 0.05 * wind) * k + 0.02 * hit;
    p.z += (0.16 + 0.1 * wind) * k - 0.26 * hit;
    this.setArm(0.4 * k, 0, 0.7 * k);
    mesh.quaternion.slerp(digPose, k);
    strikeAngles.set(0.24 * wind - 0.07 * hit, 0, -0.08 * wind);
    mesh.quaternion.premultiply(strikeRotation.setFromEuler(strikeAngles));

    // Левая рука тянется от плеча к черенку; пока лопата в одной руке — она под экраном
    leftFist.set(0, LEFT_HAND * mesh.scale.x, 0).applyQuaternion(mesh.quaternion);
    leftFist.x -= 0.2 * (1 - k);
    leftFist.y -= 0.8 * (1 - k);
    stretchArm(left, leftFist, leftDir.copy(leftShoulder).sub(leftFist).normalize());
  }

  // Мотыга: занести над плечом, опустить лезвием в землю и протянуть на себя
  hoePose(mesh) {
    const [wind, hit, drag] = this.hoe.pose;
    const p = this.grip.position;
    p.x += 0.03 * wind - 0.16 * hit;
    p.y += 0.14 * wind - 0.02 * hit - 0.05 * drag;
    p.z += 0.08 * wind - 0.34 * hit + 0.16 * drag;
    this.setArm(0.6 * hit, 0, 0.75 * hit);
    mesh.rotateY(-0.7 * hit);
    sideAngles.set(0.42 * wind - 0.62 * hit, 0.1 * hit, 0.3 * hit - 0.12 * wind);
    mesh.quaternion.premultiply(strikeRotation.setFromEuler(sideAngles));
  }

  // Топор выносится справа лезвием вбок, встаёт в руке и чуть качается
  drawAxe(mesh, t) {
    const smooth = THREE.MathUtils.smoothstep;
    const low = (1 - Math.min(1, t / 0.6)) ** 3;
    const sway = Math.exp(-3.3 * t) * Math.cos(5.6 * t) * (1 - smooth(t, 0.75, 1));
    const p = this.grip.position;
    p.x += 0.3 * low;
    p.y -= 0.95 * low + 0.03 * smooth(t, 0.3, 0.52) * (1 - smooth(t, 0.52, 0.95));
    p.z -= 0.1 * low;
    this.grip.rotation.z = -0.3 * sway;
    strikeAngles.set(-0.25 * sway, 0.5 * sway, -1.05 * sway);
    mesh.quaternion.premultiply(strikeRotation.setFromEuler(strikeAngles));
  }

  spinSword({ mesh, rest }, t) {
    const smooth = THREE.MathUtils.smoothstep;
    const reach = smooth(t, 0, 0.27) * (1 - smooth(t, 0.70, 1));
    const turn = 2 * Math.PI * smooth(t, 0.09, 0.93);
    const sweep = Math.sin(turn);
    this.grip.position.x *= 1 - reach * (0.39 + 0.07 * sweep);
    this.grip.position.y += reach * (0.155 - 0.032 * Math.cos(turn)) - 0.95 * (1 - smooth(t, 0, 0.19));
    this.grip.position.z -= 0.54 * reach;
    this.setArm(reach, reach * (0.25 - 0.45 * sweep));

    // Tilt the spin plane out from the wrist so the descending blade passes beyond the arm.
    mesh.quaternion.copy(t < 0.5 ? drawPose : rest).slerp(spinPlane, reach);
    mesh.rotateZ(turn);
    mesh.rotateY(-0.37 * sweep);
  }

  minePose(phase, first) {
    const kind = likeStone(this.held);
    if (!heavyDraw[kind] || kind === 'stone_hoe' || this.strike < 1) return;
    if (kind === 'stone_shovel') this.digHold = DIG_HOLD;
    const smooth = THREE.MathUtils.smoothstep;
    this.mineWind = smooth(phase, 0, 0.5) * (1 - smooth(phase, 0.5, 0.92));
    this.mineHit = smooth(phase, 0.52, 1) + (first ? 0 : 1 - smooth(phase, 0, 0.46));
  }

  swingPick(mesh) {
    const wind = this.mineWind, hit = this.mineHit;
    const p = this.grip.position;
    p.x += 0.055 * wind - 0.27 * hit;
    p.y += 0.115 * wind + 0.085 * hit;
    p.z += 0.065 * wind - 0.32 * hit;
    this.setArm(0.92 * hit, -0.18 * hit);
    strikeAngles.set(0.38 * wind - 0.53 * hit, -0.29 * hit, 0.55 * hit - 0.23 * wind);
    mesh.quaternion.premultiply(strikeRotation.setFromEuler(strikeAngles));
  }

  // Добыча топором — сбоку: отвести вправо и вогнать лезвие справа налево
  swingAxe(mesh) {
    const wind = this.mineWind, hit = this.mineHit;
    const p = this.grip.position;
    p.x += 0.08 * wind - 0.19 * hit;
    p.y += 0.04 * wind + 0.06 * hit;
    p.z += 0.02 * wind - 0.3 * hit;
    this.setArm(0.6 * hit, 0, 0.75 * hit); // локоть в сторону, рукоять — перед рукой
    sideAngles.set(-0.3 * wind - 0.3 * hit, 0.4 * hit - 0.55 * wind, 0.35 * hit - 0.32 * wind);
    mesh.quaternion.premultiply(strikeRotation.setFromEuler(sideAngles));
  }

  // Удар топором по врагу: замах вверх и вправо, рубящий наискось вниз и влево
  strikeAxe(mesh) {
    const t = this.strike, smooth = THREE.MathUtils.smoothstep;
    const wind = smooth(t, 0, 0.24) * (1 - smooth(t, 0.24, 0.44));
    const hit = smooth(t, 0.26, 0.48) * (1 - smooth(t, 0.58, 1));
    const p = this.grip.position;
    p.x += 0.09 * wind - 0.35 * hit;
    p.y += 0.17 * wind - 0.02 * hit;
    p.z += 0.06 * wind - 0.34 * hit;
    this.setArm(0.95 * hit, -0.2 * hit);
    strikeAngles.set(0.42 * wind - 0.75 * hit, -0.15 * hit, 1.7 * hit - 0.55 * wind);
    mesh.quaternion.premultiply(strikeRotation.setFromEuler(strikeAngles));
  }

  strikePose(mesh, stab) {
    const t = this.strike, smooth = THREE.MathUtils.smoothstep;
    const wind = smooth(t, 0, 0.16) * (1 - smooth(t, 0.16, 0.36));
    const swing = smooth(t, 0.14, stab ? 0.45 : 0.55) * (1 - smooth(t, 0.61, 1));
    const reach = smooth(t, 0.08, 0.42) * (1 - smooth(t, 0.49, 0.97));
    const p = this.grip.position;
    p.x += 0.09 * wind - (stab ? 0.14 : 0.33) * reach;
    p.y += 0.06 * wind + 0.23 * reach - (stab ? 0 : 0.12) * swing;
    p.z += 0.05 * wind - (stab ? 0.58 : 0.29) * reach;
    this.setArm(reach, -0.22 * swing);
    strikeAngles.set((stab ? -1.02 : -0.47) * reach, 0, (stab ? 0.85 : 2.43) * swing - 0.32 * wind);
    mesh.quaternion.premultiply(strikeRotation.setFromEuler(strikeAngles));
  }

  render(renderer, aspect, id, light) {
    if (this.gesture.t < 0.48) id = this.gesture.item;
    let model = this.models.get(id);
    const simple = !model;
    if (simple) {
      if (this.simple?.id !== id) {
        this.simple?.mesh.material?.dispose();
        const mesh = id ? this.items.handMesh(id) : new THREE.Group();
        mesh.visible = !!id;
        mesh.position.set(0, 0.09 + mesh.position.y, -0.1);
        this.simple = { id, mesh, rest: mesh.quaternion.clone() };
      }
      model = this.simple;
    }
    const { mesh } = model;
    if (this.active !== model) {
      this.active?.mesh.removeFromParent();
      this.grip.add(mesh);
      this.active = model;
    }
    if (this.camera.aspect !== aspect) {
      this.camera.aspect = aspect;
      this.camera.updateProjectionMatrix();
    }
    this.grip.scale.setScalar(Math.min(1, aspect / 1.65));
    this.grip.position.set(0.226 * Math.min(aspect, 1.93), -0.305, -1);
    const kind = likeStone(id);
    const sword = blades.has(id);
    const t = this.drawProgress;
    this.grip.rotation.z = 0;
    if (sword && this.spin && t < 1) {
      this.spinSword(model, t);
    } else {
      mesh.quaternion.copy(model.rest);
      this.setArm(0, 0);
    }
    if (sword) {
      const settle = this.spin ? THREE.MathUtils.smoothstep(t, 0.70, 1) : 1;
      this.grip.position.x *= 1 - 0.31 * settle;
      this.grip.position.y -= 0.14 * settle;
      if (!this.spin && t < 1) this.drawSword(t);
      if (this.strike < 1) this.strikePose(mesh, id === 'fang_knife');
    }
    if (kind === 'stone_pickaxe') {
      this.swingPick(mesh);
      if (t < 1) this.drawPick(mesh, t);
    }
    if (kind === 'stone_hoe') {
      this.hoePose(mesh);
      if (t < 1) this.drawPick(mesh, t);
    }
    this.avatar.lArm.visible = false;
    if (kind === 'stone_shovel') {
      this.dig(model);
      if (t < 1) this.drawShovel(mesh, t);
    }
    if (kind === 'stone_axe') {
      if (this.strike < 1) this.strikeAxe(mesh);
      else this.swingAxe(mesh);
      if (t < 1) this.drawAxe(mesh, t);
      mesh.position.set(0, 0, 0);
      if (this.toss !== null) this.tossAxe(model);
    }
    if (simple || (!sword && kind !== 'stone_axe' && this.mineWind + this.mineHit < 0.01 && this.hoe.t >= 1)) {
      const { reach, wind, place } = this.gesture;
      this.grip.position.x += 0.05 * wind - (place ? 0.19 : 0.27) * reach;
      this.grip.position.y += 0.08 * wind + 0.09 * reach;
      this.grip.position.z += 0.04 * wind - (place ? 0.32 : 0.22) * reach;
      this.grip.rotation.z = 0.35 * reach - 0.18 * wind;
      this.setArm(reach, 0);
    }
    mesh.visible = !this.hold && (!simple || !!id);
    if (this.hold) this.ledgePose();
    else if (this.stow) {
      const low = THREE.MathUtils.smoothstep(this.stow, 0, 1);
      this.grip.position.y -= 0.98 * low;
      this.grip.rotation.z += 0.22 * low;
    }
    if (mesh.material) itemLight(mesh.material.color, light, id);
    this.avatar.baseMat.color.copy(light);
    this.avatar.overMat.color.copy(light);
    const clear = renderer.autoClear;
    renderer.autoClear = false;
    renderer.clearDepth();
    renderer.render(this.scene, this.camera);
    renderer.autoClear = clear;
  }

  dispose() {
    this.stopSpinSound?.();
    this.disposed = true;
    this.simple?.mesh.material?.dispose();
    this.avatar.dispose();
    for (const { mesh, drop, map } of this.models.values()) {
      mesh.geometry.dispose();
      mesh.material.dispose();
      drop.dispose();
      map.dispose();
    }
    this.models.clear();
  }
}
