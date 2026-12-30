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
  // Входят с нынешней версией сообщений: сами сообщения те же, добавились только новые
  const now = fs.readFileSync('crates/core/src/config.rs', 'utf8').match(/PROTOCOL: u32 = (\d+)/)[1];
  for (const f of fs.readdirSync(tests).filter((f) => f.endsWith('.mjs'))) {
    const file = path.join(tests, f), text = fs.readFileSync(file, 'utf8');
    const own = text.replace(/^import \{([^}]*)\} from '\.\.\/game\/js\/config\.js';/m, (line, names) => {
      const rest = names.split(',').map((n) => n.trim()).filter((n) => n && n !== 'PROTOCOL');
      return names.includes('PROTOCOL') ? `import { ${rest.join(', ')} } from '../game/js/config.js'; const PROTOCOL = ${now};` : line;
    });
    if (own !== text) fs.writeFileSync(file, own);
  }
  fs.copyFileSync('golden/port/rust-server.mjs', path.join(tests, 'rust-server.mjs'));
  const helpers = path.join(tests, 'helpers.mjs');
  fs.writeFileSync(helpers, fs.readFileSync(helpers, 'utf8')
    .replace("import { GameServer } from '../server/server.mjs'", "import { GameServer, seen } from './rust-server.mjs'")
    .replace('const i = this.waiters.findIndex', 'seen(m);\n      const i = this.waiters.findIndex'));
  return tests;
}
