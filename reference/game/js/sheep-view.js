import { soundPan } from './sound-logic.js';
// Овцы на экране (поведение считает сервер). Модель — данные из sheep-rig.js: части-боксы с пивотами и иерархией
// (туловище со вторым слоем шерсти, голова с пучками, уши, ноги, хвост, плоскость лица). Анимации — клипы данными
// (sheep-clips.js) на общем движке mob-anim.js: слои, кроссфейд, пружины ушей и хвоста, события (лицо, частицы,
// звук); время клипа — от общего игрового времени и начала клипа, которое присылает сервер. Здесь — текстуры
// (рисуются кодом, без сглаживания) и матрицы частей по иерархии.
//
// Все овцы рисуются общими InstancedMesh по видам частей (туловище, шерсть, голова, 2 пучка, уши, хвост, ноги,
// лицо) — 9 draw call на всё стадо мира. Лица (sheep-faces.js) — отдельная текстура-сетка; какое показать, задаёт
// атрибут экземпляра (число), так что setFace и моргание ничего не пересоздают — меняется одно число в буфере.

import {StockView} from './stock-view.js';
import * as THREE from 'three';
import { FACE_NAMES, FACE_INDEX, FACE_TEX, FACE_COLORS, FACE_ATLAS, faceCell, faceGrid, faceToShow } from './sheep-faces.js';
import { PARTS, ATLAS, PALETTE, boxFaces, createPose, woolTint, HITBOX, SLEEP_DROP, PX } from './sheep-rig.js';
import { Animator, compileClips } from './mob-anim.js';
import { SHEEP_CLIPS, SHEEP_LAYERS, SHEEP_SPRINGS, CLIP_INDEX } from './sheep-clips.js';
import { Particles } from './particles.js';
import { segmentPos, STATE_NAMES, LOOK_YAW, LOOK_PITCH } from './sheep-logic.js';

const MAX = 256; // овец в кадре

// --- Текстура частей (по развёртке боксов из PARTS) ---
function paintAtlas() {
  const c = document.createElement('canvas');
  c.width = ATLAS.w;
  c.height = ATLAS.h;
  const g = c.getContext('2d');
  let s = 7;
  const rnd = () => ((s = (Math.imul(s, 1103515245) + 12345) >>> 0) / 4294967296);
  const px = (x, y, rgb, k = 1) => {
    g.fillStyle = `rgb(${rgb.map((v) => Math.round(Math.max(0, Math.min(255, v * k)))).join(',')})`;
    g.fillRect(x, y, 1, 1);
  };
  // Шерсть «комочками» 2×2 разной светлоты; holes — доля прозрачных комочков (второй слой: сквозь них виден первый)
  const wool = ([x0, y0, w, h], base, holes = 0) => {
    for (let y = 0; y < h; y += 2) for (let x = 0; x < w; x += 2) {
      if (holes && rnd() < holes) continue;
      const k = 0.87 + rnd() * 0.19;
      for (let dy = 0; dy < 2 && y + dy < h; dy++) for (let dx = 0; dx < 2 && x + dx < w; dx++) {
        px(x0 + x + dx, y0 + y + dy, base, k - (dx + dy === 2 ? 0.04 : 0));
      }
    }
  };
  const flat = ([x0, y0, w, h], base, jitter = 0.03) => {
    for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) px(x0 + x, y0 + y, base, 1 - jitter + rnd() * jitter * 2);
  };
  const done = new Set();
  for (const p of PARTS) {
    if (!p.box || done.has(p.box.uv.join())) continue;
    done.add(p.box.uv.join());
    const F = boxFaces(p.box);
    switch (p.paint) {
      case 'bodyInner':
        for (const r of Object.values(F)) wool(r, PALETTE.woolShade);
        break;
      case 'woolOuter':
        for (const [name, r] of Object.entries(F)) wool(r, PALETTE.wool, name === 'ny' ? 0 : 0.1);
        break;
      case 'tuft':
        for (const r of Object.values(F)) wool(r, PALETTE.wool);
        break;
      case 'tail':
        // Шерсть с тёмной каймой на торце — квадратик хвоста читается и на фоне туловища
        for (const [name, r] of Object.entries(F)) {
          wool(r, PALETTE.wool);
          if (name !== 'pz') continue;
          const [x0, y0, w, h] = r;
          for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) if (x === 0 || y === 0 || x === w - 1 || y === h - 1) px(x0 + x, y0 + y, PALETTE.woolShade, 0.93);
        }
        break;
      case 'head':
        // Морда и бока — гладкая светлая кожа, макушка и затылок — шерсть
        for (const [name, r] of Object.entries(F)) {
          if (name === 'nz') continue; // передняя грань прозрачная: там плоскость лица (без мерцания двух поверхностей)
          if (name === 'py' || name === 'pz') wool(r, PALETTE.wool);
          else flat(r, PALETTE.skin, 0.02);
        }
        break;
      case 'ear':
        // Розовые; по краю темнее
        for (const [x0, y0, w, h] of Object.values(F)) {
          for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) {
            const edge = x === 0 || y === 0 || x === w - 1 || y === h - 1;
            px(x0 + x, y0 + y, edge && w > 2 && h > 2 ? PALETTE.earDark : PALETTE.ear, 0.97 + rnd() * 0.05);
          }
        }
        break;
      case 'leg':
        // Бока: сверху шерсть (2 ряда), под ней нога, внизу копыто (2 ряда); верх — шерсть, низ — копыто
        for (const [name, [x0, y0, w, h]] of Object.entries(F)) {
          for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) {
            const c2 = name === 'py' ? PALETTE.wool : name === 'ny' ? PALETTE.hoof
              : y < 2 ? PALETTE.wool : y >= h - 2 ? PALETTE.hoof : PALETTE.leg;
            px(x0 + x, y0 + y, c2, 0.95 + rnd() * 0.08);
          }
        }
        break;
      default:
        for (const r of Object.values(F)) flat(r, PALETTE.wool);
    }
  }
  return texture(c);
}

// --- Текстура лиц: сетка ячеек FACE_ATLAS, в каждой — лицо FACE_TEX, поля — кожа ---
function paintFaces() {
  const c = document.createElement('canvas');
  c.width = c.height = FACE_ATLAS.size;
  const g = c.getContext('2d');
  const skin = FACE_COLORS['.'];
  g.fillStyle = `rgb(${skin.join(',')})`;
  g.fillRect(0, 0, c.width, c.height);
  let s = 11;
  const rnd = () => ((s = (Math.imul(s, 1103515245) + 12345) >>> 0) / 4294967296);
  FACE_NAMES.forEach((name, n) => {
    const [cx, cy] = faceCell(n);
    faceGrid(name).forEach((row, y) => {
      for (let x = 0; x < FACE_TEX.w; x++) {
        const ch = row[x];
        const k = ch === '.' ? 0.985 + rnd() * 0.03 : 1;
        g.fillStyle = `rgb(${FACE_COLORS[ch].map((v) => Math.round(Math.min(255, v * k))).join(',')})`;
        g.fillRect(cx + FACE_ATLAS.x + x, cy + FACE_ATLAS.y + y, 1, 1);
      }
    });
  });
  const t = texture(c);
  // Вблизи — пиксели без сглаживания, издали — mip-уровни (мелкие глаза не «рябят», когда овца далеко)
  t.minFilter = THREE.LinearMipmapLinearFilter;
  t.generateMipmaps = true;
  return t;
}

function texture(canvas) {
  const t = new THREE.CanvasTexture(canvas);
  t.magFilter = t.minFilter = THREE.NearestFilter; // пиксельная чёткость, без сглаживания
  t.generateMipmaps = false;
  t.wrapS = t.wrapT = THREE.ClampToEdgeWrapping;
  t.colorSpace = THREE.SRGBColorSpace;
  return t;
}

// --- Геометрия частей (в пикселях модели, относительно своего пивота) ---
const FACE_ORDER = ['px', 'nx', 'py', 'ny', 'pz', 'nz']; // порядок граней BoxGeometry
// Постоянная светотень граней (как у блоков мира): верх светлее, бока и низ темнее — объём без источников света
const FACE_SHADE = { px: 0.8, nx: 0.8, py: 1, ny: 0.62, pz: 0.9, nz: 0.9 };
function shade(g, perFace) {
  const n = g.attributes.position.count, col = new Float32Array(n * 3);
  for (let i = 0; i < n; i++) col.fill(perFace(Math.floor(i / 4)), i * 3, i * 3 + 3);
  g.setAttribute('color', new THREE.BufferAttribute(col, 3));
  return g;
}
function boxGeometry({ from, size, uv }) {
  const g = new THREE.BoxGeometry(size[0], size[1], size[2]);
  const F = boxFaces({ size, uv });
  const a = g.attributes.uv;
  for (let f = 0; f < 6; f++) {
    const [rx, ry, rw, rh] = F[FACE_ORDER[f]];
    for (let i = f * 4; i < f * 4 + 4; i++) {
      a.setXY(i, (rx + a.getX(i) * rw) / ATLAS.w, 1 - (ry + (1 - a.getY(i)) * rh) / ATLAS.h);
    }
  }
  g.translate(from[0] + size[0] / 2, from[1] + size[1] / 2, from[2] + size[2] / 2);
  return shade(g, (f) => FACE_SHADE[FACE_ORDER[f]]);
}
function faceGeometry([w, h]) {
  const g = new THREE.PlaneGeometry(w, h);
  const a = g.attributes.uv, S = FACE_ATLAS.size;
  // Лицо ячейки 0; остальные — сдвигом uv в шейдере на номер лица экземпляра
  for (let i = 0; i < a.count; i++) {
    a.setXY(i, (FACE_ATLAS.x + a.getX(i) * FACE_TEX.w) / S, 1 - (FACE_ATLAS.y + (1 - a.getY(i)) * FACE_TEX.h) / S);
  }
  g.rotateY(Math.PI); // лицом к −Z, ровно на месте (прозрачной) передней грани головы
  return shade(g, () => FACE_SHADE.nz);
}

const HURT = new THREE.Color(1, 0.45, 0.45);
const q = new THREE.Quaternion(), e = new THREE.Euler(0, 0, 0, 'YXZ'), v = new THREE.Vector3(), one = new THREE.Vector3(1, 1, 1);
const mBase = new THREE.Matrix4().makeScale(PX, PX, PX), mLocal = new THREE.Matrix4(), mFull = new THREE.Matrix4(), mScale = new THREE.Matrix4();
const mTR = new THREE.Matrix4(), mRel = new THREE.Matrix4();
const frustum = new THREE.Frustum(), viewProj = new THREE.Matrix4(), sphere = new THREE.Sphere(new THREE.Vector3(), 1.1);
const tmpEye = { x: 0, y: 0, z: 0 }, tmpDir = { x: 0, y: 0, z: 0 };
const PART_NAMES = PARTS.map((p) => p.name);
const LYING = new Set([CLIP_INDEX.sleep]);
const DEATH_LIE = 3.2; // с: сколько погибшая овца лежит на боку, прежде чем исчезнуть

// Дальность: ближе LOD_NEAR — поза каждый кадр и пружины; до LOD_MID — через кадр; дальше — раз в 4 кадра.
// Между пересчётами поза берётся из запомненных матриц (двигается только сама овца). События (частицы, звуки) —
// не дальше EVENTS_R. Невидимые (вне кадра) не анимируются вовсе.
const LOD_NEAR = 16, LOD_MID = 32, EVENTS_R = 32;
const FADE_DELAY = 0.15; // с: переход к новому клипу начинается через столько после его начала (запас на доставку)
// Звук от событий клипов не чаще, чем раз в столько секунд (на всё стадо): шаги, сопение, хруст
const SOUND_GAP = { 'step:grass': 0.12, snore: 1.8, 'break:grass': 0.3 };

export class SheepView {
  // patch(material) — туман неба и свет (graphics.patch); sounds — звуки (или null)
  constructor({ scene, patch = () => {}, sounds = null }) {
    this.sounds = sounds;
    this.texture = paintAtlas();
    this.faceTexture = paintFaces();
    this.material = new THREE.MeshBasicMaterial({ map: this.texture, alphaTest: 0.5, vertexColors: true });
    patch(this.material);
    // Лицо: своя текстура; номер лица экземпляра — атрибут faceTile (сдвиг uv к его ячейке в вершинном шейдере)
    this.faceMaterial = new THREE.MeshBasicMaterial({ map: this.faceTexture, vertexColors: true });
    this.faceMaterial.userData.kubKey = '-face';
    const step = (FACE_ATLAS.cell / FACE_ATLAS.size).toFixed(8), cols = FACE_ATLAS.cols.toFixed(1);
    this.faceMaterial.userData.kubExtra = (shader) => {
      shader.vertexShader = shader.vertexShader
        .replace('#include <common>', '#include <common>\nattribute float faceTile;')
        .replace('#include <uv_vertex>', `#include <uv_vertex>
#ifdef USE_MAP
vMapUv += vec2(mod(faceTile, ${cols}), -floor(faceTile / ${cols} + 0.01)) * ${step};
#endif`);
    };
    this.faceMaterial.onBeforeCompile = this.faceMaterial.userData.kubExtra;
    patch(this.faceMaterial);

    // Виды частей → InstancedMesh (одинаковые части — ноги, уши — делят одну геометрию)
    this.meshes = new Map();
    this.slots = PARTS.map((p) => {
      if (!p.box && !p.plane) return null;
      const key = p.mesh ?? p.name;
      let m = this.meshes.get(key);
      if (!m) {
        const geo = p.plane ? faceGeometry(p.plane.size) : boxGeometry(p.box);
        m = { key, per: 0, n: 0, face: !!p.plane, geo };
        this.meshes.set(key, m);
      }
      m.per++;
      return m;
    });
    for (const m of this.meshes.values()) {
      m.mesh = new THREE.InstancedMesh(m.geo, m.face ? this.faceMaterial : this.material, MAX * m.per);
      m.mesh.instanceMatrix.setUsage(THREE.DynamicDrawUsage);
      m.mesh.setColorAt(0, new THREE.Color(1, 1, 1));
      m.mesh.count = 0;
      m.mesh.frustumCulled = false;
      if (m.face) {
        m.tiles = new THREE.InstancedBufferAttribute(new Float32Array(MAX * m.per), 1);
        m.tiles.setUsage(THREE.DynamicDrawUsage);
        m.geo.setAttribute('faceTile', m.tiles);
      }
      scene.add(m.mesh);
    }
    this.parentIndex = PARTS.map((p) => PARTS.findIndex((o) => o.name === p.parent));
    this.tr = PARTS.map(() => new THREE.Matrix4()); // матрицы частей (без собственного масштаба) — для детей
    this.pose = createPose();
    // Анимации: клипы данными (sheep-clips.js) → общий аниматор; частицы событий
    this.clips = compileClips(SHEEP_CLIPS, PART_NAMES);
    this.animator = new Animator({ parts: PART_NAMES, clips: this.clips, layers: SHEEP_LAYERS, springs: SHEEP_SPRINGS });
    this.srcCount = this.animator.sources.length;
    this.particles = new Particles({ scene, patch });
    this.events = [];             // сработавшие события одной овцы (массив переиспользуется)
    this.soundNext = {};          // имя звука → когда можно снова (общее время)
    this.list = new Map();        // id → овца на экране
    this.clock = 0;
    this.frame = 0;
    this.stock=new StockView(scene,patch);
    this.color = new THREE.Color();
    this.shornTint = new THREE.Color(1, .63, .52);
    this.shornColor = new THREE.Color();
    this.stats = { visible: 0, evaluated: 0 };
  }

  // Сервер: [id, состояние, клип, начало клипа, x, y, z, yaw, цель x, цель z, начало пути, скорость, лицо, флаги, взгляд].
  // Положение каждый кадр считаем сами — по отрезку пути (с точки к цели со скоростью от «начала пути»); поправки от
  // сервера (новый отрезок) не дёргают овцу, а плавно гасятся. Голову к игроку «взгляд» поворачиваем сами
  upsert(list) {
    for (const [id, state, clip, start, x, y, z, yaw, tx, tz, t0, speed, face, flags, look] of list) {
      let s = this.list.get(id);
      const seg = { x, y, z, yaw, tx, tz, t0, speed };
      if (!s) {
        const tint = woolTint(((flags>>8)&255)||id);
        const p = segmentPos(seg, this.clock);
        s = {
          id, pos: new THREE.Vector3(p.x, p.y, p.z), target: new THREE.Vector3(p.x, p.y, p.z), off: new THREE.Vector3(), yaw, tYaw: yaw,
          headYaw: 0, tHead: 0, headPitch: 0, tPitch: 0, lookW: 1, dead: false, removeAt: 0, seg, state: 0, stateName: '', lookId: 0,
          flash: 0, bleatT: 3 + Math.random() * 8, tint: new THREE.Color(tint[0], tint[1], tint[2]),
          anim: this.animator.createState(id), clip: -1, clipStart: 0, speed: 0, clipName: '', debug: null, sleep: 0,
          // Запомненная поза (матрицы частей относительно точки овцы) — для кадров без пересчёта и для частиц
          rel: new Float32Array(PARTS.length * 16), piv: new Float32Array(PARTS.length * 3), hasPose: false, poseDt: 0,
          // Пружины: где были источники (голова, туловище) и с какой скоростью — в системе овцы
          srcPos: new Float32Array(this.srcCount * 3), srcVel: new Float32Array(this.srcCount * 3), srcYaw: yaw, srcInit: false,
          override: null, overrideT: 0, shownBy: 0, evFace: 0, evFaceT: 0, shown: 0,
        };
        this.list.set(id, s);
      }
      // Новый отрезок: где овца сейчас на экране — относительно нового предсказания; разница плавно уйдёт
      const was = s.seg;
      s.seg = seg;
      if (was !== seg) {
        const p = segmentPos(seg, this.clock);
        s.off.set(s.pos.x - p.x, s.pos.y - p.y, s.pos.z - p.z);
        if (s.off.lengthSq() > 9) s.off.set(0, 0, 0); // далеко (телепорт, долго не видели) — сразу на место
      }
      s.kind=(flags>>2)&3;s.young=(flags>>4)&15;s.coat=(flags>>8)&255;s.falling=s.seg.y<s.pos.y-.08;
      s.state = state;
      s.stateName = STATE_NAMES[state] ?? '';
      s.lookId = look;
      s.sheared = (flags & 1) === 1;
      s.growth=!!(flags&2);
      s.expr = s.shownBy = Math.max(0, Math.min(FACE_NAMES.length - 1, face | 0)); // лицо — по номеру (имени), не покадрово
      const moveSpeed = speed > 0 ? speed : s.speed; // стоит — темп шага прежний
      if (clip !== s.clip || start !== s.clipStart || moveSpeed !== s.speed) {
        s.clip = clip;
        s.clipStart = start;
        s.speed = moveSpeed;
        s.clipName = this.clips.names[clip] ?? '';
        s.sleep = LYING.has(clip) ? 1 : 0;
        if (!s.debug) this.#playServer(s);
      }
    }
  }

  // Клип от сервера: начало — по общему времени, скорость — от скорости шага (ходьба быстрее — шаги чаще).
  // Переход к нему — тоже по общему времени (начало + FADE_DELAY): к этому моменту сообщение обычно уже дошло до всех
  // игроков, и у всех переход одинаковый
  #playServer(s) {
    const c = this.clips.list[s.clip];
    if (!c) return;
    const rate = c.speedRef > 0 && s.speed > 0 ? s.speed / c.speedRef : 1;
    this.animator.play(s.anim, s.clip, s.clipStart, rate, this.clock, s.clipStart + FADE_DELAY);
  }

  // Овца ушла. deathAt — погибла в этот момент общего времени: играет смерть (заваливается на бок), лежит
  // DEATH_LIE секунд и исчезает облачком пыли; иначе — сразу
  remove(id, deathAt = null) {
    const s = this.list.get(id);
    if (!s) return;
    if (deathAt === null) {
      this.list.delete(id);
      return;
    }
    s.dead = true;
    s.debug = null;
    s.override = null;
    this.animator.play(s.anim, 'death', deathAt, 1, this.clock, deathAt);
    s.removeAt = deathAt + DEATH_LIE;
  }

  // Лицо овцы id: имя из FACE_NAMES (или номер); seconds — сколько держать (по умолчанию — пока не снимут).
  // null — вернуть лицо, которое присылает сервер. Модель не пересоздаётся: меняется номер плитки экземпляра.
  // Возвращает имя, которое теперь показано, или null, если такой овцы нет
  setFace(id, name, seconds = Infinity) {
    const s = this.list.get(id);
    if (!s) return null;
    if (name == null) {
      s.override = null;
      return FACE_NAMES[s.shownBy ?? 0];
    }
    const n = typeof name === 'number' ? name : FACE_INDEX[name];
    if (!Number.isInteger(n) || n < 0 || n >= FACE_NAMES.length) throw new Error(`Нет лица «${name}». Есть: ${FACE_NAMES.join(', ')}`);
    s.override = n;
    s.overrideT = seconds;
    return FACE_NAMES[n];
  }

  // Отладка: проиграть клип на овце id только у себя (циклы — seconds секунд, разовые — один раз), потом — снова
  // то, что присылает сервер. null — сразу вернуть. Возвращает имя клипа
  playClip(id, name, seconds = 4) {
    const s = this.list.get(id);
    if (!s) return null;
    if (name == null) {
      s.debug = null;
      this.#playServer(s);
      return s.clipName;
    }
    const c = this.animator.clip(name);
    if (!c) throw new Error(`Нет клипа «${name}». Есть: ${this.clips.names.join(', ')}`);
    if (c.layer !== 'base') throw new Error(`«${name}» — клип верхнего слоя: он играет вместе с базовым (${this.clips.list.filter((x) => x.upper === c.name).map((x) => x.name).join(', ')})`);
    s.debug = { name: c.name, until: this.clock + (c.loop ? seconds : c.duration + 0.4) };
    this.animator.play(s.anim, c.index, this.clock, 1, this.clock);
    return c.name;
  }

  // Что сейчас играет у овцы (для подписи отладки): { name, pos } или null
  debugInfo(id) {
    const s = this.list.get(id);
    if (!s) return null;
    const L = s.anim.layers;
    const base = this.clips.list[L[0].clip]?.name ?? '—', upper = this.clips.list[L[1]?.clip]?.name;
    return { name: `№${s.id} ${s.stateName} · ${upper ? `${base} + ${upper}` : base}`, debug: !!s.debug, pos: s.pos };
  }

  // Ближайшая овца к точке (не дальше maxD) или null
  nearest(x, y, z, maxD = 16) {
    let best = null, bd = maxD;
    for (const s of this.list.values()) {
      if (s.dead) continue;
      const d = Math.hypot(s.pos.x - x, s.pos.y - y, s.pos.z - z);
      if (d < bd) { bd = d; best = s; }
    }
    return best;
  }

  flash(id) {
    const s = this.list.get(id);
    if (!s) return;
    s.flash = 0.35;
    this.#sound(s, 'sheepHurt', 1);
  }

  // Ближайшая овца на луче (для удара): { id, d } или null. Хитбокс повёрнут вместе с овцой (HITBOX из модели);
  // спящая ниже — и хитбокс ниже. Без выделения памяти (вызывается каждый кадр)
  pick(rayBox, eye, dir, maxD) {
    let best = null, bestD = maxD, bestId = 0;
    for (const s of this.list.values()) {
      if (s.dead) continue;
      const c = Math.cos(s.yaw), sn = Math.sin(s.yaw);
      const dx = eye.x - s.pos.x, dz = eye.z - s.pos.z;
      tmpEye.x = dx * c - dz * sn; tmpEye.y = eye.y - s.pos.y; tmpEye.z = dx * sn + dz * c;
      tmpDir.x = dir.x * c - dir.z * sn; tmpDir.y = dir.y; tmpDir.z = dir.x * sn + dir.z * c;
      const scale=(1-s.young*.47/15)*(s.kind===2?.65:s.kind===1?1.25:1);const top=(HITBOX.y1-s.sleep*SLEEP_DROP*PX)*scale;
      const d = rayBox(tmpEye, tmpDir, HITBOX.x0*scale,HITBOX.y0,HITBOX.z0*scale,HITBOX.x1*scale,top,HITBOX.z1*scale);
      if (d < bestD) { bestD = d; bestId = s.id; best = true; }
    }
    return best ? { id: bestId, d: bestD } : null;
  }

  #sound(s, name, gain, near = 16) {
    if (!this.sounds || !this.camera) return;
    const d = s.pos.distanceTo(this.camera.position);
    if (d > near) return;
    if(name==='bleat'||(name==='sheepHurt'&&(s.kind||s.young)))name=s.young?['lamb','calf','chick'][s.kind]:['bleat','moo','cluck'][s.kind];
    this.sounds.play(name, (this.sounds.indoor&&d>4?.36:1)*gain * Math.max(0, 1 - d / near), soundPan(this.camera, s.pos.x, s.pos.y, s.pos.z));
  }

  // Каждый кадр. lightAt(x, y, z) → THREE.Color (свет места); camera — для звуков и отсечения;
  // clock — общее игровое время (то же, что у сервера): по нему идут клипы
  update(dt, camera, lightAt, clock) {
    this.clock = clock;
    this.camera = camera;
    this.stock.mesh.count=0;this.frame++;
    for (const m of this.meshes.values()) m.n = 0;
    const k = 1 - Math.exp(-dt * 10);
    let drawn = 0, evaluated = 0;
    camera.updateMatrixWorld();
    frustum.setFromProjectionMatrix(viewProj.multiplyMatrices(camera.projectionMatrix, camera.matrixWorldInverse));
    for (const s of this.list.values()) {
      // Положение — по отрезку пути (общее время), поправка от сервера плавно гаснет
      const g = s.seg;
      segmentPos(g, clock, s.target);
      s.off.multiplyScalar(Math.exp(-dt * 8));
      s.pos.copy(s.target).add(s.off);
      const mdx = g.tx - g.x, mdz = g.tz - g.z, moving = g.speed > 0 && Math.hypot(s.target.x - g.tx, s.target.z - g.tz) > 0.02;
      s.tYaw = moving ? Math.atan2(-mdx, -mdz) : g.yaw;
      s.yaw += angleDelta(s.yaw, s.tYaw) * Math.min(1, dt * 12);
      // Голова — к игроку, на которого смотрит (id от сервера): поворот и наклон считаем сами
      const lp = s.lookId && this.lookPos ? this.lookPos(s.lookId) : null;
      if (lp) {
        const want = Math.atan2(-(lp.x - s.pos.x), -(lp.z - s.pos.z));
        s.tHead = Math.max(-LOOK_YAW, Math.min(LOOK_YAW, angleDelta(s.yaw, want)));
        s.tPitch = Math.max(-LOOK_PITCH, Math.min(LOOK_PITCH, Math.atan2(lp.y + 1.62 - (s.pos.y + 0.9), Math.max(0.5, Math.hypot(lp.x - s.pos.x, lp.z - s.pos.z)))));
      } else s.tHead = s.tPitch = 0;
      s.headYaw += (s.tHead - s.headYaw) * k;
      s.headPitch += (s.tPitch - s.headPitch) * k;
      s.flash = Math.max(0, s.flash - dt);
      if (s.dead && clock >= s.removeAt) {
        this.particles.emit('dust', s.pos.x, s.pos.y + 0.4, s.pos.z, 8);
        this.list.delete(s.id);
        continue;
      }
      if (s.debug && clock >= s.debug.until) {
        s.debug = null;
        this.#playServer(s);
      }
      s.shown = faceToShow(s, dt); // подмена (F7) > событие клипа > от сервера; в покое — моргает
      const dist = s.pos.distanceTo(camera.position);
      if (!s.sleep) {
        s.bleatT -= dt;
        if (s.bleatT <= 0) { s.bleatT = 6 + Math.random() * 12; this.#sound(s, 'bleat', 0.8); }
      }

      // Вне кадра — не анимируем и не рисуем
      if (drawn >= MAX) continue;
      sphere.center.set(s.pos.x, s.pos.y + 0.6, s.pos.z);
      if (!frustum.intersectsSphere(sphere)) { s.srcInit = false; continue; }
      drawn++;

      if(s.kind){
         this.color.copy(lightAt(s.pos.x,s.pos.y+.75,s.pos.z));if(s.flash>0)this.color.multiply(HURT);
         this.stock.draw(s,clock,this.color,dist,dt);continue
      }
      // Пересчёт позы: ближние — каждый кадр, дальние — реже (по очереди, чтобы нагрузка не скакала)
      s.poseDt += dt;
      const every = dist < LOD_NEAR ? 1 : dist < LOD_MID ? 2 : 4;
      if (!s.hasPose || (this.frame + s.id) % every === 0) {
        evaluated++;
        const events = dist < EVENTS_R ? this.events : null;
        this.animator.evaluate(s.anim, clock, this.pose, events);
        // Голова — к игроку (поворот и наклон от сервера), насколько клип разрешает; вес меняется плавно
        s.lookW += (this.animator.look - s.lookW) * Math.min(1, s.poseDt * 6);
        this.pose.list[HEAD].rot[1] += s.headYaw * s.lookW;
        this.pose.list[HEAD].rot[0] += s.headPitch * s.lookW;
        if (dist < LOD_NEAR) {
          this.#trackSources(s);
          this.animator.springStep(s.anim, Math.min(s.poseDt, 0.1), s.anim.accel);
          this.animator.springApply(s.anim, this.pose);
        } else this.animator.springReset(s.anim);
        this.#solve(s);
        s.poseDt = 0;
        s.hasPose = true;
        if (events && events.length) this.#fire(s, events);
        this.events.length = 0;
      }

      // Свет места × оттенок шерсти этой овцы (× вспышка от удара)
      this.color.copy(lightAt(s.pos.x, s.pos.y + 0.8, s.pos.z)).multiply(s.tint);
      if (s.flash > 0) this.color.multiply(HURT);
      this.#place(s);
    }
    for (const m of this.meshes.values()) {
      m.mesh.count = m.n;
      m.mesh.instanceMatrix.needsUpdate = true;
      if (m.mesh.instanceColor) m.mesh.instanceColor.needsUpdate = true;
      if (m.tiles) m.tiles.needsUpdate = true;
    }
    this.stock.end();this.particles.update(dt, camera, lightAt);
    this.stats.visible = drawn;
    this.stats.evaluated = evaluated;
  }

  // Матрицы частей относительно точки овцы (масштаб пикселя модели, без положения и поворота): запоминаются в s.rel;
  // часть = родитель · T(масштаб родителя ⊙ (пивот + сдвиг)) · R(поворот в покое + поворот); геометрия — ещё · S(масштаб)
  #solve(s) {
    const P = this.pose.list;
    for (let i = 0; i < PARTS.length; i++) {
      const part = PARTS[i], pose = P[i], r0 = part.rot0;
      const pi = this.parentIndex[i];
      const ps = pi >= 0 ? P[pi].scl : null;
      v.set(part.pivot[0] + pose.pos[0], part.pivot[1] + pose.pos[1], part.pivot[2] + pose.pos[2]);
      if (ps) v.set(v.x * ps[0], v.y * ps[1], v.z * ps[2]);
      e.set(pose.rot[0] + (r0 ? r0[0] : 0), pose.rot[1] + (r0 ? r0[1] : 0), pose.rot[2] + (r0 ? r0[2] : 0));
      mLocal.compose(v, q.setFromEuler(e), one);
      const tr = this.tr[i].multiplyMatrices(pi >= 0 ? this.tr[pi] : mBase, mLocal);
      s.piv[i * 3] = tr.elements[12];
      s.piv[i * 3 + 1] = tr.elements[13];
      s.piv[i * 3 + 2] = tr.elements[14];
      if (!this.slots[i]) continue;
      mFull.multiplyMatrices(tr, mScale.makeScale(pose.scl[0], pose.scl[1], pose.scl[2]));
      mFull.toArray(s.rel, i * 16);
    }
  }

  // Каждый кадр: запомненная поза → на место овцы
  #place(s) {
    mTR.compose(s.pos, q.setFromEuler(e.set(0, s.yaw, 0)), one);
    if(s.young){const a=1-.47*s.young/15;mTR.multiply(mScale.makeScale(a,a,a))}
    for (let i = 0; i < PARTS.length; i++) {
      const slot = this.slots[i];
      if (!slot) continue;
      if(s.sheared&&PARTS[i].name==='wool'&&!s.growth)continue;
      mFull.multiplyMatrices(mTR, mRel.fromArray(s.rel, i * 16));
      if(s.sheared&&PARTS[i].name==='wool')mFull.multiply(mScale.makeScale(.92,.94,.94));
      if(s.young&&PARTS[i].name==='head')mFull.multiply(mScale.makeScale(1.12,1.12,1.12));
      slot.mesh.setMatrixAt(slot.n, mFull);
      slot.mesh.setColorAt(slot.n, s.sheared&&PARTS[i].name==='body'?this.shornColor.copy(this.color).multiply(this.shornTint):this.color);
      if (slot.tiles) slot.tiles.setX(slot.n, s.shown);
      slot.n++;
    }
  }

  // Ускорения источников пружин (голова, туловище) в системе овцы — по тому, как они двигались с прошлого пересчёта
  #trackSources(s) {
    const dt = Math.max(1 / 240, s.poseDt), acc = s.anim.accel;
    const c = Math.cos(s.yaw), sn = Math.sin(s.yaw);
    const yawRate = s.srcInit ? angleDelta(s.srcYaw, s.yaw) / dt : 0;
    for (let j = 0; j < this.srcCount; j++) {
      const p = this.animator.sources[j];
      // Мировая точка источника: точка овцы + поворот × (точка в системе овцы)
      const lx = s.piv[p * 3], ly = s.piv[p * 3 + 1], lz = s.piv[p * 3 + 2];
      const wx = s.pos.x + lx * c + lz * sn, wy = s.pos.y + ly, wz = s.pos.z - lx * sn + lz * c;
      if (s.srcInit) {
        const vx = (wx - s.srcPos[j * 3]) / dt, vy = (wy - s.srcPos[j * 3 + 1]) / dt, vz = (wz - s.srcPos[j * 3 + 2]) / dt;
        const lvx = vx * c - vz * sn, lvz = vx * sn + vz * c; // скорость в системе овцы
        const ax = (lvx - s.srcVel[j * 3]) / dt, ay = (vy - s.srcVel[j * 3 + 1]) / dt, az = (lvz - s.srcVel[j * 3 + 2]) / dt;
        const f = Math.min(1, dt * 15); // сглаживание: без дрожи от неровного шага кадров
        acc[j * 4] += (ax - acc[j * 4]) * f;
        acc[j * 4 + 1] += (ay - acc[j * 4 + 1]) * f;
        acc[j * 4 + 2] += (az - acc[j * 4 + 2]) * f;
        acc[j * 4 + 3] += (yawRate - acc[j * 4 + 3]) * f;
        s.srcVel[j * 3] = lvx; s.srcVel[j * 3 + 1] = vy; s.srcVel[j * 3 + 2] = lvz;
      } else {
        s.srcVel[j * 3] = s.srcVel[j * 3 + 1] = s.srcVel[j * 3 + 2] = 0;
        acc[j * 4] = acc[j * 4 + 1] = acc[j * 4 + 2] = acc[j * 4 + 3] = 0;
      }
      s.srcPos[j * 3] = wx; s.srcPos[j * 3 + 1] = wy; s.srcPos[j * 3 + 2] = wz;
    }
    s.srcYaw = s.yaw;
    s.srcInit = true;
  }

  // События клипов: лицо, частицы у части модели, звук
  #fire(s, events) {
    const c = Math.cos(s.yaw), sn = Math.sin(s.yaw);
    for (const ev of events) {
      if (ev.type === 'face') {
        const n = FACE_INDEX[ev.face];
        if (n !== undefined) { s.evFace = n; s.evFaceT = ev.dur ?? 0.8; }
      } else if (ev.type === 'particles') {
        const p = PART_INDEX[ev.part] ?? 0, at = ev.at;
        const lx = s.piv[p * 3] + (at ? at[0] * PX : 0), ly = s.piv[p * 3 + 1] + (at ? at[1] * PX : 0), lz = s.piv[p * 3 + 2] + (at ? at[2] * PX : 0);
        this.particles.emit(ev.kind, s.pos.x + lx * c + lz * sn, s.pos.y + ly, s.pos.z - lx * sn + lz * c, ev.n ?? 1);
      } else if (ev.type === 'sound') {
        const gap = SOUND_GAP[ev.name] ?? 0.1;
        if ((this.soundNext[ev.name] ?? -Infinity) > this.clock) continue;
        this.soundNext[ev.name] = this.clock + gap;
        this.#sound(s, ev.name, ev.gain ?? 0.5, ev.near ?? 16);
      }
    }
  }

  dispose() {
    for (const m of this.meshes.values()) {
      m.mesh.removeFromParent();
      m.geo.dispose();
      m.mesh.dispose?.();
    }
    this.stock.dispose();this.particles.dispose();
    this.material.dispose();
    this.faceMaterial.dispose();
    this.texture.dispose();
    this.faceTexture.dispose();
  }
}

const PART_INDEX = Object.fromEntries(PART_NAMES.map((n, i) => [n, i]));
const HEAD = PART_INDEX.head;

function angleDelta(a, b) {
  let d = (b - a) % (Math.PI * 2);
  if (d > Math.PI) d -= Math.PI * 2;
  if (d < -Math.PI) d += Math.PI * 2;
  return d;
}
