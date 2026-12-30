// Прежние проверки рядом с настоящими файлами прежней игры, но сервер у них — новый.
import fs from 'node:fs';
import path from 'node:path';

export function tree(reference) {
  const root = path.resolve('target/port'), tests = path.join(root, 'tests');
  fs.mkdirSync(tests, { recursive: true });
  for (const f of fs.readdirSync(reference)) {
    if (f === 'tests' || fs.existsSync(path.join(root, f))) continue;
    const from = path.resolve(reference, f);
    if (fs.statSync(from).isDirectory()) fs.symlinkSync(from, path.join(root, f), 'junction');
    else fs.copyFileSync(from, path.join(root, f));
  }
  for (const f of fs.readdirSync(path.join(reference, 'tests'))) fs.copyFileSync(path.join(reference, 'tests', f), path.join(tests, f));
  fs.copyFileSync('golden/port/rust-server.mjs', path.join(tests, 'rust-server.mjs'));
  const helpers = path.join(tests, 'helpers.mjs');
  fs.writeFileSync(helpers, fs.readFileSync(helpers, 'utf8')
    .replace("import { GameServer } from '../server/server.mjs'", "import { GameServer, seen } from './rust-server.mjs'")
    .replace('const i = this.waiters.findIndex', 'seen(m);\n      const i = this.waiters.findIndex'));
  return tests;
}
