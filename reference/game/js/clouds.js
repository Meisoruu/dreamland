// Облака на экране. Режимы: 'off' — нет, 'simple' — дрейф и облачность (крупные клетки, без построек и
// игроков), 'live' — плюс постройки и игроки раздвигают облака.
//
// Один меш на всю сетку: у каждой клетки верх, низ и боковые грани к соседям. Высоту вершин считает
// вершинный шейдер по маленькой текстуре плотности (R — прошлый кадр облаков, G — следующий, между ними
// — интерполяция), поэтому из JS в кадре уходит только обновление текстуры 10 раз в секунду. Грань между
// клетками одинаковой высоты схлопывается в нулевую (не рисуется). Полупрозрачность без артефактов:
// сначала проход глубины, потом цвета — видна только ближняя поверхность облака. Камера в облаке —
// ближние грани плавно истаивают, а не закрывают экран белой стеной.

import * as THREE from 'three';
import { CloudField, CLOUD_Y, CLOUD_THICK, cloudColor, CLOUD_Y as BASE } from './cloud-field.js';
import { CloudGrid } from './cloud-grid.js';
import { SKY_GLSL } from './sky-model.js';

const LAYOUT = {
  live: (extent) => { const cell = Math.max(4, Math.ceil((extent * 2) / 64)); return { cell, n: Math.min(64, Math.ceil((extent * 2) / cell) + 2) }; },
  simple: (extent) => { const cell = Math.max(8, Math.ceil((extent * 2) / 32)); return { cell, n: Math.min(32, Math.ceil((extent * 2) / cell) + 2) }; },
};
const BAND = [BASE - 4, BASE + CLOUD_THICK + 3]; // игрок на этих высотах раздвигает облака

const VERT = /* glsl */ `
uniform sampler2D uDensity;
uniform vec3 kSunDir;
uniform float uN, uCell, uAlpha, uCenter, uHalf;
attribute vec2 aA;     // своя клетка
attribute vec2 aB;     // соседняя (для боковой грани; у верха и низа — та же)
attribute float aKind; // 0 — верх, 1 — низ, 2 — боковая верхняя часть, 3 — боковая нижняя часть
attribute float aEnd;  // боковая грань: 0 — нижний край, 1 — верхний
attribute float aShade;
varying float vShade;
varying vec2 vCloud;
varying vec3 vWorld;
float h(vec2 c) {
  if (c.x < 0.0 || c.y < 0.0 || c.x >= uN || c.y >= uN) return 0.0;
  vec2 v = texelFetch(uDensity, ivec2(c), 0).rg;
  return mix(v.r, v.g, uAlpha);
}
float topY(float k) { return uCenter + uHalf * k * (1.0 + 1.65*k); }
float botY(float k) { return uCenter - uHalf * 0.7 * k; }
void main() {
  float hA = h(aA), hB = h(aB);
  vec3 p = position;
  if (aKind < 1.5) {
    if (hA < 0.004) p.xz = (aA + 0.5) * uCell; // пустая клетка — точка (нулевая площадь)
    p.y = aKind < 0.5 ? topY(hA) : botY(hA);
  } else if (aKind < 2.5) {
    p.y = mix(min(topY(hA), topY(hB)), max(topY(hA), topY(hB)), aEnd);
  } else {
    p.y = mix(min(botY(hA), botY(hB)), max(botY(hA), botY(hB)), aEnd);
  }
  vShade = aShade;
  vec2 cell = hA > hB ? aA : aB;
  vec2 ray = normalize(kSunDir.xz);
  float mass = max(hA,hB);
  float cover = 0.64*h(cell+round(ray)) + 0.36*h(cell+round(ray*2.2));
  vCloud = vec2(mass,cover);
  vec4 world = modelMatrix * vec4(p, 1.0);
  vWorld = world.xyz;
  gl_Position = projectionMatrix * viewMatrix * world;
}`;

const FRAG = /* glsl */ `
// kub:clouds — метка: по ней ошибка сборки этого шейдера выключает только облака
${SKY_GLSL}
uniform vec3 uColor, uFogColor, uCam;
uniform float kSunVis, uOffset;
varying vec2 vCloud;
uniform float uFogNear, uFogFar, uOpacity, uDepthPass, uUseSky;
varying float vShade;
varying vec3 vWorld;
void main() {
  float dist = distance(vWorld, uCam);
  float a = uOpacity * smoothstep(2.0, 16.0, dist) * (1.0 - smoothstep(uFogFar * 0.85, uFogFar, dist)); // у камеры — истаивает
  if (uDepthPass > 0.5) {
    if (a < 0.4) discard; // истаявшее у камеры не закрывает то, что за ним
    gl_FragColor = vec4(0.0);
    return;
  }
  // Цвет облаков задан в sRGB — считаем в линейном, туман — цвет неба в этом направлении (как у мира)
  vec3 dir = normalize(vWorld - uCam);
  vec3 normal = normalize(cross(dFdx(vWorld),dFdy(vWorld)));
  float facing = max(0.0,dot(normal,kSunDir));
  float height = smoothstep(57.4,63.0,vWorld.y-uOffset);
  float light = clamp(0.14 + 0.48*height + 0.48*facing + 0.35*(1.0-vCloud.x) - 0.24*vCloud.y,0.0,1.0);
  float warm = (1.0-smoothstep(0.03,0.4,abs(kSunDir.y))) * kSunVis;
  float rim = pow(max(dot(dir,kSunDir),0.0),6.0) * (1.0-0.72*vCloud.x);
  vec3 shade = mix(vec3(0.53,0.63,0.83), vec3(0.39,0.21,0.54), warm);
  vec3 c = kubLinear(uColor) * mix(shade,vec3(1.17,1.09,1.0),light) * vShade;
  c += kSunVis * (rim*0.75 + facing*0.19) * mix(vec3(1.0),vec3(1.0,0.46,0.16),warm);
  vec3 fogC = uUseSky > 0.5 ? kubLinear(kubSky(dir)) : uFogColor;
  c = mix(c, fogC, smoothstep(uFogNear, uFogFar, dist) * 0.85);
  gl_FragColor = vec4(c, a);
  #include <colorspace_fragment>
}`;

// Геометрия сетки n×n: верх, низ и по две части боковых граней между соседями (и с краем сетки)
function buildGeometry(n, cell) {
  const quads = n * n * 2 + (n + 1) * n * 2 * 2;
  const pos = new Float32Array(quads * 4 * 3), A = new Float32Array(quads * 8), B = new Float32Array(quads * 8);
  const kind = new Float32Array(quads * 4), end = new Float32Array(quads * 4), shade = new Float32Array(quads * 4);
  const index = new Uint32Array(quads * 6);
  let q = 0;
  const quad = (corners, a, b, k, ends, s) => {
    for (let v = 0; v < 4; v++) {
      const o = q * 4 + v;
      pos.set(corners[v], o * 3);
      A[o * 2] = a[0]; A[o * 2 + 1] = a[1];
      B[o * 2] = b[0]; B[o * 2 + 1] = b[1];
      kind[o] = k;
      end[o] = ends[v];
      shade[o] = s;
    }
    const b0 = q * 4;
    index.set([b0, b0 + 1, b0 + 2, b0, b0 + 2, b0 + 3], q * 6);
    q++;
  };
  const Z = [0, 0, 0, 0];
  for (let j = 0; j < n; j++) {
    for (let i = 0; i < n; i++) {
      const x0 = i * cell, x1 = x0 + cell, z0 = j * cell, z1 = z0 + cell;
      quad([[x0, 0, z0], [x0, 0, z1], [x1, 0, z1], [x1, 0, z0]], [i, j], [i, j], 0, Z, 1.0);   // верх
      quad([[x0, 0, z0], [x1, 0, z0], [x1, 0, z1], [x0, 0, z1]], [i, j], [i, j], 1, Z, 0.72);  // низ
    }
  }
  // Боковые грани по X (между клетками i и i+1, i от −1 до n−1) и по Z
  for (let j = 0; j < n; j++) {
    for (let i = -1; i < n; i++) {
      const x = (i + 1) * cell, z0 = j * cell, z1 = z0 + cell;
      for (const k of [2, 3]) quad([[x, 0, z0], [x, 0, z1], [x, 0, z1], [x, 0, z0]], [i, j], [i + 1, j], k, [0, 0, 1, 1], 0.9);
    }
  }
  for (let j = -1; j < n; j++) {
    for (let i = 0; i < n; i++) {
      const z = (j + 1) * cell, x0 = i * cell, x1 = x0 + cell;
      for (const k of [2, 3]) quad([[x0, 0, z], [x1, 0, z], [x1, 0, z], [x0, 0, z]], [i, j], [i, j + 1], k, [0, 0, 1, 1], 0.94);
    }
  }
  const g = new THREE.BufferGeometry();
  g.setAttribute('position', new THREE.BufferAttribute(pos.subarray(0, q * 12), 3));
  g.setAttribute('aA', new THREE.BufferAttribute(A.subarray(0, q * 8), 2));
  g.setAttribute('aB', new THREE.BufferAttribute(B.subarray(0, q * 8), 2));
  g.setAttribute('aKind', new THREE.BufferAttribute(kind.subarray(0, q * 4), 1));
  g.setAttribute('aEnd', new THREE.BufferAttribute(end.subarray(0, q * 4), 1));
  g.setAttribute('aShade', new THREE.BufferAttribute(shade.subarray(0, q * 4), 1));
  g.setIndex(new THREE.BufferAttribute(index.subarray(0, q * 6), 1));
  g.boundingSphere = new THREE.Sphere(new THREE.Vector3(n * cell / 2, CLOUD_Y, n * cell / 2), n * cell);
  return g;
}

export class Clouds {
  // renderer — для проверки возможностей (текстура в вершинном шейдере); log(text) — в общий лог
  // shared — общие uniform-ы неба из graphics.js (цвет тумана = цвет неба); без них — туман одного цвета
  constructor({ scene, renderer, seed, offset = 0, mode = 'live', radius = 7, log = () => {}, shared = null }) {
    this.shared = shared ?? { kZenith: { value: new THREE.Color() }, kHorizon: { value: new THREE.Color() }, kGlow: { value: new THREE.Color() }, kSunDir: { value: new THREE.Vector3(1, 0, 0) } };
    this.scene = scene;
    this.log = log;
    this.offset = offset;
    this.field = new CloudField(seed);
    this.grid = new CloudGrid(this.field, { cell: 4, n: 8 });
    this.supported = !!renderer?.capabilities?.isWebGL2 && (renderer.capabilities.maxVertexTextures ?? 0) > 0;
    if (!this.supported) log('Облака выключены: нет WebGL2 или текстур в вершинном шейдере');
    this.mesh = null;
    this.depthMesh = null;
    this.stats = { avg: 0, max: 0, maxWindow: 0, cells: 0 };
    this.trails = new Map(); // id игрока → [{ x, z, t }] — след в облаках
    this.mode = 'off';
    this.radius = radius;
    this.setMode(mode, radius);
  }

  setMode(mode, radius = this.radius) {
    const m = this.supported && (mode === 'live' || mode === 'simple') ? mode : 'off';
    if (m === this.mode && radius === this.radius && this.mesh) return;
    this.#disposeMesh();
    this.mode = m;
    if (this.shared.kWisps) this.shared.kWisps.value = m === 'live' ? 1 : 0;
    this.radius = radius;
    if (m === 'off') return;
    const { cell, n } = LAYOUT[m](radius * 16);
    this.grid.setLayout(cell, n);
    this.stats.cells = n * n;
    this.texture = new THREE.DataTexture(this.grid.rg, n, n, THREE.RGFormat, THREE.UnsignedByteType);
    this.texture.magFilter = this.texture.minFilter = THREE.NearestFilter;
    this.texture.generateMipmaps = false;
    const uniforms = {
      uDensity: { value: this.texture }, uN: { value: n }, uCell: { value: cell }, uAlpha: { value: 1 },
      uOffset: { value: this.offset }, uCenter: { value: CLOUD_Y + CLOUD_THICK / 2 }, uHalf: { value: CLOUD_THICK / 2 },
      uColor: { value: new THREE.Color(1, 1, 1) }, uFogColor: { value: new THREE.Color() }, uCam: { value: new THREE.Vector3() },
      uFogNear: { value: 50 }, uFogFar: { value: 100 }, uOpacity: { value: 0.88 }, uDepthPass: { value: 0 },
      uUseSky: { value: 0 }, ...this.shared,
    };
    const geometry = buildGeometry(n, cell);
    const common = { vertexShader: VERT, fragmentShader: FRAG, side: THREE.DoubleSide, transparent: true };
    // Проход глубины (только ближняя поверхность облака), затем цвета по ней
    this.depthMat = new THREE.ShaderMaterial({ ...common, uniforms: { ...uniforms, uDepthPass: { value: 1 } }, colorWrite: false, depthWrite: true });
    this.colorMat = new THREE.ShaderMaterial({ ...common, uniforms, depthWrite: false, depthFunc: THREE.LessEqualDepth });
    this.depthMesh = new THREE.Mesh(geometry, this.depthMat);
    this.mesh = new THREE.Mesh(geometry, this.colorMat);
    for (const [mesh, order] of [[this.depthMesh, 5], [this.mesh, 6]]) {
      mesh.renderOrder = order; // после воды
      mesh.frustumCulled = false;
      mesh.matrixAutoUpdate = false;
      this.scene.add(mesh);
    }
    this.uploaded = false;
  }

  setChunkObstacles(cx, cz, flat) {
    this.grid.setChunkObstacles(cx, cz, flat);
  }

  updateObstacles(flat) {
    this.grid.updateObstacles(flat);
  }

  // Игроки на высоте облаков (и их след за последние 3 с) раздвигают облака
  #pushers(players, t) {
    const out = [];
    for (const p of players) {
      if (p.y - this.offset < BAND[0] || p.y - this.offset > BAND[1]) continue;
      out.push({ x: p.x, z: p.z, r: 3, s: 0.9 });
      let trail = this.trails.get(p.id);
      if (!trail) this.trails.set(p.id, (trail = []));
      const last = trail[trail.length - 1];
      if (!last || t - last.t > 0.25 || t < last.t) trail.push({ x: p.x, z: p.z, t });
    }
    for (const [id, trail] of this.trails) {
      while (trail.length && (t - trail[0].t > 3 || t < trail[0].t)) trail.shift();
      if (!trail.length) { this.trails.delete(id); continue; }
      for (const s of trail) out.push({ x: s.x, z: s.z, r: 2.5, s: 0.6 * (1 - (t - s.t) / 3) });
    }
    return out;
  }

  // Каждый кадр. t — время мира (с, без скачка через полночь); phase — доля суток; players — [{ id, x, y, z }]
  // useSky — туман цветом неба (шейдерное небо включено)
  update({ t, sky, phase, camera, fog, players = [], useSky = false }) {
    if (this.mode === 'off' || !sky) return;
    const t0 = performance.now();
    const live = this.mode === 'live';
    const changed = this.grid.step(t, {
      sky, camX: camera.position.x, camZ: camera.position.z,
      pushers: live ? this.#pushers(players, t) : null, obstacles: live,
    }, live ? 0.8 : 0.4);
    if (changed) {
      this.texture.needsUpdate = true;
      const [ox, oz] = this.grid.origin;
      for (const mesh of [this.mesh, this.depthMesh]) {
        mesh.position.set(ox, this.offset, oz);
        mesh.updateMatrix();
      }
    }
    const u = this.colorMat.uniforms, ud = this.depthMat.uniforms;
    const a = this.grid.alpha(t);
    u.uAlpha.value = ud.uAlpha.value = a;
    const [r, g, b] = cloudColor(phase, this.field.sky.cover(sky, t));
    u.uColor.value.setRGB(r, g, b);
    if (fog) {
      u.uFogColor.value.copy(fog.color);
      u.uFogNear.value = fog.near;
      u.uFogFar.value = ud.uFogFar.value = Math.max(fog.far, 60);
    }
    u.uUseSky.value = useSky ? 1 : 0;
    u.uCam.value.copy(camera.position);
    ud.uCam.value.copy(camera.position);
    // Время JS на облака: среднее (сглаженное) и худшее за последнюю секунду
    const ms = performance.now() - t0;
    this.stats.avg += (ms - this.stats.avg) * 0.05;
    this.stats.maxWindow = Math.max(this.stats.maxWindow, ms);
  }

  // Раз в секунду (оверлей F3): худшее время за прошедшую секунду
  takeStats() {
    this.stats.max = this.stats.maxWindow;
    this.stats.maxWindow = 0;
    return this.stats;
  }

  #disposeMesh() {
    if (!this.mesh) return;
    this.mesh.removeFromParent();
    this.depthMesh.removeFromParent();
    this.mesh.geometry.dispose();
    this.colorMat.dispose();
    this.depthMat.dispose();
    this.texture.dispose();
    this.mesh = this.depthMesh = null;
  }

  dispose() {
    this.#disposeMesh();
    this.mode = 'off';
  }
}
