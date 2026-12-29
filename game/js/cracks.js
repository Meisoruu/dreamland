// Трещины на добываемом блоке: 10 стадий, нарисованы кодом (ветвящиеся линии от середины, с каждой стадией
// длиннее и гуще). Один куб чуть больше блока с полупрозрачной текстурой нужной стадии.

import * as THREE from 'three';
import { mulberry32 } from './noise.js';

const STAGES = 10, PX = 16;

function crackAtlas() {
  const c = document.createElement('canvas');
  c.width = PX * STAGES;
  c.height = PX;
  const ctx = c.getContext('2d');
  // Пути трещин: случайные блуждания из центра; стадия k рисует первые (k+1)/STAGES шагов каждого
  const rand = mulberry32(4242);
  const paths = [];
  for (let p = 0; p < 7; p++) {
    let x = 7.5 + (rand() - 0.5) * 3, y = 7.5 + (rand() - 0.5) * 3;
    let dir = rand() * Math.PI * 2;
    const pts = [];
    for (let s = 0; s < 12; s++) {
      dir += (rand() - 0.5) * 1.1;
      x = Math.max(0, Math.min(15, x + Math.cos(dir)));
      y = Math.max(0, Math.min(15, y + Math.sin(dir)));
      pts.push([Math.round(x), Math.round(y)]);
    }
    paths.push(pts);
  }
  for (let k = 0; k < STAGES; k++) {
    const len = Math.ceil(((k + 1) / STAGES) * 12);
    const count = Math.min(paths.length, 2 + Math.floor(k * 0.6));
    ctx.fillStyle = 'rgba(0, 0, 0, 0.75)';
    for (let p = 0; p < count; p++) {
      for (const [x, y] of paths[p].slice(0, len)) ctx.fillRect(k * PX + x, y, 1, 1);
    }
  }
  return c;
}

export class Cracks {
  constructor(scene) {
    const tex = new THREE.CanvasTexture(crackAtlas());
    tex.magFilter = tex.minFilter = THREE.NearestFilter;
    tex.generateMipmaps = false;
    tex.colorSpace = THREE.SRGBColorSpace;
    tex.repeat.set(1 / STAGES, 1);
    this.texture = tex;
    this.mesh = new THREE.Mesh(
      new THREE.BoxGeometry(1.004, 1.004, 1.004),
      new THREE.MeshBasicMaterial({ map: tex, transparent: true, depthWrite: false, polygonOffset: true, polygonOffsetFactor: -1, polygonOffsetUnits: -1, fog: false }),
    );
    this.mesh.visible = false;
    this.mesh.renderOrder = 3;
    scene.add(this.mesh);
  }

  // progress 0…1 (null — спрятать)
  show(x, y, z, progress) {
    if (progress === null) {
      this.mesh.visible = false;
      return;
    }
    const stage = Math.min(STAGES - 1, Math.floor(progress * STAGES));
    this.texture.offset.x = stage / STAGES;
    this.mesh.position.set(x + 0.5, y + 0.5, z + 0.5);
    this.mesh.visible = true;
  }

  dispose() {
    this.mesh.removeFromParent();
    this.mesh.geometry.dispose();
    this.mesh.material.dispose();
    this.texture.dispose();
  }
}
