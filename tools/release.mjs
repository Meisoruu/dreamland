// Собрать игру, которую можно отдать: в ней нет имени пользователя и путей этого компьютера.
//   node tools/release.mjs
// В Windows получится dist/dreamland-<версия>-portable.exe, в Linux — dist/dreamland-<версия>-linux-x64: такие имена ждут
// лаунчеры. Рядом тексты лицензий и .pdb или .debug — для разбора сбоев, отдавать их не нужно. У пробной версии для Windows
// (с дефисом) ещё и архив для друга: exe, лицензии и как проверить.
// Собирать для Linux надо в самой старой системе из тех, где игра должна идти: сейчас это Ubuntu 22.04 (glibc 2.35).
import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const linux = process.platform === 'linux', GLIBC = 35;
os.setPriority(os.constants.priority.PRIORITY_BELOW_NORMAL); // сборка не мешает работать за компьютером
const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..'), home = os.homedir();
const [cargo, rustup] = ['.cargo', '.rustup'].map((f) => path.join(home, f)), tool = path.join(cargo, 'bin', linux ? 'cargo' : 'cargo.exe');
// RUSTFLAGS заменяет rustflags из .cargo/config.toml, поэтому берём их оттуда и дописываем своё
const config = fs.readFileSync(path.join(root, '.cargo/config.toml'), 'utf8').split(/^(?=\[)/m);
const own = [...config.find((part) => part.startsWith(`[target.x86_64-${linux ? 'unknown-linux-gnu' : 'pc-windows-msvc'}]`)).match(/^rustflags = \[(.+)\]\r?$/m)[1].matchAll(/"([^"]+)"/g)].map((m) => m[1]);
const sources = path.join(cargo, 'registry', 'src');
const hide = [...fs.readdirSync(sources).map((d) => [path.join(sources, d), 'crates']), [cargo, 'cargo'], [rustup, 'rustup'], [root, 'dreamland']];
const flags = [...own, ...hide.reverse().map(([from, to]) => `--remap-path-prefix=${from}=${to}`)];
execFileSync(tool, ['build', '--release', '-p', 'dreamland', '--bin', 'dreamland', ...process.argv.slice(2)], {
  cwd: root, stdio: 'inherit', env: { ...process.env, CARGO_ENCODED_RUSTFLAGS: flags.join('\x1f') },
});

const { version } = JSON.parse(execFileSync(tool, ['metadata', '--no-deps', '--format-version', '1'], { cwd: root, maxBuffer: 1 << 26 })).packages.find((p) => p.name === 'dreamland');
fs.mkdirSync(path.join(root, 'dist'), { recursive: true });
const to = (name) => path.join(root, 'dist', `dreamland-${version}${name}`);
const built = path.join(root, 'target/release', linux ? 'dreamland' : 'dreamland.exe'), ready = to(linux ? '-linux-x64' : '-portable.exe');
if (linux) {
  // Сведения для разбора сбоев лежат в самом файле: уносим их в отдельный
  execFileSync('objcopy', ['--only-keep-debug', built, to('-linux-x64.debug')]);
  execFileSync('strip', ['--strip-unneeded', '-o', ready, built]);
  fs.chmodSync(ready, 0o755);
}
const exe = fs.readFileSync(linux ? ready : built);
const text = [exe.toString('latin1'), exe.toString('utf16le'), exe.subarray(1).toString('utf16le')].map((t) => t.toLowerCase());
// Имя в сборочной системе бывает и «dev»: такое найдётся везде, поэтому короткие ищем только внутри путей
const secret = [path.basename(home), os.hostname(), root, home].filter((s) => !linux || s.length > 3).map((s) => s.toLowerCase());
const found = secret.filter((s) => [s, s.replaceAll('\\', '/')].some((v) => text.some((t) => t.includes(v))));
if (found.length) throw new Error(`в игре осталось лишнее: ${found.join(', ')}`);
if (linux) {
  const newest = Math.max(...[...text[0].matchAll(/glibc_2\.(\d+)/g)].map((m) => +m[1]));
  if (newest > GLIBC) throw new Error(`игре нужна glibc 2.${newest}: в более старых системах она не запустится`);
  console.log(`нужна glibc от 2.${newest}; библиотеки: ${[...execFileSync('objdump', ['-p', ready], { encoding: 'utf8' }).matchAll(/NEEDED\s+(\S+)/g)].map((m) => m[1]).join(' ')}`);
} else {
  fs.copyFileSync(built, ready);
  fs.copyFileSync(path.join(root, 'target/release/dreamland.pdb'), to('.pdb'));
}
fs.copyFileSync(path.join(root, 'crates/app/data/licenses.txt'), to('-licenses.txt'));
if (version.includes('-') && !linux) {
  const dist = path.join(root, 'dist'), names = ['-portable.exe', '-licenses.txt'].map((n) => path.basename(to(n)));
  fs.writeFileSync(path.join(dist, 'readme.txt'), '\ufeff' + fs.readFileSync(path.join(root, 'tools/trial.txt'), 'utf8').replaceAll(/\r?\n/g, '\r\n'));
  fs.rmSync(to('.zip'), { force: true });
  execFileSync('C:\\Windows\\System32\\tar.exe', ['-a', '-c', '-f', to('.zip'), '-C', dist, ...names, 'readme.txt']);
  fs.rmSync(path.join(dist, 'readme.txt'));
}
console.log(`dist/${path.basename(ready)} — ${(exe.length / 2 ** 20).toFixed(1)} МБ, имени и путей внутри нет`);
