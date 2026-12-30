// Окно лаунчера
import { pngSize } from './shared/skin-file.js';
import { skinCanvas, nickColor } from './shared/skin.js';
import { TEXT, LANG_NAMES, pickLanguage, translate } from './i18n.js';
import { paintBackgrounds, paintLogo } from './pixels.js';
import { drawSkin, upgradeSkin, isWholePng, isBlank } from './skin-tools.js';

const api = window.launcher;
const $ = (id) => document.getElementById(id);
const el = (tag, text, cls) => Object.assign(document.createElement(tag), { textContent: text ?? '', className: cls ?? '' });
const MB = 1048576;

let state = await api.state();
let lang = 'en';
let busy = null;     // null | 'loading' | 'starting' — чем занят лаунчер, кроме загрузки
let problem = null;  // { key, retry } — что пошло не так
const t = (key, vars) => translate(lang, key, vars);
const mb = (bytes) => Math.round(bytes / MB);

const latest = () => state.versions[0]?.version ?? null;
const chosen = () => {
  const id = state.settings.selected === 'latest' ? latest() : state.settings.selected;
  return state.versions.find((v) => v.version === id) ?? state.versions[0] ?? null;
};

// --- Что на экране ---

function render() {
  lang = pickLanguage(state.settings.lang, state.systemLang);
  document.documentElement.lang = lang;
  for (const node of document.querySelectorAll('[data-t]')) node.textContent = t(node.dataset.t);
  renderVersions();
  renderNews();
  renderStrip();
  renderOptions();
  renderSkin();
}

function renderVersions() {
  const options = state.versions.map((v) => {
    const o = el('option', `${v.version}${v.installed ? ' ✓' : ''}`);
    o.value = v.version;
    return o;
  });
  if (latest()) options.unshift(Object.assign(el('option', t('latest', { v: latest() })), { value: 'latest' }));
  $('version').replaceChildren(...options);
  $('version').value = state.versions.some((v) => v.version === state.settings.selected) ? state.settings.selected : 'latest';
  $('version').disabled = !options.length;
  const v = chosen();
  $('go').textContent = busy === 'starting' ? t('starting') : t(!v || v.installed ? 'play' : 'download');
  $('go').disabled = !v || busy === 'starting' || (!!state.job && !v.installed);
}

function renderNews() {
  $('entries').replaceChildren(...state.versions.map((v) => {
    const box = document.createElement('article');
    const head = el('h2'), link = el('a', `dreamland ${v.version}${v.title[lang] ? ` «${v.title[lang]}»` : ''}`);
    if (lang === 'en') link.textContent = `dreamland ${v.version}${v.title.en ? `: ${v.title.en}` : ''}`;
    link.href = '#';
    link.addEventListener('click', (e) => { e.preventDefault(); select(v.version); });
    head.append(link);
    const list = document.createElement('ul');
    list.append(...v.notes[lang].map((line) => el('li', line)));
    box.append(head, list, el('p', v.installed ? t('installed') : t('size', { mb: mb(v.size) }), 'meta'));
    return box;
  }));
}

function renderStrip() {
  const v = chosen(), job = state.job;
  let text = '', action = null, bad = false;
  if (job) {
    text = t('downloading', { v: job.version, done: mb(job.done), mb: mb(job.size) });
    action = ['cancel', () => api.cancel()];
  } else if (busy === 'starting') text = t('startingLong', { v: v.version });
  else if (busy === 'loading' && !state.versions.length) text = t('loading');
  else if (problem) {
    text = t(problem.key);
    bad = true;
    action = problem.retry ? ['retry', problem.retry] : null;
  } else if (v) text = [v.ownWorlds && t('ownWorlds', { v: v.version }), !v.profile && t('noProfile')].filter(Boolean).join(' ');
  $('strip').classList.toggle('on', !!text);
  $('strip').classList.toggle('bad', bad);
  $('strip-text').textContent = text;
  $('strip-bar').style.width = job ? `${(job.done / job.size) * 100}%` : '0';
  $('strip-action').hidden = !action;
  if (action) {
    $('strip-action').textContent = t(action[0]);
    $('strip-action').onclick = (e) => { e.preventDefault(); action[1](); };
  }
}

function renderOptions() {
  const auto = el('option', t('langAuto', { name: LANG_NAMES[pickLanguage('auto', state.systemLang)] }));
  auto.value = 'auto';
  $('lang').replaceChildren(auto, ...Object.keys(TEXT).map((id) => Object.assign(el('option', LANG_NAMES[id]), { value: id })));
  $('lang').value = state.settings.lang;
  const have = state.versions.filter((v) => v.installed);
  $('installed').replaceChildren(...(have.length ? have.map((v) => {
    const row = el('li'), button = el('button', t('remove'));
    button.addEventListener('click', async () => { await run(api.remove(v.version)); if (problem) $('options-box').close(); });
    row.append(el('span', v.version), el('span', t('size', { mb: mb(v.size) })), button);
    return row;
  }) : [el('li', t('none'))]));
  $('about').textContent = t('about', { v: state.launcher });
}

async function renderSkin() {
  let canvas = null;
  if (state.skin) canvas = (await readImage(`data:image/png;base64,${state.skin}`).catch(() => null))?.canvas;
  canvas ??= skinCanvas(nickColor(state.settings.nick || 'Player'));
  drawSkin($('skin-view').firstElementChild, canvas);
  drawSkin($('skin-big'), canvas);
  $('skin-reset-row').hidden = $('skin-clear').hidden = !state.skin;
}

// --- Действия ---

async function reload() {
  state = await api.state();
  render();
}

// Дождаться действия и показать, если оно не вышло
async function run(promise, retry = null) {
  problem = null;
  const { error } = (await promise) ?? {};
  if (error && error !== 'cancelled') problem = { key: `e${error[0].toUpperCase()}${error.slice(1)}`, retry };
  await reload();
  return !error;
}

async function select(version) {
  state.settings.selected = version;
  problem = null;
  render();
  await api.set('selected', version);
}

async function loadVersions() {
  busy = 'loading';
  problem = null;
  renderStrip();
  const res = await api.refresh();
  busy = null;
  state = { ...res.state, settings: state.settings };
  if (res.error) problem = { key: state.versions.length ? 'offline' : 'offlineEmpty', retry: loadVersions };
  render();
}

async function go() {
  const v = chosen();
  if (!v || $('go').disabled) return;
  await saveNick();
  if (!v.installed) {
    const work = api.install(v.version);
    state.job = { version: v.version, done: 0, size: v.size };
    problem = null;
    renderVersions();
    renderStrip();
    await run(work, () => { select(v.version).then(go); });
    return;
  }
  busy = 'starting';
  problem = null;
  render();
  const work = api.play(v.version);
  work.finally(() => { busy = null; });
  await run(work);
}

api.onProgress((p) => {
  state.job = p;
  renderStrip();
});

// Имя: буквы, цифры, пробел, _ - . — те же правила, что в игре
async function saveNick() {
  const nick = Array.from($('nick').value).filter((ch) => /[\p{L}\p{N} _.-]/u.test(ch)).slice(0, 16).join('').trim();
  $('nick').value = nick;
  if (nick === state.settings.nick) return;
  state.settings.nick = nick;
  await api.set('nick', nick);
  renderSkin();
}

// --- Скин ---

async function readImage(url) {
  const img = new Image();
  img.src = url;
  await img.decode();
  const canvas = document.createElement('canvas');
  canvas.width = canvas.height = 64;
  const ctx = canvas.getContext('2d', { willReadFrequently: true });
  ctx.drawImage(img, 0, 0);
  if (img.naturalHeight === 32) ctx.putImageData(new ImageData(upgradeSkin(ctx.getImageData(0, 0, 64, 32).data), 64, 64), 0, 0);
  return { canvas };
}

function skinMessage(key, vars, good = false) {
  $('skin-message').textContent = key ? t(key, vars) : '';
  $('skin-message').className = good ? 'good' : 'bad';
}

async function useSkin(file) {
  if (!file) return;
  skinMessage(null);
  const bytes = new Uint8Array(await file.slice(0, 4 * MB).arrayBuffer());
  const head = pngSize(bytes);
  if (!head) return skinMessage('skinNotPng');
  if (head.w !== 64 || (head.h !== 64 && head.h !== 32)) return skinMessage('skinSize', head);
  if (!isWholePng(bytes)) return skinMessage('skinBroken'); // Chrome открыл бы и обрезанный файл
  const url = await new Promise((done) => { const r = new FileReader(); r.onload = () => done(r.result); r.readAsDataURL(file.slice(0, file.size, 'image/png')); });
  let canvas;
  try {
    ({ canvas } = await readImage(url));
  } catch {
    return skinMessage('skinBroken');
  }
  if (isBlank(canvas)) return skinMessage('skinEmpty');
  const blob = await new Promise((done) => canvas.toBlob(done, 'image/png'));
  const res = await api.setSkin(new Uint8Array(await blob.arrayBuffer()));
  if (res?.error) return skinMessage('skinBroken');
  await reload();
  skinMessage('skinSaved', {}, true);
}

async function clearSkin() {
  await api.setSkin(null);
  await reload();
  skinMessage('skinCleared', {}, true);
}

// --- События ---

const onLink = (node, fn) => node.addEventListener('click', (e) => { e.preventDefault(); fn(); });
for (const a of document.querySelectorAll('[data-open]')) onLink(a, () => api.open(a.dataset.open, chosen()?.version));
for (const a of document.querySelectorAll('[data-act=skin]')) onLink(a, () => { skinMessage(null); $('skin-box').showModal(); });
$('login').addEventListener('submit', (e) => { e.preventDefault(); go(); });
$('nick').addEventListener('change', saveNick);
$('version').addEventListener('change', () => select($('version').value));
$('keep').addEventListener('change', () => { state.settings.keepOpen = $('keep').checked; api.set('keepOpen', $('keep').checked); });
$('options').addEventListener('click', () => $('options-box').showModal());
$('options-close').addEventListener('click', () => $('options-box').close());
$('lang').addEventListener('change', () => { state.settings.lang = $('lang').value; api.set('lang', $('lang').value); render(); });
$('skin-close').addEventListener('click', () => $('skin-box').close());
$('skin-pick').addEventListener('click', () => $('skin-file').click());
$('skin-file').addEventListener('change', () => { useSkin($('skin-file').files[0]); $('skin-file').value = ''; });
$('skin-clear').addEventListener('click', clearSkin);
onLink($('skin-reset'), clearSkin);
for (const type of ['dragover', 'dragleave', 'drop']) window.addEventListener(type, (e) => {
  e.preventDefault();
  $('drop').classList.toggle('over', type === 'dragover');
  if (type !== 'drop' || !e.dataTransfer.files[0]) return;
  if (!$('skin-box').open) $('skin-box').showModal();
  useSkin(e.dataTransfer.files[0]);
});

paintBackgrounds(document.documentElement);
paintLogo($('logo'));
$('nick').value = state.settings.nick;
$('keep').checked = state.settings.keepOpen;
render();
loadVersions();
