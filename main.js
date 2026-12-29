// Главный процесс Electron: окно игры, отдача файлов игры по схеме app://,
// запуск встроенного сервера (в отдельном процессе — server/host.mjs), локальная сеть,
// лог и аварийное сохранение мира.

const { app, BrowserWindow, ipcMain, protocol, Menu, powerMonitor, utilityProcess, MessageChannelMain, clipboard, screen } = require('electron');
const path = require('node:path');
const fs = require('node:fs');
const crypto = require('node:crypto');
const { pathToFileURL } = require('node:url');
const { ServerSupervisor } = require('./server/supervisor.cjs');
const { buildReport, pcSpecs } = require('./server/log-report.cjs');
const { resolveAppFile } = require('./server/app-files.cjs');

const GAME_DIR = path.join(__dirname, 'game');
// three.js закрывает этот путь для require.resolve, поэтому берём файл прямо из node_modules
const THREE_PATH = path.join(__dirname, 'node_modules', 'three', 'build', 'three.module.js');
const MIME = {
  '.html': 'text/html; charset=utf-8', '.js': 'text/javascript; charset=utf-8', '.css': 'text/css; charset=utf-8',
  '.json': 'application/json', '.png': 'image/png', '.svg': 'image/svg+xml', '.mp3': 'audio/mpeg', '.wav': 'audio/wav',
};


const BIND = process.env.KUBOMIR_BIND || '0.0.0.0';

// Для проверок: KUBOMIR_DATA_DIR=папка — миры и настройки хранятся там, а не в %APPDATA%\Kubomir.
// Задаётся до app.whenReady, иначе Electron уже откроет хранилище в обычной папке.
// Сохраняем путь к мирам и настройкам после переименования игры.
const profile = process.env.KUBOMIR_DATA_DIR ? path.resolve(process.env.KUBOMIR_DATA_DIR) : path.join(app.getPath('appData'), 'Kubomir');
fs.mkdirSync(profile, { recursive: true });
app.setPath('userData', profile);

// Только одно окно игры: два экземпляра писали бы в один файл мира и затирали друг друга.
// Второй запуск показывает уже открытое окно и закрывается (замок общий на папку данных).
const primary = app.requestSingleInstanceLock();
if (!primary) app.quit();

// --- Лог в файл: %APPDATA%\Kubomir\logs\kubomir.log, до 1 МБ, одна старая копия (.1) ---

const LOG_LIMIT = 1024 * 1024;
let lastLogLine = '', lastLogAt = 0;
function log(message) {
  const text = String(message);
  const now = Date.now();
  if (text === lastLogLine && now - lastLogAt < 5000) return; // одна и та же ошибка сотни раз подряд
  lastLogLine = text;
  lastLogAt = now;
  const line = `[${new Date(now).toISOString()}] ${text}`;
  console.log(line);
  try {
    const file = path.join(app.getPath('userData'), 'logs', 'kubomir.log');
    fs.mkdirSync(path.dirname(file), { recursive: true });
    if ((fs.statSync(file, { throwIfNoEntry: false })?.size ?? 0) > LOG_LIMIT) fs.renameSync(file, `${file}.1`);
    fs.appendFileSync(file, `${line}\n`);
  } catch {
    // лог не записался — игре это не мешает
  }
}

// Кадры не привязаны к частоте монитора (вертикальная синхронизация выключена):
// иначе FPS упирается в герцовку. Скорость задаёт лимит FPS из настроек игры.
app.commandLine.appendSwitch('disable-frame-rate-limit');
app.commandLine.appendSwitch('disable-gpu-vsync');
app.commandLine.appendSwitch('disable-renderer-backgrounding');
app.commandLine.appendSwitch('disable-backgrounding-occluded-windows');

// Схема app:// ведёт себя как обычный сайт (модули, fetch, localStorage), но файлы берутся из приложения
protocol.registerSchemesAsPrivileged([{ scheme: 'app', privileges: { standard: true, supportFetchAPI: true, stream: true } }]);

let win = null;
let quitting = false;
const load = (file) => import(pathToFileURL(path.join(__dirname, 'server', file)).href);

// Сервер живёт в отдельном процессе: его тяжёлая работа не тормозит окно, а его падение не роняет игру.
// Токен хоста — один на всё время работы приложения: после перезапуска упавшего сервера хост остаётся хостом.
const HOST_TOKEN = crypto.randomBytes(16).toString('hex');
const supervisor = new ServerSupervisor({
  fork: (entry, args, options) => utilityProcess.fork(entry, args, options),
  entry: path.join(__dirname, 'server', 'host.mjs'),
  log: (line) => log(line),
});
let serverRun = null;  // { single, opts, addresses } — как запущен сервер сейчас
let lastRun = null;    // как он был запущен в последний раз (для «Запустить снова» после падения)

supervisor.on('event', (ev) => {
  if (ev?.type === 'saved') return; // время сохранения хранит supervisor
  sendServerEvent(ev);
});
supervisor.on('crash', ({ message, savedAt }) => {
  if (quitting) return;
  const single = !!serverRun?.single;
  serverRun = null;
  const when = savedAt ? new Date(savedAt).toLocaleTimeString('ru-RU', { hour: '2-digit', minute: '2-digit' }) : null;
  sendServerEvent({
    type: 'crash',
    message: single
      ? (when ? `Ошибка игры. Мир сохранён в ${when}.` : 'Ошибка игры. Мир с начала этого запуска не сохранялся.')
      : (when ? `Сервер остановился из-за ошибки. Мир сохранён в ${when}.` : 'Сервер остановился из-за ошибки. С начала этого запуска мир не сохранялся.'),
    detail: message,
    single,
  });
});

async function stopServer() {
  serverRun = null;
  return supervisor.stop();
}

// Срочное сохранение мира: сбой главного процесса, выключение компьютера (force — ждать прямо здесь:
// при выключении Windows event loop больше не крутится, а сервер в своём процессе успевает сохранить)
let lastEmergency = 0;
function emergencySave(reason, force = false) {
  if (!supervisor.running) return;
  const now = Date.now();
  if (!force && now - lastEmergency < 5000) return; // при повторяющемся сбое не сохраняем каждый тик
  lastEmergency = now;
  log(`${reason}: срочное сохранение мира`);
  supervisor.saveNow({ block: force }).then((ok) => log(`${reason}: мир ${ok ? 'сохранён' : 'сохранить не удалось'}`));
}

process.on('uncaughtException', (err) => {
  log(`Необработанная ошибка: ${err?.stack ?? err}`);
  emergencySave('Сбой программы');
});
process.on('unhandledRejection', (err) => {
  log(`Необработанная ошибка (promise): ${err?.stack ?? err}`);
  emergencySave('Сбой программы');
});

// Событие сервера (ошибка сохранения и т. п.) → в лог и в окно игры
function sendServerEvent(ev) {
  log(`[сервер] ${ev.message}${ev.detail ? ` (${ev.detail})` : ''}`);
  if (win && !win.isDestroyed()) win.webContents.send('server:event', { type: String(ev.type), message: String(ev.message), single: ev.single === true });
}

function createWindow() {
  win = new BrowserWindow({
    width: 1280,
    height: 800,
    minWidth: 800,
    minHeight: 500,
    backgroundColor: '#2b1d12',
    title: 'dreamland',
    icon: path.join(__dirname, 'game', 'icon.png'), // нарисована кодом: tools/make-icon.mjs
    webPreferences: {
      preload: path.join(__dirname, 'preload.js'), contextIsolation: true, sandbox: true, nodeIntegration: false,
      backgroundThrottling: false, // свёрнутое или закрытое другим окно не «замирает» (важно в сетевой игре)
    },
  });
  win.webContents.setWindowOpenHandler(() => ({ action: 'deny' }));
  win.webContents.on('will-navigate', (e, url) => { if (!url.startsWith('app://')) e.preventDefault(); });
  // F11 — полный экран: и в меню, и в игре. Перехватываем здесь, поэтому работает при любом открытом окне игры
  win.webContents.on('before-input-event', (e, input) => {
    if (input.key !== 'F11') return;
    e.preventDefault();
    if (input.type === 'keyDown' && !input.isAutoRepeat) win.setFullScreen(!win.isFullScreen());
  });
  // Выход из Windows или выключение: before-quit в этом случае не приходит — сохраняем сразу
  win.on('session-end', () => emergencySave('Завершение сеанса Windows', true));
  win.loadURL('app://game/index.html');
}

// Второй запуск: показать уже открытое окно
app.on('second-instance', () => {
  if (!win || win.isDestroyed()) return;
  if (win.isMinimized()) win.restore();
  win.show();
  win.focus();
});

if (primary) app.whenReady().then(() => {
  Menu.setApplicationMenu(null);
  log(`Запуск dreamland ${app.getVersion()}, данные: ${app.getPath('userData')}`);
  powerMonitor.on('shutdown', () => emergencySave('Выключение компьютера', true));

  // app://game/… → файлы из папки game, /vendor/three.module.js → из node_modules
  protocol.handle('app', async (req) => {
    // Битый адрес или выход за папку игры — 404 (раньше битый адрес ронял обработчик)
    const file = resolveAppFile(new URL(req.url).pathname, GAME_DIR, THREE_PATH);
    if (!file) return new Response('Not found', { status: 404 });
    try {
      const data = await fs.promises.readFile(file);
      return new Response(data, { headers: { 'content-type': MIME[path.extname(file).toLowerCase()] ?? 'application/octet-stream' } });
    } catch {
      return new Response('Not found', { status: 404 });
    }
  });

  // Запуск сервера в отдельном процессе. Мир нельзя загрузить, не рискуя им (файл занят и т. п.), —
  // придёт ошибка с понятным текстом. Ответ: порт, токен хоста (только этому окну), адреса, предупреждения.
  async function runServer(run) {
    try {
      const info = await supervisor.start(run.opts);
      serverRun = run;
      lastRun = run;
      for (const w of info.warnings) log(`[сервер] ${w}`);
      return { port: info.port, token: HOST_TOKEN, addresses: run.addresses, worldDir: info.worldDir, warnings: info.warnings };
    } catch (err) {
      log(`Сервер не запустился: ${err?.message ?? err}`);
      throw err;
    }
  }

  // Список миров (папки в userData/worlds): что есть, создать, переименовать, удалить (в корзину .trash)
  const worldsRoot = () => path.join(app.getPath('userData'), 'worlds');
  ipcMain.handle('worlds:list', async () => (await load('worlds.mjs')).listWorlds(worldsRoot()));
  ipcMain.handle('worlds:create', async (_e, o) => (await load('worlds.mjs')).createWorld(worldsRoot(), { name: o?.name, mode: o?.mode, difficulty:o?.difficulty, seed: o?.seed }));
  ipcMain.handle('worlds:rename', async (_e, id, name) => (await load('worlds.mjs')).renameWorld(worldsRoot(), String(id), name));
  ipcMain.handle('worlds:delete', async (_e, id) => {
    if (supervisor.running && serverRun?.world === String(id)) throw new Error('Этот мир сейчас открыт — сначала выйдите из него или остановите сервер.');
    return (await load('worlds.mjs')).deleteWorld(worldsRoot(), String(id));
  });

  // mode 'single' — только для этого компьютера, 'public' — для всех; world — id мира (по умолчанию single / server)
  ipcMain.handle('server:start', async (_e, opts) => {
    const single = opts?.mode === 'single';
    if (single) throw new Error('Для одиночного мира используйте локальный запуск.');
    const port = single ? 0 : Number(opts?.port);
    if (!single && !(Number.isInteger(port) && port >= 1024 && port <= 65535)) throw new Error('Порт должен быть числом от 1024 до 65535.');
    // Одиночная игра не останавливает молча свой сервер вместе с подключёнными друзьями
    if (single && supervisor.running && serverRun && !serverRun.single) throw new Error('Сейчас работает ваш сервер — к нему могут быть подключены друзья. Сначала остановите его кнопкой «Остановить сервер», потом запускайте одиночную игру.');
    await stopServer();
    const { localAddresses } = await load('netinfo.mjs');
    const W = await load('worlds.mjs');
    const world = opts?.world ?? (single ? 'single' : 'server');
    const { worldDir, legacyFile } = W.worldPaths(worldsRoot(), world);
    if (W.worldInfo(worldsRoot(), world)) W.touchWorld(worldsRoot(), world); // наверх списка
    return runServer({
      single,
      world,
      addresses: single ? [] : localAddresses(),
      opts: {
        port,
        host: single ? '127.0.0.1' : BIND,
        announce: W.worldInfo(worldsRoot(), world)?.name ?? 'Мир сервера', // название в списке игр сети
        worldDir,    // папка мира
        legacyFile,  // старый формат (single.json / server.json) — переведётся сам
        gameDir: GAME_DIR,
        threePath: THREE_PATH,
        hostToken: HOST_TOKEN,
      },
    });
  });

  // Одиночная игра: отдельный процесс без HTTP/WS и без сетевого порта.
  async function openLocal(event, find) {
    if (serverRun && !serverRun.single) throw new Error('Сначала остановите работающий сервер для друзей.');
    await stopServer();
    const W = await load('worlds.mjs');
    const { root, id: world, bench = false } = find(W);
    const { worldDir, legacyFile } = W.worldPaths(root, world);
    if (W.worldInfo(root, world)) W.touchWorld(root, world);
    const opts = {
      mode: 'local', listen: false, host: BIND,
      announce: W.worldInfo(root, world)?.name ?? 'Мир', // покажется в списке, когда мир откроют для сети
      worldDir, legacyFile,
      gameDir: GAME_DIR, threePath: THREE_PATH,
    };
    const info = await supervisor.start(opts);
    serverRun = { single: true, world, opts, bench };
    lastRun = serverRun;
    for (const warning of info.warnings) log(`[игра] ${warning}`);
    const { port1, port2 } = new MessageChannelMain();
    try {
      supervisor.connectLocal(port1);
      if (!event.sender.isDestroyed()) event.sender.postMessage('game:local-port', null, [port2]);
      else { port1.close(); port2.close(); throw new Error('Окно игры уже закрыто.'); }
    } catch (err) {
      try { port1.close(); port2.close(); } catch { /* already closed */ }
      await stopServer();
      throw err;
    }
    return { warnings: info.warnings };
  }
  ipcMain.handle('game:open-local-world', (event, worldId) => openLocal(event, () => ({ root: worldsRoot(), id: String(worldId || 'single') })));
  // Проверка FPS: временный мир, после неё стирается (server:stop)
  ipcMain.handle('game:open-bench', (event) => openLocal(event, (W) => ({ ...W.createBenchWorld(worldsRoot()), bench: true })));

  // «Запустить снова» после падения: тот же мир и тот же порт (свой сервер) — клиенты вернутся сами.
  // Одиночная игра — на новом свободном порту (окно игры подключится заново).
  ipcMain.handle('server:restart', async () => {
    if (!lastRun) throw new Error('Нечего перезапускать: сервер ещё не запускался.');
    await stopServer();
    return runServer(lastRun);
  });

  ipcMain.handle('server:stop', async () => {
    const bench = serverRun?.bench;
    const saved = await stopServer();
    if (bench) {
      try { (await load('worlds.mjs')).clearBenchWorld(worldsRoot()); } catch (err) { log(`Временный мир не стёрся, сотрётся в следующий раз: ${err.message}`); }
    }
    return saved;
  });

  ipcMain.handle('server:lan', async () => {
    if (!serverRun?.single || serverRun.opts.mode !== 'local') throw new Error('Откройте одиночный мир.');
    const { localAddresses } = await load('netinfo.mjs');
    const addresses = localAddresses();
    const { port } = await supervisor.openLan();
    return { port, addresses };
  });

  ipcMain.handle('lan:find', async () => (await load('lan-discovery.mjs')).findGames());

  ipcMain.on('app:quit', () => app.quit());

  // «Скопировать лог»: лог этого запуска и то, что записало окно игры
  ipcMain.handle('log:copy', async (_e, report) => {
    const text = await fs.promises.readFile(path.join(app.getPath('userData'), 'logs', 'kubomir.log'), 'utf8').catch(() => '');
    clipboard.writeText(buildReport({ log: text, report, version: app.getVersion(), specs: pcSpecs(screen.getAllDisplays()) }));
    return true;
  });

  // Ник и скин из лаунчера: ник — в KUBOMIR_NICK, скин Minecraft — skin.png в папке данных
  ipcMain.handle('app:info', async () => {
    const { cleanSkin } = await import(pathToFileURL(path.join(GAME_DIR, 'js', 'skin-file.js')).href);
    const file = await fs.promises.readFile(path.join(app.getPath('userData'), 'skin.png')).catch(() => null);
    return {
      version: app.getVersion(), userData: app.getPath('userData'),
      nick: process.env.KUBOMIR_NICK ?? null, skin: file && cleanSkin(file.toString('base64')),
    };
  });

  // Строка из окна игры в общий лог (графика: откат шейдеров, потеря контекста, решения «Авто»)
  ipcMain.on('app:log', (_e, text) => log(`[окно] ${String(text).replace(/\s+/g, ' ').slice(0, 300)}`));



  createWindow();
});

// Перед выходом: сохранить мир (сервер ждём до 10 с), остановить сервер
app.on('before-quit', (e) => {
  if (quitting || !supervisor.running) return;
  e.preventDefault();
  quitting = true;
  stopServer()
    .then((saved) => log(saved ? 'Выход: мир сохранён' : 'Выход: мир сохранить не удалось'))
    .catch((err) => log(`Ошибка при остановке сервера: ${err?.stack ?? err}`))
    .finally(() => app.quit());
});

app.on('window-all-closed', () => app.quit());
