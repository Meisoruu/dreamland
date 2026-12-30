// Записи игрока: ходьба, прыжки, вода, уступы, край в приседе, полёт, случайные блоки → golden/player.{json,bin}.gz.
// В json — из чего сложены площадки, в bin — ввод и всё состояние игрока после каждого кадра.
import { mulberry32, Numbers, saveJson, use } from './lib.mjs';
const B = await use('blocks.js'), { Player } = await use('player.js');
const id = (name) => { const b = B.BLOCKS.find((b) => b.name === name); if (!b) throw new Error(name); return b.id; };
const SIZE = 40, Y = 64, ids = [], r0 = mulberry32(5);
const floor = (name = 'stone') => [-SIZE, 0, -SIZE, SIZE, Y - 1, SIZE, id(name)];
const box = (x0, y0, z0, x1, y1, z1, name) => [x0, Y + y0, z0, x1, Y + y1, z1, typeof name === 'number' ? name : id(name)];
const stairs = B.BLOCKS.filter((b) => /stairs|slab|fence|gate|door|bed|campfire|chest|cactus|lantern|trough|barrel/.test(b.name)).map((b) => b.id);

const arenas = {
  walk: { boxes: [floor(), ...Array.from({ length: 60 }, () => { const x = Math.floor(r0() * 30 - 15), z = Math.floor(r0() * 30 - 15); return box(x, 0, z, x, 0, z, r0() < 0.5 ? 'stone' : stairs[Math.floor(r0() * stairs.length)]); })], jump: 0.1, sneak: 0, sprint: 0.5 },
  climb: { boxes: [floor(), box(4, 0, -20, 6, 1, 20, 'stone'), box(-6, 0, -20, -5, 2, 20, 'dirt'), box(-20, 0, 6, 20, 0, 7, 'planks'), box(-20, 0, 8, 20, 1, 9, 'log'), box(-20, 0, -8, 0, 1, -8, 'cactus'), box(1, 0, -8, 20, 0, -8, stairs[3]), box(-20, 3, -20, 20, 3, -14, 'glass')], jump: 0.7, sneak: 0.05, sprint: 0.6 },
  water: { boxes: [floor(), box(-15, -6, -15, 15, -1, 15, 'water'), box(-3, -6, -3, 3, -3, 3, 'sand'), box(5, -6, 0, 6, -2, 9, 'stone'), box(-9, -6, 0, -8, 0, 9, 'dirt'), box(0, -2, -10, 6, -2, -8, stairs[1]), box(9, -1, -15, 9, -1, 15, 'planks')], jump: 0.55, sneak: 0.1, sprint: 0.3 },
  edge: { boxes: [[-SIZE, 0, -SIZE, SIZE, 20, SIZE, id('stone')], box(-3, 0, -3, 3, 0, 3, 'grass'), box(4, 0, 0, 8, 0, 0, 'planks'), box(0, 0, 4, 0, 0, 9, stairs[0]), box(-9, -1, -9, -4, -1, 9, 'dirt')], jump: 0.05, sneak: 0.85, sprint: 0.2, home: true },
  fly: { boxes: [floor(), box(5, 0, 5, 8, 9, 8, 'stone'), box(-9, 4, -9, -2, 4, -2, 'glass')], jump: 0.4, sneak: 0.3, sprint: 0.5, fly: true },
  jumble: { boxes: [floor(), ...Array.from({ length: 1500 }, () => { const x = Math.floor(r0() * 24 - 12), y = Math.floor(r0() * 5), z = Math.floor(r0() * 24 - 12); return box(x, y, z, x, y, z, Math.floor(r0() * B.BLOCKS.length)); })], jump: 0.5, sneak: 0.15, sprint: 0.5, lag: true, auto: true },
};

const out = new Numbers(), FRAMES = 3600;
for (const [name, a] of Object.entries(arenas)) {
  const cells = new Map();
  for (const [x0, y0, z0, x1, y1, z1, b] of a.boxes) if (y1 > Y - 8 || a.home) for (let x = x0; x <= x1; x++) for (let y = Math.max(y0, Y - 45); y <= y1; y++) for (let z = z0; z <= z1; z++) cells.set(`${x},${y},${z}`, b);
  const inside = (v) => v >= -SIZE && v <= SIZE;
  const world = { getBlock: (x, y, z) => (!inside(x) || !inside(z) ? -1 : cells.get(`${x},${y},${z}`) ?? 0) };
  const p = new Player(world), r = mulberry32(name.length * 1000 + 7);
  p.pos.set(0.5, Y + 6, 0.5);
  p.flyAllowed = !!a.fly;
  p.autoJump = !!a.auto;
  const input = { forward: 0, strafe: 0, jump: false, sneak: false, sprint: false, cancelSprint() { this.cancelled = true; } };
  const seen = { climb: 0, crouch: 0, inWater: 0, onGround: 0, fly: 0, fell: 0, mounted: 0 };
  let turn = 0;
  for (let n = 0; n < FRAMES; n++) {
    if (r() < 0.04) input.forward = [1, 1, 1, 0, -1, 0.6][Math.floor(r() * 6)];
    if (r() < 0.04) input.strafe = [0, 0, 1, -1, 0.4][Math.floor(r() * 5)];
    if (r() < 0.08) input.jump = r() < a.jump;
    if (r() < 0.03) input.sneak = r() < a.sneak;
    if (r() < 0.03) input.sprint = r() < a.sprint;
    if (r() < 0.02) turn = (r() - 0.5) * 0.15;
    p.yaw += turn;
    const dt = a.lag && r() < 0.05 ? 0.05 + r() * 0.05 : 1 / 60 + (r() - 0.5) * 0.002;
    // Действия вне обычного кадра: взлёт, перенос, снаряжение, усталость, выталкивание
    let act = 0, arg = 0;
    if (a.fly && r() < 0.01) { act = 1; p.toggleFly(); }
    else if (r() < 0.002 || (a.home && p.pos.y < Y - 30)) { act = 2; p.pos.set(0.5, Y + 3, 0.5); }
    else if (r() < 0.003) { act = 3; arg = p.pace = [1, 1.15, 0.85][Math.floor(r() * 3)]; }
    else if (r() < 0.003) { act = 4; arg = p.exhausted = r() < 0.5; }
    else if (r() < 0.01) { act = 5; p.unstuck(); }
    input.cancelled = false;
    p.update(dt, input);
    out.push(dt, p.yaw, input.forward, input.strafe, input.jump * 1 + input.sneak * 2 + input.sprint * 4, act, arg);
    out.push(p.pos.x, p.pos.y, p.pos.z, p.vel.x, p.vel.y, p.vel.z, p.fell, p.targetSpeed, p.stepLift || 0, p.mounted);
    out.push(p.onGround * 1 + p.inWater * 2 + p.hitWall * 4 + p.crouch * 8 + !!p.climb * 16 + !!p.jumped * 32 + p.grabbed * 64 + p.fly * 128 + input.cancelled * 256);
    const cactus = p.touching(B.CACTUS), fire = p.touchingModel(id('campfire_lit'));
    out.push(cactus ? cactus.x * 1e4 + cactus.z : -1e9, fire ? fire.x * 1e4 + fire.z : -1e9, p.climb ? p.climb.time + p.climb.hands[0].y + p.climb.hands[1].x : 0);
    for (const k in seen) if (p[k]) seen[k]++;
    if (n % 50 === 0) { p.fell = p.mounted = p.stepLift = 0; p.jumped = p.grabbed = false; }
  }
  console.log(name, JSON.stringify(seen));
}
saveJson('player.json.gz', { frames: FRAMES, size: SIZE, y: Y, fields: 21, arenas: Object.entries(arenas).map(([name, a]) => ({ name, boxes: a.boxes, fly: !!a.fly, auto: !!a.auto })) });
out.save('player.bin.gz');
