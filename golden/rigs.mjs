// Модели мобов в движении: место каждой коробки у врагов, скелетов, коров, кур и овец, цвета, рисунки, частицы и погода.
//   node golden/rigs.mjs reference
import { createHash } from 'node:crypto';
import * as T from '../reference/node_modules/three/build/three.module.js';
import { mulberry32, saveJson, use } from './lib.mjs';

// Картинки рисуются прямоугольниками по точке: холст — массив точек
const sheets = [];
class Sheet {
  width = 0; height = 0;
  constructor() { sheets.push(this); }
  getContext() {
    const c = this;
    return {
      fillStyle: '',
      fillRect(x0, y0, w, h) {
        c.pixels ??= new Uint8Array(c.width * c.height * 4);
        const rgb = this.fillStyle.match(/\d+/g).map(Number);
        for (let y = y0; y < y0 + h; y++) for (let x = x0; x < x0 + w; x++) c.pixels.set([...rgb, 255], (y * c.width + x) * 4);
      },
    };
  }
}
globalThis.document = { createElement: () => new Sheet() };
const hash = (c) => createHash('sha256').update(c.pixels).digest('hex');

const int = (v) => Math.round(v * 1e4) || 0;
const rows = (e) => [0, 4, 8, 12, 1, 5, 9, 13, 2, 6, 10, 14].map((k) => int(e[k]));
const out = {};

// --- Враги и скелеты ---
{
  const { rig, pose } = await use('enemy-rig.js'), { species, swordsman } = await use('enemy-config.js');
  const { SNAPS } = await use('skeleton-rig.js');
  out.snaps = SNAPS;
  const calm = ['Idle', 'Wander', 'Alert', 'Chase', 'PrepareAttack', 'Attack', 'Recovery', 'Hurt'];
  out.foes = [['dusk', 4, false], ['dusk', 7, false], ['rustle', 3, false], ['crag', 6, false], ['crag', 9, false], ['skeleton', 11, false], ['skeleton', 12, true]].map(([kind, id, armed]) => {
    const r = mulberry32(id * 31 + 5), c = armed ? swordsman : species[kind], bones = kind === 'skeleton';
    const m = { id, kind, c, rig: rig(kind, id, armed), pos: new T.Vector3(3, 20, -5), phase: 0, yaw: 0.4, flash: 0, stride: 0, state: bones ? 'Bones' : 'Idle', age: 0, fade: 0, target: 0 };
    const parts = m.rig.parts.map((p) => [p.color.r, p.color.g, p.color.b].map(int).concat(p.glow ? 1 : 0, p.tile ?? -1));
    const steps = [];
    let t = 50 + id, plan = bones ? [['Bones', 0.3], ['Rise', c.rise]] : [], left = 0.2;
    for (let k = 0; k < 900; k++) {
      const dt = 0.008 + r() * 0.012;
      t += dt;
      m.age += dt;
      left -= dt;
      if (left <= 0) {
        const last = k > 780 && m.state !== 'Death';
        const [state, time] = plan.shift() ?? (last ? ['Death', 9] : [calm[Math.floor(r() * calm.length)], 0.15 + r() * 0.9]);
        if (m.state !== 'Death') { m.state = state; m.age = 0; left = time; m.target = r() < 0.5 ? 1 : 0; if (r() < 0.3) m.flash = 0.23; }
      }
      m.flash = Math.max(0, m.flash - dt);
      if (m.state === 'Death') m.fade = Math.min(1, m.age / 1.6);
      const still = ['Bones', 'Rise', 'Death'].includes(m.state), speed = still ? 0 : r() < 0.98 && k % 200 < 140 ? c.run * 0.8 : 0;
      m.pos.x += Math.sin(m.yaw) * speed * dt;
      m.pos.z += Math.cos(m.yaw) * speed * dt;
      m.phase += speed * dt * Math.PI * 2 / c.stride;
      if (!still) m.yaw += (r() - 0.5) * 0.1;
      pose(m, dt, t, speed);
      const step = [dt, t, m.pos.x, m.pos.y, m.pos.z, m.yaw, m.phase, m.flash, m.state, m.age, m.fade, m.target, speed];
      const keep = k % 45 === 44 || (m.state === 'Attack' && k % 9 === 0) || (m.state === 'Rise' && k % 24 === 0);
      if (keep) step.push(m.rig.parts.flatMap((p) => rows(p.node.matrixWorld.elements)), m.rig.glow ?? -1, m.rig.blade ? rows(m.rig.blade.matrixWorld.elements) : null);
      steps.push(step);
    }
    return { kind, id, armed, parts, steps };
  });
}

// --- Коровы и куры ---
const scene = { add() {} };
{
  const { StockView } = await use('stock-view.js'), r = mulberry32(77), v = new StockView(scene, () => {}), light = new T.Color(0.9, 0.8, 0.7);
  const states = ['idle', 'eat', 'yawn', 'stretch', 'alert', 'walk'], clips = ['idle', 'walk', 'crouch', 'joy_hop', 'sleep'];
  const list = Array.from({ length: 10 }, (_, id) => ({ id: id + 1, kind: 1 + id % 2, young: id % 5 === 0 ? 15 : id % 5 === 1 ? 6 : 0, coat: id * 3 + 1, headPitch: 0.1, headYaw: 0, flash: 0, dead: false, falling: false, sleep: 0, stateName: 'idle', clipName: 'idle', clipStart: 90, yaw: id, pos: new T.Vector3(id, 5, -id), seg: { speed: 0 } }));
  out.stock = [];
  let t = 100;
  for (let k = 0; k < 400; k++) {
    const dt = 0.01 + r() * 0.01, s = list[k % list.length];
    t += dt;
    if (r() < 0.6) {
      s.stateName = states[Math.floor(r() * states.length)]; s.clipName = clips[Math.floor(r() * clips.length)]; s.clipStart = t - r();
      s.sleep = s.clipName === 'sleep' ? 1 : 0; s.seg.speed = r() < 0.4 ? 1 : 0; s.falling = r() < 0.2; s.dead = r() < 0.1; s.flash = r() < 0.2 ? 0.3 : 0;
      s.headYaw = r() - 0.5; s.headPitch = r() * 0.6 - 0.3; s.yaw += r() - 0.5;
    }
    const dist = r() < 0.2 ? 40 : 10;
    v.mesh.count = 0;
    v.draw(s, t, light, dist, dt * 5);
    const n = v.mesh.count, a = v.mesh.instanceMatrix.array, c = v.mesh.instanceColor.array;
    const step = [s.id, t, dt * 5, dist, s.kind, s.young, s.coat, s.headPitch, s.headYaw, s.flash, s.dead, s.falling, s.sleep, s.stateName, s.clipName, s.clipStart, s.yaw, s.pos.x, s.pos.y, s.pos.z, s.seg.speed, n];
    step.push(k % 8 === 0 || k < 20 ? Array.from({ length: n }, (_, i) => rows(a.subarray(i * 16, i * 16 + 16)).concat([0, 1, 2].map((j) => int(c[i * 3 + j])))).flat() : null);
    out.stock.push(step);
  }
}

// --- Овцы: от сообщений сервера до мест частей ---
{
  const { SheepView } = await use('sheep-view.js'), { SHEEP_CLIPS, CLIP_INDEX } = await use('sheep-clips.js');
  Math.random = () => 0.5;
  const r = mulberry32(78), v = new SheepView({ scene });
  out.sheepSheets = sheets.slice(0, 2).map(hash);
  out.meshes = [...v.meshes.values()].map((m) => ({ key: m.key, at: [...m.geo.attributes.position.array], uv: [...m.geo.attributes.uv.array], color: [...m.geo.attributes.color.array], index: [...m.geo.index.array] }));
  const camera = new T.PerspectiveCamera(75, 16 / 9, 0.05, 500);
  camera.position.set(0, 4, 9);
  camera.lookAt(0, 1, 0);
  camera.updateMatrixWorld();
  const look = { x: 1, y: 0.5, z: 5 };
  v.lookPos = (id) => id === 1 ? look : null;
  const names = Object.keys(CLIP_INDEX).filter((n) => SHEEP_CLIPS[n]?.layer !== 'upper' && !/^upper/.test(n));
  const light = new T.Color(1, 1, 1);
  let clock = 500, t0 = clock;
  const pack = (id) => {
    const far = id === 4 ? -40 : 0, x = (r() - 0.5) * 6, z = (r() - 0.5) * 6 + far, name = names[Math.floor(r() * names.length)], go = r() < 0.5;
    const flags = (id === 2 ? 1 | (r() < 0.5 ? 2 : 0) : 0) | (id === 3 ? 9 << 4 : 0) | (id * 5 << 8);
    return [id, Math.floor(r() * 8), CLIP_INDEX[name], Math.round((clock - r() * 0.2) * 100) / 100, x, 0, z, r() * 6 - 3, go ? x + r() * 4 - 2 : x, go ? z + r() * 4 - 2 : z, clock, go ? 0.8 + r() * 3 : 0, Math.floor(r() * 7), flags, r() < 0.4 ? 1 : 0];
  };
  out.sheep = [];
  for (let k = 0; k < 1500; k++) {
    const dt = 0.01 + r() * 0.012;
    let sent = null, hurt = 0, died = 0;
    if (k === 0) sent = [1, 2, 3, 4].map(pack);
    else if (r() < 0.02) sent = [pack(1 + Math.floor(r() * 4))];
    if (sent) v.upsert(sent);
    if (r() < 0.004) { hurt = 1 + Math.floor(r() * 4); v.list.get(hurt) && (v.list.get(hurt).flash = 0.35); }
    if (k === 1300) { died = 1; v.remove(1, clock); }
    clock += dt;
    v.update(dt, camera, () => light, clock);
    const step = [dt, clock, sent, hurt, died];
    if (k % 60 === 59) {
      step.push([...v.meshes.values()].map((m) => {
        const a = m.mesh.instanceMatrix.array, c = m.mesh.instanceColor.array;
        return Array.from({ length: m.n }, (_, i) => [...rows(a.subarray(i * 16, i * 16 + 16)), ...[0, 1, 2].map((j) => int(c[i * 3 + j]))]);
      }), v.particles.alive);
    }
    out.sheep.push(step);
  }
}

// --- Частицы ---
{
  const P = await use('particles.js'), r = mulberry32(79);
  const v = new P.Particles({ scene, max: 64 }), camera = new T.PerspectiveCamera();
  out.sprites = hash(sheets.at(-1));
  camera.position.set(1, 2, 3);
  camera.rotation.set(-0.3, 0.7, 0, 'YXZ');
  camera.updateMatrixWorld();
  v.setWind(3, -2);
  Math.random = mulberry32(80); // three.js сам берёт случайные числа, пока создаёт предметы
  const kinds = Object.keys(P.PARTICLE_KINDS), light = new T.Color(0.5, 0.6, 0.7), blocked = (x, y, z) => y < -2 || x > 12;
  out.particles = { kinds, steps: [] };
  for (let k = 0; k < 900; k++) {
    const dt = 0.01 + r() * 0.02, puffs = [];
    if (r() < 0.12) puffs.push([kinds[Math.floor(r() * kinds.length)], r() * 10 - 5, r() * 4, r() * 10 - 5, 1 + Math.floor(r() * 4)]);
    for (const p of puffs) v.emit(...p);
    v.update(dt, camera, () => light, blocked);
    const step = [dt, puffs, v.alive];
    if (k % 25 === 0) {
      const a = v.mesh.instanceMatrix.array, c = v.mesh.instanceColor.array;
      step.push(Array.from({ length: v.alive }, (_, i) => [...rows(a.subarray(i * 16, i * 16 + 16)), ...[0, 1, 2].map((j) => int(c[i * 3 + j])), v.sprite.array[i]]));
    }
    out.particles.steps.push(step);
  }
}
saveJson('rigs.json.gz', out);
