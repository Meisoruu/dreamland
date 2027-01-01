// Выложить версию: сначала исходный код, потом игру в релизы GitHub, откуда её берут лаунчеры.
//   node tools/publish.mjs           — собрать копию кода, проверить её и файлы игры, ничего не отправляя
//   node tools/publish.mjs source    — отправить исходный код последнего коммита
//   node tools/publish.mjs release   — выложить из dist игру для Windows и для Linux и тексты лицензий
//   node tools/publish.mjs launcher  — выложить лаунчер для Linux; лаунчер для Windows — из папки прежней игры
// Файлы для Linux собираются в Linux (tools/release.mjs, tools/launcher-linux.mjs) и кладутся в dist здесь.
// Код уходит чистой копией одним коммитом, без рабочих заметок и без частей прежней игры, которые новой не нужны.
// Репозиторий — по номеру из reference/launcher/config.json, вход в GitHub — тот же, что у git.

import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { gunzipSync, zstdDecompressSync } from 'node:zlib';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const what = process.argv[2] ?? 'dry';
if (!['dry', 'source', 'release', 'launcher'].includes(what)) throw new Error('понимаю только source, release и launcher');
const git = (cwd, args, options = {}) => execFileSync('git', args, { cwd, encoding: 'utf8', maxBuffer: 1 << 28, ...options });
const { page, repoId } = JSON.parse(fs.readFileSync(path.join(ROOT, 'reference/launcher/config.json'), 'utf8'));
const version = /^version = "([^"]+)"/m.exec(git(ROOT, ['show', 'HEAD:Cargo.toml']))[1];
const headers = { accept: 'application/vnd.github+json', 'user-agent': 'dreamland-release' };

// Рабочие заметки и замеры остаются дома; из прежней игры нужны клиент для телефона и лаунчер
const NOTES = ['ПРАВИЛА-ПАТЧНОУТОВ.txt', 'README.md', 'STATUS.md', 'PARITY.md', 'SHA256SUMS'];
// В assets лежат заготовки, которых в игре ещё нет
const HOME = ['golden/bench/', 'assets/'];
const OLD = ['game/', 'launcher/', 'build/', 'tools/make-icon.mjs', 'LICENSE', 'package.json', 'package-lock.json'];
const THREE = ['build/three.module.js', 'LICENSE', 'package.json', 'README.md'].map((f) => `node_modules/three/${f}`);
const wanted = (file) => {
  if (!file.startsWith('reference/')) return !NOTES.includes(file) && !HOME.some((p) => file.startsWith(p));
  const old = file.slice('reference/'.length);
  return OLD.some((p) => (p.endsWith('/') ? old.startsWith(p) : old === p)) || THREE.includes(old);
};

async function source(send) {
  const info = await (await fetch(`https://api.github.com/repositories/${repoId}`, { headers })).json();
  if (!info.owner) throw new Error(`GitHub не отвечает: ${info.message}`);
  const temp = fs.mkdtempSync(path.join(os.tmpdir(), 'dreamland-source-'));
  try {
    const copy = path.join(temp, 'copy');
    git(temp, ['-c', 'core.autocrlf=false', 'clone', '-q', '--depth=1', `${page}.git`, copy]);
    git(copy, ['config', 'core.autocrlf', 'false']);
    for (const name of fs.readdirSync(copy)) if (name !== '.git') fs.rmSync(path.join(copy, name), { recursive: true });
    const files = git(ROOT, ['ls-tree', '-r', '-z', '--name-only', 'HEAD']).split('\0').filter((f) => f && wanted(f));
    // Берём из коммита, а не из папки: незаконченные правки не уходят. Свой индекс — чтобы не задеть настоящий
    const env = { ...process.env, GIT_INDEX_FILE: path.join(temp, 'index') };
    git(ROOT, ['read-tree', 'HEAD'], { env });
    git(ROOT, ['checkout-index', '-z', '--stdin', `--prefix=${copy.replaceAll('\\', '/')}/`], { env, input: files.join('\0') });
    // README там — страница для игроков
    fs.writeFileSync(path.join(copy, 'README.md'), git(ROOT, ['show', 'HEAD:tools/players.md']));
    fs.writeFileSync(path.join(copy, 'DEVELOPMENT.md'), git(ROOT, ['show', 'HEAD:README.md']));

    // Сжатое (gz, сцены Blender) смотрим развёрнутым: внутри бывают пути этого компьютера
    const open = (file) => {
      const data = fs.readFileSync(path.join(copy, file));
      if (data.length > 4 && data.readUInt32LE(0) === 0xfd2fb528) return zstdDecompressSync(data);
      return data[0] === 0x1f && data[1] === 0x8b ? gunzipSync(data) : data;
    };
    // Личное ищем и в двоичных файлах; нули убираем, чтобы найти и UTF-16
    const emails = [['config', 'user.email'], ['config', '--global', 'user.email']].map((a) => {
      try { return git(ROOT, a).trim(); } catch { return ''; }
    });
    const own = [os.userInfo().username, os.hostname(), ...emails.filter((e) => !e.endsWith('@users.noreply.github.com'))]
      .filter((s) => s.length > 3).map((s) => s.toLowerCase());
    const keys = /gh[pousr]_[A-Za-z0-9]{30}|github_pat_[A-Za-z0-9]|sk-ant-[a-z0-9]|AKIA[0-9A-Z]{16}|-----BEGIN [A-Z ]*PRIVATE KEY/; // регистр важен: в звуке base64 бывает что угодно
    const bad = [...files, 'DEVELOPMENT.md'].filter((file) => {
      const text = `${file}\n${open(file).toString('latin1').replaceAll('\0', '')}`;
      return own.some((s) => text.toLowerCase().includes(s)) || keys.test(text);
    });
    if (bad.length) throw new Error(`Личные данные или ключи, ничего не отправлено:\n${bad.join('\n')}`);

    git(copy, ['add', '-A'], { stdio: 'pipe' });
    const total = files.reduce((n, f) => n + fs.statSync(path.join(copy, f)).size, 0);
    const changes = git(copy, ['diff', '--cached', '--shortstat']).trim();
    console.log(`${version}: файлов ${files.length + 1}, ${(total / 2 ** 20).toFixed(1)} МБ, личных данных нет\n${changes || 'изменений нет'}`);
    if (!send) {
      if (process.env.KEEP_COPY) fs.cpSync(copy, process.env.KEEP_COPY, { recursive: true, filter: (f) => path.basename(f) !== '.git' });
    } else if (changes) {
      // Почта в коммите — служебный адрес GitHub
      const { login, id } = info.owner;
      git(copy, ['-c', `user.name=${login}`, '-c', `user.email=${id}+${login}@users.noreply.github.com`, 'commit', '-q', '-m', `Исходный код dreamland ${version}`]);
      git(copy, ['push', '-q', 'origin', 'HEAD:main']);
      console.log(`отправлено: ${git(copy, ['rev-parse', 'HEAD']).trim()}`);
    }
  } finally {
    fs.rmSync(temp, { recursive: true, force: true, maxRetries: 4 });
  }
}

// Описание: английский, потом русский. По метке «ru» лаунчер берёт нужный язык
const note = JSON.parse(fs.readFileSync(path.join(ROOT, 'tools/release-notes.json'), 'utf8')).find((v) => v.version === version);
if (!note) throw new Error(`нет описания версии ${version} в tools/release-notes.json`);
const list = (lines) => lines.map((l) => `- ${l}`).join('\n');
const body = `${list(note.en)}\n\n<!-- ru -->\n---\n\n${list(note.ru)}\n`;
const GAME = {
  tag: `v${version}`, name: version, body, make_latest: 'true',
  files: ['-portable.exe', '-linux-x64', '-licenses.txt'].map((end) => path.join(ROOT, 'dist', `dreamland-${version}${end}`)),
};
const launcher = JSON.parse(git(ROOT, ['show', 'HEAD:launcher-linux/package.json'])).version;
// Отдельный выпуск: «последней версией» на странице остаётся игра, а лаунчеры такую метку пропускают
const LAUNCHER = {
  tag: `launcher-linux-${launcher}`, name: `dreamland Launcher for Linux ${launcher}`, make_latest: 'false',
  files: [path.join(ROOT, 'dist/dreamland-launcher-linux.AppImage')],
  body: `${list(JSON.parse(git(ROOT, ['show', 'HEAD:launcher-linux/notes.json'])).en)}\n\n<!-- ru -->\n---\n\n${list(JSON.parse(git(ROOT, ['show', 'HEAD:launcher-linux/notes.json'])).ru)}\n`,
};
const assets = [...GAME.files, ...LAUNCHER.files];
const sum = (file) => `sha256:${createHash('sha256').update(fs.readFileSync(file)).digest('hex')}`;

async function release({ tag, files, ...about }) {
  for (const file of files) {
    const text = fs.readFileSync(file).toString('latin1').replaceAll('\0', '').toLowerCase();
    if ([os.userInfo().username, os.hostname()].some((s) => s.length > 3 && text.includes(s.toLowerCase()))) throw new Error(`${path.basename(file)}: внутри имя этого компьютера или человека`);
  }
  // Ключ отдаёт git; он остаётся в памяти этого процесса
  const answer = git(ROOT, ['credential', 'fill'], { input: 'protocol=https\nhost=github.com\n\n' });
  const token = /^password=(.*)$/m.exec(answer)?.[1].trim();
  if (!token) throw new Error('Нет входа в GitHub: git credential-manager github login');
  const api = async (url, { method = 'GET', body, type } = {}) => {
    const res = await fetch(url.startsWith('https:') ? url : `https://api.github.com${url}`, {
      method, body: type || body === undefined ? body : JSON.stringify(body),
      headers: { ...headers, authorization: `Bearer ${token}`, ...(type && { 'content-type': type }) },
    });
    const text = await res.text();
    if (!res.ok) throw new Error(`${method} ${new URL(res.url).pathname}: ${res.status} ${text.slice(0, 300)}`);
    return text ? JSON.parse(text) : null;
  };
  const me = await api('/user'), { full_name: repo, owner } = await api(`/repositories/${repoId}`);
  if (me.id !== owner.id) throw new Error('Вход выполнен под другим именем: репозиторий принадлежит не ему');

  // Черновик → файлы → публикация: без файлов релиз никто не увидит
  const info = { tag_name: tag, ...about };
  let rel = (await api(`/repos/${repo}/releases?per_page=100`)).find((r) => r.tag_name === tag);
  rel ??= await api(`/repos/${repo}/releases`, { method: 'POST', body: { ...info, draft: true } });
  for (const file of files) {
    const name = path.basename(file), old = rel.assets?.find((a) => a.name === name);
    if (old?.state === 'uploaded') {
      if (old.size !== fs.statSync(file).size) throw new Error(`${name} уже выложен, но другого размера: поднимите версию`);
      continue;
    }
    if (old) await api(`/repos/${repo}/releases/assets/${old.id}`, { method: 'DELETE' }); // недокачанный обрывок
    const start = Date.now(), type = name.endsWith('.txt') ? 'text/plain; charset=utf-8' : 'application/octet-stream';
    const made = await api(`https://uploads.github.com/repos/${repo}/releases/${rel.id}/assets?name=${encodeURIComponent(name)}`, { method: 'POST', type, body: await fs.openAsBlob(file) });
    if (made.digest && made.digest !== sum(file)) throw new Error(`${name}: на GitHub другой отпечаток`);
    console.log(`${name}: ${(fs.statSync(file).size / 2 ** 20).toFixed(1)} МБ за ${((Date.now() - start) / 1000).toFixed(0)} с`);
  }
  const done = await api(`/repos/${repo}/releases/${rel.id}`, { method: 'PATCH', body: { ...info, draft: false } });
  console.log(`выложено: ${done.html_url}`);
}

for (const file of assets) console.log(fs.existsSync(file) ? `${path.basename(file)}: ${(fs.statSync(file).size / 2 ** 20).toFixed(1)} МБ, ${sum(file)}` : `нет файла ${path.basename(file)}`);
if (what === 'release') await release(GAME);
else if (what === 'launcher') await release(LAUNCHER);
else {
  await source(what === 'source');
  if (what === 'dry') console.log(`\n${body}`);
}
