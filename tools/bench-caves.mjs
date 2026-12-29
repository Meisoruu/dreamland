import { Generator } from '../game/js/worldgen.js';
import { BIG_SIZE, fillBig, buildChunk } from '../game/js/mesh-core.js';
import { cpus } from 'node:os';
console.log(cpus()[0].model);
for (const v of [1, 2]) {
  const times = [],
    mesh = [],
    big = new Uint16Array(BIG_SIZE);
  let faces = 0;
  for (let seed = 0; seed <= 50; seed++) {
    const g = new Generator(seed, true, v),
      chunks = [];
    for (let z = -1; z <= 1; z++)
      for (let x = -1; x <= 1; x++) {
        const t = performance.now();
        chunks.push({ cx: x, cz: z, ...g.generateChunk(x, z) });
        if (seed) times.push(performance.now() - t);
      }
    const t = performance.now(),
      c = chunks[4];
    const max = fillBig(big, (x, z) => chunks[4 + z * 3 + x], c);
    const result = buildChunk(big, c.maxY, max);
    if (seed) {
      mesh.push(performance.now() - t);
      for (const key of ['solid', 'water', 'cutout']) faces += (result[key]?.index.length || 0) / 6;
    }
  }
  const stats = (a) => {
    a.sort((x, y) => x - y);
    return [a.reduce((x, y) => x + y, 0) / a.length, a[Math.floor(a.length * 0.95)]].map((n) => n.toFixed(2));
  };
  console.log(v, 'generation mean/p95', stats(times), 'mesh mean/p95', stats(mesh), 'faces', faces / 50);
}
