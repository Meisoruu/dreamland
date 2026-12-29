// Выложить версии игры в релизы GitHub, откуда их качает лаунчер. Запуск:
//   node tools/publish-releases.mjs            — все версии из release-notes.json, у которых есть exe
//   node tools/publish-releases.mjs 1.14.0     — только эту
//   node tools/publish-releases.mjs launcher   — сам лаунчер (после npm run dist:launcher) и ссылка на него в README
// Репозиторий — по номеру из launcher/config.json (имя меняется вместе с аккаунтом), описания —
// tools/release-notes.json. Повторный запуск уже выложенное не качает заново, а описания обновляет.
// Вход в GitHub — тот же, что у git (git credential-manager github login).

import fs from 'node:fs';
import path from 'node:path';
import { execFileSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const read = (file) => JSON.parse(fs.readFileSync(path.join(ROOT, file), 'utf8'));
const { repoId } = read('launcher/config.json');
const all = read('tools/release-notes.json');
const only = process.argv.slice(2);

// Метка у лаунчера без номера версии игры, поэтому в список версий он не попадает
const launcherVersion = read('launcher/package.json').version;
const LAUNCHER = {
  tag: `launcher-${launcherVersion}`, name: `dreamland Launcher ${launcherVersion}`, file: 'dist/launcher/dreamland-launcher.exe',
  en: ['Close the game and the launcher opens again.', 'Downloads use several connections and no longer get stuck on a slow one.', 'Pick any version of dreamland, download it and play.', 'Use your Minecraft skin: a PNG, 64×64 or 64×32 pixels. It works in the game from version 1.14.0.', 'English and Russian. The language follows Windows and can be changed in Options.'],
  ru: ['Закрыли игру — лаунчер открывается снова.', 'Загрузка идёт по нескольким соединениям и больше не застревает на медленном.', 'Выбирайте любую версию dreamland, скачивайте и играйте.', 'Можно поставить скин из Minecraft: PNG 64×64 или 64×32 точки. В игре он работает с версии 1.14.0.', 'Английский и русский. Язык берётся из Windows, сменить его можно в настройках.'],
};

// Ключ отдаёт git; он остаётся в памяти этого процесса
const answer = execFileSync('git', ['credential', 'fill'], { input: 'protocol=https\nhost=github.com\n\n', encoding: 'utf8' });
const token = /^password=(.*)$/m.exec(answer)?.[1].trim();
if (!token) throw new Error('Нет входа в GitHub: git credential-manager github login');

async function api(url, { method = 'GET', body, type, missing = false } = {}) {
  const res = await fetch(url.startsWith('https:') ? url : `https://api.github.com${url}`, {
    method, body: type || body === undefined ? body : JSON.stringify(body),
    headers: { authorization: `Bearer ${token}`, accept: 'application/vnd.github+json', 'user-agent': 'dreamland-release', ...(type && { 'content-type': type }) },
  });
  if (missing && res.status === 404) return null;
  const text = await res.text();
  if (!res.ok) throw new Error(`${method} ${new URL(res.url).pathname}: ${res.status} ${text.slice(0, 300)}`);
  return text ? JSON.parse(text) : null;
}

const me = await api('/user');
const { full_name: repo, owner } = await api(`/repositories/${repoId}`);
if (me.id !== owner.id) throw new Error(`Вход выполнен как ${me.login}, а репозиторий принадлежит ${owner.login}`);
const launcherUrl = `https://github.com/${repo}/releases/download/${LAUNCHER.tag}/${path.basename(LAUNCHER.file)}`;

const README = `# dreamland

A voxel game for Windows.

**[Download the launcher](${launcherUrl})** and run it. Pick a version, press Download, then Play. Nothing needs installing.

Windows may warn you about an unknown app, because the files are not digitally signed. Choose "More info", then "Run anyway".

You can also play without the launcher: every version is on the [Releases](https://github.com/${repo}/releases) page as a \`-portable.exe\` file.

---

Воксельная игра для Windows.

**[Скачайте лаунчер](${launcherUrl})** и запустите. Выберите версию, нажмите «Скачать», потом «Играть». Установка не нужна.

Windows может предупредить о неизвестном приложении: у файлов нет цифровой подписи. Нажмите «Подробнее», затем «Выполнить в любом случае».

Можно играть и без лаунчера: все версии лежат на странице [Releases](https://github.com/${repo}/releases) файлами \`-portable.exe\`.
`;

// Описание релиза: английский, потом русский. По метке «ru» лаунчер берёт нужный язык
const list = (lines) => lines.map((l) => `- ${l}`).join('\n');
const notes = (v) => `${list(v.en)}\n\n<!-- ru${v.title ? `: ${v.title.ru}` : ''} -->\n---\n\n${list(v.ru)}\n`;

async function writeReadme({ replace }) {
  const now = await api(`/repos/${repo}/contents/README.md`, { missing: true });
  if (now && (!replace || Buffer.from(now.content, 'base64').toString() === README)) return;
  // Почта в коммите — служебный адрес GitHub, личный адрес не публикуется
  const committer = { name: me.login, email: `${me.id}+${me.login}@users.noreply.github.com` };
  await api(`/repos/${repo}/contents/README.md`, { method: 'PUT', body: { message: 'README', sha: now?.sha, content: Buffer.from(README).toString('base64'), committer, author: committer } });
  console.log('README обновлён');
}
await writeReadme({ replace: false }); // без первого коммита релизы не создать
const releases = await api(`/repos/${repo}/releases?per_page=100`);

// Черновик → файл → публикация: без файла релиз никто не увидит
async function publish(tag, relName, source, body, latest) {
  const info = { tag_name: tag, name: relName, body, make_latest: String(latest) };
  const file = path.join(ROOT, source), size = fs.statSync(file).size, asset = path.basename(file);
  let rel = releases.find((r) => r.tag_name === tag);
  const old = rel?.assets.find((a) => a.name === asset);
  const ready = old?.state === 'uploaded';
  if (ready && old.size !== size) throw new Error(`${asset} (${tag}) уже выложен, но другого размера: поднимите версию или удалите его на GitHub сами`);
  if (old && !ready) await api(`/repos/${repo}/releases/assets/${old.id}`, { method: 'DELETE' }); // недокачанный обрывок
  rel ??= await api(`/repos/${repo}/releases`, { method: 'POST', body: { ...info, draft: true } });
  if (!ready) {
    const t = Date.now();
    await api(`https://uploads.github.com/repos/${repo}/releases/${rel.id}/assets?name=${encodeURIComponent(asset)}`, { method: 'POST', type: 'application/octet-stream', body: await fs.openAsBlob(file) });
    console.log(`${tag}: ${asset}, ${(size / 1048576).toFixed(0)} МБ за ${((Date.now() - t) / 1000).toFixed(0)} с`);
  }
  await api(`/repos/${repo}/releases/${rel.id}`, { method: 'PATCH', body: { ...info, draft: false } });
}

const newest = all.filter((v) => fs.existsSync(path.join(ROOT, v.file))).at(-1)?.version;
for (const v of all) {
  if (only.length ? !only.includes(v.version) : !fs.existsSync(path.join(ROOT, v.file))) continue;
  await publish(`v${v.version}`, v.version + (v.title ? ` ${v.title.en}` : ''), v.file, notes(v), v.version === newest);
}
if (only.includes('launcher')) {
  await publish(LAUNCHER.tag, LAUNCHER.name, LAUNCHER.file, notes(LAUNCHER), false);
  await writeReadme({ replace: true }); // ссылка на новый файл — когда он уже на месте
}
console.log('готово');
