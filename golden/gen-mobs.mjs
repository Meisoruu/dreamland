// Модели скелета, Сумрачника и Камнеспина из прежней игры (там они выгружены из Blockbench: art/*.bbmodel) →
// crates/client/src/mobs/*.json и картинки. Строка: имя, родитель, сустав, коробки [ячейка, середина ×3, размер ×3,
// светится ли], у меча — коробка вокруг него.   node golden/gen-mobs.mjs <папка прежней игры>
import fs from 'node:fs';
import path from 'node:path';
import { use } from './lib.mjs';
const { skeletonModel } = await use('skeleton-model.js'), { duskModel } = await use('dusk-model.js'), { cragModel } = await use('crag-model.js');
const flat = Object.fromEntries(Object.entries(duskModel).map(([name, [at, boxes]]) => [name, [name === 'body' ? null : 'body', at, boxes]]));
for (const [kind, model] of Object.entries({ skeleton: skeletonModel, dusk: flat, crag: cragModel })) {
  const rows = Object.entries(model).map(([name, [parent, at, boxes, body]]) =>
    JSON.stringify([name, parent, at, boxes.map((b) => [...b.slice(0, 7), b[7] ? 1 : 0]), body?.slice(0, 7) ?? null]));
  fs.writeFileSync(`crates/client/src/mobs/${kind}.json`, `[\n${rows.join(',\n')}\n]\n`);
  fs.copyFileSync(path.join(process.argv[2], `game/models/${kind}.png`), `crates/art/data/${kind}.png`);
}
