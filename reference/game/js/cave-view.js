import * as THREE from 'three';
import { C, SOLID, isLava, isWater, LOG_KIND, SPRING_WATER } from './blocks.js';
const colors = [0x152a20, 0x24192f, 0x191c21, 0x242328, 0x39180d, 0x101321];
const rand = Math.random;
const axis = [
  [1, 0, 0],
  [-1, 0, 0],
  [0, 0, 1],
  [0, 0, -1],
  [0, 1, 0],
  [0, -1, 0],
];
// Local ambience only. One batch of cubes for motes and drops.
export class CaveView {
  constructor(game) {
    this.g = game;
    this.fade = 0;
    this.cool = 0;
    this.timer = 0;
    this.fx = [];
    this.tmp = new THREE.Object3D();
    this.color = new THREE.Color();
    this.mesh = new THREE.InstancedMesh(new THREE.BoxGeometry(), new THREE.MeshBasicMaterial(), 64);
    this.mesh.setColorAt(0, this.color.setHex(0xffffff)); // сразу с цветами копий: иначе программа шейдера собиралась бы заново посреди игры
    this.mesh.count = 0;
    this.mesh.frustumCulled = false;
    game.scene.add(this.mesh);
  }
  cube(x, y, z, w, h, d, c, a = 0) {
    const o = this.tmp,
      i = this.mesh.count;
    if (i >= 64) return;
    o.position.set(x, y, z);
    o.scale.set(w, h, d);
    o.rotation.z = a;
    o.updateMatrix();
    this.mesh.setMatrixAt(i, o.matrix);
    this.mesh.setColorAt(i, this.color.setHex(c));
    this.mesh.count++;
  }
  sample(x, y, z) {
    const { world: w, sounds: s } = this.g,
      g = w.gen;
    const h = g.column(x, z).h;
    this.zone = g.caves.climate(x, y, z).id;
    this.target = Math.min(1, Math.max(0, (h - y) / 7)) * (1 - w.getLight(x, y, z) / 14);
    if (!this.target) return;
    let size = 0;
    for (const [a, b, c] of axis)
      for (let j = 1; j <= 16; j++) {
        if (w.getBlock(x + j * a, y + j * b, z + j * c) !== 0) break;
        size++;
      }
    this.room = size / 96;
    let sound = this.room > 0.4 ? 'cavern' : 'airPop',
      pan = 0;
    for (let i = 0; i < 38; i++) {
      const u = x + Math.floor(rand() * 13) - 6,
        v = y + Math.floor(rand() * 9) - 4,
        t = z + Math.floor(rand() * 13) - 6;
      if (w.getBlock(u, v, t) !== 0) continue;
      const roof = w.getBlock(u, v + 1, t),
        floor = w.getBlock(u, v - 1, t);
      let c = 0x847c70,
        dy = 0.035;
      if (isLava(floor)) {
        c = 0xff821b;
        dy = 1.2;
        sound = 'boil';
      } else if (roof === C.roots) {
        c = 0x88bfef;
        dy = -3;
        sound = 'airPop';
      } else if (isWater(floor)) sound = floor === SPRING_WATER ? 'cascade' : 'water';
      else if (LOG_KIND[roof]) sound = 'timber';
      else if (this.zone === 1) c = 0x9878be;
      else if (this.zone === 0 && rand() < 0.15) c = 0xa5ce5c;
      else if (SOLID[roof] && rand() < 0.03) {
        c = 0x634e3a;
        dy = -4;
        sound = 'break:stone';
      } else if (rand() < 0.9) continue;
      pan = (u - x) / 7;
      if (this.fx.length < 32) this.fx.push({ x: u + 0.5, y: v + 0.5, z: t + 0.5, c, dy, life: 2 });
    }
    if (this.cool <= 0) {
      s?.play(sound, 0.12 + this.room * 0.28, pan);
      this.cool = 4 + rand() * 11;
    }
  }
  steam(x, y, z) {
    if (this.g.camera.position.distanceTo({ x, y, z }) > 16) return;
    this.g.sounds?.play('fizzle', 0.32);
    for (let i = 0; i < 5 && this.fx.length < 32; i++)
      this.fx.push({ x: x + rand(), y: y + 1, z: z + rand(), dy: 1 + rand(), c: 0xadaba5, life: 0.8 });
  }
  update(dt, p, under) {
    const { world: w, sounds: s, graphics, scene } = this.g;
    if (!w.gen.caves) return;
    this.cool -= dt;
    if ((this.timer -= dt) <= 0) {
      this.timer = 0.27;
      this.sample(Math.floor(p.x), Math.floor(p.y), Math.floor(p.z));
    }
    const f = (this.fade += ((this.target || 0) - this.fade) * (1 - Math.exp(-dt * 2)));
    if (s) {
      s.cave = f;
      s.room = this.room || 0;
    }
    if (!under) {
      const u = graphics.u;
      const tint = this.color.setHex(colors[this.zone]);
      scene.fog.color.lerp(tint, f);
      u.kHorizon.value.lerp(tint, f * 0.99);
      u.kHaze.value *= 1 - f;
      u.kZenith.value.lerp(tint, f * 0.99);
      u.kSunVis.value *= 1 - f;
      u.kFogFar.value = scene.fog.far *= 1 - 0.55 * f;
      u.kFogNear.value = scene.fog.near *= 1 - 0.85 * f;
      if (!graphics.fancy) graphics.light.multiplyScalar(1 - 0.83 * f);
    }
    this.mesh.count = 0;
    this.fx = this.fx.filter((q) => {
      if ((q.life -= dt) <= 0 || Math.abs(q.x - p.x) > 14) return false;
      q.y += q.dy * dt;
      if (w.getBlock(Math.floor(q.x), Math.floor(q.y), Math.floor(q.z)) !== 0) {
        if (q.dy < 0) this.cube(q.x, q.y + 0.2, q.z, 0.19, 0.025, 0.19, q.c);
        return false;
      }
      this.cube(q.x + 0.06 * Math.sin(q.life * 4), q.y, q.z, 0.032, q.dy < 0 ? 0.11 : 0.032, 0.032, q.c);
      return true;
    });
    this.mesh.instanceMatrix.needsUpdate = true;
    if (this.mesh.instanceColor) this.mesh.instanceColor.needsUpdate = true;
  }
  dispose() {
    if (this.g.sounds) this.g.sounds.cave = 0;
    this.mesh.removeFromParent();
    this.mesh.geometry.dispose();
    this.mesh.material.dispose();
    this.mesh.dispose();
  }
}
