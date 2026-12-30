// Эталон поиска: ближайшие родник, шахта и биом из разных точек, сооружения в прямоугольнике. Все виды миров.
import { mulberry32, saveJson, use } from './lib.mjs';
const { Generator } = await use('worldgen.js');
const { WORLD_LIMIT } = await use('config.js');
const { BIOME_NAMES } = await use('biomes.js').catch(() => ({}));
const biomes = BIOME_NAMES?.length ?? 16, r = mulberry32(77), out = { biomes, worlds: [] };
const spot = (far) => Math.floor((r() * 2 - 1) * far);
for (const [seed, flora, version, trees, land] of [[20, true, 3, true, 2], [12345, true, 3, true, 2], [1, true, 3, true, 1], [73, true, 2, false, 1], [7, false, 1, false, 1]]) {
  const g = new Generator(seed, flora, version, trees, land), w = { seed, flora, version, trees, land, places: [], biomes: [], areas: [] };
  const at = [[0, 0], [WORLD_LIMIT - 40, 100], [-WORLD_LIMIT, -WORLD_LIMIT]];
  for (let i = 0; i < 9; i++) at.push([spot(9000), spot(9000)]);
  for (const [x, z] of at) for (const kind of ['spring', 'mine'])
    for (const far of [2000, 300]) { const p = g.locate(kind, x + 0.25, z, far); w.places.push([x + 0.25, z, kind, far, p && [p.x, p.y, p.z]]); }
  for (const [x, z] of at.slice(0, 5)) for (let b = 0; b < biomes; b++) { const p = g.locateBiome(b, x, z, 1200); w.biomes.push([x, z, b, p && [p.x, p.y, p.z]]); }
  for (const [x, z] of at) {
    const q = [x + spot(700), z + spot(700)];
    w.areas.push([[x, z], q, g.featuresIn(x, z, ...q).map((p) => [p.kind, p.x, p.y, p.z, p.box.x0, p.box.y0, p.box.z0, p.box.x1, p.box.y1, p.box.z1])]);
  }
  out.worlds.push(w);
}
saveJson('locate.json.gz', out);
console.log(out.worlds.map((w) => [w.places.filter((p) => p[4]).length, w.biomes.filter((b) => b[3]).length, w.areas.flatMap((a) => a[2]).length].join('/')).join(' '), 'биомов', biomes);
