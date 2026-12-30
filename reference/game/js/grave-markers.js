// Метки мест смерти в мире: столб света над вещами и табличка с расстоянием (видна и сквозь стены).
// Список присылает сервер (сообщение graves): вещи забрали — метки нет.

import * as THREE from 'three';

const BEAM_HEIGHT = 48,
  BEAM_WIDTH = 0.55;
const LABEL_Y = 1.5; // блоков над вещами
const NEAR = 3; // ближе табличка бледнеет, чтобы не мешать собирать
const REACH = 40; // дальше точку для таблички берём по направлению: за дальней плоскостью камеры её не видно
export const SKULL =
  'M8 1C4.4 1 2 3.4 2 6.6c0 2 .9 3.4 2.3 4.3V13c0 .6.4 1 1 1h5.4c.6 0 1-.4 1-1v-2.1C13.1 10 14 8.6 14 6.6 14 3.4 11.6 1 8 1Z';

export const metres = (d) => (d < 1000 ? `${Math.round(d)} м` : `${(d / 1000).toFixed(1).replace('.', ',')} км`);

function beamTexture() {
  const c = Object.assign(document.createElement('canvas'), { width: 16, height: 64 }),
    g = c.getContext('2d');
  const img = g.createImageData(16, 64);
  for (let y = 0; y < 64; y++)
    for (let x = 0; x < 16; x++) {
      const side = 1 - Math.abs((x - 7.5) / 8),
        up = y / 63; // y = 0 — верх
      const a = side ** 1.6 * 0.75 * up ** 0.8 + (side > 0.75 ? 0.25 * up : 0);
      img.data.set([255, 176 + side * 60, 84 + side * 110, a * 255], (y * 16 + x) * 4);
    }
  g.putImageData(img, 0, 0);
  const t = new THREE.CanvasTexture(c);
  t.colorSpace = THREE.SRGBColorSpace;
  return t;
}

export class GraveMarkers {
  constructor(scene, layer) {
    this.layer = layer;
    this.list = new Map(); // номер → { pos, mesh, tag, text }
    this.group = new THREE.Group();
    scene.add(this.group);
    this.geo = new THREE.PlaneGeometry(BEAM_WIDTH, BEAM_HEIGHT).translate(0, BEAM_HEIGHT / 2, 0);
    this.mat = new THREE.MeshBasicMaterial({
      map: beamTexture(),
      transparent: true,
      depthWrite: false,
      fog: false,
      side: THREE.DoubleSide,
      blending: THREE.AdditiveBlending,
    });
    this.t = 0;
    this.tmp = new THREE.Vector3();
  }

  set(rows) {
    const seen = new Set();
    for (const [id, x, y, z] of rows) {
      seen.add(id);
      let g = this.list.get(id);
      if (!g) {
        const tag = document.createElement('div');
        tag.className = 'grave-tag';
        tag.innerHTML = `<svg viewBox="0 0 16 16" aria-hidden="true"><path d="${SKULL}"/><circle cx="5.7" cy="7" r="1.5"/><circle cx="10.3" cy="7" r="1.5"/></svg><span></span>`;
        tag.hidden = true;
        this.layer.append(tag);
        const mesh = new THREE.Mesh(this.geo, this.mat);
        mesh.renderOrder = 5;
        this.group.add(mesh);
        this.list.set(id, (g = { pos: new THREE.Vector3(x, y, z), mesh, tag, text: '' }));
      }
      g.pos.set(x, y, z);
    }
    for (const id of [...this.list.keys()]) if (!seen.has(id)) this.#remove(id);
  }

  #remove(id) {
    const g = this.list.get(id);
    g.tag.remove();
    g.mesh.removeFromParent();
    this.list.delete(id);
  }

  update(dt, camera) {
    if (!this.list.size) return;
    this.t += dt;
    this.mat.opacity = 0.72 + Math.sin(this.t * 2.2) * 0.16;
    const w = window.innerWidth,
      h = window.innerHeight,
      c = camera.position;
    camera.updateMatrixWorld();
    for (const g of this.list.values()) {
      const dx = g.pos.x - c.x,
        dz = g.pos.z - c.z,
        d = g.pos.distanceTo(c);
      g.mesh.position.copy(g.pos);
      g.mesh.position.y -= 0.2;
      g.mesh.rotation.y = Math.atan2(-dx, -dz); // лицом к камере
      // Вблизи столб сужается и исчезает — иначе слепит и мешает собирать
      const wide = Math.min(1, (Math.hypot(dx, dz) - 2) / 6);
      g.mesh.visible = wide > 0;
      if (wide > 0) g.mesh.scale.x = wide;
      const v = this.tmp.set(g.pos.x, g.pos.y + LABEL_Y, g.pos.z).sub(c);
      if (v.length() > REACH) v.setLength(REACH);
      v.add(c).project(camera);
      const show = v.z < 1 && Math.abs(v.x) < 1.1 && Math.abs(v.y) < 1.1;
      if (g.tag.hidden === show) g.tag.hidden = !show;
      if (!show) continue;
      const text = `Ваши вещи · ${metres(d)}`;
      if (text !== g.text) g.tag.lastChild.textContent = g.text = text;
      g.tag.style.opacity = d < NEAR ? '0.35' : '1';
      g.tag.style.transform = `translate(${(((v.x + 1) / 2) * w).toFixed(1)}px, ${(((1 - v.y) / 2) * h).toFixed(1)}px) translate(-50%, -100%)`;
    }
  }

  dispose() {
    this.set([]);
    this.group.removeFromParent();
    this.geo.dispose();
    this.mat.map.dispose();
    this.mat.dispose();
  }
}
