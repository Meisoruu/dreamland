// Релизы GitHub → список версий для лаунчера, и какая папка миров нужна версии. Без Electron — чтобы проверять тестами.

const VERSION = /^v?(\d{1,4}\.\d{1,4}\.\d{1,4})$/;
const FILE = /^[A-Za-z0-9._-]+-portable\.exe$/;

function compareVersions(a, b) {
  const x = a.split('.').map(Number), y = b.split('.').map(Number);
  return x[0] - y[0] || x[1] - y[1] || x[2] - y[2];
}

// Описание релиза: пункты «- …» на английском, метка <!-- ru: название -->, потом пункты на русском
function parseNotes(body, name) {
  const text = String(body ?? '');
  const mark = /<!--\s*ru(?::\s*([^>]*?))?\s*-->/.exec(text);
  const items = (part) => part.split(/\r?\n/).map((l) => /^\s*[-*]\s+(.+)$/.exec(l)?.[1].trim()).filter(Boolean).slice(0, 12);
  const en = items(mark ? text.slice(0, mark.index) : text);
  const ru = mark ? items(text.slice(mark.index)) : [];
  const title = String(name ?? '').replace(/^v?[\d.]+\s*/, '').slice(0, 60);
  return { notes: { en, ru: ru.length ? ru : en }, title: { en: title, ru: mark?.[1]?.slice(0, 60) || title } };
}

// Имя владельца в ссылке может быть любым: список запрошен по номеру репозитория, а аккаунт могли переименовать
const REPO = /^https:\/\/github\.com\/[A-Za-z0-9-]+\/[A-Za-z0-9._-]+$/;
const isReleaseFile = (url, tail) => typeof url === 'string' && url.endsWith(tail) && REPO.test(url.slice(0, -tail.length));

// Ответ GitHub → версии, новые сверху. Берём только exe из релиза с той же меткой.
function parseReleases(json) {
  const list = [];
  for (const r of Array.isArray(json) ? json : []) {
    const version = VERSION.exec(r?.tag_name ?? '')?.[1];
    if (!version || r.draft || r.prerelease || list.some((v) => v.version === version)) continue;
    const asset = r.assets?.find((a) => FILE.test(a?.name ?? '') && a.state === 'uploaded'
      && isReleaseFile(a.browser_download_url, `/releases/download/${r.tag_name}/${a.name}`));
    if (!asset || !Number.isInteger(asset.size) || asset.size <= 0) continue;
    list.push({
      version, file: asset.name, size: asset.size, url: asset.browser_download_url,
      sha256: /^sha256:([0-9a-f]{64})$/.exec(asset.digest ?? '')?.[1] ?? null,
      ...parseNotes(r.body, r.name),
    });
  }
  return list.sort((a, b) => compareVersions(b.version, a.version));
}

// Миры новой версии старая может испортить: незнакомые блоки она выбросит. Поэтому общая папка миров — у самой
// новой из запускавшихся версий и новее, а версии старее получают каждая свою папку.
const BASE = '1.13.1'; // с этой версией общая папка жила до лаунчера
function usesSharedWorlds(version, newestPlayed) {
  const limit = newestPlayed && compareVersions(newestPlayed, BASE) > 0 ? newestPlayed : BASE;
  return compareVersions(version, limit) >= 0;
}

const PROFILE_SINCE = '1.14.0'; // с этой версии игра берёт из лаунчера ник и скин
const knowsProfile = (version) => compareVersions(version, PROFILE_SINCE) >= 0;

module.exports = { compareVersions, parseReleases, usesSharedWorlds, knowsProfile };
