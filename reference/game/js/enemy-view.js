import * as T from 'three';
import { Particles } from './particles.js';
import { rules as R, species, swordsman, skeletons, bodyOf } from './enemy-config.js';
import { rig, pose } from './enemy-rig.js';
import { SNAPS, skeletonBoxes } from './skeleton-rig.js';
import { mulberry32 } from './noise.js';
import { Playback, Track } from './motion.js';
const color = new T.Color(),
  red = new T.Color(0xff3731),
  delta = new T.Vector3(),
  sphere = new T.Sphere(),
  projection = new T.Matrix4(),
  frustum = new T.Frustum();
const tau = Math.PI * 2;
const CROWD = R.limit + skeletons.limit; // сколько существ может быть рядом
// Для скелетов — атлас Blender, для остальных прежняя зернистая текстура.
function createBatch(game, skeleton = false) {
  const capacity = skeleton ? skeletons.limit * skeletonBoxes : R.limit * 64;
  const geom = new T.BoxGeometry(),
    colors = [];
  for (const shade of [0.78, 0.66, 1, 0.48, 0.91, 0.71]) for (let j = 0; j < 4; j++) colors.push(shade, shade, shade);
  geom.setAttribute('color', new T.Float32BufferAttribute(colors, 3));
  const rand = mulberry32(4951),
    pixels = new Uint8Array(8 * 8 * 4);
  for (let i = 0; i < pixels.length; i += 4) {
    const v = rand(),
      k = v < 0.1 ? 108 : v < 0.35 ? 166 : v < 0.7 ? 208 : 253;
    pixels.set([k, Math.min(255, k + rand() * 13), Math.min(255, k + (v < 0.2 ? 32 : 2)), 255], i);
  }
  const map = skeleton ? new T.TextureLoader().load(new URL('../models/skeleton.png', import.meta.url).href)
    : new T.DataTexture(pixels, 8, 8);
  const mat = new T.MeshBasicMaterial({ map, vertexColors: true });
  if (skeleton) {
    map.colorSpace = T.SRGBColorSpace;
    map.magFilter = map.minFilter = T.NearestFilter;
    map.generateMipmaps = false;
    geom.setAttribute('boneTile', new T.InstancedBufferAttribute(new Float32Array(capacity), 1).setUsage(T.DynamicDrawUsage));
    mat.userData.kubKey = '-skeleton';
    mat.userData.kubExtra = (shader) => {
      shader.vertexShader = shader.vertexShader
        .replace('#include <common>', '#include <common>\nattribute float boneTile;')
        .replace('#include <uv_vertex>', `#include <uv_vertex>
          vMapUv = ((vMapUv - 0.5) * 0.993 + 0.5 + vec2(mod(boneTile, 4.), 3. - floor(boneTile / 4.))) / 4.;`);
    };
  } else map.needsUpdate = true;
  game.graphics.patch(mat, 'entity');
  const batch = new T.InstancedMesh(geom, mat, capacity);
  batch.count = 0;
  batch.frustumCulled = false;
  batch.instanceMatrix.setUsage(T.DynamicDrawUsage);
  batch.setColorAt(0, red);
  batch.instanceColor.setUsage(T.DynamicDrawUsage);
  game.scene.add(batch);
  return batch;
}
// Мечи скелетов: та же модель, что в руке игрока. Освещена как кости — грани затенены по направлению.
function createBlades(game) {
  const model = new URL('../models/blunt_stone_sword.json', import.meta.url).href;
  const map = new T.TextureLoader().load(new URL('../models/blunt_stone_sword.png', import.meta.url).href);
  map.flipY = false;
  map.colorSpace = T.SRGBColorSpace;
  map.magFilter = T.NearestFilter;
  map.minFilter = T.NearestMipmapLinearFilter;
  const mat = new T.MeshBasicMaterial({ map, vertexColors: true });
  game.graphics.patch(mat, 'entity');
  const mesh = new T.InstancedMesh(new T.BufferGeometry(), mat, skeletons.limit);
  mesh.count = 0;
  mesh.frustumCulled = false;
  mesh.instanceMatrix.setUsage(T.DynamicDrawUsage);
  mesh.setColorAt(0, red);
  mesh.instanceColor.setUsage(T.DynamicDrawUsage);
  game.scene.add(mesh);
  const show = (geo) => {
    if (!mesh.parent) return geo.dispose(); // из мира уже вышли
    const { array } = geo.attributes.normal,
      shades = [];
    for (let i = 0; i < array.length; i += 3) {
      const [x, y, z] = array.subarray(i, i + 3);
      const k = x * x * (x > 0 ? 0.78 : 0.66) + y * y * (y > 0 ? 1 : 0.48) + z * z * (z > 0 ? 0.91 : 0.71);
      shades.push(k, k, k);
    }
    geo.setAttribute('color', new T.Float32BufferAttribute(shades, 3));
    mesh.geometry = geo.scale(16, 16, 16); // скелет собран в 1/16 блока
    mesh.userData.ready = true;
  };
  new T.BufferGeometryLoader().loadAsync(model).then(show, (err) => console.warn('blunt_stone_sword', err));
  return mesh;
}
// Узкий ореол в плоскости глазниц. Проверка глубины прячет его за стенами и затылком.
function createHalos(game) {
  const pixels = new Uint8Array(32 * 32 * 4);
  for (let i = 0; i < 1024; i++) {
    const r = Math.hypot(i % 32 - 15.5, Math.floor(i / 32) - 15.5) / 16;
    pixels.set([16, 225, 255, 255 * Math.max(0, 1 - r) ** 2.5], i * 4);
  }
  const map = new T.DataTexture(pixels, 32, 32);
  map.needsUpdate = true;
  const mat = new T.MeshBasicMaterial({ map, transparent: true, blending: T.AdditiveBlending, depthWrite: false });
  const mesh = new T.InstancedMesh(new T.PlaneGeometry(10, 7).translate(0, 0, 0.6), mat, skeletons.limit * 2);
  mesh.count = 0;
  mesh.frustumCulled = false;
  game.scene.add(mesh);
  return mesh;
}

export class EnemyView {
  constructor(game, welcome, sig) {
    this.game = game;
    this.list = new Map();
    this.t = 0;
    this.batch = createBatch(game);
    this.skeletons = createBatch(game, true);
    this.blades = createBlades(game);
    this.halos = createHalos(game);
    this.fx = new Particles({ scene: game.scene, max: R.particles, patch: (m) => game.graphics.patch(m, 'entity') });
    this.setting = document.getElementById('pause-difficulty');
    this.setting.disabled = !game.host;
    this.setting.value = welcome.difficulty;
    this.setting.addEventListener(
      'change',
      () => game.net.send({ type: 'difficulty', value: this.setting.value }),
      sig,
    );
    this.panel = game.sheepDebug.el;
    this.panel.style.maxHeight = '88vh';
    this.panel.style.overflowY = 'auto';
    this.panel.insertAdjacentHTML(
      'afterbegin',
      '<div class="sd-head"><b>Противники</b><span data-keys="{mobs}"></span></div><div class="sd-row enemies"></div><div class="sd-row overlays"></div><pre class="sd-info enemies-info"></pre>',
    );
    game.binds.fill(this.panel);
    this.info = this.panel.querySelector('.enemies-info');
    const action = (msg) => game.net.send({ type: 'enemyDebug', open: true, ...msg });
    for (const [spawn, c] of Object.entries(species)) {
      const b = document.createElement('button');
      b.textContent = c.name;
      b.disabled = !game.host;
      b.onclick = () => action({ spawn });
      this.panel.querySelector('.enemies').append(b);
    }
    this.playback = new Playback(); // время показа: снимки сервера приходят неровно
    this.flags = {};
    for (const [key, name] of Object.entries({
      boxes: 'Хитбоксы',
      paths: 'Путь',
      ranges: 'Обзор',
      peace: 'Без агрессии',
    })) {
      const el = document.createElement('label'),
        input = document.createElement('input');
      input.type = 'checkbox';
      input.style.width = 'auto';
      el.append(input, name);
      this.panel.querySelector('.overlays').append(el);
      this.flags[key] = input;
      if (key === 'peace') {
        input.disabled = !game.host;
        input.onchange = () => {
          this.pending = !input.checked;
          action({ aggressive: this.pending });
        };
      }
    }
    const geo = new T.BufferGeometry();
    geo.setAttribute('position', new T.BufferAttribute(new Float32Array(CROWD * 96 * 6), 3));
    geo.setAttribute('color', new T.BufferAttribute(new Float32Array(CROWD * 96 * 6), 3));
    this.lines = new T.LineSegments(
      geo,
      new T.LineBasicMaterial({ vertexColors: true, depthTest: false, transparent: true, opacity: 0.8 }),
    );
    this.lines.frustumCulled = false;
    this.lines.visible = false;
    game.scene.add(this.lines);
  }
  receive(packet) {
    const seen = new Set();
    const play = this.playback;
    play.receive(packet.t);
    for (const [id, kind, x, y, z, yaw, state, age, hp, target, fire, serial, fade, route] of packet.list) {
      seen.add(id);
      let m = this.list.get(id);
      if (!m) {
        const armed = kind === 'skeleton' && !!packet.armed?.includes(id);
        m = {
          id,
          kind,
          c: armed ? swordsman : species[kind],
          rig: rig(kind, id, armed),
          pos: new T.Vector3(x, y, z),
          track: new Track(),
          phase: 0,
          yaw,
          flash: 0,
          stride: 0,
          serial,
          next: this.t + Math.random() * 6,
          flame: 0,
        };
        this.list.set(id, m);
      }
      if (m.serial !== serial) {
        m.flash = 0.23;
        this.fx.emit('hit', x, y + bodyOf(m).h * 0.6, z, 4);
      }
      if (m.state !== state) {
        m.sound = m.posed = false;
        if (state === 'Rise') {
          m.snap = SNAPS.filter((k) => k * m.c.rise < age - 0.2).length;
          this.play(m, 'rise');
          this.fx.emit('dust', x, y + 0.2, z, 7);
        }
        if (state === 'Death') this.play(m, 'death');
        if (state === 'Attack' && m.rig.armed) this.play(m, 'swing');
        if (state === 'PrepareAttack') this.play(m, 'ready');
        if (state === 'Recovery' && kind === 'rustle') this.play(m, 'land');
      }
      Object.assign(m, { state, age, hp, target, fire, serial, fade, route, heading: yaw });
      m.track.push(packet.t, x, y, z, play.at);
    }
    for (const id of this.list.keys()) if (!seen.has(id)) this.list.delete(id);
    if (this.setting.value !== packet.difficulty) this.setting.value = packet.difficulty;
    if (this.pending === packet.aggressive) this.pending = undefined;
    if (this.pending === undefined) this.flags.peace.checked = !packet.aggressive;
    if (this.game.sheepDebug.open) {
      this.info.textContent = [
        'Активно: ' + packet.count + ' · ИИ ' + packet.ms + ' мс',
        ...[...this.list.values()].map(
          (m) =>
            '#' +
            m.id +
            ' ' +
            m.c.name +
            ' ' +
            m.hp +
            ' HP · ' +
            m.state +
            ' → ' +
            (m.target < 0 ? 'овца ' + -m.target : m.target ? 'игрок ' + m.target : '—'),
        ),
      ].join('\n');
    }
  }
  play(m, event) {
    const { camera, sounds } = this.game;
    delta.copy(m.pos).sub(camera.position);
    const gain = (1 - Math.min(1, delta.length() / R.soundRange)) ** 2 * (0.8 + Math.random() * 0.35);
    if (gain > 0.01) sounds?.play(m.kind + '_' + event, gain, delta.transformDirection(camera.matrixWorldInverse).x);
  }
  pick(ray, eye, dir, best) {
    let hit = null;
    for (const m of this.list.values()) {
      if (!m.hp) continue;
      const { x, y, z } = m.pos,
        { h, r } = bodyOf(m);
      const d = ray(eye, dir, x - r, y, z - r, x + r, y + h, z + r);
      if (d < best) {
        best = d;
        hit = { id: m.id, d };
      }
    }
    return hit;
  }
  update(dt) {
    const { camera, lightAtFn, world } = this.game;
    this.t += dt;
    this.playback.step(dt);
    camera.updateMatrixWorld();
    frustum.setFromProjectionMatrix(projection.multiplyMatrices(camera.projectionMatrix, camera.matrixWorldInverse));
    this.batch.count = this.skeletons.count = this.blades.count = this.halos.count = 0;
    this.n = 0;
    for (const m of this.list.values()) {
      const { pos, c, kind } = m;
      const x = pos.x,
        z = pos.z;
      m.track.read(this.playback.at, dt, pos);
      m.yaw += Math.atan2(Math.sin(m.heading - m.yaw), Math.cos(m.heading - m.yaw)) * (1 - Math.exp(-dt * 16));
      m.age += dt;
      m.flash = Math.max(0, m.flash - dt);
      const dist = camera.position.distanceTo(pos),
        travel = Math.hypot(pos.x - x, pos.z - z);
      const old = m.phase;
      m.phase += (travel * tau) / c.stride;
      if (dist < R.soundRange) {
        if (Math.floor(old / Math.PI) !== Math.floor(m.phase / Math.PI) && m.state !== 'Attack') this.play(m, 'step');
        // Кости, со стуком встающие на место
        while (m.state === 'Rise' && m.age >= SNAPS[m.snap] * c.rise) {
          m.snap++;
          this.play(m, 'bone');
        }
        if (m.hp && this.t > m.next && m.state !== 'Bones' && m.state !== 'Rise') {
          this.play(m, 'idle');
          m.next = this.t + R.quiet + Math.random() * R.quietExtra;
        }
        if (m.state === 'Attack' && !m.sound && m.age >= c.contact) {
          m.sound = true;
          this.play(m, m.rig.armed ? 'blade' : 'strike');
          if (kind === 'crag')
            for (let i = 0; i < 22; i++)
              this.fx.emit('dust', pos.x + Math.sin(i) * 1.45, pos.y + 0.14, pos.z + Math.cos(i) * 1.45, 2);
        }
      }
      if (this.game.sheepDebug.open) this.debug(m);
      sphere.center.copy(pos);
      sphere.center.y += c.h * 0.5;
      sphere.radius = c.h + 1;
      if (
        dist > R.render ||
        !frustum.intersectsSphere(sphere) ||
        !world.getChunk(Math.floor(pos.x / 16), Math.floor(pos.z / 16))
      )
        continue;
      if (m.fire && this.t > m.flame) {
        m.flame = this.t + 0.07;
        this.fx.emit('flame', pos.x, pos.y + Math.random() * c.h, pos.z, 3);
      }
      if (dist < R.strideRange || !m.posed || m.state === 'Death' || m.state === 'Rise') {
        pose(m, dt, this.t, travel / Math.max(0.001, dt));
        m.posed = true;
      } else {
        m.rig.root.position.copy(pos);
        m.rig.root.rotation.y = m.yaw;
        m.rig.root.scale.setScalar((1 - m.fade) / 16);
        m.rig.root.updateMatrixWorld(true);
      }
      const light = lightAtFn(pos.x, pos.y + c.h * 0.65, pos.z);
      const b = kind === 'skeleton' ? this.skeletons : this.batch;
      for (const part of m.rig.parts) {
        if (b === this.skeletons) {
          b.geometry.attributes.boneTile.setX(b.count, part.tile);
          if (part.glow && part.tile === 11 && m.rig.glow > 0) {
            const halos = this.halos;
            halos.setMatrixAt(halos.count, part.node.matrixWorld);
            halos.setColorAt(halos.count++, color.setScalar(m.rig.glow * (1.15 - 0.75 * Math.min(1, light.g))));
          }
        }
        color.copy(part.color);
        if (!part.glow) color.multiply(light);
        else if (m.rig.glow !== undefined) color.multiplyScalar(m.rig.glow); // глаза скелета гаснут и загораются
        if (m.flash > 0) color.lerp(red, m.flash * 3);
        b.setMatrixAt(b.count, part.node.matrixWorld);
        b.setColorAt(b.count++, color);
      }
      if (m.rig.blade && this.blades.userData.ready) {
        color.copy(light);
        if (m.flash > 0) color.lerp(red, m.flash * 3);
        this.blades.setMatrixAt(this.blades.count, m.rig.blade.matrixWorld);
        this.blades.setColorAt(this.blades.count++, color);
      }
    }
    this.lines.visible = this.n > 0;
    if (this.n) {
      const g = this.lines.geometry;
      g.setDrawRange(0, this.n);
      g.attributes.position.needsUpdate = g.attributes.color.needsUpdate = true;
    }
    for (const b of [this.batch, this.skeletons, this.blades, this.halos]) {
      if (!b.count) continue;
      b.instanceMatrix.needsUpdate = b.instanceColor.needsUpdate = true;
      if (b === this.skeletons) b.geometry.attributes.boneTile.needsUpdate = true;
    }
    this.fx.update(dt, camera, lightAtFn);
  }
  debug(m) {
    const { position: pos, color: col } = this.lines.geometry.attributes;
    const line = (a, b, c) => {
      color.setHex(c);
      for (const v of [a, b]) {
        pos.setXYZ(this.n, ...v);
        col.setXYZ(this.n++, color.r, color.g, color.b);
      }
    };
    const { x, y, z } = m.pos,
      { r, h } = bodyOf(m);
    if (this.flags.boxes.checked)
      for (const i of [-r, r])
        for (const j of [-r, r]) {
          line([x + i, y, z + j], [x + i, y + h, z + j], 0xff6843);
          for (const k of [y, y + h])
            line([x + i, k, z + j], i === j ? [x - i, k, z + j] : [x + i, k, z - j], 0xff6843);
        }
    if (this.flags.paths.checked) {
      let last = [x, y + 0.12, z];
      for (const q of m.route ?? []) {
        const v = [q.x, q.y + 0.12, q.z];
        line(last, v, 0x43ffa5);
        last = v;
      }
    }
    if (this.flags.ranges.checked) {
      // Груда костей видит только перед собой: рисуем её сектор обзора, у остальных — круг
      const lies = m.state === 'Bones',
        sight = lies ? skeletons.detect : m.c.sight,
        arc = lies ? (skeletons.fov * Math.PI) / 180 : tau;
      const at = (i) => {
        const a = m.yaw + (i / 48 - 0.5) * arc;
        return [x + sight * Math.sin(a), y + 0.18, z + sight * Math.cos(a)];
      };
      for (let i = 0; i < 48; i++) line(at(i), at(i + 1), 0xffd761);
      if (lies) for (const i of [0, 48]) line([x, y + 0.18, z], at(i), 0xffd761);
    }
  }
  dispose() {
    for (const mesh of [this.lines, this.batch, this.skeletons, this.blades, this.halos]) {
      mesh.removeFromParent();
      mesh.geometry.dispose();
      mesh.material.map?.dispose();
      mesh.material.dispose();
      mesh.dispose?.();
      this.game.graphics.unpatch(mesh.material);
    }
    this.game.graphics.unpatch(this.fx.material);
    this.fx.dispose();
    this.list.clear();
  }
}
