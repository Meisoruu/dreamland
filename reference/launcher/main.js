// Лаунчер dreamland: список версий из релизов GitHub, загрузка с проверкой, запуск, ник и скин.

const { app, BrowserWindow, dialog, ipcMain, protocol, net, session, shell, Menu } = require('electron');
const path = require('node:path');
const fs = require('node:fs');
const { spawn } = require('node:child_process');
const { pathToFileURL } = require('node:url');
const { parseReleases, usesSharedWorlds, knowsProfile, compareVersions } = require('./lib/releases.cjs');
const { download } = require('./lib/download.cjs');
// Список берём по номеру репозитория: имя меняется вместе с аккаунтом GitHub. page — запасная ссылка, пока списка нет
const { repoId, page } = require('./config.json');

// Для проверок: DREAMLAND_LAUNCHER_DIR — своя папка лаунчера, KUBOMIR_DATA_DIR — папка миров, DREAMLAND_API —
// другой адрес списка версий (только из исходников)
const root = process.env.DREAMLAND_LAUNCHER_DIR ? path.resolve(process.env.DREAMLAND_LAUNCHER_DIR) : path.join(app.getPath('appData'), 'dreamland-launcher');
const worlds = process.env.KUBOMIR_DATA_DIR ? path.resolve(process.env.KUBOMIR_DATA_DIR) : path.join(app.getPath('appData'), 'Kubomir');
const API = (!app.isPackaged && process.env.DREAMLAND_API) || `https://api.github.com/repositories/${repoId}/releases?per_page=100`;
fs.mkdirSync(root, { recursive: true });
app.setPath('userData', path.join(root, 'window'));
const primary = app.requestSingleInstanceLock();
if (!primary) app.quit();

protocol.registerSchemesAsPrivileged([{ scheme: 'launcher', privileges: { standard: true, supportFetchAPI: true } }]);

const file = (...p) => path.join(root, ...p);
const SKIN = file('skin.png');
const readJson = (f) => { try { return JSON.parse(fs.readFileSync(f, 'utf8')); } catch { return null; } };
function writeJson(f, value) {
  fs.writeFileSync(`${f}.tmp`, JSON.stringify(value, null, 1));
  fs.renameSync(`${f}.tmp`, f);
}

// --- Настройки ---

const RULES = {
  lang: (v) => ['auto', 'en', 'ru'].includes(v),
  nick: (v) => typeof v === 'string' && v.length <= 32,
  selected: (v) => v === 'latest' || /^\d+\.\d+\.\d+$/.test(v),
  keepOpen: (v) => typeof v === 'boolean',
};
const settings = { lang: 'auto', nick: '', selected: 'latest', keepOpen: false, newestPlayed: null };
const saved = readJson(file('settings.json')) ?? {};
for (const [key, ok] of Object.entries(RULES)) if (ok(saved[key])) settings[key] = saved[key];
if (RULES.selected(saved.newestPlayed) && saved.newestPlayed !== 'latest') settings.newestPlayed = saved.newestPlayed;
const save = () => writeJson(file('settings.json'), settings);

// --- Версии ---

let win = null;
let versions = parseReleases(readJson(file('releases.json'))); // прошлый список — пока нет связи
let job = null; // { version, done, size, abort }

const exeOf = (v) => file('versions', v.version, v.file);
const installed = (v) => fs.statSync(exeOf(v), { throwIfNoEntry: false })?.size === v.size;
const find = (version) => versions.find((v) => v.version === version);
const sharedWorlds = (version) => usesSharedWorlds(version, settings.newestPlayed);
const dataDir = (version) => (sharedWorlds(version) ? worlds : file('old-versions', version));

function state() {
  const languages = app.getPreferredSystemLanguages();
  return {
    settings: { lang: settings.lang, nick: settings.nick, selected: settings.selected, keepOpen: settings.keepOpen },
    systemLang: /^ru\b/i.test(languages[0] ?? app.getLocale()) ? 'ru' : 'en',
    launcher: app.getVersion(),
    skin: fs.existsSync(SKIN) ? fs.readFileSync(SKIN).toString('base64') : null,
    versions: versions.map((v) => ({
      version: v.version, size: v.size, title: v.title, notes: v.notes,
      installed: installed(v), ownWorlds: !sharedWorlds(v.version), profile: knowsProfile(v.version),
    })),
    job: job && { version: job.version, done: job.done, size: job.size },
  };
}

async function refresh() {
  const res = await net.fetch(API, { headers: { accept: 'application/vnd.github+json' }, cache: 'no-cache', signal: AbortSignal.timeout(15000) });
  if (!res.ok) throw new Error(`HTTP ${res.status}`);
  const json = await res.json();
  const list = parseReleases(json);
  if (!list.length) throw new Error('в ответе нет версий');
  versions = list;
  writeJson(file('releases.json'), json);
}

// Соединения разных сессий Chromium независимы, а внутри одной все загрузки идут по одному общему
let sessions = 0;
const spare = [];
function connect() {
  const own = spare.pop() ?? session.fromPartition(`download-${sessions++}`, { cache: false });
  return { own, fetch: (url, options) => own.fetch(url, options), reset: () => own.closeAllConnections() };
}

async function install(version) {
  const v = find(version);
  if (!v || job) return { error: 'busy' };
  if (installed(v)) return {};
  const abort = new AbortController();
  job = { version, done: 0, size: v.size, abort };
  let shown = 0;
  const used = [];
  try {
    await download({
      connect: () => { const c = connect(); used.push(c.own); return c; }, url: v.url, file: exeOf(v), size: v.size, sha256: v.sha256, signal: abort.signal,
      onProgress: (done, size) => {
        job.done = done;
        const now = Date.now();
        if (now - shown < 80 && done < size) return;
        shown = now;
        if (win && !win.isDestroyed()) {
          win.setProgressBar(done / size);
          win.webContents.send('progress', { version, done, size });
        }
      },
    });
    return {};
  } catch (err) {
    console.error(`Загрузка ${version}:`, err.code, err.cause ?? '');
    return { error: err.code ?? 'disk' };
  } finally {
    job = null;
    spare.push(...used);
    if (win && !win.isDestroyed()) win.setProgressBar(-1);
  }
}

// Portable-игра сначала распаковывается, а новый exe ещё и проверяет антивирус: первый раз до минуты. Игра
// запустилась, когда в её папке обновился один из этих файлов Chromium. В 1.0.0 lockfile ещё не было.
const START_FILES = ['lockfile', path.join('Local Storage', 'leveldb', 'LOG')];
const START_LIMIT = 120000; // мс: дольше не ждём
const playing = new Set(); // запущенные игры. Portable-exe ждёт саму игру, поэтому его конец — конец игры
async function play(version) {
  const v = find(version);
  if (!v || !installed(v)) return { error: 'missing' };
  const dir = dataDir(version);
  try {
    fs.mkdirSync(dir, { recursive: true });
    if (knowsProfile(version)) {
      const skin = path.join(dir, 'skin.png');
      if (fs.existsSync(SKIN)) fs.copyFileSync(SKIN, skin);
      else fs.rmSync(skin, { force: true });
    }
  } catch (err) {
    console.error('Папка игры:', err);
    return { error: 'disk' };
  }
  // Игра не должна принять наши служебные переменные (лаунчер сам — portable) за свои
  const env = Object.fromEntries(Object.entries(process.env).filter(([k]) => !/^(PORTABLE_|ELECTRON_|DREAMLAND_)/i.test(k)));
  env.KUBOMIR_DATA_DIR = dir;
  if (settings.nick) env.KUBOMIR_NICK = settings.nick;
  // Самая первая версия про KUBOMIR_DATA_DIR ещё не знала
  const args = version === '1.0.0' ? [`--user-data-dir=${dir}`] : [];
  const result = await new Promise((resolve) => {
    const child = spawn(exeOf(v), args, { env, cwd: path.dirname(exeOf(v)), detached: true, stdio: 'ignore' });
    const since = Date.now(), files = START_FILES.map((name) => path.join(dir, name));
    const timer = setInterval(() => {
      const seen = files.some((f) => fs.statSync(f, { throwIfNoEntry: false })?.mtimeMs >= since - 1000);
      if (seen || Date.now() - since > START_LIMIT) { clearInterval(timer); resolve({}); }
    }, 400);
    child.once('error', (err) => { clearInterval(timer); console.error('Запуск:', err); resolve({ error: 'start' }); });
    child.once('exit', (code) => { clearInterval(timer); resolve(code ? { error: 'start' } : {}); playing.delete(child); comeBack(); });
    playing.add(child);
    child.unref();
  });
  if (result.error) return result;
  if (sharedWorlds(version) && (!settings.newestPlayed || compareVersions(version, settings.newestPlayed) > 0)) {
    settings.newestPlayed = version;
    save();
  }
  // Окно прячется, а не закрывается: лаунчер вернётся, когда игру закроют
  if (!settings.keepOpen && !job && playing.size && win && !win.isDestroyed()) win.hide();
  return {};
}

// Все игры закрыты — снова показать лаунчер
function comeBack() {
  if (playing.size || !win || win.isDestroyed() || win.isVisible()) return;
  win.show();
  win.focus();
}

// --- Окно ---

const MIME = { '.html': 'text/html; charset=utf-8', '.js': 'text/javascript; charset=utf-8', '.css': 'text/css; charset=utf-8', '.png': 'image/png' };
const SHARED = new Set(['skin.js', 'skin-file.js', 'noise.js']); // общие с игрой модули: в exe — shared/, в исходниках — game/js/

function resolveFile(pathname) {
  const name = path.basename(pathname);
  if (pathname === '/icon.png') return app.isPackaged ? path.join(__dirname, name) : path.join(__dirname, '..', 'game', name);
  if (pathname.startsWith('/shared/')) return SHARED.has(name) ? path.join(...(app.isPackaged ? [__dirname, 'shared'] : [__dirname, '..', 'game', 'js']), name) : null;
  return /^\/[\w.-]+$/.test(pathname) ? path.join(__dirname, 'ui', name) : null;
}

function createWindow() {
  win = new BrowserWindow({
    width: 870, height: 520, useContentSize: true, minWidth: 760, minHeight: 440,
    title: 'dreamland Launcher', icon: resolveFile('/icon.png'), backgroundColor: '#1d1d1d', show: false,
    webPreferences: { preload: path.join(__dirname, 'preload.js'), contextIsolation: true, sandbox: true, nodeIntegration: false },
  });
  win.once('ready-to-show', () => win.show());
  win.webContents.setWindowOpenHandler(() => ({ action: 'deny' }));
  win.webContents.on('will-navigate', (e) => e.preventDefault());
  win.loadURL('launcher://ui/index.html');
}

app.on('second-instance', () => {
  if (!win || win.isDestroyed()) return;
  if (win.isMinimized()) win.restore();
  win.show(); // могло быть спрятано на время игры
  win.focus();
});

if (primary) app.whenReady().then(async () => {
  Menu.setApplicationMenu(null);
  const { pngSize, SKIN_MAX_BYTES } = await import(pathToFileURL(resolveFile('/shared/skin-file.js')).href);

  protocol.handle('launcher', async (req) => {
    const target = resolveFile(new URL(req.url).pathname);
    const data = target && await fs.promises.readFile(target).catch(() => null);
    return data ? new Response(data, { headers: { 'content-type': MIME[path.extname(target)] ?? 'application/octet-stream' } }) : new Response('Not found', { status: 404 });
  });

  ipcMain.handle('state', state);
  ipcMain.handle('refresh', async () => {
    try {
      await refresh();
      return { state: state() };
    } catch (err) {
      console.error('Список версий:', err?.message ?? err);
      return { error: 'offline', state: state() };
    }
  });
  ipcMain.handle('set', (_e, key, value) => {
    if (!Object.hasOwn(RULES, key) || !RULES[key](value)) return;
    settings[key] = value;
    save();
  });
  ipcMain.handle('install', (_e, version) => install(version));
  ipcMain.handle('cancel', () => job?.abort.abort());
  ipcMain.handle('play', (_e, version) => play(version));
  // Удаляется только скачанный exe; миры старых версий лежат отдельно и остаются
  ipcMain.handle('remove', async (_e, version) => {
    const v = find(version);
    if (!v || job?.version === version) return { error: 'busy' };
    try {
      await fs.promises.rm(exeOf(v), { force: true });
      return {};
    } catch {
      return { error: 'inuse' };
    }
  });
  ipcMain.handle('skin', async (_e, bytes) => {
    if (bytes === null) return void fs.rmSync(SKIN, { force: true });
    const data = Buffer.from(bytes), size = pngSize(data);
    if (size?.w !== 64 || size.h !== 64 || data.length > SKIN_MAX_BYTES) return { error: 'skin' };
    fs.writeFileSync(SKIN, data);
    return {};
  });
  ipcMain.handle('open', async (_e, what, version) => {
    if (what === 'releases' || what === 'issues') return shell.openExternal(`${versions[0]?.url.split('/releases/')[0] ?? page}/${what}`);
    if (what === 'worlds') {
      const dir = find(version) ? dataDir(version) : worlds;
      fs.mkdirSync(dir, { recursive: true });
      return shell.openPath(dir);
    }
  });

  createWindow();
}).catch((err) => {
  dialog.showErrorBox('dreamland Launcher', String(err?.stack ?? err)); // иначе программа молча висела бы без окна
  app.exit(1);
});

app.on('window-all-closed', () => { job?.abort.abort(); app.quit(); });
