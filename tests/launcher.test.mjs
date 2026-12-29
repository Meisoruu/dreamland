// Лаунчер: список версий, папки миров, загрузка с проверкой, языки, старые скины. И скины в самой игре.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import crypto from 'node:crypto';
import fs from 'node:fs';
import http from 'node:http';
import path from 'node:path';
import { createRequire, registerHooks } from 'node:module';
import { fakePng, makeTempDir, removeDir } from './helpers.mjs';
import { cleanSkin, isSlim, pngSize, SKIN_MAX_CHARS } from '../game/js/skin-file.js';
import { sanitize } from '../game/js/net.js';

const require = createRequire(import.meta.url);
const { parseReleases, usesSharedWorlds, knowsProfile, compareVersions } = require('../launcher/lib/releases.cjs');
const { download } = require('../launcher/lib/download.cjs');
// В окне лаунчера ./shared/ — это модули игры
registerHooks({ resolve: (id, ctx, next) => next(id.startsWith('./shared/') ? new URL(`../game/js/${id.slice(9)}`, import.meta.url).href : id, ctx) });
const { TEXT, pickLanguage, translate } = await import('../launcher/ui/i18n.js');
const { upgradeSkin, isWholePng } = await import('../launcher/ui/skin-tools.js');

const release = (version, more = {}, asset = {}) => ({
  tag_name: `v${version}`, name: version, draft: false, prerelease: false, body: '- One\n\n<!-- ru -->\n---\n\n- Один\n', ...more,
  assets: [{ name: `dreamland-${version}-portable.exe`, state: 'uploaded', size: 100, digest: `sha256:${'a'.repeat(64)}`,
    browser_download_url: `https://github.com/someone/dreamland/releases/download/v${version}/dreamland-${version}-portable.exe`, ...asset }],
});

test('список версий: порядок по номеру, описания на двух языках, чужое и недоделанное отбрасывается', () => {
  const list = parseReleases([
    release('1.9.1'), release('1.10.0', { name: '1.10.0 Home Sweet Home', body: '- Chests\n- Doors\n\n<!-- ru: Дом, милый дом -->\n---\n\n- Сундуки\n- Двери' }), release('1.2.0'),
    release('9.0.0', { tag_name: 'launcher-9.0.0' }), release('2.0.0', { draft: true }), release('2.0.1', {}, { browser_download_url: 'https://example.com/dreamland-2.0.1-portable.exe' }),
    release('2.0.2', {}, { state: 'starter' }), release('2.0.3', {}, { name: '../../evil-portable.exe' }), { tag_name: 'v../..', assets: [] }, null,
  ]);
  assert.deepEqual(list.map((v) => v.version), ['1.10.0', '1.9.1', '1.2.0']);
  assert.deepEqual(list[0].title, { en: 'Home Sweet Home', ru: 'Дом, милый дом' });
  assert.deepEqual(list[0].notes, { en: ['Chests', 'Doors'], ru: ['Сундуки', 'Двери'] });
  assert.equal(list[0].sha256, 'a'.repeat(64));
  assert.deepEqual(parseReleases({ message: 'rate limit' }), []);
});

test('список версий не зависит от имени аккаунта GitHub', () => {
  const url = (start) => `${start}/releases/download/v1.20.0/dreamland-1.20.0-portable.exe`;
  const seen = (start) => parseReleases([release('1.20.0', {}, { browser_download_url: url(start) })]).length;
  assert.equal(seen('https://github.com/wxctas/dreamland'), 1, 'старое имя');
  assert.equal(seen('https://github.com/Meisoruu/dreamland'), 1, 'новое имя');
  for (const bad of ['http://github.com/a/dreamland', 'https://github.com.evil.com/a/dreamland', 'https://evil.com/https://github.com/a/dreamland', 'https://github.com/a/b/c', 'https://github.com@evil.com/a']) assert.equal(seen(bad), 0, bad);
  assert.equal(parseReleases([release('1.20.0', {}, { browser_download_url: 'https://github.com/a/dreamland/releases/download/v1.0.0/dreamland-1.20.0-portable.exe' })]).length, 0, 'файл из другого релиза');
  // Адрес с именем GitHub перенаправляет только до тех пор, пока старое имя никто не занял
  assert.ok(Number.isInteger(require('../launcher/config.json').repoId));
  assert.match(fs.readFileSync(new URL('../launcher/main.js', import.meta.url), 'utf8'), /api\.github\.com\/repositories\/\$\{repoId\}\//);
});

test('описания в release-notes.json есть на обоих языках, последняя — текущая версия игры', () => {
  const notes = require('../tools/release-notes.json');
  assert.equal(notes.at(-1).version, require('../package.json').version);
  for (const [i, v] of notes.entries()) {
    assert.ok(v.en.length && v.en.length === v.ru.length, v.version);
    assert.equal(!!v.title?.en, !!v.title?.ru, v.version);
    if (i) assert.ok(compareVersions(v.version, notes[i - 1].version) > 0, 'по порядку');
  }
});

test('общие миры — только у версий не старее самой новой из запускавшихся', () => {
  assert.equal(usesSharedWorlds('1.13.1', null), true);
  assert.equal(usesSharedWorlds('1.13.0', null), false);
  assert.equal(usesSharedWorlds('1.14.0', null), true);
  assert.equal(usesSharedWorlds('1.13.1', '1.14.0'), false, 'мир уже открывали в 1.14.0');
  assert.equal(usesSharedWorlds('1.9.1', '1.5.0'), false, 'старая запись ничего не разрешает');
  assert.equal(knowsProfile('1.14.0') && !knowsProfile('1.13.1'), true);
});

// Сервер с частями файла, как у GitHub. reply(req, res, from, to) может ответить иначе и вернуть true.
async function fileServer(t, reply = () => false) {
  const data = crypto.randomBytes(3_000_000), sha256 = crypto.createHash('sha256').update(data).digest('hex');
  const server = http.createServer((req, res) => {
    const [from, to] = /bytes=(\d+)-(\d+)/.exec(req.headers.range).slice(1).map(Number);
    if (!reply(req, res, from, to, data)) res.writeHead(206).end(data.subarray(from, to + 1));
  });
  await new Promise((r) => server.listen(0, '127.0.0.1', r));
  const dir = makeTempDir();
  t.after(() => { server.closeAllConnections(); server.close(); removeDir(dir); });
  const file = path.join(dir, '1.0.0', 'game.exe'), stats = { resets: 0 };
  const connect = () => ({ fetch, reset: async () => { stats.resets++; } });
  const get = (url, more = {}) => download({ connect, url: `http://127.0.0.1:${server.address().port}${url}`, file, size: data.length, sha256, tick: 40, ...more });
  return { data, file, get, stats, left: () => fs.readdirSync(path.dirname(file)) };
}

test('загрузка: целый файл принимается, битый, недоступный и отменённый не остаётся на диске', async (t) => {
  const { data, file, get, left } = await fileServer(t, (req, res, from, to, bytes) => {
    if (req.url === '/404') return res.writeHead(404).end();
    if (req.url === '/dead') return req.socket.destroy();
    if (req.url === '/slow') { res.writeHead(206); res.write(bytes.subarray(from, from + 1000)); return true; }
    return false;
  });
  await assert.rejects(get('/404'), { code: 'network' });
  await assert.rejects(get('/dead', { tick: 5 }), { code: 'network' });
  await assert.rejects(get('/ok', { sha256: 'b'.repeat(64) }), { code: 'checksum' });
  const abort = new AbortController();
  await assert.rejects(get('/slow', { signal: abort.signal, onProgress: () => abort.abort() }), { code: 'cancelled' });
  await assert.rejects(get('/ok', { signal: abort.signal }), { code: 'cancelled' });
  assert.deepEqual(left(), [], 'обрывков нет');

  const seen = [];
  await get('/ok', { onProgress: (n) => seen.push(n) });
  assert.equal(seen.at(-1), data.length, 'ничего не посчитано дважды');
  assert.ok(seen.every((n, i) => !i || n > seen[i - 1]), 'полоса не идёт назад');
  assert.deepEqual(left(), ['game.exe']);
  assert.ok(fs.readFileSync(file).equals(data));
});

test('загрузка: после обрыва продолжается с того же байта', async (t) => {
  const starts = [];
  let got = 0;
  const { data, file, get } = await fileServer(t, (req, res, from, to, bytes) => {
    starts.push(from);
    if (starts.length > 4) return false;
    const goal = starts.length > 2 ? 400_000 : 200_000; // оба соединения получили по 100 КБ — можно рвать
    res.writeHead(206, { 'content-length': to - from + 1 });
    res.write(bytes.subarray(from, from + 100_000));
    const timer = setInterval(() => { if (got >= goal) res.destroy(); }, 5);
    return res.on('close', () => clearInterval(timer));
  });
  await get('/ok', { lines: 2, onProgress: (done) => { got = done; } });
  assert.ok(fs.readFileSync(file).equals(data));
  assert.ok(starts.includes(100_000), 'вторая попытка — не с начала');
});

test('загрузка: медленные соединения заменяются, а не держат весь файл', async (t) => {
  let asked = 0;
  const { data, file, get, stats } = await fileServer(t, (req, res, from, to, bytes) => {
    // Первые три из четырёх — по 5 КБ в 50 мс: на них одних файл шёл бы около восьми секунд
    const step = asked++ < 3 ? 5000 : 60_000;
    let at = from;
    res.writeHead(206);
    const timer = setInterval(() => { res.write(bytes.subarray(at, Math.min(at += step, to + 1))); if (at > to) { clearInterval(timer); res.end(); } }, 50);
    return res.on('close', () => clearInterval(timer));
  });
  const t0 = Date.now();
  await get('/ok', { lines: 4, tick: 100 });
  assert.ok(fs.readFileSync(file).equals(data));
  assert.ok(stats.resets >= 3, `замен: ${stats.resets}`);
  assert.ok(Date.now() - t0 < 4000, `${Date.now() - t0} мс`);
});

test('состав exe лаунчера: общие с игрой модули и их метка ES-модулей на месте', () => {
  const shared = require('../launcher/builder.json').files.filter((f) => f.to === 'shared').flatMap((f) => f.filter);
  assert.ok(shared.includes('package.json'), 'без него Electron читает модули как CommonJS и лаунчер не открывается');
  assert.equal(require('../game/package.json').type, 'module');
  const used = new Set(['skin-file.js']);
  for (const file of fs.readdirSync(new URL('../launcher/ui/', import.meta.url))) {
    if (!file.endsWith('.js')) continue;
    for (const m of fs.readFileSync(new URL(`../launcher/ui/${file}`, import.meta.url), 'utf8').matchAll(/from '\.\/shared\/([\w-]+\.js)'/g)) used.add(m[1]);
  }
  for (const file of used) {
    assert.ok(shared.includes(file), file);
    for (const m of fs.readFileSync(new URL(`../game/js/${file}`, import.meta.url), 'utf8').matchAll(/from '\.\/([\w-]+\.js)'/g)) assert.ok(shared.includes(m[1]), `${file} → ${m[1]}`);
  }
});

test('языки: одинаковые ключи и подстановки, язык системы', () => {
  assert.deepEqual(Object.keys(TEXT.ru).sort(), Object.keys(TEXT.en).sort());
  for (const key of Object.keys(TEXT.en)) {
    const vars = (s) => [...s.matchAll(/\{\w+\}/g)].map((m) => m[0]).sort();
    assert.deepEqual(vars(TEXT.ru[key]), vars(TEXT.en[key]), key);
  }
  assert.equal(pickLanguage('auto', 'ru'), 'ru');
  assert.equal(pickLanguage('auto', 'de'), 'en');
  assert.equal(pickLanguage('en', 'ru'), 'en');
  assert.equal(translate('en', 'latest', { v: '1.14.0' }), 'Latest (1.14.0)');
});

test('скин: принимается только PNG 64×64 разумного размера', () => {
  const ok = fakePng().toString('base64');
  assert.equal(cleanSkin(ok), ok);
  assert.deepEqual(pngSize(fakePng(64, 32)), { w: 64, h: 32 });
  for (const bad of [null, 5, '', 'AAAA'.repeat(40), `${ok}!`, fakePng(64, 32).toString('base64'), fakePng(4096, 4096).toString('base64'), fakePng(64, 64, SKIN_MAX_CHARS).toString('base64')]) assert.equal(cleanSkin(bad), null);
  assert.deepEqual(sanitize({ type: 'skin', id: 3, data: ok, x: 1 }), { type: 'skin', id: 3, data: ok });
  assert.equal(sanitize({ type: 'skin', id: 3, data: 'javascript:' }), null);
  assert.equal(sanitize({ type: 'skin', id: 'a', data: ok }), null);
  assert.equal(isWholePng(fakePng()), false);
  assert.equal(isWholePng(Buffer.concat([fakePng(), Buffer.from('IEND\0\0\0\0')])), true);
});

test('старый скин 64×32: левые рука и нога — зеркальные правые, залитая шапка убирается', () => {
  const src = new Uint8ClampedArray(64 * 32 * 4);
  for (let i = 0; i < 64 * 32; i++) src.set([i % 64, Math.floor(i / 64), 9, 255], i * 4);
  const out = upgradeSkin(src);
  const at = (x, y) => [...out.subarray((y * 64 + x) * 4, (y * 64 + x) * 4 + 4)];
  assert.deepEqual(at(20, 52), [7, 20, 9, 255], 'перёд левой ноги — отражённый перёд правой');
  assert.deepEqual(at(24, 52), [3, 20, 9, 255], 'внешний бок остаётся внешним');
  assert.deepEqual(at(39, 63), [44, 31, 9, 255], 'рука');
  assert.deepEqual(at(8, 8), [8, 8, 9, 255], 'голова на месте');
  assert.equal(at(40, 8)[3], 0);
  assert.equal(isSlim(out), false);
  for (let y = 20; y < 32; y++) for (const x of [54, 55]) out[(y * 64 + x) * 4 + 3] = 0;
  assert.equal(isSlim(out), true);
});
