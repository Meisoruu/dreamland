// Номера блоков и плиток из golden/tables.json → crates/core/src/blocks/ids.rs. Руками этот файл не правят.
import fs from 'node:fs';
import path from 'node:path';
const dir = import.meta.dirname, t = JSON.parse(fs.readFileSync(path.join(dir, 'tables.json'), 'utf8'));
// Чего в прежней игре нет: новое — только в конец обоих списков
for (const name of ['diamond_ore']) {
  t.blocks.push({ id: t.blocks.length, name });
  t.tileNames.push(name);
}
// Лежачие брёвна: плитки у них от стоячих
for (const log of ['log', 'birch_log', 'spruce_log', 'acacia_log'])
  for (const axis of ['x', 'z']) t.blocks.push({ id: t.blocks.length, name: `${log}_${axis}` });
// Саженцы
for (const wood of ['oak', 'birch', 'spruce', 'acacia', 'willow']) {
  t.blocks.push({ id: t.blocks.length, name: `${wood}_sapling` });
  t.tileNames.push(`bloom_${wood}_sapling`);
}
const lines = ['//! Номера блоков и плиток. Файл сделан скриптом golden/gen-ids.mjs из таблиц игры на JavaScript — руками не править.',
  '//! Порядок менять нельзя: номера лежат в сообщениях сети, новое — только в конец.', '', 'use super::Id;', ''];
for (const b of t.blocks) lines.push(`pub const ${b.name.toUpperCase()}: Id = ${b.id};`);
lines.push('', '/// Плитки атласа', 'pub mod tile {');
t.tileNames.forEach((n, i) => lines.push(`    pub const ${n.toUpperCase()}: u16 = ${i};`));
lines.push('}', '', '/// Имена плиток по порядку номеров', `pub const TILE_NAMES: [&str; ${t.tileNames.length}] = [`, ...t.tileNames.map((n) => `    "${n}",`), '];', '');
fs.writeFileSync(path.join(dir, '../crates/core/src/blocks/ids.rs'), lines.join('\n'));
console.log('блоков', t.blocks.length, 'плиток', t.tileNames.length);
