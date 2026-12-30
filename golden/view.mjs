// Эталон видимости: какие секции видно из нескольких точек мира с зерном 20 (225 чанков вокруг нуля).
//   view.mjs <папка, где лежит game> <файл json>
import { writeFileSync } from 'node:fs';
import path from 'node:path';
import { pathToFileURL } from 'node:url';
const [, , root, out] = process.argv;
const use = (f) => import(pathToFileURL(path.resolve(root, 'game/js', f)).href);
const { Generator } = await use('worldgen.js'), { sectionLinks, fillPad, PAD_SIZE } = await use('mesh-core.js'), { markVisible } = await use('chunk-view.js');
const R = 7, g = new Generator(20, true, 3, true, 2), world = new Map(), get = (x, z) => world.get(`${x},${z}`);
for (let cx = -R - 1; cx <= R + 1; cx++) for (let cz = -R - 1; cz <= R + 1; cz++) world.set(`${cx},${cz}`, { ...g.generateChunk(cx, cz), cx, cz });
const pad = new Uint16Array(PAD_SIZE), links = [];
for (let cz = -R; cz <= R; cz++) for (let cx = -R; cx <= R; cx++) {
  const c = get(cx, cz);
  fillPad(pad, get, c, c.maxY);
  c.links = sectionLinks(pad, c.maxY);
  links.push([...c.links]);
}
// Точки: у спавна, высоко, в толще камня, под землёй в пустотах, у края области, над миром и под ним
const points = [[0.5, 91.6, 0.5, 7], [0.5, 60.2, 0.5, 7], [8.3, 140, -4.4, 7], [10.5, 20.5, 10.5, 7], [30.5, 95.1, -20.5, 5], [-44.2, 88, 31.7, 4], [0, -5, 0, 7], [-0.001, 84, -0.001, 6]];
for (let n = 0, seed = 1; n < 24; n++) {
  let x, y, z;
  do { // случайная пустая клетка под землёй
    seed = (Math.imul(seed, 1103515245) + 12345) >>> 0;
    x = (seed % 96) - 48; y = 4 + ((seed >>> 7) % 70); z = ((seed >>> 14) % 96) - 48;
  } while (get(Math.floor(x / 16), Math.floor(z / 16)).data[(y << 8) | ((z & 15) << 4) | (x & 15)]);
  points.push([x + 0.5, y + 0.5, z + 0.5, 4]);
}
const views = points.map(([x, y, z, r]) => {
  for (const c of world.values()) { c.lo = 99; c.hi = -1; }
  const inside = (cx, cz) => (Math.max(Math.abs(cx), Math.abs(cz)) <= R ? get(cx, cz) : undefined);
  markVisible(x, y, z, r, inside);
  const seen = [], cx0 = Math.floor(x / 16) - r, cz0 = Math.floor(z / 16) - r;
  for (let j = 0; j <= r * 2; j++) for (let i = 0; i <= r * 2; i++) { const c = inside(cx0 + i, cz0 + j); seen.push(c ? [c.lo, c.hi] : null); }
  return { eye: [x, y, z], radius: r, seen };
});
writeFileSync(out, JSON.stringify({ links, views }));
console.log('точек', views.length, 'видно секций', views.map((v) => v.seen.reduce((s, c) => s + (c && c[0] <= c[1] ? c[1] - c[0] + 1 : 0), 0)).join(' '));
