// Игры в локальной сети находятся сами. Кто ищет — рассылает по сети вопрос (UDP, порт DISCOVERY_PORT), каждый
// открытый мир отвечает тому, кто спросил: название, порт, сколько игроков, версия игры. Адрес берётся из самого
// пакета. Так разрешение брандмауэра нужно только хозяину мира — оно же нужно и для подключения друзей.
// Наружу из локальной сети вопросы не уходят, чужим адресам ответа нет.

import dgram from 'node:dgram';
import os from 'node:os';
import crypto from 'node:crypto';
import { PROTOCOL, VERSION, MAX_PLAYERS } from '../game/js/config.js';
import { cleanText, isLanHost } from '../game/js/protocol.js';

export const DISCOVERY_PORT = 25564;
const ASK = 'dreamland?', GAME = 'dreamland';

// Адреса, по которым слышат все компьютеры сети: у каждого адаптера свой (адрес | ~маска)
export function broadcastAddresses(interfaces = os.networkInterfaces()) {
  const out = new Set(['127.0.0.1']);
  for (const a of Object.values(interfaces).flat()) {
    if (a?.family !== 'IPv4' || a.internal || !isLanHost(a.address)) continue;
    const mask = a.netmask.split('.').map(Number);
    out.add(a.address.split('.').map((v, i) => (Number(v) | (~mask[i] & 255))).join('.'));
  }
  return [...out];
}

// Открытый мир отвечает на вопросы. info() → { name, port, players }. Порт занят или сети нет — игра работает и без этого.
// Вернёт функцию «перестать отвечать»
export function announce(info, { host = '0.0.0.0', port = DISCOVERY_PORT, log = () => {} } = {}) {
  const id = crypto.randomBytes(8).toString('hex');
  const socket = dgram.createSocket({ type: 'udp4', reuseAddr: true });
  let closed = false;
  const close = () => { if (!closed) { closed = true; try { socket.close(); } catch { /* уже закрыт */ } } };
  // Ошибка после запуска — это «спросивший уже ушёл», слушаем дальше
  let ready = false;
  socket.on('listening', () => { ready = true; });
  socket.on('error', (err) => { if (!ready) { log(`Мир не будет виден в списке игр сети: ${err.message}`); close(); } });
  socket.on('message', (data, from) => {
    if (data.length > 64 || data.toString() !== ASK || !isLanHost(from.address)) return;
    const reply = JSON.stringify({ game: GAME, id, v: PROTOCOL, version: VERSION, max: MAX_PLAYERS, ...info() });
    socket.send(reply, from.port, from.address, () => {});
  });
  socket.bind(port, host);
  socket.unref?.();
  return close;
}

// Ответ мира → { id, address, port, name, players, max, version, same } или null (мусор)
export function parseReply(data, address) {
  if (data.length > 1024 || !isLanHost(address)) return null;
  let m;
  try { m = JSON.parse(data.toString()); } catch { return null; }
  if (m?.game !== GAME || !/^[0-9a-f]{16}$/.test(m.id) || !Number.isInteger(m.port) || m.port < 1 || m.port > 65535) return null;
  const count = (v) => (Number.isInteger(v) && v >= 0 && v < 1000 ? v : 0);
  return {
    id: m.id, address, port: m.port, name: cleanText(m.name, 40) || 'Мир', players: count(m.players), max: count(m.max),
    version: cleanText(m.version, 12), same: m.v === PROTOCOL,
  };
}

// Спросить сеть и подождать ответов wait мс. Один мир — одна строка, даже если ответил с нескольких адресов
export function findGames({ wait = 900, port = DISCOVERY_PORT, targets = broadcastAddresses() } = {}) {
  return new Promise((resolve) => {
    const found = new Map(), socket = dgram.createSocket('udp4');
    const done = () => {
      clearTimeout(timer);
      try { socket.close(); } catch { /* уже закрыт */ }
      resolve([...found.values()].sort((a, b) => a.name.localeCompare(b.name, 'ru')));
    };
    const timer = setTimeout(done, wait);
    socket.on('error', () => {}); // по одному из адресов никто не слушает — ждём остальных до конца
    socket.on('message', (data, from) => {
      const g = parseReply(data, from.address);
      if (!g || found.size >= 50) return;
      const old = found.get(g.id);
      if (!old || old.address.startsWith('127.')) found.set(g.id, g);
    });
    socket.bind(0, () => {
      try { socket.setBroadcast(true); } catch { /* останется свой компьютер */ }
      for (const t of targets) socket.send(ASK, port, t, () => {}); // адаптер без сети — ошибка, остальным не мешает
    });
  });
}
