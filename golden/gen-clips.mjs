// Клипы овцы прежней игры → crates/core/src/mobs/sheep/clips.json: одно и то же — данные, а не код.
import fs from 'node:fs';
import { here, use } from './lib.mjs';
const { SHEEP_CLIPS } = await use('sheep-clips.js');
// По клипу на абзац, по дорожке на строку: так файл можно читать и править руками
const text = Object.entries(SHEEP_CLIPS).map(([name, c]) => {
  const { tracks, events, ...rest } = c;
  const lines = Object.entries(tracks).flatMap(([part, t]) => Object.entries(t).map(([ch, keys]) => `      ["${part}", "${ch}", ${JSON.stringify(keys)}]`));
  const ev = (events ?? []).map((e) => `      ${JSON.stringify(e)}`);
  return `  "${name}": {\n    ${Object.entries(rest).map(([k, v]) => `"${k}": ${JSON.stringify(v)}`).join(', ')},\n    "tracks": [\n${lines.join(',\n')}\n    ],\n    "events": [${ev.length ? `\n${ev.join(',\n')}\n    ` : ''}]\n  }`;
});
fs.writeFileSync(here('../crates/core/src/mobs/sheep/clips.json'), `{\n${text.join(',\n')}\n}\n`);
const all = Object.values(SHEEP_CLIPS).flatMap((c) => c.events ?? []);
console.log(Object.keys(SHEEP_CLIPS).join(' '));
for (const type of new Set(all.map((e) => e.type))) console.log(type, JSON.stringify(all.filter((e) => e.type === type)));
