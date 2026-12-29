// Скелет из шахты: модель из отдельных костей и все его движения. Кости лежат грудой на полу, слетаются на
// свои места, а после гибели рассыпаются. Размеры — в шестнадцатых блока, вперёд — +Z, правая рука — −X.
import * as T from 'three';
import { skeletonModel as SKELETON } from './skeleton-model.js';
import { mulberry32 } from './noise.js';

const LEG = 5.4; // бедро и голень одной длины
const ANKLE = 0.9;
const HIP = 11.9;

// Груда: середина кости x, z, высота над полом, повороты: по сторонам света, наклон, на бок
const PILE = {
  sword: [-6, 0.2, 1.9, -0.27, 1.57, 0],
  ribs: [-0.8, -2.8, 0, 0.45, -1.42, 0.12],
  pelvis: [4.6, -1.2, 0, -0.7, -0.9, 0.25],
  spine: [3.2, -6, 0, 1.1, 1.57, 0.3],
  skull: [0.4, 4, 0, 0, -0.14, 0.3],
  jaw: [-4.4, 5.4, 0, 0.75, 0.05, 0],
  thigh0: [-5.6, 0.4, 0, 0.3, 1.57, 0.4],
  thigh1: [5.6, 3.9, 0, -0.45, 1.57, 0.9],
  shin0: [-1.4, 7.8, 0, 1.45, 1.57, 0.2],
  shin1: [4, 0.6, 2.4, 0.95, 1.45, 0.7],
  foot0: [-7, -3.6, 0, 2.5, 0, 0],
  foot1: [7.4, -3.8, 0, -2.2, 0, 1.4],
  arm0: [-1.6, -1.6, 4.1, 1.05, 1.5, 0],
  arm1: [1.2, -4.4, 4, -0.6, 1.66, 0],
  fore0: [-4.4, -7, 0, 1.75, 1.57, 1.5],
  fore1: [6.4, 7, 0, 0.85, 1.57, 1.4],
  hand0: [-7.2, 4, 0, 0.6, 1.57, 0],
  hand1: [2.6, 8.6, 0, 2.6, 1.57, 0],
};
// Сборка: когда кость срывается с пола и когда встаёт на место (доли подъёма). Снизу вверх, череп — последним
const GATHER = {
  foot0: [0.09, 0.23],
  foot1: [0.11, 0.26],
  shin0: [0.14, 0.31],
  shin1: [0.17, 0.34],
  thigh0: [0.21, 0.38],
  thigh1: [0.24, 0.41],
  pelvis: [0.28, 0.45],
  spine: [0.34, 0.5],
  ribs: [0.38, 0.55],
  arm0: [0.42, 0.59],
  arm1: [0.45, 0.62],
  fore0: [0.49, 0.66],
  fore1: [0.52, 0.69],
  hand0: [0.56, 0.72],
  hand1: [0.59, 0.75],
  skull: [0.62, 0.82],
  jaw: [0.69, 0.87],
};
// В эти доли подъёма кости со стуком встают на место
export const SNAPS = Object.values(GATHER)
  .map(([, end]) => end)
  .sort((a, b) => a - b);

const tau = Math.PI * 2;
const { sin, cos, abs, min, max, hypot, atan2, acos } = Math;
const sat = (x) => min(1, max(0, x));
const ease = (x) => ((x = sat(x)), x * x * (3 - 2 * x));
const size = new T.Vector3(),
  shift = new T.Vector3(),
  spin = new T.Quaternion(),
  up = new T.Vector3(0, 1, 0);

// Как лежит кость: углы коробок касаются пола, а не уходят в него
function lie(boxes, [x, z, lift, ry, rx, rz], random) {
  const wild = (k) => (random() - 0.5) * k;
  const q = new T.Quaternion().setFromEuler(new T.Euler(rx + wild(0.1), ry + wild(0.3), rz + wild(0.2), 'YXZ'));
  const box = new T.Box3();
  for (const [, a, b, c, w, h, d] of boxes)
    for (let i = 0; i < 8; i++)
      box.expandByPoint(
        shift.set(a + (i & 1 ? w : -w) / 2, b + (i & 2 ? h : -h) / 2, c + (i & 4 ? d : -d) / 2).applyQuaternion(q),
      );
  box.getCenter(shift);
  return { q, p: new T.Vector3(x + wild(0.8) - shift.x, lift + 0.05 - box.min.y, z + wild(0.8) - shift.z) };
}

export const skeletonBoxes = Object.values(SKELETON).reduce((n, [, , boxes]) => n + boxes.length, 0);
export function skeletonRig(id, armed = false) {
  const root = new T.Group(),
    frame = new T.Group(), // скрытый каркас: где костям положено быть
    parts = [],
    joints = {},
    bones = [],
    random = mulberry32(id * 7919 + 17);
  for (const [name, [parent, at, boxes, body]] of Object.entries(SKELETON)) {
    if (name === 'sword' && !armed) continue;
    const joint = (joints[name] = new T.Group()),
      node = new T.Group();
    joint.position.set(...at);
    root.add(node);
    for (const [tile, x, y, z, w, h, d, glow = false] of boxes) {
      const part = new T.Group();
      part.position.set(x, y, z);
      part.scale.set(w, h, d);
      node.add(part);
      if (armed && name === 'hand0' && y < -2) {
        part.position.set(x, -1.88, 0.85);
        part.rotation.x = -0.96;
      }
      parts.push({ node: part, tile, color: new T.Color().multiplyScalar(glow ? 1 : 0.96 + (id % 5) * 0.04), glow });
    }
    bones.push({
      name,
      parent,
      joint,
      node,
      pile: lie(body ? [body] : boxes, PILE[name], random),
      p: new T.Vector3(),
      q: new T.Quaternion(),
    });
  }
  for (const { parent, joint } of bones) (joints[parent] ?? frame).add(joint);
  const blade = bones.find((b) => b.name === 'sword')?.node; // меч — не кубы, а своя сетка (enemy-view.js)
  return { root, frame, joints, bones, parts, armed, blade, bladeAngles: new T.Euler(), glow: 0, reach: 0, pose };
}

// Нога до точки пола: y — высота бедра над щиколоткой, z — вынос стопы вперёд. Стопа остаётся ровной
function leg(thigh, shin, foot, y, z, toe) {
  const bend = acos(min(1, hypot(y, z) / (2 * LEG))),
    a = atan2(z, y);
  thigh.rotation.x = -a - bend;
  shin.rotation.x = 2 * bend;
  foot.rotation.x = a - bend + toe;
}

function pose(m, dt, t, speed) {
  const { rig, state, age, c, phase } = m,
    { root, frame, joints: J, bones } = rig;
  const blend = 1 - Math.exp(-dt * 14);
  const set = (part, k, v, fast) => (part[k] += (v - part[k]) * (fast ? 1 : blend));
  const rise = state === 'Rise' ? sat(age / c.rise) : 1;
  const [bonesDown, dead] = [state === 'Bones', state === 'Death'];

  root.position.copy(m.pos);
  root.rotation.set(0, m.yaw, 0);
  root.scale.setScalar((1 - m.fade) / 16);
  if (bonesDown) {
    rig.lie = m.yaw;
    rig.glow = 0;
    if (!rig.settled)
      for (const b of bones) {
        b.node.position.copy(b.pile.p);
        b.node.quaternion.copy(b.pile.q);
        b.node.scale.setScalar(1);
      }
    rig.settled = true;
    return root.updateMatrixWorld(true);
  }
  rig.settled = false;
  if (dead) crumble(m);
  else {
    rig.fallen = false;
    // Каркас: шаг, взгляд, замах
    const hunts = ['Alert', 'Chase', 'PrepareAttack', 'Attack', 'Recovery'].includes(state) || rise < 1,
      attack = state === 'Attack',
      prep = state === 'PrepareAttack' ? ease(age / c.wind) : attack ? 1 - ease(age / c.contact) : 0,
      strike = attack ? ease(age / c.contact) * ease((c.attack - age) / (c.attack - c.contact)) : 0,
      flinch = sat(m.flash * 5);
    set(m, 'stride', sat(speed / c.run) ** 0.55);
    set(rig, 'reach', hunts ? 1 : 0);
    const walk = m.stride,
      amp = min(1, walk * 2),
      low = 1 - ease((rise - 0.5) / 0.36), // пока не собрался, сидит на корточках
      swing = cos(phase) * walk,
      jerk = sin(Math.floor(t * 1.3 + m.id) * 12.9898) * 0.5; // мёртвые двигаются рывками
    const breath = sin(t * 2.7 + m.id);
    J.pelvis.position.x = 0.42 * sin(phase) * walk + 0.12 * breath;
    J.pelvis.position.y = HIP - 1.5 * amp - cos(2 * phase) * 0.45 * amp - 6.2 * low - 1.1 * strike + 0.085 * breath;
    set(J.pelvis.rotation, 'y', sin(phase) * 0.1 * walk);
    set(
      J.spine.rotation,
      'x',
      0.045 + 0.18 * walk + 0.08 * rig.reach + 0.73 * low + 0.32 * strike - 0.21 * prep + 0.026 * breath,
      rise < 1,
    );
    set(J.spine.rotation, 'z', breath * 0.045 + sin(phase) * 0.084 * walk + 0.16 * prep - 0.11 * strike);
    set(J.ribs.rotation, 'x', 0.05 + 0.08 * rig.reach + 0.55 * low - flinch * 0.42, rise < 1);
    set(J.ribs.rotation, 'y', swing * -0.16 - prep * 0.5 + strike * 0.55, attack);
    set(J.skull.rotation, 'x', -0.12 * rig.reach - 0.55 * low - 0.1 * walk - flinch * 0.3 + 0.15 * prep);
    set(J.skull.rotation, 'y', hunts ? -0.8 * J.ribs.rotation.y : jerk);
    set(J.skull.rotation, 'z', 0.11 * sin(t * 1.9 + m.id) + 0.21 * jerk + 0.24 * flinch);
    const chatter = hunts ? 0.115 * abs(sin(t * 13 + m.id)) : 0;
    // Встав, лязгает челюстью
    const clack = rise < 1 ? 0.6 * sin(Math.PI * sat((rise - 0.87) / 0.13)) : 0;
    set(J.jaw.rotation, 'x', 0.05 + 0.1 * rig.reach + chatter + 0.45 * prep + clack, rise < 1);
    for (const i of [0, 1]) {
      const cycle = (((phase / tau + i / 2) % 1) + 1) % 1,
        stance = cycle < 0.5; // стопа на полу едет назад ровно со скоростью тела
      const z = (stance ? 0.25 - cycle : cycle - 0.75) * c.stride * 16 * amp,
        lift = stance ? 0 : sin((cycle - 0.5) * tau) * walk * 2.4;
      const side = i ? 1 : -1;
      leg(J['thigh' + i], J['shin' + i], J['foot' + i], J.pelvis.position.y - 0.5 - ANKLE - lift, z, lift * 0.16);
      const arm = J['arm' + i],
        fore = J['fore' + i],
        hand = J['hand' + i],
        back = i ? -swing : swing;
      // Левая рука балансирует, правая отводится для удара. Кисть смыкается на рукояти.
      if (!i && rig.armed) {
        set(arm.rotation, 'x', -0.32 + back * 0.29 - 2.05 * prep - 1.31 * strike + flinch * 0.6, attack);
        set(arm.rotation, 'z', -0.26 - 0.33 * prep + 0.35 * strike, attack);
        set(fore.rotation, 'x', -0.94 + 0.14 * prep + 0.69 * strike + back * 0.15, attack);
        set(hand.rotation, 'x', -0.11 + 0.32 * strike, attack);
      } else {
        const reach = rig.reach * (i ? 0.52 : 0.75);
        set(arm.rotation, 'x', back * 0.72 - reach - low * 0.48 + flinch * 0.6 +
          (i ? -0.55 * prep + 0.64 * strike : 0.64 * prep - 1.13 * strike), attack);
        set(arm.rotation, 'z', side * (0.15 + 0.06 * sin(t * 2 + i + m.id) + 0.26 * prep - 0.15 * strike));
        set(fore.rotation, 'x', -0.32 - 0.56 * reach - 0.92 * prep + 0.52 * strike + back * 0.22, attack);
        set(hand.rotation, 'x', -0.08 - 0.24 * rig.reach - 0.32 * prep + 0.33 * strike, attack);
      }
      set(hand.rotation, 'z', side * (0.08 + 0.18 * sin(phase) * walk));
    }
    frame.updateMatrixWorld(true);
    if (rig.armed) {
      // Клинок проходит по диагонали от правого плеча к цели в момент contact.
      const sword = J.sword;
      const cut = attack ? sin(Math.PI * sat((age - c.contact) / (c.attack - c.contact))) : 0;
      J.hand0.getWorldQuaternion(sword.quaternion).invert();
      rig.bladeAngles.set(0.76 - 1.22 * prep + 0.89 * strike + 0.78 * cut + swing * 0.14,
        -0.53 - 0.13 * prep + 0.69 * strike + 0.38 * cut, -0.25 + 0.67 * strike, 'YXZ');
      sword.quaternion.multiply(spin.setFromEuler(rig.bladeAngles));
      sword.updateMatrixWorld(true);
    }
    rig.glow = rise < 1 ? ease((rise - 0.02) / 0.1) * (1.25 + 0.36 * sin(t * 31)) : 1.16 + 0.14 * sin(t * 5.3 + m.id) + prep * 0.9;
    gather(m, rise, t);
  }
  root.updateMatrixWorld(true);
}

// Кости на своих местах; во время подъёма — на пути к ним с пола
function gather({ rig, yaw }, rise, t) {
  // Груда осталась лежать как лежала, хотя сам скелет уже поворачивается к игроку
  spin.setFromAxisAngle(up, (rig.lie ?? yaw) - yaw);
  rig.bones.forEach(({ name, joint, node, pile, p, q }, i) => {
    joint.matrixWorld.decompose(p, q, size);
    node.scale.setScalar(1);
    const [from, to] = name === 'sword' ? [0.57, 0.8] : GATHER[name],
      k = ease((rise - from) / (to - from));
    if (k === 1) {
      node.position.copy(p);
      node.quaternion.copy(q);
      return;
    }
    shift.copy(pile.p).applyQuaternion(spin);
    node.quaternion.copy(spin).multiply(pile.q).slerp(q, k);
    // Сначала груда дрожит, потом кости одна за другой взлетают по дуге
    const tremble = sat(rise / 0.09) * (1 - k);
    node.position.lerpVectors(shift, p, k);
    node.position.y +=
      sin(Math.PI * k) * (4.5 + 0.2 * shift.distanceTo(p)) + 0.45 * tremble * abs(sin(t * 34 + i * 2.4));
    node.position.z += sin(Math.PI * k) * (i % 2 ? 1.85 : -1.85);
    node.position.x += 0.22 * tremble * sin(t * 47 + i * 1.7);
  });
}

// Гибель: связь пропала, кости осыпаются на пол, подскакивают и обращаются в прах
const FALL = 380; // ускорение падения
function crumble({ rig, age, c }) {
  if (!rig.fallen) {
    rig.fallen = true;
    for (const b of rig.bones) {
      b.p.copy(b.node.position);
      b.q.copy(b.node.quaternion);
    }
  }
  rig.glow = sat(1 - age / 0.3);
  rig.bones.forEach(({ name, node, pile, p, q }, i) => {
    const drop = max(0.2, Math.sqrt((2 * max(0, p.y - pile.p.y)) / FALL)),
      late = age - 0.004 * p.y, // ноги подламываются первыми
      k = sat(late / drop),
      hop = sat((late - drop) / 0.24);
    shift.set(pile.p.x * 1.2, pile.p.y, pile.p.z * 1.2);
    node.position.lerpVectors(p, shift, k);
    node.position.y = p.y + (shift.y - p.y) * k * k + (i % 3 + 4.4) * hop * (1 - hop);
    node.quaternion.copy(q).slerp(pile.q, k);
    // Сервер уже выдал отдельный предмет при гибели.
    const dust = name === 'sword' ? sat(1 - age / 0.16) : sat((c.death - age - (i % 5) * 0.025) / 0.3);
    node.scale.setScalar(dust);
    node.position.y *= dust;
  });
}
