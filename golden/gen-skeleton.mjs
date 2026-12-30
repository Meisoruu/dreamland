// Кости скелета прежней игры → crates/client/src/mobs/skeleton.json: имя, родитель, сустав, коробки
// [плитка, середина ×3, размер ×3, светится ли], у меча — коробка вокруг него.  node golden/gen-skeleton.mjs reference
import fs from 'node:fs';
import path from 'node:path';
import { use } from './lib.mjs';
const { skeletonModel } = await use('skeleton-model.js');
const rows = Object.entries(skeletonModel).map(([name, [parent, at, boxes, body]]) =>
  JSON.stringify([name, parent, at, boxes.map((b) => [...b.slice(0, 7), b[7] ? 1 : 0]), body?.slice(0, 7) ?? null]));
fs.mkdirSync('crates/client/src/mobs', { recursive: true });
fs.writeFileSync('crates/client/src/mobs/skeleton.json', `[\n${rows.join(',\n')}\n]\n`);
fs.copyFileSync(path.join(process.argv[2], 'game/models/skeleton.png'), 'crates/art/data/skeleton.png');
