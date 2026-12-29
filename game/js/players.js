// Другие игроки: фигурки из кубов, плавное движение (интерполяция), ники над головой.
// Всё, что приходит по сети, недоверенное: числа проверены в net.js, ник — только textContent.

import * as THREE from 'three';
import { Gesture } from './gesture.js';
import { Avatar } from './avatar.js';
import { HeldGlow, itemLight } from './hand-light.js';
import { cleanWorn } from './gear.js';
import { skinCanvas, nickColor, decodeSkin } from './skin.js';

const NAME_Y = 2.1;
const NAME_CROUCH = 0.3;  // в приседе ник ниже (рост 1.5 вместо 1.8)
const CROUCH_RATE = 30;   // 1/с: поза приседа догоняет флаг из сети (≈0.1 с, как глаза у своего игрока)
const DRINK_RATE = 12;    // 1/с: рука поднимается ко рту и опускается за ≈0.25 с
const FLOW_RATE = 5;      // 1/с: плащ откидывается на бегу и опускается
const CLIMB_IN = 26, CLIMB_OUT = 9; // 1/с: руки взлетают к краю быстро, опускаются плавно
const EDGE_RATE = 20;     // 1/с: высота края от других игроков приходит рывками
const NAME_RANGE = 64;
const angleDelta = (a, b) => Math.atan2(Math.sin(b - a), Math.cos(b - a));

const HURT_TINT = new THREE.Color(1, 0.45, 0.45);
const pillow = new THREE.Vector3();

// Фигурка: модель, шаги, поза, предмет в руке — одно и то же у других игроков и у своего в третьем лице
const figure = (avatar, { yaw = 0, pitch = 0, item = null, crouch = false } = {}) => ({
  avatar, item, yaw, pitch, body: yaw, phase: 0, gesture: new Gesture(),
  crouch: crouch ? 1 : 0, tCrouch: crouch ? 1 : 0, // присед: сейчас (0…1) и куда идёт
  act: null, drink: 0,                             // что делает ('drink' | null) и поза питья сейчас (0…1)
  tClimb: false, climb: 0, tEdge: 0, edge: 0,      // лезет на уступ: поза (0…1) и на сколько блоков край выше ног
});

// Кадр анимации. Место модели (avatar.root), yaw и pitch уже новые; speed — скорость по земле, items — предметы в руке
function animate(p, dt, speed, items) {
  const ease = (rate) => (dt ? 1 - Math.exp(-dt * rate) : 0);
  p.phase += dt * speed * 2.2;
  if (p.flash > 0) {
    p.flash -= dt;
    for (const m of p.avatar.skinMats) m.color.multiply(HURT_TINT);
  }
  p.crouch += (p.tCrouch - p.crouch) * ease(CROUCH_RATE);
  if (Math.abs(p.tCrouch - p.crouch) < 1e-3) p.crouch = p.tCrouch;
  const drinking = p.act === 'drink' ? 1 : 0;
  p.drink += (drinking - p.drink) * ease(DRINK_RATE);
  if (Math.abs(drinking - p.drink) < 1e-3) p.drink = drinking;
  if (p.climb < 0.05) p.edge = p.tEdge;
  p.edge += (p.tEdge - p.edge) * ease(EDGE_RATE);
  p.climb += (Number(p.tClimb) - p.climb) * ease(p.tClimb ? CLIMB_IN : CLIMB_OUT);
  if (!p.tClimb && p.climb < 1e-3) p.climb = 0;
  p.avatar.flow += (Math.min(1, speed / 5) - p.avatar.flow) * ease(FLOW_RATE);
  const g = p.gesture;
  const id = g.update(dt, p.item);
  const tool = items?.tools.models.get(id);
  if (id !== p.shown || tool !== p.tool) {
    p.mesh?.material.dispose();
    p.avatar.hand.clear();
    p.mesh = id && items?.handMesh(id);
    if (p.mesh) p.avatar.hand.add(p.mesh);
    p.avatar.hand.rotation.y = tool ? -0.3 : 0; // инструмент — не ребром к тем, кто сзади
    p.shown = id;
    p.tool = tool;
  }
  if (p.mesh) itemLight(p.mesh.material.color, p.avatar.baseMat.color, id);
  const delta = angleDelta(p.body, p.yaw);
  const look = THREE.MathUtils.clamp(delta * Math.exp(-dt * (speed > 0.2 ? 9 : 2)), -1.12, 1.12);
  p.body = p.yaw - look;
  p.avatar.pose(p.body, p.pitch, Math.sin(p.phase) * Math.min(1, speed / 4) * 0.8, p.crouch, p.drink, look, g.reach, g.wind, p.climb, p.edge);
}

export class RemotePlayers {
  constructor(scene, nameLayer) {
    this.scene = scene;
    this.nameLayer = nameLayer;
    this.list = new Map(); // id → игрок
    this.tmp = new THREE.Vector3();
    this.light = 1;
    // Графика (этап 11): материалам модели — тот же туман неба, что у мира; при удалении — отпустить
    this.decorate = null;   // (avatar) => void
    this.undecorate = null; // (avatar) => void
  }

  get count() {
    return this.list.size;
  }

  add({ id, nick, x, y, z, yaw, pitch, item = null, worn = null, crouch = false, poison = false }) {
    if (this.list.has(id)) this.remove(id);
    const avatar = new Avatar(skinCanvas(nickColor(nick)), false);
    avatar.setLight(this.light);
    avatar.wear(cleanWorn(worn));
    this.decorate?.(avatar);
    const tag = document.createElement('div');
    tag.className = 'nametag';
    tag.textContent = nick;
    tag.hidden = true;
    this.nameLayer.append(tag);
    this.scene.add(avatar.root);
    this.list.set(id, {
      ...figure(avatar, { yaw, pitch, item, crouch }), tag, nick,
      pos: new THREE.Vector3(x, y, z), target: new THREE.Vector3(x, y, z), tYaw: yaw, tPitch: pitch,
      dim: null, // присел — ник полупрозрачный
      // Отравлен: пузырьки над головой пускает игра, bubbleT — до следующего
      poison: poison === true, bubbleT: 0,
      glow: new HeldGlow(), // свет от предмета в руке (игра показывает его на блоках вокруг)
    });
  }

  // Свой скин другого игрока (сообщение skin); битый — остаётся обычный вид
  async setSkin(id, data) {
    const p = this.list.get(id);
    const skin = p && await decodeSkin(data);
    if (skin && this.list.get(id) === p) p.avatar.setSkin(skin.canvas, skin.slim);
  }

  // Другой игрок надел или снял снаряжение (сообщение worn)
  setWorn(id, list) {
    this.list.get(id)?.avatar.wear(list);
  }

  // Другой игрок отравлен / выздоровел (сообщение fx)
  setPoison(id, on) {
    const p = this.list.get(id);
    if (p) p.poison = on === true;
  }

  // Другой игрок пьёт ('drink' — рука у рта) или перестал (null) — сообщение act
  setAct(id, a) {
    const p = this.list.get(id);
    if (p) p.act = a === 'drink' ? 'drink' : null;
  }

  // pose: 1 — присел, 2 и больше — лезет на уступ (см. climbPose в climb.js)
  move(id, x, y, z, yaw, pitch, pose = 0) {
    const p = this.list.get(id);
    if (!p) return;
    p.target.set(x, y, z);
    p.tYaw = yaw;
    p.tPitch = pitch;
    p.tCrouch = pose === 1 ? 1 : 0;
    p.tClimb = pose >= 2;
    if (p.tClimb) p.tEdge = pose - 2;
  }

  remove(id) {
    const p = this.list.get(id);
    if (!p) return;
    p.tag.remove();
    p.mesh?.material.dispose();
    this.undecorate?.(p.avatar);
    p.avatar.dispose();
    this.list.delete(id);
  }

  clear() {
    for (const id of [...this.list.keys()]) this.remove(id);
  }

  // По игроку попали — модель коротко краснеет
  flash(id) {
    const p = this.list.get(id);
    if (p) p.flash = 0.35;
  }

  setLight(k) {
    this.light = k;
    for (const p of this.list.values()) p.avatar.setLight(k);
  }

  // Плавно догоняем присланные позиции (20 раз в секунду), анимируем шаги, ставим ники
  update(dt, camera) {
    const k = dt ? 1 - Math.exp(-dt * 15) : 0;
    const kc = dt ? 1 - Math.exp(-dt * CROUCH_RATE) : 0;
    const w = window.innerWidth, h = window.innerHeight;
    for (const p of this.list.values()) {
      const px = p.pos.x, pz = p.pos.z;
      p.pos.lerp(p.target, k);
      p.yaw += angleDelta(p.yaw, p.tYaw) * k;
      p.pitch += (p.tPitch - p.pitch) * k;
      const speed = dt ? Math.hypot(p.pos.x - px, p.pos.z - pz) / dt : 0;
      p.avatar.root.position.copy(p.pos);
      animate(p, dt, speed, this.items);
      if(p.bed)p.lastBed=p.bed;
      p.lie=(p.lie||0)+((p.bed?1:0)-(p.lie||0))*kc;
      const root=p.avatar.root;
      if(p.lie>.001&&p.lastBed){
        const [,x,y,z,d]=p.lastBed, angle=-d*Math.PI/2;
        pillow.set(x+.5+Math.sin(angle)*1.28,y+.86,z+.5+Math.cos(angle)*1.28);
        root.position.lerp(pillow,p.lie);root.rotation.set(-Math.PI/2*p.lie,angle*p.lie,0,'YXZ');
        p.avatar.model.rotation.y*=1-p.lie;
      }else root.rotation.set(0,0,0);
      const dim = p.tCrouch === 1;
      if (p.dim !== dim) {
        p.dim = dim;
        p.tag.classList.toggle('crouch', dim);
      }

      const v = this.tmp.set(root.position.x, root.position.y + NAME_Y - NAME_CROUCH * p.crouch - p.lie, root.position.z);
      const far = v.distanceTo(camera.position) > NAME_RANGE;
      v.project(camera);
      const show = !far && v.z < 1 && Math.abs(v.x) < 1.2 && Math.abs(v.y) < 1.2;
      if (p.tag.hidden === show) p.tag.hidden = !show;
      if (show) p.tag.style.transform = `translate(${(((v.x + 1) / 2) * w).toFixed(1)}px, ${(((1 - v.y) / 2) * h).toFixed(1)}px) translate(-50%, -100%)`;
    }
  }

  dispose() {
    this.clear();
  }
}

// Свой игрок в третьем лице. Место и взгляд — прямо от игры, без сглаживания по сети
export class OwnPlayer {
  constructor(scene, nick, skin = null) {
    this.avatar = new Avatar(skin?.canvas ?? skinCanvas(nickColor(nick)), skin?.slim ?? false);
    this.p = figure(this.avatar);
    this.last = new THREE.Vector3();
    this.avatar.root.visible = false;
    scene.add(this.avatar.root);
  }

  // Взмах: удар или добыча; place — поставил блок или применил предмет
  swing(item, place = false) {
    this.p.gesture.start(item, place);
  }

  flash() {
    this.p.flash = 0.35;
  }

  // pos — ноги; lift — на сколько модель ниже (плавный шаг на ступеньку); act — 'drink': рука у рта;
  // climb — на сколько блоков выше ног край, на который лезет, или null
  update(dt, { pos, lift = 0, yaw, pitch, crouch, climb = null, item, worn, act = null, visible }) {
    const p = this.p, root = this.avatar.root;
    this.avatar.wear(worn);
    const speed = dt ? Math.hypot(pos.x - this.last.x, pos.z - this.last.z) / dt : 0;
    this.last.copy(pos);
    root.position.set(pos.x, pos.y - lift, pos.z);
    if (visible && !root.visible) p.body = yaw; // модель появляется лицом туда же, куда взгляд
    root.visible = visible;
    Object.assign(p, { yaw, pitch, item, act, tCrouch: crouch ? 1 : 0, tClimb: climb !== null, tEdge: climb ?? p.tEdge });
    animate(p, dt, speed, this.items);
  }

  dispose() {
    this.p.mesh?.material.dispose();
    this.avatar.dispose();
  }
}
