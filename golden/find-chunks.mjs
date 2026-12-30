// Где искать чанки для эталона сборки: печатает, в каких чанках больше всего нужных блоков.
//   find-chunks.mjs <папка, где лежит game> <зерно> <радиус>
import path from 'node:path';
import { pathToFileURL } from 'node:url';
const [, , root, seed, radius] = process.argv;
const use = (f) => import(pathToFileURL(path.resolve(root, 'game/js', f)).href);
const { Generator } = await use('worldgen.js'), { BLOCKS } = await use('blocks.js');
const id = (name) => BLOCKS.findIndex((b) => b.name === name);
const want = {
  листва: ['leaves'], берёза: ['birch_leaves'], ель: ['spruce_leaves'], снег: ['snowy_grass'], акация: ['acacia_leaves'], ива: ['willow_leaves'],
  болото: ['mud'], вода: ['water'], кувшинки: ['lily_pad'], рельсы: ['rail', 'rail_x'], паутина: ['web'], лава: ['lava'], магма: ['magma'],
  кристаллы: ['crystal', 'amethyst'], песок: ['sand'], красный: ['red_sand'], кактус: ['cactus'], грядки: ['carrot', 'potato', 'wheat', 'tomato'],
  родник: ['spring_water'], кости: ['bone_pile'], лёд: ['ice'],
};
const g = new Generator(Number(seed), true, 3, true, 2), best = {}, R = Number(radius);
for (let cx = -R; cx <= R; cx++) for (let cz = -R; cz <= R; cz++) {
  const count = new Uint32Array(BLOCKS.length);
  for (const b of g.generateChunk(cx, cz).data) count[b]++;
  for (const [what, names] of Object.entries(want)) {
    const n = names.reduce((s, name) => s + (count[id(name)] ?? 0), 0);
    if (n > (best[what]?.n ?? 0)) best[what] = { n, cx, cz };
  }
}
for (const [what, b] of Object.entries(best)) console.log(seed, what, b.cx, b.cz, b.n);
