// Переносит рисунки «по строкам из букв» из игры на JavaScript в crates/art/src/sprites.rs: набирать их руками незачем
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const read = (f) => fs.readFileSync(path.join(root, 'reference/game/js', f), 'utf8');
const grab = (text, name) => { // «const name = …;» верхнего уровня
  const from = text.indexOf(`const ${name} = `);
  if (from < 0) throw new Error(`нет ${name}`);
  const end = /\n[\]})]+;/.exec(text.slice(from));
  const line = text.indexOf('\n', from);
  const one = text.slice(from, line);
  return one.trimEnd().endsWith(';') ? one : text.slice(from, from + end.index + end[0].length);
};
const run = (text, names, out) => new Function(`${names.map((n) => grab(text, n)).join('\n')}\nreturn ${out};`)();

const land = run(read('land-textures.js'), ['DRY', 'SEDGE', 'FROST', 'WOOD', 'GREEN', 'sprites', 'ROOTS_SIDE', 'ROOTS_TOP', 'BIRCH_MARKS',
  'SPRUCE_BARK', 'ACACIA_BARK', 'SNOW_FRINGE', 'ICE_LINES', 'PODZOL_FRINGE'],
'{ sprites, ROOTS_SIDE, ROOTS_TOP, BIRCH_MARKS, SPRUCE_BARK, ACACIA_BARK, SNOW_FRINGE, ICE_LINES, PODZOL_FRINGE }');
const wild = run(read('flower-sprites.js'), ['heads', 'ink', 'foliage', 'groundColors', 'groundArt'], '{ heads, ink, foliage, groundColors, groundArt }');
// «const leaves» в flower-sprites.js записан в две строки
const leaves = new Function(`return ${/const leaves = (\{[^}]+\});/.exec(read('flower-sprites.js'))[1]};`)();

const hex = (v) => `0x${v.toString(16).padStart(6, '0')}`;
const rows = (list, pad) => list.map((r) => `${pad}"${r}",\n`).join('');
const inks = (o) => Object.entries(o).map(([k, v]) => `(b'${k}', ${hex(v)})`).join(', ');
let out = `//! Рисунки по строкам из букв — перенесены программой golden/gen-sprites.mjs, руками не править

use crate::kit::Ink;

`;
for (const name of ['ROOTS_SIDE', 'ROOTS_TOP', 'BIRCH_MARKS', 'SPRUCE_BARK', 'ACACIA_BARK', 'SNOW_FRINGE', 'ICE_LINES', 'PODZOL_FRINGE']) {
  out += `pub const ${name}: &[&str] = &[\n${rows(land[name], '    ')}];\n`;
}
out += `\n/// Головки цветов, 9 точек в ширину\npub const HEADS: [(&str, &[&str]); ${Object.keys(wild.heads).length}] = [\n`;
for (const [name, list] of Object.entries(wild.heads)) out += `    (\n        "${name}",\n        &[\n${rows(list, '            ')}        ],\n    ),\n`;
out += `];\npub const HEAD_INK: Ink = &[${inks(wild.ink)}];\n`;

const all = [];
for (const [name, [list, ink]] of Object.entries(land.sprites)) all.push([name, list, ink]);
for (const [name, list] of Object.entries(wild.foliage)) all.push([`wild_${name}`, list, leaves]);
for (const [name, list] of Object.entries(wild.groundArt)) all.push([name, list, wild.groundColors]);
out += `\n/// Плитка, строки от верхушки к земле и краски\npub const SPRITES: [(&str, &[&str], Ink); ${all.length}] = [\n`;
for (const [name, list, ink] of all) {
  const used = new Set(list.join('')), mine = Object.fromEntries(Object.entries(ink).filter(([k]) => used.has(k)));
  for (const c of used) if (c !== '.' && !(c in ink)) throw new Error(`${name}: нет краски ${c}`);
  out += `    (\n        "${name}",\n        &[\n${rows(list, '            ')}        ],\n        &[${inks(mine)}],\n    ),\n`;
}
out += `];\n`;
fs.writeFileSync(path.join(root, 'crates/art/src/sprites.rs'), out);
console.log('рисунков', all.length);
