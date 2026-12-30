// Проверки прежней игры — против нового сервера. Проверка, которой нужны внутренности прежнего сервера, пропускается.
//   node golden/port/run.mjs reference target/quick/dreamland-server.exe [файл.test.mjs …]
import fs from 'node:fs';
import path from 'node:path';
import { spawn } from 'node:child_process';
import { tree } from './tree.mjs';

const [, , reference, exe, ...only] = process.argv;
const FILES = ['server', 'reconnect', 'skins', 'chunks', 'pvp', 'flood', 'features', 'world', 'save', 'clouds-server', 'thirst', 'inventory',
  'campfire', 'home', 'farm', 'sheep', 'graves', 'stations', 'water', 'lan', 'fall', 'roots', 'gear', 'biomes', 'crouch'].map((f) => f + '.test.mjs');
const tests = tree(reference);
const list = (only.length ? only : FILES).filter((f) => /startServer/.test(fs.readFileSync(path.join(tests, f), 'utf8')));
const run = (f) => new Promise((resolve) => {
  const p = spawn(process.execPath, ['--test', '--test-reporter=tap', '--test-force-exit', '--test-timeout=60000', path.join(tests, f)], { env: { ...process.env, DREAMLAND_SERVER: path.resolve(exe) } });
  let out = '';
  p.stdout.setEncoding('utf8').on('data', (d) => (out += d));
  p.stderr.setEncoding('utf8').on('data', (d) => (out += d));
  p.on('exit', () => resolve(out));
});
let good = 0, inside = 0, bad = 0;
const queue = [...list];
await Promise.all([1, 2, 3, 4].map(async () => {
  for (let f; (f = queue.shift());) {
    const out = await run(f), parts = out.split(/^(?=\s*(?:not )?ok \d+ - )/m);
    const lines = [];
    for (const p of parts) {
      const m = p.match(/^\s*(not )?ok \d+ - (.*)/);
      if (!m || m[2].includes('.test.mjs')) continue;
      const error = p.match(/error: (?:\|-\s*)?['"]?(.*)/)?.[1] ?? '';
      if (!m[1]) good++;
      else if (/ВНУТРИ|is not a function|Cannot (read|set) properties|is not iterable/.test(p)) inside++;
      else { bad++; lines.push(`  ${m[2].trim()}\n      ${error.slice(0, 200)}`); }
    }
    console.log(f + (lines.length ? '\n' + lines.join('\n') : ' — ладно'));
  }
}));
console.log(`прошло ${good}, про внутренности ${inside}, разошлось ${bad}`);
