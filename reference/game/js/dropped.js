// Предметы, лежащие в мире (их физику считает сервер): маленький кубик блока или плоская картинка
// предмета, медленно вращаются и покачиваются. Подобранный предмет коротко летит к игроку.

import * as THREE from 'three';
import { ITEMS } from './items.js';
import { blockGeometry, modelGeometry } from './falling.js';
import { torchSparks } from './torch-sparks.js';
import { HOME } from './home-models.js';
import { F } from './farm-data.js';
import { itemCanvas, drawBlock } from './item-icons.js';
import { OPAQUE, isLiquid, LOW, MODEL_ITEMS } from './blocks.js';

const BLOCK_SIZE = 0.26, MODEL_SIZE = 0.45, FLAT_SIZE = 0.42, FLY_TIME = 0.15;

export class DroppedItems {
  // patch(material) — туман неба и свет (graphics.patch), unpatch(material) — материал больше не нужен.
  // У каждого предмета свой материал (копия общего): его цвет — свет места, где он лежит (update, lightAt)
  constructor({ tools, scene, texture, blockAt, patch = () => {}, unpatch = () => {} }) {
    this.tools = tools;
    this.group = new THREE.Group();
    scene.add(this.group);
    this.blockAt = blockAt;
    if (blockAt) this.group.add(this.shadows = makeShadows());
    this.blockMat = new THREE.MeshBasicMaterial({ map: texture, vertexColors: true });
    patch(this.blockMat);
    this.toolMat = new THREE.MeshBasicMaterial({ map: texture }); // образец для прогрева: инструмент в руке (handMesh)
    this.patch = patch;
    this.unpatch = unpatch;
    this.flatMats = new Map(); // id → материал с картинкой предмета
    this.geos = new Map();
    this.flatGeo = new THREE.PlaneGeometry(FLAT_SIZE, FLAT_SIZE);
    this.list = new Map(); // eid → { mesh, target, n, id, fly }
    this.t = 0;
  }

  #mesh(id) {
    const block = ITEMS[id]?.block;
    const model = MODEL_ITEMS.has(block);
    if (block !== undefined && (model || (!HOME[block] && !F[block]))) {
      if (!this.geos.has(block)) this.geos.set(block, model ? modelGeometry(block) : blockGeometry(block));
      const m = new THREE.Mesh(this.geos.get(block), this.blockMat);
      m.scale.setScalar(model ? MODEL_SIZE : BLOCK_SIZE);
      return m;
    }
    if (!this.flatMats.has(id)) {
      const tex = new THREE.CanvasTexture(block === undefined ? itemCanvas(id) : drawBlock(block, 64));
      tex.magFilter = tex.minFilter = THREE.NearestFilter;
      tex.generateMipmaps = false;
      tex.colorSpace = THREE.SRGBColorSpace;
      const mat = new THREE.MeshBasicMaterial({ map: tex, alphaTest: 0.5, side: THREE.DoubleSide });
      this.patch(mat);
      this.flatMats.set(id, mat);
    }
    return new THREE.Mesh(this.flatGeo, this.flatMats.get(id));
  }

  // Высокая модель (костёр, фонарь) лежит на земле, а не по пояс в ней
  #lift(id, mesh) {
    if (!MODEL_ITEMS.has(ITEMS[id]?.block)) return 0;
    const g = mesh.geometry;
    if (!g.boundingBox) g.computeBoundingBox();
    return Math.max(0, g.boundingBox.max.y * MODEL_SIZE - 0.03);
  }

  // Материалы для прогрева шейдеров: кубик блока и плоский предмет (с картинкой палки)
  handMesh(id) {
    const tool = this.tools.models.get(id);
    if (tool) {
      const mesh = new THREE.Mesh(tool.mesh.geometry, new THREE.MeshBasicMaterial({ map: tool.map }));
      mesh.scale.setScalar(0.85);
      mesh.rotation.set(-1.22, -1.57, 0, 'XYZ');
      return mesh;
    }
    const mesh = this.#mesh(id);
    mesh.material = mesh.material.clone();
    mesh.material.alphaTest = 0.45;
    if (id === 'torch') {
      mesh.scale.setScalar(0.5);
      mesh.position.y = 0.09; // рука держит рукоять, а не середину
      mesh.add(torchSparks(0.44));
    } else if (MODEL_ITEMS.has(ITEMS[id]?.block)) {
      mesh.scale.setScalar(MODEL_SIZE * 0.7); // в руке — чуть мельче, чем на земле
      if (id === 'lantern') mesh.position.y = 0.08; // фонарь виден над рукой целиком
    }
    mesh.rotation.y = -0.55;
    return mesh;
  }

  warmMaterials() {
    this.#mesh('stick');
    return [this.blockMat, this.flatMats.get('stick'), this.toolMat];
  }

  // Сервер: [eid, id, n, x, y, z] — новый предмет или новое положение/количество
  upsert(list) {
    for (const [eid, id, n, x, y, z] of list) {
      let e = this.list.get(eid);
      if (!e || e.id !== id) {
        if (e) this.#forget(e);
        e = { mesh: this.#mesh(id), target: new THREE.Vector3(x, y, z), id, phase: (eid * 1.7) % 6.28, fly: null };
        e.lift = this.#lift(id, e.mesh);
        e.mat = e.mesh.material.clone(); // своя яркость (программа шейдера та же — ключ кэша общий)
        this.patch(e.mat);
        e.mesh.material = e.mat;
        e.mesh.position.set(x, y, z);
        this.group.add(e.mesh);
        this.list.set(eid, e);
      }
      e.target.set(x, y, z);
      e.n = n;
    }
  }

  // Предмет исчез; to — кому достался: его позиция (Vector3) — предмет долетит туда
  remove(eid, toPos = null) {
    const e = this.list.get(eid);
    if (!e) return;
    if (toPos) e.fly = { t: 0, from: e.mesh.position.clone(), to: toPos.clone() };
    else this.#drop(eid);
  }

  #drop(eid) {
    const e = this.list.get(eid);
    if (e) this.#forget(e);
    this.list.delete(eid);
  }

  #forget(e) {
    e.mesh.removeFromParent();
    this.unpatch(e.mat);
    e.mat.dispose(); // текстура — общая, её не трогаем
  }

  // lightAt(x, y, z) → THREE.Color — свет места (небо и костры); без него — общий свет из setLight
  update(dt, camera, lightAt = null) {
    if (this.shadows) this.shadows.count = 0;
    this.t += dt;
    const k = 1 - Math.exp(-dt * 15);
    for (const [eid, e] of this.list) {
      const m = e.mesh;
      const tool = this.tools?.models.get(e.id);
      if (tool && m.geometry !== tool.drop) {
        m.geometry = tool.drop;
        e.mat.map = tool.map;
        e.mat.needsUpdate = true;
      }
      if (e.fly) {
        e.fly.t += dt;
        const a = Math.min(1, e.fly.t / FLY_TIME);
        m.position.lerpVectors(e.fly.from, e.fly.to, a);
        if (a >= 1) this.#drop(eid);
        continue;
      }
      m.position.x += (e.target.x - m.position.x) * k;
      m.position.z += (e.target.z - m.position.z) * k;
      m.position.y += (e.target.y + (tool ? 0.015 : e.lift + 0.08 + Math.sin(this.t * 2.2 + e.phase) * 0.05) - m.position.y) * k;
      if (tool) m.rotation.set(0, Math.atan2(camera.position.x - m.position.x, camera.position.z - m.position.z), 0);
      else if (ITEMS[e.id]?.block !== undefined) m.rotation.y = this.t * 1.1 + e.phase;
      else m.quaternion.copy(camera.quaternion); // плоский предмет всегда лицом к камере
      if (this.shadows) projectShadow(this.shadows, this.blockAt, m.position, camera.position, !!tool);
      if (lightAt) e.mat.color.copy(lightAt(m.position.x, m.position.y + 0.2, m.position.z));
    }
    if (this.shadows?.count) {
      this.shadows.instanceMatrix.needsUpdate = true;
      this.shadows.geometry.attributes.contact.needsUpdate = true;
    }
  }

  setLight(k) {
    const mats = [this.blockMat, ...this.flatMats.values()];
    for (const e of this.list.values()) mats.push(e.mat);
    for (const m of mats) {
      if (typeof k === 'number') m.color.setScalar(k);
      else m.color.copy(k);
    }
  }

  dispose() {
    for (const e of this.list.values()) this.#forget(e);
    this.list.clear();
    this.group.removeFromParent();
    if (this.shadows) {
      this.shadows.geometry.dispose();
      this.shadows.material.dispose();
      this.shadows.dispose();
    }
    for (const g of this.geos.values()) g.dispose();
    this.flatGeo.dispose();
    this.blockMat.dispose();
    this.toolMat.dispose();
    for (const m of this.flatMats.values()) {
      m.map.dispose();
      m.dispose();
    }
  }
}

// Один экземпляр на участок пола. Границы квадрата обрезают тень на уступах.
const capacity = 512;
const placement = new THREE.Matrix4();
function makeShadows() {
  const geo = new THREE.PlaneGeometry(1,1).rotateX(-Math.PI/2);
  geo.setAttribute('contact',new THREE.InstancedBufferAttribute(new Float32Array(capacity*4),4).setUsage(THREE.DynamicDrawUsage));
  const mat = new THREE.ShaderMaterial({
    transparent:true, depthWrite:false, polygonOffset:true, polygonOffsetFactor:-1, polygonOffsetUnits:-1,
    vertexShader: `
      attribute vec4 contact;
      varying vec3 shade;
      void main(){
        shade = vec3((position.xz-contact.xy)/contact.z,contact.w);
        gl_Position = projectionMatrix*modelViewMatrix*instanceMatrix*vec4(position,1.0);
      }`,
    fragmentShader: `
      varying vec3 shade;
      void main(){
        float a = max(0.0,1.0-dot(shade.xy,shade.xy));
        gl_FragColor = vec4(0.0,0.0,0.0,shade.z*a*a);
      }`,
  });
  const mesh = new THREE.InstancedMesh(geo,mat,capacity);
  mesh.count = 0;
  mesh.frustumCulled = false;
  mesh.instanceMatrix.setUsage(THREE.DynamicDrawUsage);
  return mesh;
}

function projectShadow(mesh,blockAt,pos,eye,tool) {
  const {x,y,z} = pos;
  const fade = 1-THREE.MathUtils.smoothstep(pos.distanceToSquared(eye),100,256);
  if (!fade) return;
  const radius = tool ? 0.48 : 0.34;
  for (let i=Math.floor(x-radius); i<=Math.floor(x+radius); i++) {
    for (let k=Math.floor(z-radius); k<=Math.floor(z+radius); k++) {
      if (mesh.count >= capacity) return;
      const h = Math.floor(y+0.02);
      const floor = blockAt(i,h-1,k);
      if (!OPAQUE[floor] || LOW[floor]) continue;
      const above = blockAt(i,h,k);
      if (OPAQUE[above] || isLiquid(above)) continue;
      const opacity = fade*0.65*(1-THREE.MathUtils.smoothstep(y-h,0.14,0.93));
      if (!opacity) continue;
      mesh.setMatrixAt(mesh.count,placement.makeTranslation(i+0.5,h,k+0.5));
      mesh.geometry.attributes.contact.setXYZW(mesh.count++,x-i-0.5,z-k-0.5,radius,opacity);
    }
  }
}
