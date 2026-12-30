// Общие правила протокола для клиента и сервера: очистка текста, ники, адреса.
// Всё, что пришло по сети, проходит через эти функции.

import { CHAT_MAX, NICK_MAX, DEFAULT_PORT } from './config.js';

// Управляющие и невидимые символы (переводы строк, нулевой ширины, смена направления текста)
const JUNK = [[0x00, 0x1f], [0x7f, 0x9f], [0x200b, 0x200f], [0x2028, 0x202e], [0x2060, 0x2069], [0xfeff, 0xfeff]];
const isJunk = (cp) => JUNK.some(([a, b]) => cp >= a && cp <= b);

export function cleanText(text, max = CHAT_MAX) {
  if (typeof text !== 'string') return '';
  const chars = Array.from(text.slice(0, max * 4)).filter((ch) => !isJunk(ch.codePointAt(0)));
  return chars.join('').replace(/\s+/g, ' ').trim().slice(0, max);
}

// Ник: буквы, цифры, пробел, _ - . (до 16 символов). Пустая строка — ник негодный.
export function cleanNick(nick) {
  const s = cleanText(nick, NICK_MAX * 2);
  const ok = Array.from(s).filter((ch) => /[\p{L}\p{N} _.-]/u.test(ch)).join('').trim();
  return Array.from(ok).slice(0, NICK_MAX).join('').trim();
}

// «IP:порт», «host» или «[IPv6]:порт» → { host, port } либо { error }
export function parseAddress(input) {
  const s = String(input ?? '').trim();
  if (!s) return { error: 'Введите адрес сервера, например 192.168.1.5:25565.' };
  let host, portText;
  const v6 = /^\[([0-9a-fA-F:]+)\](?::(\d+))?$/.exec(s);
  if (v6) {
    host = v6[1];
    portText = v6[2];
  } else {
    const m = /^([A-Za-z0-9.-]{1,253})(?::(\d{1,5}))?$/.exec(s);
    if (!m) return { error: 'Неверный адрес. Нужно IP или имя и порт через двоеточие, например 192.168.1.5:25565.' };
    host = m[1];
    portText = m[2];
  }
  const port = portText === undefined ? DEFAULT_PORT : Number(portText);
  if (!Number.isInteger(port) || port < 1 || port > 65535) return { error: 'Порт должен быть числом от 1 до 65535.' };
  return { host, port, label: v6 ? `[${host}]:${port}` : `${host}:${port}` };
}

// Сети игр через интернет: Radmin VPN — 26.*, Hamachi — 25.*, Tailscale — 100.64–100.127. Возвращает название или null
export function vpnOf(host) {
  const [a, b] = String(host).replace(/^::ffff:/, '').split('.').map(Number);
  return a === 26 ? 'Radmin VPN' : a === 25 ? 'Hamachi' : a === 100 && b >= 64 && b <= 127 ? 'Tailscale' : null;
}

// Адрес локальной сети или такой VPN: с остальными игра не соединяется
export function isLanHost(host) {
  if (host === 'localhost' || host === '::1') return true;
  const parts = String(host).replace(/^::ffff:/, '').split('.');
  if (parts.length !== 4 || parts.some(p => !/^(0|[1-9]\d{0,2})$/.test(p) || +p > 255)) return false;
  const [a,b] = parts.map(Number);
  return a === 127 || a === 10 || (a === 192 && b === 168) ||
    (a === 172 && b >= 16 && b <= 31) || (a === 169 && b === 254) || !!vpnOf(host);
}

export const isNum = (v) => typeof v === 'number' && Number.isFinite(v);
export const isInt = (v) => Number.isInteger(v);
