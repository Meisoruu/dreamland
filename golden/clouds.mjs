// Облака: погода, плотность в точках, сетка с постройками и игроками → golden/clouds.bin.gz.
import { mulberry32, Numbers, use } from './lib.mjs';
const F = await use('cloud-field.js'), G = await use('cloud-grid.js');
const out = new Numbers(), r = mulberry32(77);
const put = (s) => { const w = s.wind, c = s.cover; out.push(w.mode === 'fixed', w.t0, w.ox, w.oz, w.vx, w.vz, c.mode === 'fixed', c.t0, c.from ?? -1, c.value); };
for (const seed of [1, 777, 2 ** 31 - 1]) {
  const field = new F.CloudField(seed);
  let sky = F.defaultSky(), t = 0;
  for (let k = 0; k < 40; k++) {
    t += r() * 300;
    const kind = Math.floor(r() * 5), a = (r() - 0.5) * 50, b = (r() - 0.5) * 50;
    if (kind === 0) sky = field.sky.setWind(sky, t, [a, b]);
    if (kind === 1) sky = field.sky.setWind(sky, t, 'auto');
    if (kind === 2) sky = field.sky.setCover(sky, t, a / 20);
    if (kind === 3) sky = field.sky.setCover(sky, t, 'auto');
    const at = t + r() * 25, f = field.frame(sky, at);
    put(sky);
    out.push(f.ox, f.oz, f.dx, f.dz, f.windy, f.cover, f.thr);
    const wall = (x, z) => Math.max(0, 1 - Math.hypot(x - 10, z + 5) / 6);
    const push = [{ x: 3, z: 4, r: 5, s: 0.9 }, { x: -20, z: 8, r: 3, s: 0.4 }];
    for (let i = 0; i < 60; i++) {
      const x = (r() - 0.5) * 100, z = (r() - 0.5) * 100;
      out.push(x, z, field.density(x, z, f), field.density(x, z, f, wall, push));
    }
  }
  // Сетка: камера идёт, постройки появляются и сносятся, время считать кончается
  const grid = new G.CloudGrid(field, { cell: seed === 777 ? 8 : 4, n: 24 });
  let cam = 0;
  for (let k = 0; k < 160; k++) {
    t += k === 90 ? 30 : r() * 0.06;
    cam += r() * 3;
    if (k % 20 === 3) {
      const flat = [];
      for (let i = 0; i < 6; i++) flat.push(Math.floor(cam / 4) + Math.floor(r() * 12) - 6, Math.floor(r() * 12) - 6, Math.floor(r() * 12));
      grid.updateObstacles(flat);
      out.push(...flat);
    }
    if (k % 40 === 7) { const flat = [0, 1, 9, 2, 3, 4]; grid.setChunkObstacles(0, 0, flat); }
    const budget = Math.floor(r() * 30);
    let left = 0;
    const done = grid.step(t, { sky, camX: cam, camZ: -cam / 2, pushers: k % 3 ? [{ x: cam, z: 0, r: 6, s: 0.8 }] : null, obstacles: k < 130 }, budget, () => left++);
    out.push(t, cam, budget, done, grid.alpha(t), ...grid.origin);
    if (done) { out.push(...grid.a, ...grid.b); for (const v of grid.rg) out.push(v); }
  }
}
out.save('clouds.bin.gz');
