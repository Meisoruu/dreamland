// Номера блоков и плиток из golden/tables.json → crates/core/src/blocks/ids.rs. Руками этот файл не правят.
import fs from 'node:fs';
import path from 'node:path';
const dir = import.meta.dirname, t = JSON.parse(fs.readFileSync(path.join(dir, 'tables.json'), 'utf8'));
const lines = ['//! Номера блоков и плиток. Файл сделан скриптом golden/gen-ids.mjs из таблиц игры на JavaScript — руками не править.',
  '//! Порядок менять нельзя: номера лежат в сообщениях сети, новое — только в конец.', '', 'use super::Id;', ''];
for (const b of t.blocks) lines.push(`pub const ${b.name.toUpperCase()}: Id = ${b.id};`);
lines.push('', '/// Плитки атласа', 'pub mod tile {');
t.tileNames.forEach((n, i) => lines.push(`    pub const ${n.toUpperCase()}: u16 = ${i};`));
lines.push('}', '', '/// Имена плиток по порядку номеров', `pub const TILE_NAMES: [&str; ${t.tileNames.length}] = [`, ...t.tileNames.map((n) => `    "${n}",`), '];', '');
fs.writeFileSync(path.join(dir, '../crates/core/src/blocks/ids.rs'), lines.join('\n'));
console.log('блоков', t.blocks.length, 'плиток', t.tileNames.length);
