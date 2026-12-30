// Пускает несколько частей эталона сразу, с пониженным приоритетом, движком самой игры.
//   node golden/run-parts.mjs <electron.exe> <сколько разом> <скрипт> <папка с game> часть часть ...
import { spawn } from 'node:child_process';
import os from 'node:os';
const [, , electron, many, script, root, ...parts] = process.argv;
let failed = 0;
const one = (part) => new Promise((done) => {
  const t = Date.now(), p = spawn(electron, [script, root, ...part.split('+')], { env: { ...process.env, ELECTRON_RUN_AS_NODE: '1' }, windowsHide: true });
  try { os.setPriority(p.pid, os.constants.priority.PRIORITY_BELOW_NORMAL); } catch { /* не вышло — не беда */ }
  let out = '';
  p.stdout.on('data', (d) => { out += d; });
  p.stderr.on('data', (d) => { out += d; });
  p.on('close', (code) => { if (code) failed++; console.log(`${out}  (${part}: ${((Date.now() - t) / 1000).toFixed(0)} с${code ? `, код ${code}` : ''})`); done(); });
});
const queue = [...parts];
await Promise.all(Array.from({ length: Number(many) }, async () => { while (queue.length) await one(queue.shift()); }));
process.exit(failed ? 1 : 0);
