// Места записей в банке звуков → crates/audio/src/palette.rs
//   node golden/gen-sounds.mjs reference
import fs from 'node:fs';
import path from 'node:path';
import { pathToFileURL } from 'node:url';
const { RECIPES } = await import(pathToFileURL(path.resolve(process.argv[2], 'game/js/sound-palette.js')).href);
const n = (v) => (Number.isInteger(v) ? `${v}.0` : `${v}`);
// Своё, чего не было в прежней игре: crates/audio/data/snow.wav, сразу за effects.wav
RECIPES['step:snow'] = [188.26, 188.7, 189.14, 189.58, 190.02, 190.46].map((at) => [at, 0.42]);
RECIPES.panel = [190.9, 191.54, 192.18].map((at) => [at, 0.62]); // panel.wav, следом
const rows = Object.keys(RECIPES).sort((a, b) => (a < b ? -1 : 1)).map((k) => `    ("${k}", &[${RECIPES[k].map(([a, b]) => `(${n(a)}, ${n(b)})`).join(', ')}]),`);
fs.writeFileSync('crates/audio/src/palette.rs', `//! Банк звуков: начало и длина каждого дубля, с. Написано командой \`node golden/gen-sounds.mjs reference\`.

type Takes = &'static [(f64, f64)];

#[rustfmt::skip]
pub const PALETTE: &[(&str, Takes)] = &[
${rows.join('\n')}
];

pub fn takes(name: &str) -> Option<Takes> {
    PALETTE.binary_search_by(|r| r.0.cmp(name)).ok().map(|i| PALETTE[i].1)
}
`);
console.log(`звуков ${rows.length}`);
