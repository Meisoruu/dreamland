// Эффекты костров и воды: огонь, дым и искры над горящими кострами, треск рядом, шипение, когда костёр погас;
// частицы по запросу игры — пар при кипячении, брызги при наборе воды и глотке, пузырьки отравления у других
// игроков, вспышка при разжигании. Частицы — один пул (particles.js): в кадре ничего не создаётся.
// Свет от костра не рисуется: в шейдере мира нет точечных источников (только небо).

import * as THREE from 'three';
import { FLAME, FLAME_COLORS, flamePixel } from './campfire-model.js';
import { Particles } from './particles.js';
import { soundPan, distanceGain } from './sound-logic.js';

const FX_RANGE = 48;              // блоков от камеры: дальше костры не дымят (частицы не тратим)
const SOUND_RANGE = 16;           // блоков: дальше треска не слышно
const FLAME_EVERY = 0.4;          // с между язычками, что отрываются от пламени одного костра
const FLAME_FPS = 11;             // кадров пламени в секунду
const SMOKE_EVERY = 0.4;          // … клубами дыма
const SPARK_EVERY = 0.7;          // … искрами (в среднем, вразброс)
const CRACKLE_EVERY = [0.45, 1.3]; // с между треском (вразброс)
const MAX_CATCHUP = 3;            // после долгого кадра — не больше стольких частиц одного вида разом
const FLAME_Y = 0.75, SMOKE_Y = 1.05; // язычки отрываются от верхней половины пламени, дым — над ним

const rnd = (a, b) => a + Math.random() * (b - a);

// Пламя: две плоскости крест-накрест, кадры подряд на одной картинке
function flameTexture() {
  const { w, h, frames } = FLAME, data = new Uint8Array(w * frames * h * 4);
  for (let f = 0; f < frames; f++) for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) {
    const c = flamePixel(f, x, y);
    if (c >= 0) data.set([...FLAME_COLORS[c], 255], (y * w * frames + f * w + x) * 4);
  }
  const t = new THREE.DataTexture(data, w * frames, h);
  t.colorSpace = THREE.SRGBColorSpace;
  t.repeat.x = 1 / frames;
  t.needsUpdate = true;
  return t;
}

function flameGeometry() {
  const pos = [], uv = [], index = [], top = 1 / 16 + FLAME.h / 16, r = 0.45;
  for (const [x, z] of [[r, r], [r, -r]]) {
    const n = pos.length / 3;
    pos.push(-x, 1 / 16, -z, x, 1 / 16, z, x, top, z, -x, top, -z);
    uv.push(0, 0, 1, 0, 1, 1, 0, 1);
    index.push(n, n + 1, n + 2, n, n + 2, n + 3);
  }
  const g = new THREE.BufferGeometry();
  g.setAttribute('position', new THREE.Float32BufferAttribute(pos, 3));
  g.setAttribute('uv', new THREE.Float32BufferAttribute(uv, 2));
  g.setIndex(index);
  return g;
}

export class CampfireFX {
  // scene — сцена three.js; patch(material) — туман неба и свет (graphics.patch); sounds — SoundSystem | null;
  // graphics — Graphics (на будущее: свет костров); blockAt(x, y, z) → id блока на клиенте (-1 — чанк не загружен)
  constructor({ scene = null, patch = () => {}, sounds = null, graphics = null, blockAt = () => -1 } = {}) {
    this.scene = scene;
    this.patch = patch;
    this.sounds = sounds;
    this.graphics = graphics;
    this.blockAt = blockAt;
    this.fires = new Map(); // "x,y,z" → { x, y, z, flameT, smokeT, sparkT, crackT }
    this.particles = scene ? new Particles({ scene, patch, max: 512 }) : null;
    if (scene) {
      this.flameMat = new THREE.MeshBasicMaterial({ map: flameTexture(), alphaTest: 0.5, side: THREE.DoubleSide });
      this.flameMat.color.setScalar(1.12); // ярче белого: на высокой графике вокруг огня ореол
      patch(this.flameMat);
      this.flameGeo = flameGeometry();
    }
    this.time = 0;
    this.camX = 0;
    this.camY = 0;
    this.camZ = 0;
  }

  // Костёр в (x, y, z) зажёгся (lit = true) или погас / сломан (false). Погас рядом — шипение и дымок
  setFire(x, y, z, lit) {
    const k = `${x},${y},${z}`;
    if (lit) {
      if (!this.fires.has(k)) {
        this.fires.set(k, { x, y, z, flameT: Math.random() * FLAME_EVERY, smokeT: Math.random() * SMOKE_EVERY, sparkT: rnd(0, SPARK_EVERY * 2), crackT: rnd(...CRACKLE_EVERY), flame: this.#flame(x, y, z) });
      }
      return;
    }
    this.fires.get(k)?.flame?.removeFromParent();
    if (!this.fires.delete(k)) return;
    const d = Math.hypot(x + 0.5 - this.camX, y + 0.5 - this.camY, z + 0.5 - this.camZ);
    const g = distanceGain(d, SOUND_RANGE);
    if (g > 0) {
      this.sounds?.play('fizzle', g);
      this.emit('steam', x + 0.5, y + 0.5, z + 0.5, 4);
    }
  }

  #flame(x, y, z) {
    if (!this.scene) return null;
    const m = new THREE.Mesh(this.flameGeo, this.flameMat);
    m.position.set(x + 0.5, y, z + 0.5);
    m.rotation.y = (((x * 7 + z * 13) % 4) + 4) % 4 * Math.PI / 2; // соседние костры — не близнецы
    this.scene.add(m);
    return m;
  }

  // Частицы: 'flame' | 'smoke' | 'steam' | 'bubble' | 'drop' | 'spark'
  emit(kind, x, y, z, n = 1) {
    this.particles?.emit(kind, x, y, z, n);
  }

  // Ветер (блоков/с): дым сносит
  setWind(x, z) {
    this.particles?.setWind(x, z);
  }

  // Каждый кадр: lightAt(x, y, z) → THREE.Color
  update(dt, camera, lightAt) {
    const c = camera.position;
    this.camX = c.x;
    this.camY = c.y;
    this.camZ = c.z;
    if (!this.particles) return;
    this.time += dt;
    this.flameMat.map.offset.x = (Math.floor(this.time * FLAME_FPS) % FLAME.frames) / FLAME.frames;
    for (const f of this.fires.values()) {
      const cx = f.x + 0.5, cz = f.z + 0.5;
      const d = Math.hypot(cx - c.x, f.y + 0.5 - c.y, cz - c.z);
      if (d > FX_RANGE) continue;
      let n = 0;
      for (f.flameT -= dt; f.flameT <= 0; f.flameT += FLAME_EVERY) if (n++ < MAX_CATCHUP) this.particles.emit('flame', cx, f.y + FLAME_Y, cz);
      n = 0;
      for (f.smokeT -= dt; f.smokeT <= 0; f.smokeT += SMOKE_EVERY) if (n++ < MAX_CATCHUP) this.particles.emit('smoke', cx, f.y + SMOKE_Y, cz);
      f.sparkT -= dt;
      if (f.sparkT <= 0) {
        f.sparkT = rnd(SPARK_EVERY * 0.3, SPARK_EVERY * 1.7);
        this.particles.emit('spark', cx, f.y + FLAME_Y + 0.1, cz);
      }
      f.crackT -= dt;
      if (f.crackT <= 0) {
        f.crackT = rnd(...CRACKLE_EVERY);
        const g = distanceGain(d, SOUND_RANGE);
        if (g > 0) this.sounds?.play('crackle', g, soundPan(camera, cx, f.y+.5, cz));
      }
    }
    this.particles.update(dt, camera, lightAt);
  }

  get fireCount() {
    return this.fires.size;
  }

  dispose() {
    for (const f of this.fires.values()) f.flame?.removeFromParent();
    this.flameGeo?.dispose();
    this.flameMat?.map.dispose();
    this.flameMat?.dispose();
    this.fires.clear();
    this.particles?.dispose();
    this.particles = null;
  }
}
