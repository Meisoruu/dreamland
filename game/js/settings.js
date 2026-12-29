// Настройки и недавние серверы (хранятся в браузере/приложении), ограничитель FPS

import { GRAPHICS_MODES } from './sky-model.js';
import { SPRINT_FOV } from './config.js';
import { normalizeBinds } from './binds.js';

const KEY = 'kubomir-pc.settings.v1';
const RECENT_KEY = 'kubomir-pc.recent.v1';

export const FPS_OPTIONS = [30, 60, 75, 120, 144, 0]; // 0 — без ограничения (частота экрана)
export const RADIUS_MIN = 3;
export const RADIUS_MAX = 12;

export const CLOUD_MODES = ['off', 'simple', 'live'];
export const MINIMAP_MODES = ['north', 'rotate', 'off'];
export { GRAPHICS_MODES };

export function defaultSettings(isTouch) {
  // облака: замер в эмуляции телефона — «живые» тянет (см. отчёт этапа 10); графика — «Авто» (этап 11)
  return { nick: '', radius: isTouch ? 4 : 7, sensitivity: 1, fps: 60, port: 25565, ambient:.65,rain:1,volume: 0.7, clouds: 'live', graphics: 'auto', pauseOnFocus: true, minimap: 'north', minimapZoom: 1, speedEffect: SPRINT_FOV.effectDefault, binds: {} };
}

function read(key) {
  try {
    return JSON.parse(localStorage.getItem(key));
  } catch {
    return null;
  }
}

function write(key, value) {
  try {
    localStorage.setItem(key, JSON.stringify(value));
  } catch {
    // хранилище недоступно — работает до перезапуска
  }
}

export function loadSettings(isTouch) {
  return normalizeSettings(read(KEY), isTouch);
}

// Сохранённые настройки (любой версии, в том числе старые без новых полей) → проверенные настройки.
// Неизвестное или неверное значение заменяется значением по умолчанию.
export function normalizeSettings(s, isTouch) {
  const d = defaultSettings(isTouch);
  if (!s || typeof s !== 'object') return d;
  return {
    nick: typeof s.nick === 'string' ? s.nick.slice(0, 16) : d.nick,
    radius: Number.isInteger(s.radius) && s.radius >= RADIUS_MIN && s.radius <= RADIUS_MAX ? s.radius : d.radius,
    sensitivity: Number.isFinite(s.sensitivity) && s.sensitivity >= 0.2 && s.sensitivity <= 3 ? s.sensitivity : d.sensitivity,
    fps: FPS_OPTIONS.includes(s.fps) ? s.fps : d.fps,
    port: Number.isInteger(s.port) && s.port >= 1024 && s.port <= 65535 ? s.port : d.port,
    ambient:Number.isFinite(s.ambient)?Math.max(0,Math.min(1,s.ambient)):.65,rain:[0,.4,1].includes(s.rain)?s.rain:1,
    volume: Number.isFinite(s.volume) && s.volume >= 0 && s.volume <= 1 ? s.volume : d.volume, // громкость звуков (этап 8)
    clouds: CLOUD_MODES.includes(s.clouds) ? s.clouds : d.clouds, // облака (этап 10)
    graphics: GRAPHICS_MODES.includes(s.graphics) ? s.graphics : d.graphics, // качество графики (этап 11)
    minimap: MINIMAP_MODES.includes(s.minimap) ? s.minimap : d.minimap,
    minimapZoom: [0, 1, 2].includes(s.minimapZoom) ? s.minimapZoom : d.minimapZoom,
    pauseOnFocus: typeof s.pauseOnFocus === 'boolean' ? s.pauseOnFocus : d.pauseOnFocus,
    speedEffect: Number.isInteger(s.speedEffect) && s.speedEffect >= SPRINT_FOV.effectMin && s.speedEffect <= SPRINT_FOV.effectMax ? s.speedEffect : d.speedEffect,
    binds: normalizeBinds(s.binds), // управление: только клавиши, отличные от обычных
  };
}

export const saveSettings = (s) => write(KEY, s);

// Недавние серверы: [{ address, at }] — последние сверху, не больше 8
export function loadRecent() {
  const list = read(RECENT_KEY);
  return Array.isArray(list) ? list.filter((r) => typeof r?.address === 'string' && r.address.length <= 80).slice(0, 8) : [];
}

export function rememberServer(address) {
  const list = loadRecent().filter((r) => r.address !== address);
  list.unshift({ address, at: Date.now() });
  write(RECENT_KEY, list.slice(0, 8));
}

// Ключи возвращения: «адрес|ник» → ключ, который сервер выдал при входе. Нужен, чтобы после обрыва
// связи вернуться на своё место, даже если сервер ещё не заметил, что старое подключение умерло.
const RESUME_KEY = 'kubomir-pc.resume.v1';
const resumeId = (address, nick) => `${address}|${String(nick).toLowerCase()}`;

export function loadResume(address, nick) {
  const map = read(RESUME_KEY);
  const v = map && typeof map === 'object' ? map[resumeId(address, nick)] : null;
  return typeof v === 'string' && /^[0-9a-f]{32}$/.test(v) ? v : null;
}

export function saveResume(address, nick, key) {
  const map = read(RESUME_KEY);
  const next = map && typeof map === 'object' && !Array.isArray(map) ? map : {};
  delete next[resumeId(address, nick)];
  next[resumeId(address, nick)] = key;
  const keys = Object.keys(next);
  for (const k of keys.slice(0, Math.max(0, keys.length - 32))) delete next[k]; // не больше 32 записей
  write(RESUME_KEY, next);
}

export function forgetServer(address) {
  write(RECENT_KEY, loadRecent().filter((r) => r.address !== address));
}

// Ограничитель кадров: копит время и пропускает кадры, пока не наберётся интервал
export class FrameLimiter {
  constructor() {
    this.acc = 0;
    this.last = null;
  }

  tick(now, fps) {
    if (this.last === null) {
      this.last = now;
      return true;
    }
    const elapsed = now - this.last;
    this.last = now;
    if (!fps) {
      this.acc = 0;
      return true;
    }
    const interval = 1000 / fps;
    this.acc += elapsed;
    if (this.acc < interval - 0.5) return false;
    this.acc = Math.min(this.acc - interval, interval);
    return true;
  }
}
