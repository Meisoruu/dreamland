// Модели инструментов прежней игры → компактные файлы crates/art/data/*.bin: число вершин и номеров (u32),
// места, нормали, развёртка (f32), номера вершин (u16). Картинки копируются как есть.
import fs from 'node:fs';
import path from 'node:path';

const game = process.argv[2], out = 'crates/art/data';
fs.mkdirSync(out, { recursive: true });
for (const name of ['stone_axe', 'stone_pickaxe', 'stone_shovel', 'stone_sword', 'blunt_stone_sword', 'iron_hoe']) {
  const from = path.join(game, 'game/models', name);
  const { attributes: a, index } = JSON.parse(fs.readFileSync(from + '.json', 'utf8')).data;
  const n = a.position.array.length / 3;
  const list = index ? index.array : Array.from({ length: n }, (_, i) => i);
  fs.writeFileSync(path.join(out, name + '.bin'), Buffer.concat([
    Buffer.from(new Uint32Array([n, list.length]).buffer),
    ...[a.position, a.normal, a.uv].map((v) => Buffer.from(new Float32Array(v.array).buffer)),
    Buffer.from(new Uint16Array(list).buffer),
  ]));
  fs.copyFileSync(from + '.png', path.join(out, name + '.png'));
  console.log(name, n, list.length / 3);
}
