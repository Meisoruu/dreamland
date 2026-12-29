// Точка входа: рендерер, меню (одиночная игра, свой сервер, подключение), настройки, главный цикл.
// В приложении (Electron) доступен window.desktop; в браузере телефона — только подключение к серверу,
// с которого открыта страница.

import * as THREE from 'three';
import { Game } from './game.js';
import { NetClient } from './net.js';
import { LocalTransport } from './local-transport.js';
import { createAtlas } from './textures.js';
import { DEFAULT_PORT, VERSION } from './config.js';
import { cleanNick, parseAddress, isLanHost } from './protocol.js';
import { loadSettings, saveSettings, loadRecent, rememberServer, forgetServer, FrameLimiter } from './settings.js';
import { SoundSystem } from './sounds.js';
import { decodeSkin } from './skin.js';
import { Binds } from './binds.js';
import { ControlsPanel } from './controls-ui.js';
import { Journal, copyText } from './report.js';
import { Benchmark, STAGES, benchReport, verdict } from './bench.js';

const desktop = window.desktop ?? null; // есть только в приложении
const isTouch = matchMedia('(pointer: coarse)').matches;
const localPortWaiters = [];
window.addEventListener('message', (event) => {
  if (event.source !== window || event.data?.type !== 'kubomir-local-port' || !event.ports?.[0]) return;
  localPortWaiters.shift()?.accept(event.ports[0]);
});
function waitForLocalPort() {
  let resolve;
  const waiter = { accept: (port) => resolve(port) };
  const promise = new Promise((done) => { resolve = done; localPortWaiters.push(waiter); });
  return { promise, cancel: () => { const i = localPortWaiters.indexOf(waiter); if (i >= 0) localPortWaiters.splice(i, 1); } };
}

// --- Рендерер ---

const canvas = document.getElementById('game');
const renderer = new THREE.WebGLRenderer({ canvas, antialias: false, powerPreference: 'high-performance' });
// Кадр рисуется в несколько проходов (финальная обработка) — счётчики draw calls сбрасываем сами, раз в кадр
renderer.info.autoReset = false;
const scene = new THREE.Scene();
const camera = new THREE.PerspectiveCamera(75, 1, 0.1, 200);
camera.rotation.order = 'YXZ';
const atlas = createAtlas();
const settings = loadSettings(isTouch);
// Клавиши — одни на меню и на все миры; игра и подсказки берут их отсюда
const binds = new Binds(settings.binds);
binds.watch(window);
// Звуки — одни на всё окно: браузер запускает звук только после жеста, и это делается один раз
const sounds = new SoundSystem(settings.volume);

function resize() {
  renderer.setPixelRatio(Math.min(window.devicePixelRatio, isTouch ? 1.5 : 2));
  renderer.setSize(window.innerWidth, window.innerHeight, false);
  camera.aspect = window.innerWidth / window.innerHeight;
  camera.updateProjectionMatrix();
}
window.addEventListener('resize', resize);
window.addEventListener('orientationchange', () => setTimeout(resize, 200));
resize();
document.addEventListener('contextmenu', (e) => e.preventDefault());
document.addEventListener('gesturestart', (e) => e.preventDefault());
document.addEventListener('touchmove', (e) => { if (!e.target.closest('.scroll')) e.preventDefault(); }, { passive: false });

// --- Меню ---

const $ = (id) => document.getElementById(id);
$('version').textContent = `версия ${VERSION}`;
const menu = $('menu');
const panels = [...menu.querySelectorAll('[data-panel]')];
document.body.classList.toggle('in-app', !!desktop);
document.body.classList.toggle('touch-ui', isTouch);

function showPanel(name) {
  menu.hidden = false;
  controls.cancel(); // связь оборвалась, пока ждали клавишу, — окно назначения не должно остаться поверх
  for (const p of panels) p.hidden = p.dataset.panel !== name;
}

// Ошибка с кнопкой «Скопировать лог». retry — как у setStatus
const journal = new Journal();
journal.listen(window, console);
let failure = '';
function note(text) {
  journal.add(text);
  desktop?.log?.(text);
}
function setFailure(text, back = 'main', retry = false) {
  setStatus(text, null, back, retry);
  failed(text);
  $('status-log').hidden = false;
}
function failed(text) {
  failure = text;
  note(`показана ошибка: ${text}`);
}
function gpuName() {
  const gl = renderer.getContext(), info = gl.getExtension('WEBGL_debug_renderer_info');
  return gl.getParameter(info ? info.UNMASKED_RENDERER_WEBGL : gl.RENDERER) ?? '?'; // null — контекст потерян
}
let copiedTimer = 0;
async function copyLog(btn) {
  const text = btn.id === 'bench-log' ? `${benchText}\n\n${journal.text()}` : journal.text(failure);
  const report = `Видеокарта: ${gpuName()}\n${desktop?.copyLog ? '' : `Потоков процессора: ${navigator.hardwareConcurrency ?? '?'}, экран ${screen.width}×${screen.height}\n`}\n${text}`;
  const ok = await (desktop?.copyLog ? desktop.copyLog(report) : copyText(`dreamland ${VERSION}, ${navigator.userAgent}\n${report}`)).catch(() => false);
  btn.textContent = ok ? 'Лог скопирован' : 'Не удалось скопировать';
  clearTimeout(copiedTimer);
  copiedTimer = setTimeout(() => { for (const id of ['status-log', 'host-log', 'save-warning-log', 'bench-log']) $(id).textContent = 'Скопировать лог'; }, 2500);
}

// retry — показать кнопку повтора (а «Назад» становится «В меню»): true — «Переподключиться» к тому же
// адресу, { label, run } — своя кнопка (например, «Запустить снова» после падения сервера)
let retryAction = null;
function setStatus(text, progress = null, back = 'main', retry = false) {
  showPanel('status');
  $('status-text').textContent = text;
  $('progress').hidden = progress === null;
  if (progress !== null) $('progress-bar').style.width = `${Math.round(progress * 100)}%`;
  $('status-back').dataset.to = back;
  $('status-back').textContent = retry ? 'В меню' : 'Назад';
  $('status-log').hidden = true;
  $('status-retry').hidden = !retry;
  $('status-retry').textContent = retry?.label ?? 'Переподключиться';
  retryAction = retry?.run ?? null;
}

// Ник: из поля, иначе случайный «ИгрокNNN»
const nickInput = $('nick');
nickInput.value = settings.nick;
nickInput.addEventListener('change', () => {
  nickInput.value = cleanNick(nickInput.value);
  settings.nick = nickInput.value;
  saveSettings(settings);
});
// Лаунчер передаёт ник и скин (папка данных, skin.png) — ждём их перед входом в игру
let skin = null;
const launcherProfile = Promise.resolve(desktop?.info()).then(async (info) => {
  if (info?.nick) nickInput.value = settings.nick = cleanNick(info.nick) || settings.nick;
  if (info?.skin) skin = await decodeSkin(info.skin);
}).catch((err) => console.warn('ник и скин из лаунчера не прочитались:', err?.message ?? err));
function currentNick() {
  let nick = cleanNick(nickInput.value);
  if (!nick) {
    nick = `Игрок${Math.floor(100 + Math.random() * 900)}`;
    nickInput.value = nick;
  }
  settings.nick = nick;
  saveSettings(settings);
  return nick;
}

// --- Игра ---

let game = null;
// Буферы финальной обработки — под новый размер окна (после resize() выше)
window.addEventListener('resize', () => game?.graphics.resize());
let session = null; // { kind: 'single' | 'host' | 'remote', label }
let hostInfo = null; // запущенный в приложении сервер
let attempt = 0;
let pendingNotes = []; // предупреждения о мире (восстановлен из копии и т. п.) — в чат, когда начнётся игра
let saveProblem = null; // текст, пока мир не сохраняется
let lastPlay = null; // { address, token, kind } — для кнопки «Переподключиться»

// Ошибка из главного процесса приходит как «Error invoking remote method 'x': Error: текст» — оставляем текст
const ipcError = (err) => String(err?.message ?? err).replace(/^Error invoking remote method '[^']*': (?:\w*Error: )?/, '');

// Плашка сверху экрана: ошибки сохранения, предупреждения о мире, падение сервера. Видна и в меню, и в игре.
// action — { label, run }: кнопка на плашке (например, «Запустить снова»)
const banner = $('save-warning');
let bannerAction = null;
function showBanner(text, action = null, crash = false) {
  $('save-warning-log').hidden = !crash;
  $('save-warning-text').textContent = text;
  bannerAction = action;
  $('save-warning-action').hidden = !action;
  $('save-warning-action').textContent = action?.label ?? '';
  banner.hidden = false;
}
function hideBanner() {
  banner.hidden = true;
  bannerAction = null;
}
$('save-warning-close').addEventListener('click', hideBanner);
$('save-warning-log').addEventListener('click', (e) => copyLog(e.currentTarget));
$('save-warning-action').addEventListener('click', () => bannerAction?.run());

desktop?.onServerEvent?.((ev) => {
  if (ev.type === 'save-error') {
    saveProblem = ev.message;
    showBanner(ev.message);
  } else if (ev.type === 'save-ok') {
    saveProblem = null;
    hideBanner();
  } else if (ev.type === 'crash') {
    onServerCrash(ev);
    return;
  } else return;
  game?.notify(ev.message);
});

// Свой сервер упал (его процесс завершился с ошибкой). Окно игры живо.
function onServerCrash(ev) {
  if (ev.single) {
    // Одиночная игра: после перезапуска порт будет другой — выходим на экран с кнопкой «Запустить снова»
    if (game && session?.kind === 'bench') game.exit(ev.message);
    if (game && session?.kind === 'single') game.exit(ev.message, { restart: true });
    return;
  }
  if (!hostInfo) return; // свой сервер уже остановлен из меню
  hostInfo.crashed = true;
  failed(ev.message);
  showBanner(ev.message, { label: 'Запустить снова', run: restartHost }, true);
  game?.notify(`${ev.message} Друзья подключатся заново сами, когда сервер снова запустится.`);
  if (!$('host-message').closest('[data-panel]').hidden) $('host-message').textContent = ev.message;
}

// «Запустить снова»: тот же мир и тот же порт — игроки (и окно хоста) переподключатся сами
async function restartHost() {
  $('save-warning-action').hidden = true;
  try {
    const info = await desktop.restartServer();
    hostInfo = info;
    hideBanner();
    game?.notify('Сервер снова запущен.');
    if (!menu.hidden && !$('host-message').closest('[data-panel]').hidden) showHosting();
  } catch (err) {
    failed(`Сервер не запустился: ${ipcError(err)}`);
    showBanner(failure, { label: 'Запустить снова', run: restartHost }, true);
  }
}

async function play(address, token, kind) {
  const my = ++attempt;
  lastPlay = { address, token, kind };
  await launcherProfile;
  const nick = currentNick();
  note(`подключение к ${address.label}`);
  setStatus(`Подключение к ${address.label}…`, null, kind === 'host' ? 'hosting' : kind === 'remote' ? 'connect' : 'main');
  const net = new NetClient({ address, nick, token });
  let welcome;
  try {
    welcome = await net.connect();
  } catch (err) {
    if (my !== attempt) return;
    if (kind === 'single') await desktop?.stopServer();
    setFailure(err.message, kind === 'host' ? 'hosting' : kind === 'remote' ? 'connect' : 'main');
    return;
  }
  if (my !== attempt) { net.close(); return; }
  if (kind === 'remote') rememberServer(address.label);
  startGame(net, welcome, kind, address.label);
}

function startGame(net, welcome, kind, label = '', wake = false) {
  session = { kind, label };
  setStatus('Загрузка мира…', 0);
  game = new Game({
    renderer, scene, camera, atlas, isTouch, settings, net, welcome, sounds, skin, binds, wake, bench,
    ui: {
      onProgress: (p) => setStatus('Загрузка мира…', p),
      onReady: () => { menu.hidden = true; },
      openLan: desktop?.openLan,
      onNet: (s) => note(`связь: ${s.state}${s.reason ? ` (${s.reason === 'timeout' ? 'нет ответа' : 'соединение закрыто'})` : ''}${s.attempt ? `, попытка ${s.attempt} из ${s.max}` : ''}${s.message ? `: ${s.message}` : ''}`),
      openSettings: () => showSettings(true),
      changeSettings,
      onExit: (message, opts) => leaveGame(message, opts),
    },
  });
  for (const note of pendingNotes) game.notify(note);
  if (saveProblem) game.notify(saveProblem);
  pendingNotes = [];
}

// Предупреждения о загруженном мире: на плашку и в чат при входе в игру
function noteWarnings(warnings) {
  pendingNotes = Array.isArray(warnings) ? warnings.map(String) : [];
  if (pendingNotes.length) showBanner(pendingNotes.join(' '));
}

async function leaveGame(message, { retry = false, restart = false } = {}) {
  game = null;
  const kind = session?.kind;
  session = null;
  if (kind === 'bench') {
    endBench();
    setStatus('Завершаю проверку…');
    await desktop?.stopServer();
    if (message) setFailure(message);
    else if (benchResult) showBench(benchResult);
    else showPanel('main');
    return;
  }
  // Упал сервер одиночной игры — предложить запустить мир снова
  if (restart) {
    await desktop?.stopServer();
    setFailure(message, 'main', { label: 'Запустить снова', run: () => playSingle() });
    return;
  }
  // Связь не вернулась сама — предложить попробовать ещё раз (одиночная игра идёт на этом же компьютере)
  if (retry && message && (kind === 'remote' || (kind === 'host' && hostInfo))) {
    setFailure(message, kind === 'remote' ? 'main' : 'hosting', true);
    return;
  }
  if (kind === 'single') await desktop?.stopServer();
  if (kind === 'host' && hostInfo) {
    showHosting();
    if (message) {
      failed(message);
      $('host-message').textContent = message;
      $('host-log').hidden = false;
    }
    return;
  }
  if (message) setFailure(message, kind === 'remote' ? 'connect' : 'main');
  else if (kind === 'remote') showConnect();
  else showPanel('main');
}

// --- Одиночная игра: свой сервер только для этого компьютера ---

// --- Миры ---

let worldList = [];        // [{ id, name, mode, seed, day, created, lastPlayed, size }]
let selectedWorld = null;  // id выбранного в списке
let renaming = null;       // id мира, который переименовываем (панель «Новый мир» в режиме названия)
let deleteArmed = null;    // id мира, для которого «Удалить» нажато один раз (второе нажатие — удалить)

const MODE_NAMES = { survival: 'выживание', creative: 'творчество' };
function ago(ms) {
  if (!ms) return '';
  const d = new Date(ms), now = new Date();
  const same = d.toDateString() === now.toDateString();
  return same ? `сегодня в ${d.toLocaleTimeString('ru-RU', { hour: '2-digit', minute: '2-digit' })}` : d.toLocaleDateString('ru-RU', { day: 'numeric', month: 'long', year: d.getFullYear() === now.getFullYear() ? undefined : 'numeric' });
}
const sizeText = (b) => (b >= 1048576 ? `${(b / 1048576).toFixed(1)} МБ` : `${Math.max(1, Math.round(b / 1024))} КБ`);

async function showWorlds(keep = selectedWorld) {
  $('worlds-error').textContent = '';
  deleteArmed = null;
  try {
    worldList = await desktop.listWorlds();
  } catch (err) {
    worldList = [];
    $('worlds-error').textContent = `Не удалось прочитать миры: ${ipcError(err)}`;
  }
  selectedWorld = worldList.some((w) => w.id === keep) ? keep : worldList[0]?.id ?? null;
  renderWorlds();
  showPanel('worlds');
}

function renderWorlds() {
  $('worlds-empty').hidden = worldList.length > 0;
  for (const id of ['world-play', 'world-rename', 'world-delete']) $(id).disabled = !selectedWorld;
  $('world-delete').textContent = deleteArmed ? 'Точно удалить?' : 'Удалить';
  $('world-delete').classList.toggle('danger', !!deleteArmed);
  $('world-list').replaceChildren(...worldList.map((w) => {
    const b = document.createElement('button');
    b.type = 'button';
    b.className = 'world-item' + (w.id === selectedWorld ? ' selected' : '');
    b.setAttribute('role', 'option');
    b.setAttribute('aria-selected', String(w.id === selectedWorld));
    const name = document.createElement('span');
    name.className = 'world-name';
    name.textContent = w.name;
    const meta = document.createElement('span');
    meta.className = 'world-meta';
    meta.textContent = [MODE_NAMES[w.mode] ?? '', w.day ? `день ${w.day + 1}` : '', w.lastPlayed ? `играли ${ago(w.lastPlayed)}` : '', sizeText(w.size)].filter(Boolean).join(' · ');
    b.append(name, meta);
    b.addEventListener('click', () => { selectedWorld = w.id; deleteArmed = null; renderWorlds(); });
    b.addEventListener('dblclick', () => { selectedWorld = w.id; playSingle(w.id); });
    return b;
  }));
}

let forServer = false;
function showNewWorld(rename = null, host = false) {
  forServer = host;
  renaming = rename;
  const w = rename && worldList.find((x) => x.id === rename);
  $('new-world-title').textContent = w ? 'Переименовать мир' : 'Новый мир';
  $('new-world-extra').hidden = !!w;
  $('world-create').textContent = w ? 'Сохранить' : host ? 'Создать для сервера' : 'Создать и играть';
  $('world-name').value = w ? w.name : `Мир ${worldList.length + 1}`;
  $('world-seed').value = '';
  $('world-difficulty').value='normal'; $('world-mode').value = 'survival';
  $('new-world-error').textContent = '';
  showPanel('newWorld');
  $('world-name').select();
}

async function submitNewWorld() {
  const name = $('world-name').value.trim();
  if (!name) { $('new-world-error').textContent = 'Введите название.'; return; }
  try {
    if (renaming) {
      await desktop.renameWorld(renaming, name);
      await showWorlds(renaming);
      return;
    }
    const w = await desktop.createWorld({ name, mode: $('world-mode').value, difficulty:$('world-difficulty').value, seed: $('world-seed').value });
    selectedWorld = w.id;
    if (forServer) {
      await fillHostWorlds();
      $('host-world').value = w.id;
      showPanel('create');
    } else await playSingle(w.id, true);
  } catch (err) {
    $('new-world-error').textContent = ipcError(err);
  }
}

async function deleteSelectedWorld() {
  if (!selectedWorld) return;
  if (deleteArmed !== selectedWorld) { deleteArmed = selectedWorld; renderWorlds(); return; } // первое нажатие — переспросить
  try {
    await desktop.deleteWorld(selectedWorld);
    selectedWorld = null;
    await showWorlds();
  } catch (err) {
    $('worlds-error').textContent = ipcError(err);
  }
}

// fresh — мир только что создан: игрок в нём просыпается
async function playSingle(worldId = selectedWorld, fresh = false) {
  if (!desktop) return;
  if (!worldId) return showWorlds();
  const worldName = worldList.find((w) => w.id === worldId)?.name ?? 'мир';
  await openLocal(() => desktop.openLocalWorld(worldId), 'single', worldName, fresh);
}

async function openLocal(open, kind, worldName, fresh = false) {
  // Свой сервер работает — одиночная игра остановила бы его вместе с друзьями. Запрещено (и в главном процессе тоже).
  if (hostInfo && !hostInfo.crashed) {
    setStatus('Сейчас работает ваш сервер — к нему могут быть подключены друзья. Сначала остановите его кнопкой «Остановить сервер», потом запускайте одиночную игру.', null, 'hosting');
    return;
  }
  if (hostInfo?.crashed) { // свой сервер упал и не перезапущен — забываем его
    hostInfo = null;
    hideBanner();
  }
  setStatus('Запуск мира…');
  await launcherProfile;
  const portReady = waitForLocalPort();
  try {
    const s = await open();
    noteWarnings(s.warnings);
    const transport = new LocalTransport(await portReady.promise);
    const net = new NetClient({ nick: currentNick(), transport });
    const welcome = await net.connect();
    startGame(net, welcome, kind, worldName, fresh);
  } catch (err) {
    endBench();
    portReady.cancel();
    await desktop?.stopServer();
    setFailure(`Не удалось запустить мир: ${ipcError(err)}`);
  }
}

// --- Проверка FPS ---
// Временный мир, одинаковый у всех; настройки — те, что выбраны, но без лимита FPS. Esc — прервать

let bench = null;
let benchResult = null;
let benchText = '';

async function runBench() {
  benchResult = null;
  bench = new Benchmark({
    onStage: (stage) => note(`проверка FPS: ${STAGES[stage]}`),
    onDone: (result) => { benchResult = result; benchText = benchReport(result, benchAbout()); note('проверка FPS: готово'); setTimeout(() => game?.exit()); },
  });
  document.body.classList.add('benching');
  await openLocal(() => desktop.openBenchWorld(), 'bench', 'проверка FPS');
  if (!game) endBench();
}

function endBench() {
  bench = null;
  document.body.classList.remove('benching');
  $('bench-bar').hidden = true;
}

// Компьютер и настройки — для отчёта
function benchAbout() {
  const size = renderer.getDrawingBufferSize(new THREE.Vector2());
  return {
    'Версия игры': VERSION,
    'Картинка': `${size.x}×${size.y}, масштаб экрана ${window.devicePixelRatio}`,
    'Графика': game.graphics.describe(),
    'Дальность': `${settings.radius} чанков`,
    'Облака': settings.clouds,
    'Лимит FPS в игре': settings.fps || 'нет',
  };
}

function showBench({ all, look, fly }) {
  $('bench-fps').textContent = Math.round(all.fps);
  $('bench-rows').replaceChildren(...[
    [STAGES.look, `${Math.round(look.fps)} FPS`],
    [STAGES.fly, `${Math.round(fly.fps)} FPS`],
    ['Худший 1% кадров', `${Math.round(all.low)} FPS`],
    ['Самый долгий кадр', `${Math.round(all.gapMax)} мс`],
  ].flatMap(([name, value]) => [Object.assign(document.createElement('dt'), { textContent: name }), Object.assign(document.createElement('dd'), { textContent: value })]));
  $('bench-verdict').textContent = verdict(all);
  $('bench-note').textContent = desktop.web ? 'В браузере FPS не бывает выше частоты экрана.'
    : settings.fps ? `Проверка шла без лимита. В игре сейчас стоит лимит ${settings.fps} FPS.` : '';
  showPanel('bench');
}

window.addEventListener('keydown', (e) => {
  if (!binds.is(e, 'pause') || session?.kind !== 'bench' || game?.state !== 'playing') return;
  e.preventDefault();
  game.exit();
});

// --- Свой сервер ---

const portInput = $('host-port');
portInput.value = String(settings.port);

async function startHosting() {
  const port = Number(portInput.value);
  if (!Number.isInteger(port) || port < 1024 || port > 65535) {
    $('create-error').textContent = 'Порт — число от 1024 до 65535. Обычно 25565.';
    return;
  }
  settings.port = port;
  saveSettings(settings);
  $('create-error').textContent = '';
  setStatus('Запуск сервера…', null, 'create');
  try {
    hostInfo = await desktop.startServer({ mode: 'public', port, world: $('host-world').value || 'server' });
  } catch (err) {
    setFailure(`Сервер не запустился: ${ipcError(err)}`, 'create');
    return;
  }
  noteWarnings(hostInfo.warnings);
  showHosting();

}

function row(label, value, note = '') {
  const el = document.createElement('div');
  el.className = 'addr-row';
  const a = document.createElement('b');
  a.textContent = value;
  const b = document.createElement('span');
  b.textContent = note ? `${label} · ${note}` : label;
  el.append(a, b);
  return el;
}

function showHosting() {
  showPanel('hosting');
  const { port, addresses } = hostInfo;
  $('host-title').textContent = `Сервер работает на порту ${port}`;
  $('host-message').textContent = '';
  $('host-log').hidden = true;
  $('host-warning').textContent = (hostInfo.warnings ?? []).join(' ');
  const lan = addresses.find((a) => a.kind === 'локальная сеть');
  $('host-local').replaceChildren(...(addresses.length
    ? addresses.map((a) => row(a.kind, `${a.address}:${port}`, a.adapter))
    : [row('нет сетевых адаптеров', `127.0.0.1:${port}`)]));
  $('host-phone').textContent = lan ? `http://${lan.address}:${port}` : 'нет адреса в локальной сети';
}

async function stopHosting() {
  attempt++;
  await desktop.stopServer();
  hostInfo = null;
  showPanel('main');
}

// --- Подключение ---

const addrInput = $('address');

function renderRecent() {
  const list = loadRecent().filter(r => isLanHost(parseAddress(r.address).host));
  $('recent-box').hidden = !list.length;
  $('recent').replaceChildren(...list.map((r) => {
    const item = document.createElement('div');
    item.className = 'recent-item';
    const go = document.createElement('button');
    go.type = 'button';
    go.textContent = r.address;
    go.addEventListener('click', () => {
      addrInput.value = r.address;
      connectTo(r.address);
    });
    const del = document.createElement('button');
    del.type = 'button';
    del.className = 'recent-del';
    del.setAttribute('aria-label', `Убрать ${r.address}`);
    del.textContent = '×';
    del.addEventListener('click', () => { forgetServer(r.address); renderRecent(); });
    item.append(go, del);
    return item;
  }));
}

// Игры в вашей сети: спрашиваем раз в пару секунд, пока открыто окно «Подключиться»
let lanSearch = false;
async function searchLan() {
  if (!desktop?.findGames || lanSearch) return;
  lanSearch = true;
  $('lan-box').hidden = false;
  $('lan-list').replaceChildren();
  $('lan-note').textContent = 'Ищем…';
  const open = () => !menu.hidden && !$('lan-box').closest('[data-panel]').hidden;
  let shown = '';
  while (open()) {
    const games = await desktop.findGames().catch(() => []);
    const key = JSON.stringify(games);
    if (key !== shown) { // без изменений не перерисовываем: иначе щелчок попал бы мимо
      shown = key;
      $('lan-list').replaceChildren(...games.map(lanGame));
    }
    $('lan-note').textContent = games.length ? '' : 'Пока никого. Хозяин мира нажимает Esc → «Открыть для сети», и мир появится здесь.';
    await new Promise((r) => setTimeout(r, 1500));
  }
  lanSearch = false;
}

function lanGame(g) {
  const btn = Object.assign(document.createElement('button'), { type: 'button', className: 'lan-game', disabled: !g.same });
  const name = Object.assign(document.createElement('b'), { textContent: g.name });
  const info = Object.assign(document.createElement('span'), {
    textContent: `${g.address}:${g.port} · игроков ${g.players} из ${g.max}${g.same ? '' : ` · нужна версия ${g.version}`}`,
  });
  btn.append(name, info);
  btn.addEventListener('click', () => connectTo(`${g.address}:${g.port}`));
  return btn;
}

function showConnect() {
  renderRecent();
  showPanel('connect');
  searchLan();
}

function connectTo(text) {
  const addr = parseAddress(text);
  if (!addr.error && !isLanHost(addr.host)) addr.error = 'Нужен адрес компьютера с сервером в локальной сети или в Radmin VPN (начинается с 26).';
  if (addr.error) {
    $('connect-error').textContent = addr.error;
    return;
  }
  $('connect-error').textContent = '';
  play(addr, null, 'remote');
}

// --- Настройки ---

let settingsFromPause = false;
function showSettings(fromPause) {
  settingsFromPause = fromPause;
  $('set-pause-focus-row').hidden = session?.kind !== 'single';
  $('set-pause-focus').checked = settings.pauseOnFocus;
  $('set-radius').value = String(settings.radius);
  $('set-sens').value = String(settings.sensitivity);
  $('set-fps').value = String(settings.fps);
  $('set-rain').value=String(settings.rain);$('set-ambient').value=String(settings.ambient);
  $('set-volume').value = String(settings.volume);
  $('set-speed-effect').value = String(settings.speedEffect);
  $('set-clouds').value = settings.clouds;
  $('set-minimap').value = settings.minimap;
  $('set-graphics').value = settings.graphics;
  renderSettingLabels();
  if (fromPause) $('pause').hidden = true;
  showPanel('settings');
}

function renderSettingLabels() {
  $('set-radius-value').textContent = `${settings.radius} чанков (${settings.radius * 16} блоков)`;
  $('set-sens-value').textContent = `${Math.round(settings.sensitivity * 100)}%`;
  $('set-volume-value').textContent = settings.volume > 0 ? `${Math.round(settings.volume * 100)}%` : 'без звука';
  $('set-speed-effect-value').textContent = `${settings.speedEffect}%`;
  // «Авто» в игре — показать, что выбрал замер
  $('set-graphics-value').textContent = settings.graphics === 'auto' && game ? `сейчас ${game.graphics.describe()}` : '';
}

function changeSettings(patch) {
  Object.assign(settings, patch);
  saveSettings(settings);
  renderSettingLabels();
  game?.applySettings(settings);
  sounds.setVolume(settings.volume);
}
$('set-radius').addEventListener('input', (e) => changeSettings({ radius: Number(e.target.value) }));
$('set-sens').addEventListener('input', (e) => changeSettings({ sensitivity: Number(e.target.value) }));
$('set-fps').addEventListener('change', (e) => changeSettings({ fps: Number(e.target.value) }));
for(const id of ['ambient','rain'])$('set-'+id).addEventListener('input',e=>changeSettings({[id]:Number(e.target.value)}));
$('set-volume').addEventListener('input', (e) => changeSettings({ volume: Number(e.target.value) }));
$('set-speed-effect').addEventListener('input', (e) => changeSettings({ speedEffect: Number(e.target.value) }));
$('set-pause-focus').addEventListener('change', (e) => changeSettings({ pauseOnFocus: e.target.checked }));
$('set-clouds').addEventListener('change', (e) => changeSettings({ clouds: e.target.value }));
$('set-minimap').addEventListener('change', (e) => changeSettings({ minimap: e.target.value }));
$('set-graphics').addEventListener('change', (e) => changeSettings({ graphics: e.target.value }));

// Управление: раздел настроек со всеми действиями и клавишами (на телефоне клавиш нет)
$('open-controls').hidden = isTouch;

$('exit-game').hidden = !desktop?.quit; // в браузере закрывают вкладку

// Esc в паузе — обратно в игру; из настроек, открытых в паузе, — на шаг назад
addEventListener('keydown', (e) => {
  if (!game?.paused || e.repeat || e.defaultPrevented || !binds.match(e).includes('pause')) return;
  if (e.target.tagName === 'SELECT') return e.target.blur(); // первый Esc закрывает раскрытый список
  e.preventDefault();
  e.stopImmediatePropagation(); // иначе ожившее управление примет это же нажатие за новую паузу
  if (!$('pause').hidden) game.resume();
  else if (!menu.hidden) document.querySelector('.panel[data-panel]:not([hidden]) button[data-action$="Done"]')?.click();
});
const controls = new ControlsPanel({
  binds,
  onChange: () => {
    settings.binds = binds.save();
    saveSettings(settings);
    binds.fill(document); // подсказки на экране — с новыми клавишами
  },
});

// --- Кнопки меню ---

// Мир для своего сервера: «Мир сервера» (как раньше) и все остальные
async function fillHostWorlds() {
  let list = [];
  try { list = await desktop.listWorlds(); } catch { /* пусто — останется мир сервера */ }
  if (!list.some((w) => w.id === 'server')) list.push({ id: 'server', name: 'Мир сервера' });
  const sel = $('host-world'), was = sel.value || 'server';
  sel.replaceChildren(...list.map((w) => Object.assign(document.createElement('option'), { value: w.id, textContent: w.name })));
  sel.value = list.some((w) => w.id === was) ? was : 'server';
}

const actions = {
  single: () => showWorlds(),
  worldPlay: () => playSingle(selectedWorld),
  worldNew: () => showNewWorld(),
  worldRename: () => selectedWorld && showNewWorld(selectedWorld),
  worldDelete: deleteSelectedWorld,
  worldCreate: submitNewWorld,
  hostNew: () => showNewWorld(null, true),
  worldsBack: () => forServer ? showPanel('create') : showWorlds(),
  create: async () => { $('create-error').textContent = ''; if (!hostInfo) await fillHostWorlds(); showPanel(hostInfo ? 'hosting' : 'create'); },
  copyLog,
  bench: runBench,
  exitGame: () => desktop.quit(),
  connect: () => { showConnect(); addrInput.focus(); },
  settings: () => showSettings(false),
  settingsDone: () => {
    if (settingsFromPause && game) {
      menu.hidden = true;
      $('pause').hidden = false;
    } else showPanel('main');
  },
  controls: () => showPanel('controls'),
  controlsReset: () => controls.reset(),
  controlsDone: () => showPanel('settings'),
  startHost: startHosting,
  playHost: () => play({ host: '127.0.0.1', port: hostInfo.port, label: `этот компьютер:${hostInfo.port}` }, hostInfo.token, 'host'),
  stopHost: stopHosting,
  doConnect: () => connectTo(addrInput.value),
  thisServer: () => connectTo(location.host),
  back: () => { attempt++; showPanel('main'); },
  statusBack: () => {
    attempt++;
    const to = $('status-back').dataset.to || 'main';
    if (to === 'hosting' && hostInfo) showHosting();
    else if (to === 'connect') showConnect();
    else showPanel(to === 'create' ? 'create' : 'main');
  },
  retry: () => {
    const run = retryAction;
    if (run) run();
    else if (lastPlay) play(lastPlay.address, lastPlay.token, lastPlay.kind);
  },
};

menu.addEventListener('click', (e) => {
  const btn = e.target.closest('button[data-action]');
  if (btn) actions[btn.dataset.action]?.(btn);
});
const onSubmit = (input, run) => input.addEventListener('keydown', (e) => { if (binds.is(e, 'chatSend')) run(); });
onSubmit(addrInput, () => connectTo(addrInput.value));
onSubmit(portInput, () => startHosting());
onSubmit($('world-name'), () => submitNewWorld());
onSubmit($('world-seed'), () => submitNewWorld());

// В браузере (телефон): сразу предлагаем этот сервер
if (!desktop) {
  $('this-server').textContent = `Играть на этом сервере (${location.host || 'нет адреса'})`;
  $('this-server').hidden = !location.host;
}
addrInput.placeholder = `например 192.168.1.5:${DEFAULT_PORT}`;

// --- Потеря контекста WebGL (телефон свернул вкладку, сбой драйвера) ---
// three.js сам восстанавливает всё после webglcontextrestored; пока контекста нет — не рисуем и показываем
// надпись поверх (под холстом цвет неба, а не белый экран).
let contextLost = false;
canvas.addEventListener('webglcontextlost', (e) => {
  e.preventDefault(); // иначе браузер не вернёт контекст
  contextLost = true;
  $('gfx-lost').hidden = false;
  const text = 'Графика: потерян контекст WebGL — ждём восстановления';
  console.warn(text);
  desktop?.log?.(text);
});
canvas.addEventListener('webglcontextrestored', () => {
  contextLost = false;
  $('gfx-lost').hidden = true;
  game?.graphics.resize();
  const text = 'Графика: контекст WebGL восстановлен';
  console.warn(text);
  desktop?.log?.(text);
});

// --- Главный цикл ---

const limiter = new FrameLimiter();
// Статистика кадров за последнюю секунду (оверлей F3): fps, время работы кадра (обновление + отрисовка),
// худший промежуток между кадрами (так видны рывки), draw calls
const rate = { fps: 0, drawn: 0, start: null, work: 0, workMax: 0, gapMax: 0, stats: null };
let last = null;

// Один кадр игры: обновление и отрисовка
function frame(now) {
  if (!game) {
    last = null;
    return;
  }
  const gap = last === null ? 0 : now - last;
  rate.start ??= now;
  rate.drawn++;
  if (last !== null) rate.gapMax = Math.max(rate.gapMax, now - last);
  if (now - rate.start >= 1000) {
    rate.fps = Math.round((rate.drawn * 1000) / (now - rate.start));
    rate.stats = {
      fps: rate.fps, workAvg: rate.work / rate.drawn, workMax: rate.workMax, gapMax: rate.gapMax,
      calls: renderer.info.render.calls, triangles: renderer.info.render.triangles,
    };
    rate.drawn = 0;
    rate.work = rate.workMax = rate.gapMax = 0;
    rate.start = now;
  }
  const dt = last === null ? 0 : (now - last) / 1000;
  last = now;
  game.rate = rate;
  const t0 = performance.now();
  renderer.info.reset();
  game.update(dt);
  if (game?.state === 'playing' && !contextLost) game.render();
  const work = performance.now() - t0;
  rate.work += work;
  rate.workMax = Math.max(rate.workMax, work);
  if (bench && game?.state === 'playing' && gap) {
    bench.frame(gap, work, renderer.info.render, () => { const q = game.world.queueStats(); return q.gen + q.mesh; });
    showBenchBar();
  }
}

function showBenchBar() {
  if (!bench) return;
  const text = bench.left === null ? `Проверка FPS: готовлю мир… · ${binds.label('pause')} — прервать`
    : `Проверка FPS: ${rate.fps} · осталось ${Math.ceil(bench.left)} с · ${binds.label('pause')} — прервать`;
  const bar = $('bench-bar');
  bar.hidden = false;
  if (bar.textContent !== text) bar.textContent = text;
}

// В приложении кадры не привязаны к частоте монитора: с лимитом FPS запускаем кадры таймером
// точно по расписанию, без лимита — так быстро, как успевает компьютер.
// В браузере частота кадров = частота экрана, лимит может её только снизить.
let nextAt = 0;
function loop() {
  const cap = bench ? 0 : settings.fps; // проверка FPS идёт без лимита
  if (desktop && cap) {
    const interval = 1000 / cap;
    const now = performance.now();
    nextAt = Math.max(nextAt + interval, now - interval); // не копим отставание
    setTimeout(() => {
      frame(performance.now());
      loop();
    }, Math.max(0, nextAt - now));
  } else {
    requestAnimationFrame((now) => {
      if (desktop || limiter.tick(now, cap)) frame(now);
      loop();
    });
  }
}
loop();

// Закрытие окна в браузере — выйти корректно
window.addEventListener('pagehide', () => game?.net.close());
// Бег на Ctrl и ходьба на W — это Ctrl+W, а им браузер закрывает вкладку, и отменить это нельзя. Пусть хотя бы переспросит
if (!desktop || desktop.web) window.addEventListener('beforeunload', (e) => { if (game && !isTouch) e.preventDefault(); });

showPanel('main');
