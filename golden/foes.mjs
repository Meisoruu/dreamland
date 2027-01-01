// Движения новых моделей: скелет, Сумрачник и Камнеспин с его приёмами. Место каждой коробки, ячейка, свет, меч.
//   node golden/foes.mjs <папка прежней игры с новыми моделями>
// Медведь появился позже, он в своём файле: node golden/foes.mjs <папка> bear → foes-bear.json.gz
import path from 'node:path';
import { pathToFileURL } from 'node:url';
import { mulberry32, saveJson, use } from './lib.mjs';
const T = await import(pathToFileURL(path.resolve(process.argv[2], 'node_modules/three/build/three.module.js')).href);
const { rig, pose } = await use('enemy-rig.js'), { species, swordsman, cragMoves, bearMoves } = await use('enemy-config.js');
const { SNAPS } = await use('skeleton-rig.js');
const int = (v) => Math.round(v * 1e4) || 0;
const rows = (e) => [0, 4, 8, 12, 1, 5, 9, 13, 2, 6, 10, 14].map((k) => int(e[k]));
const calm = ['Idle', 'Wander', 'Alert', 'Chase', 'PrepareAttack', 'Attack', 'Recovery', 'Hurt'];
const furry = process.argv[3] === 'bear', moves = furry ? bearMoves : cragMoves;
const out = furry ? { blows: moves } : { snaps: SNAPS, blows: moves };
const who = furry ? [['bear', 5, false], ['bear', 8, false]]
  : [['dusk', 4, false], ['dusk', 7, false], ['crag', 6, false], ['crag', 9, false], ['skeleton', 11, false], ['skeleton', 12, true]];
out.foes = who.map(([kind, id, armed]) => {
  const r = mulberry32(id * 31 + 5), c = armed ? swordsman : species[kind], bones = kind === 'skeleton', crag = kind === 'crag' || furry, count = Object.keys(moves).length;
  const m = { id, kind, c, rig: rig(kind, id, armed), pos: new T.Vector3(3, 20, -5), phase: 0, yaw: 0.4, flash: 0, stride: 0, state: bones ? 'Bones' : 'Idle', age: 0, fade: 0, target: 0 };
  const parts = m.rig.parts.map((p) => [p.color.r, p.color.g, p.color.b].map(int).concat(p.glow ? 1 : 0, p.tile));
  const steps = [];
  let t = 50 + id, plan = bones ? [['Bones', 0.3], ['Rise', c.rise]] : [], left = 0.2, kinds = 0;
  for (let k = 0; k < 900; k++) {
    const dt = 0.008 + r() * 0.012;
    t += dt;
    m.age += dt;
    left -= dt;
    if (left <= 0 && m.state !== 'Death') {
      const last = k > 780;
      if (!plan.length && !last && crag && r() < 0.6) {
        const move = Object.keys(moves)[kinds++ % count], a = moves[move];
        plan = [['PrepareAttack', a.wind, move], ['Attack', a.attack, move], ['Recovery', a.recover, move]];
      }
      const [state, time, move] = last ? ['Death', 9] : plan.shift() ?? [calm[Math.floor(r() * (crag ? 4 : calm.length))], 0.15 + r() * 0.9];
      m.state = state; m.age = 0; left = time; m.move = move; m.target = r() < 0.5 ? 1 : 0;
      if (r() < 0.3) m.flash = 0.23;
    }
    m.flash = Math.max(0, m.flash - dt);
    if (m.state === 'Death') m.fade = Math.min(1, m.age / 1.6);
    const still = ['Bones', 'Rise', 'Death'].includes(m.state), speed = still ? 0 : r() < 0.98 && k % 200 < 140 ? (furry && k % 400 < 200 ? c.walk : c.run * 0.8) : 0;
    m.pos.x += Math.sin(m.yaw) * speed * dt;
    m.pos.z += Math.cos(m.yaw) * speed * dt;
    m.phase += speed * dt * Math.PI * 2 / (speed < c.runThreshold ? c.walkStride : c.stride);
    if (!still) m.yaw += (r() - 0.5) * 0.1;
    pose(m, dt, t, speed);
    const step = [dt, t, m.pos.x, m.pos.y, m.pos.z, m.yaw, m.phase, m.flash, m.state, m.age, m.fade, m.target, speed, m.move ?? null];
    const keep = k % 45 === 44 || (m.state === 'Attack' && k % 9 === 0) || (m.state === 'Rise' && k % 24 === 0) || (m.state === 'Death' && k % 12 === 0);
    if (keep) step.push(m.rig.parts.flatMap((p) => rows(p.node.matrixWorld.elements)), m.rig.glow ?? -1, m.rig.blade ? rows(m.rig.blade.matrixWorld.elements) : null);
    steps.push(step);
  }
  return { kind, id, armed, parts, steps };
});
saveJson(furry ? 'foes-bear.json.gz' : 'foes.json.gz', out);
