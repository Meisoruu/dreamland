// Знаки, которые разрешены в нике (\p{L} и \p{N}), — ровно те, что понимает прежняя игра → protocol/letters.rs.
import fs from 'node:fs';
import path from 'node:path';
const rows = [];
let from = -1;
for (let c = 0; c <= 0x110000; c++) {
  const yes = c < 0x110000 && !(c >= 0xd800 && c < 0xe000) && /[\p{L}\p{N}]/u.test(String.fromCodePoint(c));
  if (yes && from < 0) from = c;
  if (!yes && from >= 0) { rows.push([from, c - 1]); from = -1; }
}
const hex = (n) => '0x' + n.toString(16);
const lines = [];
for (let i = 0; i < rows.length; i += 6) lines.push('    ' + rows.slice(i, i + 6).map(([a, b]) => `(${hex(a)}, ${hex(b)})`).join(', ') + ',');
fs.writeFileSync(path.resolve(import.meta.dirname, '../crates/core/src/protocol/letters.rs'),
  `//! Буквы и цифры всех языков: от и до включительно. Составлено \`golden/gen-letters.mjs\`, руками не править.\n\n#[rustfmt::skip]\npub const LETTERS: [(u32, u32); ${rows.length}] = [\n${lines.join('\n')}\n];\n`);
console.log(rows.length);
