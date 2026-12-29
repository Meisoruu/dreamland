// Выложить исходный код последнего коммита в открытый репозиторий (launcher/config.json). Запуск:
//   node tools/publish-source.mjs --dry   — собрать копию и проверить её, ничего не отправляя
//   node tools/publish-source.mjs         — проверить и отправить
// При выпуске версии запускать до publish-releases.mjs: тогда архивы «Source code» у релиза будут с кодом.
// Уходит чистая копия одним коммитом: без старой истории (в ней личная почта), без art и рабочих заметок docs.

import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { execFileSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const GUIDE = 'docs/Как запустить.txt';
const git = (cwd, args, options = {}) => execFileSync('git', args, { cwd, encoding: 'utf8', maxBuffer: 1 << 28, ...options });
const json = (text) => JSON.parse(text);

const { page, repoId } = json(fs.readFileSync(path.join(ROOT, 'launcher/config.json'), 'utf8'));
const { version } = json(git(ROOT, ['show', 'HEAD:package.json']));
const info = await (await fetch(`https://api.github.com/repositories/${repoId}`, { headers: { 'user-agent': 'dreamland-release' } })).json();
if (!info.owner) throw new Error(`GitHub не отвечает: ${info.message}`);

const temp = fs.mkdtempSync(path.join(os.tmpdir(), 'dreamland-source-'));
try {
  const copy = path.join(temp, 'copy');
  git(temp, ['-c', 'core.autocrlf=false', 'clone', '-q', '--depth=1', `${page}.git`, copy]);
  git(copy, ['config', 'core.autocrlf', 'input']); // в репозитории — единые переводы строк, иначе правки тонут в них

  // README в открытом репозитории — страница для игроков, её пишет publish-releases.mjs
  for (const name of fs.readdirSync(copy)) if (name !== '.git' && name !== 'README.md') fs.rmSync(path.join(copy, name), { recursive: true });
  const files = git(ROOT, ['ls-tree', '-r', '-z', '--name-only', 'HEAD']).split('\0')
    .filter((f) => f && f !== 'README.md' && !f.startsWith('art/') && (!f.startsWith('docs/') || f === GUIDE));
  // Берём из коммита, а не из папки: незаконченные правки не уходят. Свой индекс — чтобы не задеть настоящий
  const env = { ...process.env, GIT_INDEX_FILE: path.join(temp, 'index') };
  git(ROOT, ['read-tree', 'HEAD'], { env });
  git(ROOT, ['checkout-index', '-z', '--stdin', `--prefix=${copy.replaceAll('\\', '/')}/`], { env, input: files.join('\0') });
  // Описание для разработчиков — без строк-ссылок на заметки, которых в копии нет
  const readme = git(ROOT, ['show', 'HEAD:README.md']);
  fs.writeFileSync(path.join(copy, 'DEVELOPMENT.md'), readme.replace(/^\[[^\r\n]*\]\(docs\/[^\r\n]*\r?\n(\r?\n)?/gm, ''));

  // Личное ищем и в двоичных файлах; нули убираем, чтобы найти и UTF-16
  const email = git(ROOT, ['config', 'user.email']).trim();
  const own = [os.userInfo().username, email].filter((s) => s.length > 3).map((s) => s.toLowerCase());
  const keys = /gh[pousr]_[a-z0-9]{30}|github_pat_[a-z0-9]|sk-ant-[a-z0-9]|akia[0-9a-z]{16}|-----begin [a-z ]*private key/;
  const bad = [...files, 'DEVELOPMENT.md'].filter((file) => {
    const text = `${file}\n${fs.readFileSync(path.join(copy, file)).toString('latin1').replaceAll('\0', '')}`.toLowerCase();
    return own.some((s) => text.includes(s)) || keys.test(text);
  });
  if (bad.length) throw new Error(`Личные данные или ключи, ничего не отправлено:\n${bad.join('\n')}`);

  git(copy, ['add', '-A'], { stdio: 'pipe' });
  const changes = git(copy, ['diff', '--cached', '--stat']).trim();
  console.log(`${version}: файлов ${files.length + 1}, личных данных нет\n${changes || 'изменений нет'}`);
  if (changes && !process.argv.includes('--dry')) {
    // Почта в коммите — служебный адрес GitHub
    const { login, id } = info.owner;
    git(copy, ['-c', `user.name=${login}`, '-c', `user.email=${id}+${login}@users.noreply.github.com`, 'commit', '-q', '-m', `Исходный код dreamland ${version}`]);
    git(copy, ['push', '-q', 'origin', 'HEAD:main']);
    console.log(`отправлено: ${git(copy, ['rev-parse', 'HEAD']).trim()}`);
  }
} finally {
  fs.rmSync(temp, { recursive: true, force: true, maxRetries: 4 });
}
