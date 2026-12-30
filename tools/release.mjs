// Собрать exe, который можно отдать: в нём нет имени пользователя и путей этого компьютера.
//   node tools/release.mjs
// Получится dist/dreamland-<версия>-portable.exe (такое имя ждёт лаунчер), тексты лицензий и .pdb — для разбора сбоев,
// отдавать его не нужно. У пробной версии (с дефисом) ещё и архив для друга: exe, лицензии и как проверить.
import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

os.setPriority(os.constants.priority.PRIORITY_BELOW_NORMAL); // сборка не мешает работать за компьютером
const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..'), home = os.homedir();
const cargo = path.join(home, '.cargo'), rustup = path.join(home, '.rustup');
// RUSTFLAGS заменяет rustflags из .cargo/config.toml, поэтому берём их оттуда и дописываем своё
const own = [...fs.readFileSync(path.join(root, '.cargo/config.toml'), 'utf8').match(/^rustflags = \[(.+)\]$/m)[1].matchAll(/"([^"]+)"/g)].map((m) => m[1]);
const sources = path.join(cargo, 'registry', 'src');
const hide = [...fs.readdirSync(sources).map((d) => [path.join(sources, d), 'crates']), [cargo, 'cargo'], [rustup, 'rustup'], [root, 'dreamland']];
const flags = [...own, ...hide.reverse().map(([from, to]) => `--remap-path-prefix=${from}=${to}`)];
execFileSync(path.join(cargo, 'bin', 'cargo.exe'), ['build', '--release', '-p', 'dreamland', '--bin', 'dreamland', ...process.argv.slice(2)], {
  cwd: root, stdio: 'inherit', env: { ...process.env, CARGO_ENCODED_RUSTFLAGS: flags.join('\x1f') },
});

const { version } = JSON.parse(execFileSync(path.join(cargo, 'bin', 'cargo.exe'), ['metadata', '--no-deps', '--format-version', '1'], { cwd: root, maxBuffer: 1 << 26 })).packages.find((p) => p.name === 'dreamland');
const exe = fs.readFileSync(path.join(root, 'target/release/dreamland.exe'));
const text = [exe.toString('latin1'), exe.toString('utf16le'), exe.subarray(1).toString('utf16le')].map((t) => t.toLowerCase());
const secret = [path.basename(home), os.hostname(), root, home].map((s) => s.toLowerCase());
const found = secret.filter((s) => [s, s.replaceAll('\\', '/')].some((v) => text.some((t) => t.includes(v))));
if (found.length) throw new Error(`в exe осталось лишнее: ${found.join(', ')}`);
fs.mkdirSync(path.join(root, 'dist'), { recursive: true });
const to = (name) => path.join(root, 'dist', `dreamland-${version}${name}`);
fs.copyFileSync(path.join(root, 'target/release/dreamland.exe'), to('-portable.exe'));
fs.copyFileSync(path.join(root, 'target/release/dreamland.pdb'), to('.pdb'));
fs.copyFileSync(path.join(root, 'crates/app/data/licenses.txt'), to('-licenses.txt'));
if (version.includes('-')) {
  const dist = path.join(root, 'dist'), names = ['-portable.exe', '-licenses.txt'].map((n) => path.basename(to(n)));
  fs.writeFileSync(path.join(dist, 'readme.txt'), '\ufeff' + fs.readFileSync(path.join(root, 'tools/trial.txt'), 'utf8').replaceAll(/\r?\n/g, '\r\n'));
  fs.rmSync(to('.zip'), { force: true });
  execFileSync('C:\\Windows\\System32\\tar.exe', ['-a', '-c', '-f', to('.zip'), '-C', dist, ...names, 'readme.txt']);
  fs.rmSync(path.join(dist, 'readme.txt'));
}
console.log(`dist/dreamland-${version}-portable.exe — ${(exe.length / 2 ** 20).toFixed(1)} МБ, имени и путей внутри нет`);
