import * as T from 'three';
// Один буфер для всех частей коров и птиц. Координаты в шестнадцатых долях.
const body = new T.Matrix4(),
  head = new T.Matrix4(),
  local = new T.Matrix4(),
  world = new T.Matrix4(),
  tmp = new T.Color(),
  palette = new Map();
const cow = ['#523127', '#302831', '#ad5c32', '#70402f'],
  hen = ['#fff5dc', '#c7803a', '#77544a', '#ded8bc'];
const ivory = '#fff4db',
  pink = '#e19285',
  black = '#241a21',
  gold = '#ed9b32';
function bone(parent, out, x, y, z, rx = 0, ry = 0, rz = 0, scale = 1) {
  const a = Math.cos(rx),
    b = Math.sin(rx),
    c = Math.cos(ry),
    d = Math.sin(ry),
    e = Math.cos(rz),
    f = Math.sin(rz);
  out.set(
    (c * e + d * b * f) * scale,
    (d * b * e - c * f) * scale,
    d * a * scale,
    x,
    a * f * scale,
    a * e * scale,
    -b * scale,
    y,
    (c * b * f - d * e) * scale,
    (d * f + c * b * e) * scale,
    c * a * scale,
    z,
    0,
    0,
    0,
    1,
  );
  if (parent) out.premultiply(parent);
}
export class StockView {
  constructor(scene, patch) {
    const mat = new T.MeshBasicMaterial();
    patch(mat);
    this.mesh = new T.InstancedMesh(new T.BoxGeometry(), mat, 256 * 44);
    this.mesh.setColorAt(0, new T.Color(1, 1, 1)); // сразу с цветами копий: иначе шейдер собирался бы заново посреди игры
    this.mesh.instanceMatrix.setUsage(T.DynamicDrawUsage);
    this.mesh.frustumCulled = false;
    this.mesh.count = 0;
    scene.add(this.mesh);
  }
  box(m, x, y, z, w, h, l, c, rx = 0, rz = 0) {
    let col = palette.get(c);
    if (!col) {
      col = new T.Color(c);
      palette.set(c, col);
    }
    bone(m, local, x, y, z, rx, 0, rz);
    const v = local.elements;
    for (let i = 0; i < 3; i++) {
      v[i] *= w;
      v[4 + i] *= h;
      v[8 + i] *= l;
    }
    const n = this.mesh.count++;
    this.mesh.setMatrixAt(n, local);
    this.mesh.setColorAt(n, tmp.copy(col).multiply(this.light));
  }
  draw(s, t, light, dist, dt) {
    this.light = light;
    const bird = s.kind === 2,
      baby = s.young / 15,
      scale = (1 - 0.47 * baby) / 16,
      coat = s.coat;
    const base = bird ? (baby > 0.4 ? '#ffdf66' : hen[coat % 4]) : cow[coat % 4];
    const now = t + s.id * 9.7,
      run = s.seg.speed > 0,
      phase = now * (run ? 10 + baby * 6 : 2);
    const walk = run ? Math.sin(phase) : 0;
    const nap = (s.nap = (s.nap || 0) + (s.sleep - (s.nap || 0)) * (1 - Math.exp(-dt * 4)));
    const lay = bird && s.clipName === 'crouch' ? Math.max(0, Math.sin((t - s.clipStart) * 3)) : 0;
    const preen = bird && s.stateName === 'yawn' ? Math.sin(now * 3) * 1.35 : 0;
    const stretch = s.stateName === 'stretch' ? Math.sin(now * 2) * 0.16 : 0;
    const eat = s.stateName === 'eat';
    const peck = eat ? 0.58 + 0.2 * Math.sin(now * 9) : 0;
    const bob = 0.16 * Math.sin(now * 3) + Math.abs(walk) * 0.6;
    const hurt = s.flash > 0 ? 1 : 0,
      prance = s.clipName === 'joy_hop' ? Math.abs(Math.sin(now * 6)) * 2 : 0;
    bone(null, world, s.pos.x, s.pos.y + prance * scale, s.pos.z, 0, s.yaw, hurt * 0.12 + (s.dead ? 1.4 : 0), scale);
    bone(
      world,
      body,
      0,
      (bird ? 7 : 13) + bob - nap * (bird ? 3 : 6) - lay * 2,
      0,
      -peck * 0.45 + stretch,
      0,
      walk * 0.028,
    );
    const cran = (bird ? 3 : 5) + Math.sin(now * 2) * 0.22 - nap * 3;
    bone(
      body,
      head,
      0,
      cran - peck * (bird ? 4 : 7),
      bird ? -4 - walk * 0.75 : -10,
      s.headPitch * 0.65 - peck + nap * 0.13 - stretch,
      s.headYaw * 0.68 + preen + Math.sin(now) * 0.1,
      s.stateName === 'alert' ? 0.21 : 0.045 * Math.sin(now * 1.9),
      1 + baby * 0.25,
    );
    const far = dist > 31,
      blink = nap > 0.55 || now % 4.31 < 0.17;
    if (bird) {
      this.box(body, 0, 0, 0, 8, 7, 10, base);
      this.box(body, 0, -2, -2, 7, 4, 7, baby > 0.4 ? '#ffe896' : ivory);
      this.box(head, 0, 0, 0, 6, 6, 6, base);
      this.box(head, 0, -0.5, -3.8, 3, 1.6, 2, gold);
      this.box(head, 0, 3.6, 0.2, 1.5, 2, 4, baby ? '#f58837' : '#cb3627');
      this.box(head, 0, -2, -3.3, 1.6, 2, 1, '#d53d24');
      this.box(body, 0, 2, 5, 4, 5, 2, hen[(coat + 2) % 4], 0.55);
      if (!far) this.box(body, 0, 3.4, 6, 2, 4, 1, base, 0.64);
    } else {
      this.box(body, 0, 0, 0, 14, 12, 21, base);
      this.box(body, 0, -2, 5, 14.3, 8, 6, ivory);
      this.box(body, 0, 3, -4, 14.2, 6.3, 5 + (coat % 4), ivory);
      this.box(body, 0, 6, 6, 9, 1, 6, ivory);
      this.box(head, 0, 0, 0, 11, 10, 9, base);
      this.box(head, 0, 0.7, -4.6, 3, 8, 0.5, ivory);
      this.box(head, 0, -3 - (eat ? 0.38 * Math.sin(now * 11) : 0), -5.4, 9, 4, 4, pink);
      const swing = Math.sin(now * 3) * 0.55;
      this.box(body, Math.sin(swing) * 4, 0, 11, 1, 10, 1, base, 0, swing);
      this.box(body, Math.sin(swing) * 9, -4, 11, 2, 3, 2, black, 0, swing);
      if (!baby) this.box(body, 0, -6, 5, 6, 3, 6, pink);
    }
    for (let i = -1; i <= 1; i += 2) {
      const leg = walk * i * (1 - nap);
      if (bird) {
        this.box(body, i * 2, -4.7, leg, 1, 4, 1, gold, -leg * 0.55);
        this.box(body, i * 2, -6.6, leg * 2 - 0.65, 2, 1, 3, gold);
        this.box(
          body,
          i * 4.3,
          0.3,
          0,
          2,
          5,
          7,
          baby ? '#edb743' : hen[(coat + 3) % 4],
          0.14,
          i *
            (s.falling
              ? 1.24 + 0.26 * Math.sin(now * 17)
              : run
                ? 0.82 * Math.sin(now * 18)
                : 0.08 * Math.sin(now * 4) + stretch),
        );
      } else {
        for (let j = -1; j <= 1; j += 2) {
          this.box(body, i * 4.7, -8, j * (7 + leg * 1.7), 3.7, 8, 4, j > 0 ? ivory : base, -j * leg * 0.45);
          if (!far) this.box(body, i * 4.7, -12, j * (7 + leg * 3.4), 3.8, 2, 4.3, black, -j * leg * 0.45);
        }
        if (!far) {
          this.box(body, i * 7.1, 1, ((i * coat) % 5) + 1, 1, 3, 4, ivory);
          this.box(head, i * 6, 3, 0, 4, 2, 3, base, 0, i * 0.28 * Math.sin(now * 4));
          this.box(head, i * 4, 5.6, 0, 2, 3, 2, '#e5c492', 0, -i * 0.3);
          this.box(head, i * 2, -3, -7.45, 1.4, 1, 0.25, '#754039');
          if (!baby) this.box(body, i * 1.7, -8, 6, 1, 1.6, 1, pink);
        }
      }
      if (far) continue;
      const x = i * (bird ? 1.9 : 3.3),
        z = bird ? -3.05 : -4.65;
      if (!blink) this.box(head, x, 1, z, bird ? 1.45 : 2.5, bird ? 1.85 : 2.9, 0.35, ivory);
      this.box(head, x, 1, z - 0.24, bird ? 1 : 1.5, blink ? 0.32 : bird ? 1.4 : 2, 0.35, black);
      if (!blink) this.box(head, x - 0.28, 1.45, z - 0.44, 0.47, 0.47, 0.16, '#ffffff');
    }
  }
  end() {
    const m = this.mesh;
    m.visible = m.count > 0;
    if (m.visible) {
      m.instanceMatrix.needsUpdate = true;
      m.instanceColor.needsUpdate = true;
    }
  }
  dispose() {
    const m = this.mesh;
    m.removeFromParent();
    m.dispose();
    m.geometry.dispose();
    m.material.dispose();
  }
}
