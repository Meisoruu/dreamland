// Частицы для анимаций мобов: пыль, травинки, «!», буквы Z, капли пота, звёздочки, зигзаги удара; для костра
// и воды (campfire-fx.js): пламя, дым, пар, пузырьки отравления, капли, искры. Квадраты всегда лицом к камере,
// все — один InstancedMesh (один draw call), картинки 8×8 рисуются кодом. Пул фиксированного размера: в кадре
// ничего не создаётся, лишние частицы вытесняют самые старые.

import * as THREE from 'three';

// Картинки 8×8 в ряд. Номера старых картинок не меняются (их используют клипы овец), новые — в конец
export const SPRITES = 19;
const SPR = 8;
// Картинки (по строкам): символы — цвета ниже
const ART = [
  // 0 пыль
  ['........', '..aaa...', '.aabaa..', '.abbbaa.', '.aabbba.', '..aaaa..', '...aa...', '........'],
  // 1 травинка
  ['........', '.....g..', '....gg..', '...gG...', '...G....', '..gG....', '..G.....', '........'],
  // 2 «!»
  ['..kkk...', '..krk...', '..krk...', '..krk...', '..kkk...', '..krk...', '..kkk...', '........'],
  // 3 Z
  ['........', '.kkkkkk.', '.kzzzzk.', '.kkkzk..', '..kzk...', '.kzkkkk.', '.kzzzzk.', '.kkkkkk.'],
  // 4 капля пота
  ['...w....', '...w....', '..wsw...', '..wsw...', '.wsssw..', '.wsSsw..', '..www...', '........'],
  // 5 звёздочка
  ['...y....', '...y....', '.yyYyy..', '..yYy...', '..y.y...', '.y...y..', '........', '........'],
  // 6 зигзаг удара
  ['.....yk.', '....yYk.', '...yYk..', '..yYYYk.', '..kkYy..', '...yYk..', '..yYk...', '..yk....'],
  // 7–9 пламя: три кадра мерцания (язык качается и раздваивается)
  ['....o...', '...oo...', '...oyo..', '..oyyo..', '..yYYyo.', '.oYWWYo.', '.oyWWyo.', '..ryyr..'],
  ['...o....', '...oo...', '..oyo...', '..oyyo..', '.oyYYy..', '.oYWWYo.', '.oyWWyo.', '..ryyr..'],
  ['..o..o..', '..o.oo..', '..oyoyo.', '.oyyyyo.', '.oyYYyo.', '.oYWWYo.', '..yWWy..', '..ryyr..'],
  // 10–11 дым: два вида клуба
  ['........', '..mmm...', '.mnnnm..', 'mnnpnnm.', 'mnpppnm.', '.mnnnnm.', '..mmmm..', '........'],
  ['........', '.mm.mm..', 'mnnmnnm.', 'mnppnnm.', '.mnppnm.', '.mnnnm..', '..mmm...', '........'],
  // 12 пар
  ['........', '...qq...', '..qQQq..', '.qQWWQq.', '.qQWWQq.', '..qQQq..', '...qq...', '........'],
  // 13 пузырёк отравления (кольцо с бликом)
  ['..vvvv..', '.vhH..v.', 'vH....Vv', 'vh....Vv', 'v.....Vv', 'v....VVv', '.vVVVVv.', '..vvvv..'],
  // 14 капля воды
  ['...d....', '...d....', '..dDd...', '..dDd...', '.dDlDd..', '.dDlDd..', '.dDDDd..', '..ddd...'],
  // 15 искра
  ['........', '........', '...oo...', '..oYYo..', '..oYYo..', '...oo...', '........', '........'],
  // 16–18 пыльца, лист и светлячок
  ['........', '........', '........', '...WY...', '...YY...', '........', '........', '........'],
  ['......G.', '...GhGG.', '..GhGGg.', '.GhGGgg.', '.GGGgg..', '.Gggg...', 'g.......', '........'],
  ['........', '........', '...LL...', '..LYYL..', '..LYYL..', '...LL...', '........', '........'],
];
const COLORS = {
  L: [169, 201, 43],
  a: [196, 182, 160], b: [222, 210, 190], g: [92, 160, 56], G: [120, 190, 70], k: [40, 30, 28], r: [232, 64, 52],
  z: [120, 170, 240], w: [110, 160, 220], s: [170, 214, 250], S: [235, 248, 255], y: [250, 210, 60], Y: [255, 250, 200],
  o: [246, 132, 34], W: [255, 253, 236],                                       // пламя (вместе с r, y, Y)
  m: [92, 92, 98], n: [124, 124, 130], p: [156, 156, 162],                     // дым
  q: [208, 216, 224], Q: [234, 239, 244],                                      // пар (вместе с W)
  v: [62, 140, 44], V: [116, 196, 76], h: [176, 236, 140], H: [226, 255, 206], // пузырёк
  d: [36, 98, 198], D: [84, 156, 234], l: [206, 238, 255],                     // капля
};
export const SPRITE_ART = ART; // для проверок: картинки и их цвета
export const SPRITE_COLORS = COLORS;

// Виды частиц: картинка, жизнь (с), размер (блоки), разлёт, подъём, тяжесть, торможение; lit — темнеет в тени.
// Необязательные: grow — растёт к концу жизни (меньше 0 — сжимается); pop — «выскакивает»; sway — покачивание;
// spin — вращение; spread — «!!» рядом; jitter — разброс точки появления (блоки); frames/fps — кадры подряд
// с номера sprite (fps 0 — случайный кадр на всю жизнь); glow — ярче белого (на высокой графике — ореол);
// flicker — мерцание яркости; drift — сносит ветром (setWind)
export const PARTICLE_KINDS = {
  dust: { sprite: 0, life: [0.45, 0.8], size: [0.12, 0.2], speed: [0.3, 0.8], up: [0.2, 0.6], gravity: -0.4, drag: 3, lit: true, grow: 0.7 },
  grass: { sprite: 1, life: [0.6, 0.9], size: [0.09, 0.13], speed: [0.4, 0.9], up: [0.8, 1.5], gravity: 6, drag: 1, lit: true },
  bang: { sprite: 2, life: [0.9, 0.9], size: [0.3, 0.3], speed: [0, 0], up: [0.5, 0.5], gravity: 0, drag: 5, lit: false, pop: true, spread: 0.2 },
  z: { sprite: 3, life: [1.6, 2], size: [0.16, 0.24], speed: [0.04, 0.12], up: [0.3, 0.45], gravity: 0, drag: 0.3, lit: false, sway: 0.25, grow: 0.6 },
  sweat: { sprite: 4, life: [0.45, 0.65], size: [0.09, 0.12], speed: [0.6, 1.1], up: [1, 1.6], gravity: 7, drag: 0.5, lit: true },
  star: { sprite: 5, life: [0.35, 0.5], size: [0.11, 0.17], speed: [1.2, 2.2], up: [0.6, 1.3], gravity: 2, drag: 3, lit: false, spin: 9 },
  hit: { sprite: 6, life: [0.3, 0.45], size: [0.16, 0.24], speed: [1.6, 2.6], up: [0.3, 0.9], gravity: 0, drag: 5, lit: false, pop: true },
  // Костёр и вода (campfire-fx.js). Пламя светится само (не темнеет ночью и в тени), дым и пар — по свету места
  flame: {
    sprite: 7, frames: 3, fps: 10, life: [0.4, 0.7], size: [0.2, 0.3], speed: [0.02, 0.1], up: [0.35, 0.7], gravity: -1.4, drag: 2.5,
    lit: false, glow: 1.5, flicker: 0.3, grow: -0.5, sway: 0.2, jitter: 0.17,
  },
  smoke: {
    sprite: 10, frames: 2, fps: 0, life: [2.2, 3.4], size: [0.16, 0.24], speed: [0.02, 0.08], up: [0.5, 0.75], gravity: -0.06, drag: 0.5,
    lit: true, grow: 1.9, sway: 0.15, drift: 0.4, jitter: 0.12,
  },
  steam: { sprite: 12, life: [0.6, 1], size: [0.12, 0.17], speed: [0.04, 0.16], up: [0.7, 1.1], gravity: -0.3, drag: 1.2, lit: true, grow: 1.2, sway: 0.2, jitter: 0.08 },
  bubble: { sprite: 13, life: [0.7, 1.2], size: [0.09, 0.13], speed: [0.05, 0.25], up: [0.35, 0.7], gravity: -0.2, drag: 1.5, lit: false, pop: true, sway: 0.3, jitter: 0.3 },
  drop: { sprite: 14, life: [0.45, 0.75], size: [0.07, 0.1], speed: [0.5, 1.3], up: [1.2, 2.4], gravity: 14, drag: 0.4, lit: true, jitter: 0.1 },
  spark: {
    sprite: 15, life: [0.5, 0.9], size: [0.05, 0.08], speed: [0.15, 0.5], up: [1.3, 2.3], gravity: -0.4, drag: 1.4,
    lit: false, glow: 1.7, flicker: 0.5, sway: 0.5, jitter: 0.14,
  },
  pollen: {
    sprite: 16, life: [3, 5], size: [0.065, 0.12], speed: [0.03, 0.15], up: [0.05, 0.18], gravity: 0, drag: 0,
    lit: true, glow: 1.2, drift: 0.35, sway: 0.12, bob: 0.16,
  },
  leaf: {
    sprite: 17, life: [6, 9], size: [0.14, 0.24], speed: [0.15, 0.36], up: [-1.1, -0.72], gravity: 0, drag: 0,
    lit: true, drift: 0.26, sway: 0.86, bob: 0.42, flutter: true, spin: 2,
  },
  firefly: {
    sprite: 18, life: [4, 7], size: [0.105, 0.16], speed: [0.16, 0.38], up: [0, 0.09], gravity: 0, drag: 0,
    lit: false, glow: 3.2, pulse: true, sway: 0.24, bob: 0.38,
  },
};
const KIND_LIST = Object.values(PARTICLE_KINDS);
const KIND_INDEX = Object.fromEntries(Object.keys(PARTICLE_KINDS).map((k, i) => [k, i]));

function spriteTexture() {
  const c = document.createElement('canvas');
  c.width = SPR * SPRITES;
  c.height = SPR;
  const g = c.getContext('2d');
  ART.forEach((rows, i) => rows.forEach((row, y) => [...row].forEach((ch, x) => {
    if (ch === '.') return;
    g.fillStyle = `rgb(${COLORS[ch].join(',')})`;
    g.fillRect(i * SPR + x, y, 1, 1);
  })));
  const t = new THREE.CanvasTexture(c);
  t.magFilter = t.minFilter = THREE.NearestFilter;
  t.generateMipmaps = false;
  t.colorSpace = THREE.SRGBColorSpace;
  return t;
}

const q = new THREE.Quaternion(), qz = new THREE.Quaternion(), zAxis = new THREE.Vector3(0, 0, 1);
const v = new THREE.Vector3(), sc = new THREE.Vector3(), m = new THREE.Matrix4(), white = new THREE.Color(1, 1, 1);
const bright = new THREE.Color();
const rnd = (a, b) => a + Math.random() * (b - a);

export class Particles {
  constructor({ scene, patch = () => {}, max = 384 }) {
    this.max = max;
    // Пул: по частице — позиция, скорость, возраст, жизнь, размер, вид, поворот, фаза
    this.p = new Float32Array(max * 3);
    this.vel = new Float32Array(max * 3);
    this.age = new Float32Array(max);
    this.life = new Float32Array(max).fill(0);
    this.size = new Float32Array(max);
    this.kind = new Uint8Array(max);
    this.spin = new Float32Array(max);
    this.alive = 0;
    this.next = 0;
    this.fresh = false;           // с прошлого кадра появились новые частицы
    this.windX = 0;
    this.windZ = 0;
    this.texture = spriteTexture();
    this.material = new THREE.MeshBasicMaterial({ map: this.texture, alphaTest: 0.5 });
    this.material.userData.kubKey = '-sprite';
    this.material.userData.kubExtra = (shader) => {
      shader.vertexShader = shader.vertexShader
        .replace('#include <common>', '#include <common>\nattribute float sprite;')
        .replace('#include <uv_vertex>', `#include <uv_vertex>\n#ifdef USE_MAP\nvMapUv.x += sprite * ${(1 / SPRITES).toFixed(6)};\n#endif`);
    };
    this.material.onBeforeCompile = this.material.userData.kubExtra;
    patch(this.material);
    const geo = new THREE.PlaneGeometry(1, 1);
    const uv = geo.attributes.uv;
    for (let i = 0; i < uv.count; i++) uv.setX(i, uv.getX(i) / SPRITES);
    this.sprite = new THREE.InstancedBufferAttribute(new Float32Array(max), 1);
    this.sprite.setUsage(THREE.DynamicDrawUsage);
    geo.setAttribute('sprite', this.sprite);
    this.mesh = new THREE.InstancedMesh(geo, this.material, max);
    this.mesh.instanceMatrix.setUsage(THREE.DynamicDrawUsage);
    this.mesh.setColorAt(0, white);
    this.mesh.count = 0;
    this.mesh.frustumCulled = false;
    this.mesh.renderOrder = 2;
    scene.add(this.mesh);
  }

  // Ветер для дыма (блоков/с по X и Z)
  setWind(x, z) {
    this.windX = x;
    this.windZ = z;
  }

  // n частиц вида kind в точке (x, y, z)
  emit(kind, x, y, z, n = 1) {
    const ki = KIND_INDEX[kind];
    if (ki === undefined) return;
    const K = KIND_LIST[ki];
    for (let j = 0; j < n; j++) {
      const i = this.next;
      this.next = (this.next + 1) % this.max;
      const a = Math.random() * Math.PI * 2, s = rnd(K.speed[0], K.speed[1]);
      const off = K.spread ? (j - (n - 1) / 2) * K.spread : 0; // «!!» — рядом, не друг в друге
      const jx = K.jitter ? (Math.random() * 2 - 1) * K.jitter : 0, jz = K.jitter ? (Math.random() * 2 - 1) * K.jitter : 0;
      this.p[i * 3] = x + off + jx;
      this.p[i * 3 + 1] = y;
      this.p[i * 3 + 2] = z + jz;
      this.vel[i * 3] = Math.cos(a) * s;
      this.vel[i * 3 + 1] = rnd(K.up[0], K.up[1]);
      this.vel[i * 3 + 2] = Math.sin(a) * s;
      this.age[i] = 0;
      this.life[i] = rnd(K.life[0], K.life[1]);
      this.size[i] = rnd(K.size[0], K.size[1]);
      this.kind[i] = ki;
      this.spin[i] = Math.random() * 6.28;
    }
    if (n > 0) this.fresh = true;
  }

  // Каждый кадр: движение и картинки лицом к камере. lightAt(x, y, z) → THREE.Color
  update(dt, camera, lightAt, blocked) {
    if (!this.alive && !this.fresh) return; // пусто — буферы не трогаем
    this.fresh = false;
    q.copy(camera.quaternion);
    let n = 0;
    for (let i = 0; i < this.max; i++) {
      if (this.life[i] <= 0) continue;
      const K = KIND_LIST[this.kind[i]];
      this.age[i] += dt;
      if (this.age[i] >= this.life[i]) { this.life[i] = 0; continue; }
      const o = i * 3, drag = Math.max(0, 1 - K.drag * dt);
      this.vel[o] *= drag;
      this.vel[o + 2] *= drag;
      this.vel[o + 1] = this.vel[o + 1] * drag - K.gravity * dt;
      this.p[o] += this.vel[o] * dt + (K.sway ? Math.sin(this.age[i] * 4 + this.spin[i]) * K.sway * dt : 0);
      this.p[o + 1] += this.vel[o + 1] * dt;
      this.p[o + 2] += this.vel[o + 2] * dt;
      if (K.drift) {
        this.p[o] += this.windX * K.drift * dt;
        this.p[o + 2] += this.windZ * K.drift * dt;
      }
      // Размер: «выскакивает» (pop), растёт или сжимается (grow), к концу жизни сжимается — вместо прозрачности
      const f = this.age[i] / this.life[i];
      let s = this.size[i] * (1 + (K.grow ?? 0) * f);
      let pulse = 0;
      if (K.bob) {
        const phase = this.age[i] * (2 + this.spin[i] * 0.15) + this.spin[i];
        pulse = Math.sin(phase);
        this.p[o + 1] += pulse * K.bob * dt;
        this.p[o + 2] += Math.cos(phase * 0.7) * K.bob * dt;
        if (blocked?.(Math.floor(this.p[o]), Math.floor(this.p[o + 1]), Math.floor(this.p[o + 2]))) {
          this.life[i] = 0;
          continue;
        }
        s *= Math.min(1, this.age[i] * 3, camera.position.distanceTo(v.set(this.p[o], this.p[o + 1], this.p[o + 2])));
        if (K.pulse) s *= 0.72 + 0.28 * pulse;
      }
      if (K.pop) s *= f < 0.15 ? 0.6 + 0.4 * (f / 0.15) * 1.25 : 1;
      if (f > 0.75) s *= 1 - (f - 0.75) / 0.25;
      if (K.spin) qz.setFromAxisAngle(zAxis, this.spin[i] + this.age[i] * K.spin);
      const width = K.flutter ? s * (0.3 + 0.7 * Math.abs(Math.cos(this.age[i] * 3 + this.spin[i]))) : s;
      m.compose(v.set(this.p[o], this.p[o + 1], this.p[o + 2]), K.spin ? qz.premultiply(q) : q, sc.set(width, s, s));
      this.mesh.setMatrixAt(n, m);
      let c = K.lit ? lightAt(this.p[o], this.p[o + 1], this.p[o + 2]) : white;
      if (K.glow) {
        const fl = K.pulse ? 0.56 + 0.44 * pulse
          : K.flicker ? 1 - K.flicker * (0.5 + 0.5 * Math.sin(this.age[i] * 23 + this.spin[i] * 7)) : 1;
        c = bright.copy(c).multiplyScalar(K.glow * fl);
      }
      this.mesh.setColorAt(n, c);
      // Кадр: подряд с номера sprite — по времени (fps) или один случайный на всю жизнь
      const frame = K.frames ? Math.floor(K.fps ? this.age[i] * K.fps + this.spin[i] : this.spin[i] * 3) % K.frames : 0;
      this.sprite.setX(n, K.sprite + frame);
      n++;
    }
    this.alive = n;
    this.mesh.count = n;
    this.mesh.instanceMatrix.needsUpdate = true;
    if (this.mesh.instanceColor) this.mesh.instanceColor.needsUpdate = true;
    this.sprite.needsUpdate = true;
  }

  clear() {
    this.life.fill(0);
    this.fresh = true; // в следующем кадре счётчик обнулится
  }

  dispose() {
    this.mesh.removeFromParent();
    this.mesh.geometry.dispose();
    this.mesh.dispose?.();
    this.material.dispose();
    this.texture.dispose();
  }
}
