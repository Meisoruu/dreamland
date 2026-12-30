// День и ночь: положение солнца и луны, цвет неба и тумана, яркость мира.
// Время приходит с сервера, чтобы у всех игроков было одно и то же время суток.

import * as THREE from 'three';

const DAY = new THREE.Color(0x87ceeb);
const SUNSET = new THREE.Color(0xf0a060);
const NIGHT = new THREE.Color(0x0b1026);
const smooth = (a, b, v) => {
  const t = Math.min(1, Math.max(0, (v - a) / (b - a)));
  return t * t * (3 - 2 * t);
};

function disc(color, size) {
  const m = new THREE.Mesh(
    new THREE.PlaneGeometry(size, size),
    new THREE.MeshBasicMaterial({ color, fog: false, depthWrite: false }),
  );
  m.renderOrder = -1;
  return m;
}

export class Sky {
  constructor(scene) {
    this.scene = scene;
    this.sun = disc(0xfff2a8, 14);
    this.moon = disc(0xdfe6ff, 9);
    scene.add(this.sun, this.moon);

    // Звёзды: точки на сфере вокруг камеры, видны ночью
    const pos = [];
    for (let i = 0; i < 900; i++) {
      const u = Math.random() * 2 - 1, th = Math.random() * Math.PI * 2, r = Math.sqrt(1 - u * u);
      if (u < -0.1) continue; // под горизонтом не нужны
      pos.push(r * Math.cos(th), u, r * Math.sin(th));
    }
    const g = new THREE.BufferGeometry();
    g.setAttribute('position', new THREE.Float32BufferAttribute(pos, 3));
    this.stars = new THREE.Points(g, new THREE.PointsMaterial({
      color: 0xffffff, size: 1.6, sizeAttenuation: false, transparent: true, opacity: 0, fog: false, depthWrite: false,
    }));
    this.stars.renderOrder = -2;
    this.stars.frustumCulled = false;
    scene.add(this.stars);

    this.color = new THREE.Color();
    this.dir = new THREE.Vector3();
  }

  // phase: 0 — восход, 0.25 — полдень, 0.5 — закат, 0.75 — полночь. Возвращает яркость мира.
  update(phase, camera, distance) {
    const a = phase * Math.PI * 2;
    const height = Math.sin(a); // высота солнца над горизонтом: -1…1
    this.dir.set(Math.cos(a), height, 0.25).normalize();

    const day = smooth(-0.18, 0.28, height);
    const dusk = (1 - Math.min(1, Math.abs(height) / 0.3)) * 0.7; // оранжевый у горизонта
    this.color.copy(NIGHT).lerp(DAY, day).lerp(SUNSET, dusk * (height > -0.2 ? 1 : 0));

    const d = distance * 0.9;
    this.sun.position.copy(camera.position).addScaledVector(this.dir, d);
    this.moon.position.copy(camera.position).addScaledVector(this.dir, -d);
    this.sun.lookAt(camera.position);
    this.moon.lookAt(camera.position);
    this.sun.visible = height > -0.15;
    this.moon.visible = height < 0.15;

    // Звёзды проступают в сумерках и медленно вращаются вместе с небом
    const night = 1 - smooth(-0.25, 0.05, height);
    this.stars.visible = night > 0.01;
    this.stars.material.opacity = night * 0.9;
    this.stars.position.copy(camera.position);
    this.stars.scale.setScalar(distance * 0.85);
    this.stars.rotation.set(0, 0, a);

    return 0.22 + 0.78 * day; // ночью темно, но не в ноль
  }

  // Шейдерное небо (graphics.js) включено — прежнее не показываем
  setVisible(on) {
    this.sun.visible = this.moon.visible = this.stars.visible = on;
  }

  dispose() {
    for (const m of [this.sun, this.moon, this.stars]) {
      m.removeFromParent();
      m.geometry.dispose();
      m.material.dispose();
    }
  }
}
