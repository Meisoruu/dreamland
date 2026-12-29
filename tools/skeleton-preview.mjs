// Выборка игровых поз для шкалы времени Blender. Единицы здесь — 1/16 блока.
import * as T from 'three';
import { skeletonRig } from '../game/js/skeleton-rig.js';
import { swordsman as c } from '../game/js/enemy-config.js';

const rig = skeletonRig(1, true);
const m = { rig, id: 1, pos: new T.Vector3(), c, yaw: 0, fade: 0, flash: 0, stride: 0, phase: 0 };
const frames = [], light = [], markers = {};
const nodes = Object.fromEntries(rig.bones.map(({ name, node }) => [name, node]));
const dt = 1 / 30;

function clip(state, duration, speed = 0) {
  markers[frames.length + 1] = state;
  m.state = state;
  for (let i = 0; i < Math.round(duration / dt); i++) {
    m.age = (i + 1) * dt;
    m.phase += (speed * dt * 2 * Math.PI) / c.stride;
    rig.pose(m, dt, frames.length * dt, speed);
    const pose = {};
    for (const { name, node, parent } of rig.bones) {
      const p = node.position.clone(), q = node.quaternion.clone();
      if (parent) {
        const inv = nodes[parent].quaternion.clone().invert();
        p.sub(nodes[parent].position).applyQuaternion(inv);
        q.premultiply(inv);
      }
      // (x, y, z) Three → (x, -z, y) Blender. Масштаб при распаде применяется только к кубам.
      pose[name] = [[p.x, -p.z, p.y], [q.w, q.x, -q.z, q.y], node.scale.x];
    }
    frames.push(pose);
    light.push(rig.glow);
  }
}
clip('Bones', 0.6);
clip('Rise', c.rise);
clip('Alert', 1.1);
clip('Chase', 1.7, c.run);
clip('PrepareAttack', c.wind);
clip('Attack', c.attack);
clip('Recovery', c.recover);
clip('Death', c.death);
process.stdout.write(JSON.stringify({ frames, light, markers }));

