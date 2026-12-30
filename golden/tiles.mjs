// Отпечаток каждой плитки отдельно: видно, какая именно разошлась.  node golden/tiles.mjs reference > golden/tiles.txt
import { createHash } from 'node:crypto';
import path from 'node:path';
import { pathToFileURL } from 'node:url';
const use = (f) => import(pathToFileURL(path.resolve(process.argv[2], 'game/js', f)).href);
const { TILE_NAMES } = await use('blocks.js'), { tilePixels } = await use('textures.js');
TILE_NAMES.forEach((name, t) => console.log(name, createHash('sha256').update(tilePixels(t)).digest('hex').slice(0, 12)));
