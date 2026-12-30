// 3D-модель игрока по раскладке скина Minecraft: голова, тело, руки, ноги и второй слой

import * as THREE from 'three';
import { PARTS } from './skin.js';
import { GEAR } from './gear.js';
import { gearParts, gearTexture } from './gear-models.js';

const AXIS_X = new THREE.Vector3(1, 0, 0);
const PX = 1.8 / 32; // 1 пиксель скина в блоках (игрок ростом 32 пикселя = 1.8 блока)
const EPS = 0.02;    // отступ внутрь пикселя, чтобы на краях граней не было чужих цветов

// Куб части тела. Перед смотрит в -Z, правый бок персонажа — в +X, низ куба в y = 0.
// Для каждой грани углы заданы как на картинке: верх-лево, верх-право, низ-лево, низ-право.
function partGeometry(w, h, d, u, v, inflate) {
  const x0 = (-w / 2 - inflate) * PX, x1 = (w / 2 + inflate) * PX;
  const y0 = -inflate * PX, y1 = (h + inflate) * PX;
  const z0 = (-d / 2 - inflate) * PX, z1 = (d / 2 + inflate) * PX;

  const faces = [
    { c: [[x1, y1, z0], [x0, y1, z0], [x1, y0, z0], [x0, y0, z0]], r: [u + d, v + d, w, h], s: 0.92 },         // перед
    { c: [[x0, y1, z1], [x1, y1, z1], [x0, y0, z1], [x1, y0, z1]], r: [u + d * 2 + w, v + d, w, h], s: 0.92 }, // спина
    { c: [[x1, y1, z1], [x1, y1, z0], [x1, y0, z1], [x1, y0, z0]], r: [u, v + d, d, h], s: 0.76 },             // правый бок
    { c: [[x0, y1, z0], [x0, y1, z1], [x0, y0, z0], [x0, y0, z1]], r: [u + d + w, v + d, d, h], s: 0.76 },     // левый бок
    { c: [[x1, y1, z1], [x0, y1, z1], [x1, y1, z0], [x0, y1, z0]], r: [u + d, v, w, d], s: 1.0 },              // верх
    { c: [[x1, y0, z0], [x0, y0, z0], [x1, y0, z1], [x0, y0, z1]], r: [u + d + w, v, w, d], s: 0.6 },          // низ
  ];

  const pos = [], uv = [], col = [], idx = [];
  for (const f of faces) {
    const [rx, ry, rw, rh] = f.r;
    const uL = (rx + EPS) / 64, uR = (rx + rw - EPS) / 64;
    const vT = 1 - (ry + EPS) / 64, vB = 1 - (ry + rh - EPS) / 64;
    const uvs = [[uL, vT], [uR, vT], [uL, vB], [uR, vB]];
    const b = pos.length / 3;
    for (let k = 0; k < 4; k++) {
      pos.push(...f.c[k]);
      uv.push(...uvs[k]);
      col.push(f.s, f.s, f.s);
    }
    idx.push(b, b + 2, b + 1, b + 1, b + 2, b + 3);
  }

  const g = new THREE.BufferGeometry();
  g.setAttribute('position', new THREE.Float32BufferAttribute(pos, 3));
  g.setAttribute('uv', new THREE.Float32BufferAttribute(uv, 2));
  g.setAttribute('color', new THREE.Float32BufferAttribute(col, 3));
  g.setIndex(idx);
  return g;
}

function skinTexture(canvas) {
  const t = new THREE.CanvasTexture(canvas);
  t.magFilter = THREE.NearestFilter;
  t.minFilter = THREE.NearestFilter;
  t.generateMipmaps = false;
  t.colorSpace = THREE.SRGBColorSpace;
  return t;
}

const CROUCH_LEAN = 0.49;  // рад (≈28°): наклон туловища в приседе
const CROUCH_LEGS = 0.3;   // рад: ноги отведены назад
const CROUCH_DROP = 0.1;   // блоков: модель ниже (вместе с наклоном — рост ≈1.5)
// Пьёт: правая рука вперёд и вверх (≈120°) и чуть внутрь — кисть у рта; голова слегка запрокинута
const DRINK_ARM = 2.1;
const DRINK_IN = -0.45;
const DRINK_HEAD = 0.2;
// Лезет на уступ: ладони лежат на крае (он в стольких блоках перед плечом), под конец правое колено уже наверху
const CLIMB_REACH = 0.42, SHOULDER = 22 * PX;
// Плащ висит у шеи за спиной: чуть отставлен, на бегу откидывается и колышется
const CAPE_AT = [0, 11.9 * PX, 3.1 * PX];
const CAPE_REST = 0.07, CAPE_RUN = 0.62, CAPE_WAVE = 0.09;

export class Avatar {
  constructor(canvas, slim) {
    this.root = new THREE.Group();  // точка — ноги игрока; сюда же крепится подпись
    this.model = new THREE.Group(); // части тела (пересобираются при смене модели рук)
    this.root.add(this.model);
    this.texture = skinTexture(canvas);
    this.baseMat = new THREE.MeshBasicMaterial({ map: this.texture, vertexColors: true });
    this.overMat = new THREE.MeshBasicMaterial({ map: this.texture, vertexColors: true, alphaTest: 0.5 });
    // Снаряжение: gearMat — как тело, lampMat — светится сам и от темноты не тускнеет
    this.gearMat = new THREE.MeshBasicMaterial({ map: gearTexture(), vertexColors: true, alphaTest: 0.5 });
    this.lampMat = this.gearMat.clone();
    this.skinMats = [this.baseMat, this.overMat, this.gearMat];
    this.materials = [...this.skinMats, this.lampMat];
    this.worn = [null, null, null, null];
    this.flow = 0; // плащ на ветру: 0 — стоит, 1 — бежит
    this.hand = new THREE.Group();
    // Предмет смотрит чуть наружу — его видно и со спины, из-за руки
    this.hand.position.set(0.06, -8.6 * PX, -0.12);
    this.hand.rotation.z = -0.45;
    this.hand.scale.setScalar(1.2);
    this.geometries = [];
    this.#build(slim);
  }

  // Меш части: основной слой и второй слой чуть больше
  #part(parent, base, over, inflate, y, slimW = null) {
    const [u, v, w0, h, d] = base;
    const w = slimW ?? w0;
    const g1 = partGeometry(w, h, d, u, v, 0);
    const g2 = partGeometry(w, h, d, over[0], over[1], inflate);
    this.geometries.push(g1, g2);
    const m1 = new THREE.Mesh(g1, this.baseMat);
    const m2 = new THREE.Mesh(g2, this.overMat);
    m1.position.y = m2.position.y = y * PX;
    parent.add(m1, m2);
  }

  #build(slim) {
    this.model.clear();
    for (const g of this.geometries) g.dispose();
    this.geometries = [];
    this.slim = slim;
    const aw = slim ? 3 : 4;

    // Узлы вращения: туловище (у бёдер — наклон в приседе), на нём шея и плечи; бёдра
    const pivot = (x, y, parent = this.model) => {
      const g = new THREE.Group();
      g.position.set(x * PX, y * PX, 0);
      parent.add(g);
      return g;
    };
    this.torso = pivot(0, 12);
    this.head = pivot(0, 12, this.torso);
    this.#part(this.head, PARTS.head, PARTS.hat, 0.5, 0);
    this.#part(this.torso, PARTS.body, PARTS.jacket, 0.25, 0);
    this.rArm = pivot(4 + aw / 2, 10, this.torso);
    this.#part(this.rArm, PARTS.rArm, PARTS.rSleeve, 0.25, -10, aw);
    this.rArm.add(this.hand);
    this.lArm = pivot(-(4 + aw / 2), 10, this.torso);
    this.#part(this.lArm, PARTS.lArm, PARTS.lSleeve, 0.25, -10, aw);
    this.rLeg = pivot(2, 12);
    this.#part(this.rLeg, PARTS.rLeg, PARTS.rPants, 0.25, -12);
    this.lLeg = pivot(-2, 12);
    this.#part(this.lLeg, PARTS.lLeg, PARTS.lPants, 0.25, -12);
    this.cape = new THREE.Group();
    this.cape.position.set(...CAPE_AT);
    this.torso.add(this.cape);
    this.gear = [];
    this.#dress();
  }

  // Что надето: [голова, тело, ноги, ступни], id или null (gear.js)
  wear(list) {
    if (!list || list.every((id, k) => id === this.worn[k])) return;
    this.worn = [...list];
    this.#dress();
  }

  #dress() {
    for (const m of this.gear) m.removeFromParent();
    this.gear = [];
    for (const id of this.worn) {
      if (!GEAR[id]) continue;
      for (const { part, geometry, glow } of gearParts(id, this.slim)) {
        const m = new THREE.Mesh(geometry, glow ? this.lampMat : this.gearMat);
        this[part].add(m);
        this.gear.push(m);
      }
    }
  }

  // День и ночь: яркость модели
  setLight(k) {
    for (const m of this.skinMats) {
      if (typeof k === 'number') m.color.setScalar(k);
      else m.color.copy(k);
    }
  }

  setSkin(canvas, slim) {
    this.texture.image = canvas;
    this.texture.needsUpdate = true;
    if (slim !== this.slim) this.#build(slim);
  }

  // Поворот тела и головы, размах рук и ног при ходьбе; crouch 0…1 — присед (плавно): туловище наклонено
  // вперёд на ≈28°, голова с ним опускается и выходит вперёд (взгляд тот же), ноги чуть назад, вся модель ниже.
  // drink 0…1 — пьёт (плавно): правая рука поднята ко рту (наклон туловища в приседе учтён), голова чуть назад
  // climb 0…1 — лезет на уступ (плавно), edge — на сколько блоков край выше ног
  pose(yaw, pitch, swing, crouch = 0, drink = 0, look = 0, reach = 0, wind = 0, climb = 0, edge = 0) {
    const lean = CROUCH_LEAN * crouch;
    this.model.rotation.y = yaw;
    this.model.position.y = -CROUCH_DROP * crouch;
    this.torso.rotation.x = -lean;
    this.head.rotation.set(pitch + DRINK_HEAD * drink, look, 0, 'YXZ');
    this.head.rotateOnWorldAxis(AXIS_X, lean);
    const carrying = this.hand.children.length > 0;
    const rest = carrying ? 0.53 + swing * 0.32 : swing;
    const arm = rest + lean * 0.4 + (1.58 + 0.72 * pitch + lean * 0.6 - rest) * reach + wind * 1.8;
    this.rArm.rotation.y = look * reach;
    this.rArm.rotation.order = 'YXZ';
    this.rArm.rotation.x = arm + (DRINK_ARM + lean - arm) * drink;
    this.rArm.rotation.z = DRINK_IN * drink - 0.32 * reach + 0.22 * wind + (carrying ? 0.16 * (1 - drink) : 0);
    this.lArm.rotation.x = -swing + lean * 0.4;
    this.rLeg.rotation.x = -swing - CROUCH_LEGS * crouch;
    this.lLeg.rotation.x = swing - CROUCH_LEGS * crouch;
    if (climb) {
      const to = (from, value) => from + (value - from) * climb, step = 1 - THREE.MathUtils.smoothstep(edge, 0.25, 1);
      for (const arm of [this.rArm, this.lArm]) arm.rotation.x = to(arm.rotation.x, Math.atan2(CLIMB_REACH, SHOULDER - edge - 0.1));
      this.rArm.rotation.y *= 1 - climb;
      this.rArm.rotation.z *= 1 - climb;
      this.rLeg.rotation.x = to(this.rLeg.rotation.x, 0.28 + 0.85 * step);
      this.lLeg.rotation.x = to(this.lLeg.rotation.x, -0.12 - 0.2 * step);
    }
    this.hand.visible = climb < 0.5; // руки заняты
    this.cape.rotation.x = -(CAPE_REST + CAPE_RUN * this.flow + CAPE_WAVE * this.flow * Math.sin(performance.now() / 130));
  }

  dispose() {
    this.root.removeFromParent();
    for (const g of this.geometries) g.dispose();
    for (const m of this.materials) m.dispose();
    this.texture.dispose();
  }
}
