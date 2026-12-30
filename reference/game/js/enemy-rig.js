import * as T from 'three';
import { skeletonRig } from './skeleton-rig.js';
// Local +Z is forward. All dimensions in sixteenths of a block.
export function rig(kind, id, armed = false) {
  if (kind === 'skeleton') return skeletonRig(id, armed);
  const root = new T.Group(),
    parts = [];
  function joint(parent, x, y, z) {
    const node = new T.Group();
    parent.add(node);
    node.position.set(x, y, z);
    return node;
  }
  function box(parent, color, x, y, z, w, h, d, glow = false) {
    const node = joint(parent, x, y, z);
    node.scale.set(w, h, d);
    parts.push({ node, color: new T.Color(color).multiplyScalar(glow ? 1 : 0.93 + (id % 5) * 0.045), glow });
    return node;
  }
  const cat = kind === 'rustle',
    rock = kind === 'crag',
    hip = cat ? 6 : rock ? 12 : 11;
  const body = joint(root, 0, hip, 0),
    head = joint(body, 0, cat ? 2 : rock ? 17 : 14, cat ? 8 : rock ? 6 : 3);
  const arms = [],
    legs = [],
    tails = [],
    ears = [];
  const sides = [-1, 1];
  if (cat) {
    box(body, 0x393142, 0, 1, 0, 7, 6, 15);
    box(body, 0x594553, 0, 0.4, 5, 8, 6, 6);
    box(body, 0x252232, 0, 3, -1, 5, 3, 13);
    box(body, 0x856555, 0, -1, 7, 4, 3, 3);
    box(head, 0x493b48, 0, 0, 1, 7, 5, 6);
    box(head, 0x8f6958, 0, -1, 5, 4, 2.5, 4);
    box(head, 0x1c1624, 0, -0.4, 7, 3, 1.5, 1);
    box(head, 0x302433, 0, -2.2, 5, 3.6, 0.7, 3);
    for (const s of sides) {
      const ear = joint(head, s * 2.4, 2, 0);
      ears.push(ear);
      box(ear, 0x282332, 0, 1, 0, 2, 3, 2);
      box(ear, 0xad6854, 0, 0.9, 1, 1, 1.8, 0.2);
      box(head, 0x1b1522, s * 2, 0.4, 4, 2.6, 1.8, 0.5);
      box(head, 0xffa52b, s * 2, 0.45, 4.35, 1.7, 0.85, 0.25, true);
      box(head, 0xffdf99, s * 1.4, -2.4, 5.9, 0.55, 1, 0.65);
      box(head, 0x795560, s * 3.5, -1, 1, 1.3, 2.8, 3);
      for (const end of sides) {
        const leg = joint(body, s * 2.45, 0, end * 5);
        legs.push(leg);
        box(leg, 0x493748, 0, -1, 0, 2.6, 4, end < 0 ? 4 : 2.6);
        box(leg, 0x27212d, 0, -4, -0.4, 1.65, 3, 1.7);
        box(leg, end === s ? 0xb18361 : 0x674c4a, 0, -5.35, 0.25, 2.2, 1.3, 3);
      }
    }
    let parent = body;
    for (let i = 0; i < 4; i++) {
      parent = joint(parent, 0, i ? 0 : 2, i ? -4 : -7);
      tails.push(parent);
      box(parent, i === 3 ? 0xc28b62 : i === 1 ? 0x584053 : 0x2a2436, 0, 0, -2, 3 - i * 0.35, 3 - i * 0.35, 4.35);
    }
  } else if (rock) {
    box(body, 0x393b41, 0, 10, 0, 16, 20, 12);
    box(body, 0x515758, 0, 14, -3, 19, 17, 12);
    for (let i = 0; i < 3; i++)
      for (const s of sides) {
        const y = 4 + i * 6;
        box(body, [0x737277, 0x8b867e, 0x716e68][i], s * 4.5, y, -1, 8.4, 5.5, 15);
        box(body, 0x565960, s * 5, y + 1, -9, 9, 6, 4);
        const seam = (i === 1 ? -1 : 1) * s;
        box(body, 0xe49350, seam * (i === 0 ? 3 : 2), y + 0.5, 6.6, 0.55, 3, 0.36, true);
        box(body, 0xc36232, seam * (i === 0 ? 4 : 3), y - 0.8, 6.6, 2.5, 0.5, 0.36, true);
        box(body, 0xf18941, seam * (i === 0 ? 5 : 4), y - 1.8, 6.6, 0.5, 2.3, 0.36, true);
      }
    box(head, 0x37383c, 0, 0, 1, 12, 9, 7);
    box(head, 0x979083, 0, 4, 1, 14, 4, 9);
    box(head, 0x776d62, 0, -3.5, 3, 10, 4, 5);
    for (const s of sides) {
      box(head, 0xffb45c, s * 3, 0.3, 4.6, 3.2, 1.05, 0.6, true);
      box(head, 0x56514e, s * 6, -1, 2, 2.5, 6, 6);
      const a = joint(body, s * 13, 17, 0);
      arms.push(a);
      box(a, 0x494847, 0, -7, 0, 7, 17, 8);
      box(a, s < 0 ? 0x949184 : 0x777c77, 0, 1, 0, 10, 9, 13);
      box(a, 0xb0a48d, 0, 6, 0, 8, 2, 9);
      box(a, 0x67696b, 0, -12, 0, 9, 10, 10);
      box(a, 0xd06d34, 0, -6.5, 0, 7.6, 0.55, 8.5, true);
      for (let j = -1; j <= 1; j++) box(a, 0x8a8379, j * 2.9, -17, 2, 2.6, 5, 7);
      const leg = joint(body, s * 5, 0, 0);
      legs.push(leg);
      box(leg, 0x49494a, 0, -5, 0, 7, 11, 8);
      box(leg, 0x787268, 0, -9, 1, 9, 6, 11);
    }
    box(body, 0x9a957d, id % 2 ? 5 : -5, 23, -6, 5, 5, 5);
  } else {
    box(body, 0x445262, 0, 5, 0, 8, 12, 6);
    box(body, 0x58697a, 0, 10, -1, 11, 7, 7);
    box(body, 0x31394d, 0, 11, -4, 8, 7, 4);
    box(body, 0x303748, 0, 0, 0, 9, 4, 7);
    box(head, 0x586b80, 0, 1, 0, 9, 9, 8);
    box(head, 0x36455b, 0, 4, -1, 10, 4, 8);
    box(head, 0x293044, 0, 1.5, 4, 8, 2.8, 0.5);
    box(head, 0x455469, 0, -2, 3, 6, 3, 3);
    box(head, 0x22293b, 0, -1.4, 4.6, 4, 0.6, 0.3);
    for (const s of sides) {
      box(head, 0xffeeb0, s * 2.2, 1.5, 4.4, 2, 1, 0.35, true);
      box(head, 0x738691, s * 3, -0.4, 4, 1.5, 1, 0.5);
      const a = joint(body, s * 6.7, 11, 0);
      arms.push(a);
      box(a, 0x465469, 0, -4, 0, 3.6, 11, 4);
      box(a, s > 0 ? 0x647582 : 0x516775, 0, -12, 0.8, 3.8, 8, 4.4);
      box(a, 0x344158, 0, -16, 1.3, 4, 4, 4);
      for (let i = -1; i <= 1; i++) box(a, 0x839491, i * 1.4, -18, 2, 1, 2 + (i === 0 ? 1 : 0), 1.5);
      const leg = joint(body, s * 2.5, 0, 0);
      legs.push(leg);
      box(leg, 0x394658, 0, -4, 0, 4, 10, 4);
      box(leg, 0x273042, 0, -9, 1, 4.3, 4, 6);
      for (let j = 0; j < 3; j++) box(body, j === 1 ? 0x897283 : 0x779194, s * (1 + j), 10 - j * 1.8, 3.1, 2, 1, 0.6);
    }
    box(arms[id % 2], 0x958061, 0, -10, 0.8, 4.2, 1.3, 4.7);
    box(head, 0x829692, id % 2 ? 2 : -2, 5, 3, 1, 2, 0.6);
  }
  return { root, body, head, arms, legs, tails, ears, parts, hip, cat, rock };
}
const tau = Math.PI * 2;
const sat = (x) => Math.min(1, Math.max(0, x));
export function pose(m, dt, t, speed) {
  if (m.rig.pose) return m.rig.pose(m, dt, t, speed);
  const { root, body, head, hip, cat, rock, arms, legs, tails, ears } = m.rig;
  const { state, age, c } = m,
    phase = m.phase,
    breath = Math.sin(t * (cat ? 3.8 : rock ? 1.7 : 2.4) + m.id);
  const blend = 1 - Math.exp(-dt * (rock ? 8 : 15));
  const set = (p, k, v) => (p[k] += (v - p[k]) * blend);
  set(m, 'stride', sat(speed / c.run) ** 0.55);
  const walk = m.stride,
    step = Math.sin(phase) * walk;
  const attack = state === 'Attack',
    prep = state === 'PrepareAttack' ? sat(age / c.wind) : attack ? 1 - sat(age / c.contact) : 0;
  const strike = attack ? sat(age / c.contact) * sat((c.attack - age) / (c.attack - c.contact)) : 0;
  const death = state === 'Death' ? sat(age / 0.66) ** 2 : 0,
    alert = state === 'Alert' ? 1 : 0;
  const flinch = sat(m.flash * 5);
  root.rotation.set(0, m.yaw, death * 1.55, 'YXZ');
  root.position.copy(m.pos);
  root.position.y += death * (cat ? 0.19 : rock ? 0.47 : 0.26);
  root.scale.setScalar((1 - m.fade) / 16);
  set(body.position, 'y', hip + 0.24 * breath + Math.abs(step) * (cat ? 0.85 : 1.15) - (cat ? 2.65 : 1.1) * prep);
  set(
    body.rotation,
    'x',
    (cat ? 0 : rock ? 0.04 : 0.18) +
      strike * (rock ? 0.65 : 0.27) -
      flinch * 0.36 +
      (cat ? Math.sin(phase * 2) * walk * 0.12 : 0) -
      prep * 0.12,
  );
  set(body.rotation, 'z', step * (rock ? 0.115 : 0.055));
  set(body.rotation, 'y', step * 0.1 + (rock || cat ? 0 : prep * 0.62 - strike * 0.55));
  set(head.rotation, 'x', -0.08 + breath * 0.045 - alert * 0.24 + prep * 0.23);
  set(head.rotation, 'y', m.target ? -0.5 * body.rotation.y : Math.sin(t * 1.42 + m.id) * 0.42);
  legs.forEach((leg, i) => {
    const sign = (cat ? i === 0 || i === 3 : i === 0) ? 1 : -1;
    const phaseAngle = phase + (sign < 0 ? Math.PI : 0);
    // A planted foot travels backwards by half a stride. Lift it only on the return.
    const cycle = (phaseAngle / tau) % 1,
      stance = cycle < 0.5;
    const sweep = (stance ? cycle - 0.25 : 0.75 - cycle) * c.stride * 16 * Math.min(1, walk * 2);
    const lift = stance ? 0 : Math.sin((cycle - 0.5) * tau) * walk * (cat ? 2 : 1.6);
    const angle = Math.asin(Math.max(-0.89, Math.min(0.89, sweep / hip)));
    leg.rotation.x = -body.rotation.x + angle - (cat ? strike * 0.65 : 0);
    leg.position.y =
      hip * Math.cos(angle) -
      body.position.y +
      lift -
      leg.position.x * body.rotation.z +
      leg.position.z * body.rotation.x;
  });
  arms.forEach((arm, i) => {
    const swing = Math.sin(phase - 0.37) * walk * (i ? 1 : -1);
    const aim = rock ? -2.95 * prep - 0.18 * strike : i ? -0.55 * prep - 1.95 * strike : prep * 0.6;
    const pitch = -0.21 + swing * (rock ? 0.27 : 0.62) + aim + flinch * 0.46;
    if (attack) arm.rotation.x = pitch;
    else set(arm.rotation, 'x', pitch);
    set(arm.rotation, 'z', (i ? 1 : -1) * (0.08 + 0.035 * breath + prep * (rock ? 0.14 : 0.41)));
  });
  tails.forEach((tail, i) => {
    set(tail.rotation, 'y', 0.27 * Math.sin(t * 3 - i * 0.68) + 0.12 * step);
    set(tail.rotation, 'x', 0.19 * Math.sin(phase - i * 0.5) * walk + (i ? -0.09 : 0.28) + 0.16 * prep);
  });
  ears.forEach((ear, i) => {
    set(ear.rotation, 'x', -0.25 - 0.74 * prep + alert * 0.25);
    ear.rotation.z = (i ? -0.24 : 0.24) + breath * 0.05;
  });
  root.updateMatrixWorld(true);
}
