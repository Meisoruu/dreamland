// Отпечатки игры на JavaScript, запускать движком самой игры. Части независимы — их можно пустить одновременно:
//   golden.mjs <папка, где лежит game> new|old5|old4|old3|old2|old1|tiles|light
import { createHash } from 'node:crypto';
import path from 'node:path';
import { pathToFileURL } from 'node:url';
const [, , root, part] = process.argv;
const use = (f) => import(pathToFileURL(path.resolve(root, 'game/js', f)).href);
const bytes = (a) => new Uint8Array(a.buffer, a.byteOffset, a.byteLength);
const { Generator } = await use('worldgen.js');

// Возможности мира: flora, caves, trees, land — от нынешних миров к самым старым
const WORLDS = {
  new: [true, 3, true, 2], old5: [true, 3, true, 1], old4: [true, 3, false, 1],
  old3: [true, 2, false, 1], old2: [true, 1, false, 1], old1: [false, 1, false, 1],
};
if (WORLDS[part]) { // точка появления и блоки 338 чанков
  for (const seed of [20, 1234, 777, 2147480001]) {
    const g = new Generator(seed, ...WORLDS[part]), sum = createHash('sha256'), spawn = g.findSpawn();
    sum.update(JSON.stringify(spawn));
    for (const [ox, oz] of [[0, 0], [60, -45]]) {
      for (let cx = -6; cx <= 6; cx++) for (let cz = -6; cz <= 6; cz++) sum.update(bytes(g.generateChunk(cx + ox, cz + oz).data));
    }
    console.log(`| \`${part}\` | ${seed} | ${spawn.x}, ${spawn.y}, ${spawn.z} | \`${sum.digest('hex').slice(0, 12)}\` |`);
  }
}
if (part === 'tiles') { // пиксели RGBA всех плиток по порядку
  const { TILE_NAMES } = await use('blocks.js'), { tilePixels } = await use('textures.js'), sum = createHash('sha256');
  for (let t = 0; t < TILE_NAMES.length; t++) sum.update(bytes(tilePixels(t)));
  console.log('плиток', TILE_NAMES.length, sum.digest('hex'));
}
if (part === 'light') { // уровни света и число граней: 225 чанков нового мира с зерном 20 вокруг нуля
  const { BIG_SIZE, fillBig, buildChunk } = await use('mesh-core.js');
  const g = new Generator(20, ...WORLDS.new), R = 7, world = new Map(), get = (x, z) => world.get(`${x},${z}`);
  for (let cx = -R - 1; cx <= R + 1; cx++) for (let cz = -R - 1; cz <= R + 1; cz++) world.set(`${cx},${cz}`, { ...g.generateChunk(cx, cz), cx, cz });
  const big = new Uint16Array(BIG_SIZE), sky = createHash('sha256'), fire = createHash('sha256'), quads = { solid: 0, cutout: 0, water: 0 };
  let burning = 0;
  for (let cx = -R; cx <= R; cx++) for (let cz = -R; cz <= R; cz++) {
    const c = get(cx, cz), out = buildChunk(big, c.maxY, fillBig(big, get, c), cx, cz);
    sky.update(bytes(out.light));
    if (out.blockLight) { fire.update(bytes(out.blockLight)); burning++; }
    for (const k in quads) quads[k] += (out[k]?.index.length ?? 0) / 6;
  }
  console.log('свет неба', sky.digest('hex').slice(0, 12), 'свет блоков', fire.digest('hex').slice(0, 12), 'чанков с ним', burning, 'граней', JSON.stringify(quads));
}
