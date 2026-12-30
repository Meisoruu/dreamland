import * as T from 'three';
import { SOLID, GLASS, LEAF_KIND, LOG_KIND, isLiquid, PLANKS } from './blocks.js';
import { BIOMES } from './biomes.js';
import { goods } from './farm-data.js';
import { HEIGHT } from './config.js';
import { itemIcon } from './item-icons.js';
const mat = new T.Matrix4(),
  color = new T.Color(),
  end = new T.Color(),
  vec = new T.Vector3();
const wrap = (v, size) => v - Math.floor(v / size) * size;
export class Season {
  constructor(g, signal) {
    this.g = g;
    this.time = 0;
    this.rain = 0;
    this.frost = 0;        // 0 — идёт дождь, 1 — снег: по биому вокруг
    this.biome = BIOMES[0];
    this.weather = 1;
    this.clear = 0;
    this.cloud = 0;
    this.flash = 0;
    this.timer = 0;
    this.sound = 0;
    this.rainSound = 0;
    this.rainSide = 1;
    this.song = 0;
    this.lightning = 7;
    this.fires = new Map();
    this.roofs = new Map();
    this.eggs = [];
    this.bits = [];
    g.dom.hand.addEventListener('animationend', () => g.dom.hand.classList.remove('swing'), { signal });
    this.hud = document.getElementById('hunger');
    this.hud.innerHTML = '<i></i>'.repeat(10);
    this.mesh = new T.InstancedMesh(
      new T.BoxGeometry(),
      new T.MeshBasicMaterial({ transparent: true, opacity: 0.87, depthWrite: false }),
      1850,
    );
    this.mesh.count = 0;
    this.mesh.frustumCulled = false;
    this.mesh.instanceMatrix.setUsage(T.DynamicDrawUsage);
    g.scene.add(this.mesh);
    signal.addEventListener('abort', () => {
      this.mesh.removeFromParent();
      this.mesh.geometry.dispose();
      this.mesh.material.dispose();
      this.mesh.dispose();
      this.hud.hidden = true;
      g.dom.hand.classList.remove('snack', 'swing');
      document.body.classList.remove('fed');
    });
  }
  message(m) {
    const g = this.g;
    if (m.type === 'egg') {
      this.eggs.push(m);
      return;
    }
    if (m.type === 'season') {
      this.weather = m.weather;
      this.on = m.on;
      g.player.hungry = m.on && m.n < 16;
      g.player.exhausted = m.on && m.n <= 5;
      this.hud.classList.toggle('starving', m.n <= 5);
      document.body.classList.toggle('fed', m.on);
      for (let i = 0; i < 10; i++)
        this.hud.children[i].style.setProperty('--fill', Math.max(0, Math.min(2, m.n - i * 2)) * 50 + '%');
      return;
    }
    const [x, y, z] = m.p;
    if (m.type === 'roast') {
      if (m.id) this.fires.set(m.p.join(','), m);
      else this.fires.delete(m.p.join(','));
      return;
    }
    if (Math.hypot(x - g.player.pos.x, y - g.player.pos.y, z - g.player.pos.z) > 22) return;
    if (m.name === 'shell') {
      g.campfx.emit('dust', x + 0.5, y + 1, z + 0.5, 5);
      for (let i = 0; i < 8; i++)
        this.bits.push({ x: x + Math.random(), y: y + 1, z: z + Math.random(), t: 0, c: '#ffefd3' });
    } else g.campfx.emit(m.name === 'water' ? 'drop' : 'dust', x + 0.5, y + 0.82, z + 0.5, 5);
    if (['grow', 'hoe', 'water'].includes(m.name)) g.sounds?.play(m.name, 0.6);
    if (m.name === 'love')
      for (let i = 0; i < 4; i++)
        this.bits.push({ x: x + Math.random(), y: y + 1, z: z + Math.random(), t: 0, c: '#f24756', heart: true });
  }
  swing(item) {
    const el = this.g.dom.hand;
    this.g.me.swing(item, true);
    this.g.dom.handImg.src = itemIcon(item, 128);
    el.classList.remove('swing');
    void el.offsetWidth;
    el.classList.add('swing');
  }
  eat(dt, on, id) {
    const g = this.g,
      slot = g.selected,
      send = (op) => g.net.send({ type: 'farm', op, slot });
    if (this.meal && (!on || this.meal.slot !== slot || id !== this.meal.id)) {
      if (!this.meal.done) send('cancel');
      this.meal = null;
      g.dom.hand.classList.remove('snack');
    }
    if (!on) return;
    if (!this.meal) {
      this.meal = { id, slot, t: 0, next: 0.2 };
      send('eat');
      g.dom.handImg.src = itemIcon(id, 128);
      g.dom.hand.classList.remove('swing');
      g.dom.hand.classList.add('snack');
    }
    const m = this.meal;
    if (m.done) return;
    m.t += dt;
    if (m.t >= m.next) {
      m.next += 0.38;
      g.sounds?.play(id === 'milk' ? 'drink' : ['apple', 'carrot', 'salad'].includes(id) ? 'crunch' : 'chew', 0.65);
      vec.copy(g.view.look).multiplyScalar(0.54).add(g.view.eye); // крошки — у рта в любом виде
      for (let i = 0; i < 4; i++)
        this.bits.push({
          x: vec.x + Math.random() * 0.1,
          y: vec.y - 0.09,
          z: vec.z + Math.random() * 0.1,
          c: goods[id][3],
          t: 0,
        });
    }
    if (m.t >= 1.35) {
      send('finish');
      m.done = true;
      g.dom.hand.classList.remove('snack');
    }
  }
  cover(c) {
    return (c * (1 - this.cloud) + this.cloud) * (1 - this.clear);
  }
  sky(s) {
    return s && (this.cloud > 0.005 || this.clear > 0.005)
      ? { ...s, cover: { mode: 'fixed', value: this.cover(s.cover.value), t0: 0, from: null } }
      : s;
  }
  box(x, y, z, w, h, d, c, angle = 0) {
    const mesh = this.mesh;
    if (mesh.count >= 1850) return;
    mat.makeRotationZ(angle);
    mat.scale(vec.set(w, h, d));
    mat.setPosition(x, y, z);
    mesh.setMatrixAt(mesh.count, mat);
    mesh.setColorAt(mesh.count++, typeof c === 'object' ? c : color.set(c));
  }
  roof(x, z) {
    x = Math.floor(x);
    z = Math.floor(z);
    const k = x + z * 131072;
    if (!this.roofs.has(k)) {
      let h = HEIGHT - 1;
      for (; h > 0; h--) {
        let b = this.g.world.getBlock(x, h, z);
        if (SOLID[b] || b === GLASS || isLiquid(b)) break;
      }
      this.roofs.set(k, h + 1);
    }
    return this.roofs.get(k);
  }
  update(dt) {
    const g = this.g,
      c = g.camera.position;
    this.hud.hidden = !this.on || g.state !== 'playing';
    this.mesh.count = 0;
    this.time += dt;
    const t = this.time;
    const k = 1 - Math.exp(-dt * 0.65);
    this.clear += ((this.weather === 0 ? 1 : 0) - this.clear) * k;
    this.cloud += ([0, 0, 0.65, 0.77, 0.89, 0.98][this.weather] - this.cloud) * k;
    this.rain += ([0, 0, 0, 0.28, 0.78, 1][this.weather] - this.rain) * k;
    this.timer -= dt;
    if (this.timer <= 0) {
      this.timer = 0.6;
      this.roofs.clear();
      this.biome = BIOMES[g.world.gen.column(Math.floor(c.x), Math.floor(c.z)).biome];
    }
    this.frost += ((this.biome.cold ? 1 : 0) - this.frost) * k;
    const wet = this.rain,
      night = g.time > g.dayLength / 2;
    const volume = g.settings.ambient ?? 0.65,
      quality = g.settings.rain ?? 1;
    const under = this.roof(c.x, c.z) > c.y;
    this.flash *= Math.exp(-dt * 10);
    if (this.weather === 5 && (this.lightning -= dt) < 0) {
      this.lightning = 5 + Math.random() * 12;
      const distance = 85 + Math.random() * 695;
      this.flash = 1.6 - distance / 900;
      this.delay = distance / 343;
    }
    const ambient = (id, v, pan = 0) => g.sounds?.play(id, v * volume * (under ? 0.4 : 1), pan);
    if (this.delay > 0 && (this.delay -= dt) <= 0) ambient('thunder', 1.5);
    // Фрагменты дождя длятся 1,28 с, из них 0,56 с занимает плавный переход.
    if (wet <= 0.04) this.rainSound = 0;
    else if ((this.rainSound -= dt) <= 0) {
      this.rainSound += 0.72;
      this.rainSide *= -1;
      const roof = under && g.world.getBlock(Math.floor(c.x), this.roof(c.x, c.z) - 1, Math.floor(c.z));
      const level = under && !LOG_KIND[roof] && roof !== PLANKS ? 0.72 : 1;
      if (this.frost < 0.95) ambient(under ? 'rainWood' : 'rain', wet * level * (1 - this.frost), this.rainSide * (0.18 + Math.random() * 0.18));
    }
    if ((this.sound -= dt) < 0) {
      this.sound = 0.27 + Math.random() * 0.13;
      if (this.cloud > 0.45) ambient('wind', (0.42 - 0.24 * wet * (1 - this.frost)) * this.cloud);
    }
    if ((this.song -= dt) < 0) {
      this.song = 3 + Math.random() * 6;
      if (wet < 0.4 && this.biome.songs) ambient(night ? 'cricket' : g.time < 150 ? 'bird' : 'wind', 0.44);
    }
    const n = wet * quality * (g.isTouch ? 440 : 1280);
    for (let i = 0; i < n; i++) {
      const snow = (i * 0.618) % 1 < this.frost; // на границе холода — дождь пополам со снегом
      const x = c.x + wrap(i * 7.372 - c.x + 10 + (snow ? Math.sin(t * 0.9 + i) * 0.45 : 0), 20) - 10,
        z = c.z + wrap(i * 11.1943 - c.z + 10 + (snow ? Math.cos(t * 0.7 + i * 1.7) * 0.45 : 0), 20) - 10;
      if (snow) {
        const y = c.y + wrap(i * 2.092 - t * (1.3 + (i % 5) * 0.22) - c.y, 13) - 5, s = 0.035 + (i % 4) * 0.011;
        if (y > this.roof(x, z)) this.box(x, y, z, s, s, s, 0xf4f9ff, t + i);
        continue;
      }
      const y = c.y + wrap(i * 2.092 - t * (13 + (i % 7)) - c.y, 13) - 5;
      const h = this.roof(x, z);
      if (y <= h + 0.2) {
        if (y > h - 0.18) this.box(x, h + 0.03, z, 0.067, 0.048, 0.067, 0xb1e0ef);
        continue;
      }
      this.box(x, y, z, 0.014, 0.22 + wet * 0.21, 0.014, 0x99bdd4, -0.14);
    }
    if (wet < 0.25 && !this.biome.cold)
      for (let i = 0; i < (g.isTouch ? 21 : 55); i++) {
        const x = c.x + wrap(i * 4.544 - c.x + 9, 18) - 9 + Math.sin(t * 0.8 + i),
          z = c.z + wrap(i * 7.73 - c.z + 9, 18) - 9 + Math.cos(t * 0.7 + i);
        const h = this.roof(x, z),
          b = g.world.getBlock(Math.floor(x), h - 1, Math.floor(z));
        if (h > c.y + 3 || h < c.y - 4) continue;
        const y = h + 1 + 0.47 * Math.sin(i + t);
        if (night) {
          if ((isLiquid(b) || LEAF_KIND[b] || i % 6 === 0) && Math.sin(t * 2 + i) > -0.4)
            this.box(x, y, z, 0.037, 0.037, 0.037, 0xffef82);
        } else if (i % 8 === 0) {
          for (let side = -1; side <= 1; side += 2)
            this.box(
              x + side * 0.037,
              y,
              z,
              0.08,
              0.013,
              0.106,
              i % 3 ? 0xffab3a : 0x87bdff,
              side * Math.sin(17 * t) * 0.94,
            );
        } else this.box(x, y, z, 0.013, 0.013, 0.013, 0xfde8a6);
      }
    for (const [key, m] of this.fires) {
      const [x, y, z] = m.p;
      if (g.world.getBlock(x, y, z) < 0) {
        this.fires.delete(key);
        continue;
      }
      if (Math.hypot(x - c.x, y - c.y, z - c.z) > 24) continue;
      color.set(goods[m.id][3]).lerp(end.set(0x85421e), Math.min(1, m.t / 14));
      this.box(x + 0.5, y + 0.55, z + 0.5, 0.48, 0.14, 0.32, color);
      for (let i = -1; i <= 1; i++) this.box(x + 0.5 + i * 0.13, y + 0.625, z + 0.5, 0.04, 0.02, 0.28, 0x633a25);
      if (Math.random() < dt * 3) {
        g.campfx.emit('steam', x + 0.5, y + 0.75, z + 0.5, 1);
        ambient('sizzle', 0.38);
      }
    }
    for (let i = this.eggs.length - 1; i >= 0; i--) {
      const a = this.eggs[i];
      a.t += dt;
      a.vy -= 16 * dt;
      a.x += a.vx * dt;
      a.y += a.vy * dt;
      a.z += a.vz * dt;
      if (a.t > 4 || SOLID[g.world.getBlock(Math.floor(a.x), Math.floor(a.y), Math.floor(a.z))]) this.eggs.splice(i, 1);
      else this.box(a.x, a.y, a.z, 0.15, 0.21, 0.15, 0xfff0cc, t * 9);
    }
    for (let i = this.bits.length - 1; i >= 0; i--) {
      const a = this.bits[i];
      a.t += dt;
      if (a.t > (a.heart ? 0.95 : 0.48)) {
        this.bits.splice(i, 1);
        continue;
      }
      if (a.heart) {
        for (const s of [-1, 1]) this.box(a.x + s * 0.04, a.y + a.t, a.z, 0.09, 0.16, 0.08, a.c, -s * 0.65);
      } else this.box(a.x, a.y - a.t * a.t * 1.8, a.z, 0.022, 0.017, 0.024, a.c);
    }
    this.mesh.visible = this.mesh.count > 0;
    if (this.mesh.visible) {
      this.mesh.instanceMatrix.needsUpdate = true;
      this.mesh.instanceColor.needsUpdate = true;
    }
  }
}
