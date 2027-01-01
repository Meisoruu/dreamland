// Модели скелета, Сумрачника и Камнеспина из прежней игры (там они выгружены из Blockbench: art/*.bbmodel) →
// crates/client/src/mobs/*.json и картинки; у медведя ещё и движения из Blockbench (bear-clips.json). Строка: имя, родитель, сустав, коробки [ячейка, середина ×3, размер ×3,
// светится ли], у меча — коробка вокруг него.   node golden/gen-mobs.mjs <папка прежней игры> [кто]
// Движение: имя, кадров в секунду, кадров, дорожки [сустав, что двигает, ключи [кадр, x, y, z, плавно ли]].
import fs from 'node:fs';
import path from 'node:path';
import { use } from './lib.mjs';
const { skeletonModel } = await use('skeleton-model.js'), { duskModel } = await use('dusk-model.js'), { cragModel } = await use('crag-model.js');
const { bearModel } = await use('bear-model.js'), { bearClips } = await use('bear-clips.js');
const only = process.argv[3];
const flat = Object.fromEntries(Object.entries(duskModel).map(([name, [at, boxes]]) => [name, [name === 'body' ? null : 'body', at, boxes]]));
for (const [kind, model] of Object.entries({ skeleton: skeletonModel, dusk: flat, crag: cragModel, bear: bearModel })) {
  if (only && kind !== only) continue;
  const rows = Object.entries(model).map(([name, [parent, at, boxes, body]]) =>
    JSON.stringify([name, parent, at, boxes.map((b) => [...b.slice(0, 7), b[7] ? 1 : 0]), body?.slice(0, 7) ?? null]));
  fs.writeFileSync(`crates/client/src/mobs/${kind}.json`, `[\n${rows.join(',\n')}\n]\n`);
  fs.copyFileSync(path.join(process.argv[2], `game/models/${kind}.png`), `crates/art/data/${kind}.png`);
}
if (!only || only === 'bear') {
  const rows = Object.entries(bearClips).map(([name, { fps, frames, tracks }]) =>
    `[${JSON.stringify(name)}, ${fps}, ${frames}, [\n${tracks.map((t) => '  ' + JSON.stringify(t)).join(',\n')}\n]]`);
  fs.writeFileSync('crates/client/src/mobs/bear-clips.json', `[\n${rows.join(',\n')}\n]\n`);
}
