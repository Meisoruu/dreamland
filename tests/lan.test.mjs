// Список игр в локальной сети (server/lan-discovery.mjs) и кнопка «Скопировать лог»
import { test } from 'node:test';
import assert from 'node:assert/strict';
import dgram from 'node:dgram';
import { announce, findGames, parseReply, broadcastAddresses } from '../server/lan-discovery.mjs';
import { isLanHost, vpnOf } from '../game/js/protocol.js';
import { createHost } from '../server/host.mjs';
import report from '../server/log-report.cjs';
import { Journal } from '../game/js/report.js';
import { PROTOCOL, VERSION } from '../game/js/config.js';
import { makeTempDir, removeDir, GAME_DIR, THREE_PATH } from './helpers.mjs';

const PORT = 41000 + (process.pid % 20000); // не мешаем настоящей игре на этом компьютере
const local = { port: PORT, targets: ['127.0.0.1'], wait: 300 };

test('открытые миры находятся: название, адрес, порт, игроки; закрыли — пропали', async () => {
  let players = 1;
  const stop = announce(() => ({ name: 'Остров\u202e друзей', port: 25565, players }), { host: '127.0.0.1', port: PORT });
  try {
    await new Promise((r) => setTimeout(r, 50));
    const [g] = await findGames(local);
    assert.deepEqual({ ...g, id: 0 }, { id: 0, address: '127.0.0.1', port: 25565, name: 'Остров друзей', players: 1, max: 16, version: VERSION, same: true });
    players = 3;
    assert.equal((await findGames(local))[0].players, 3);
  } finally {
    stop();
    stop(); // второй раз — не ошибка
  }
  assert.deepEqual(await findGames(local), []);
});

test('на чужие пакеты мир не отвечает', async () => {
  const stop = announce(() => ({ name: 'Мир', port: 1, players: 0 }), { host: '127.0.0.1', port: PORT + 1 });
  const s = dgram.createSocket('udp4');
  try {
    let got = 0;
    s.on('message', () => got++);
    await new Promise((r) => s.bind(0, '127.0.0.1', r));
    for (const m of ['', 'привет', 'dreamland?'.repeat(20)]) s.send(m, PORT + 1, '127.0.0.1');
    await new Promise((r) => setTimeout(r, 200));
    assert.equal(got, 0);
  } finally {
    s.close();
    stop();
  }
});

test('мусор в ответах не проходит; другая версия помечена', () => {
  const ok = { game: 'dreamland', id: '0123456789abcdef', v: PROTOCOL, version: '1.0.0', name: 'А', port: 5000, players: 2, max: 16 };
  const parse = (m, from = '192.168.1.7') => parseReply(Buffer.from(typeof m === 'string' ? m : JSON.stringify(m)), from);
  assert.equal(parse(ok).same, true);
  assert.equal(parse({ ...ok, v: PROTOCOL + 1 }).same, false);
  for (const bad of ['не json', 'null', { ...ok, game: 'x' }, { ...ok, port: 70000 }, { ...ok, port: '80' }, { ...ok, id: '<b>' }, { ...ok, name: 'я'.repeat(2000) }]) assert.equal(parse(bad), null);
  assert.equal(parse(ok, '8.8.8.8'), null); // не из локальной сети
  assert.equal(parse({ ...ok, name: 5, players: -1 }).name, 'Мир');
});

test('вопрос уходит по адресу своей подсети', () => {
  const net = (address, netmask, internal = false) => [{ family: 'IPv4', address, netmask, internal }];
  assert.deepEqual(broadcastAddresses({ a: net('192.168.1.5', '255.255.255.0'), b: net('10.1.2.3', '255.255.0.0'), c: net('8.8.4.4', '255.255.255.0'), d: net('127.0.0.1', '255.0.0.0', true) }),
    ['127.0.0.1', '192.168.1.255', '10.1.255.255']);
});

test('свой сервер виден с названием мира и пропадает после остановки', async (t) => {
  const dir = makeTempDir();
  t.after(() => removeDir(dir));
  const sent = [], host = createHost((m) => sent.push(m), { exit: () => {} });
  await host.handle({ type: 'start', id: 1, opts: { port: 0, host: '127.0.0.1', worldDir: dir + '/w', gameDir: GAME_DIR, threePath: THREE_PATH, announce: `Проверка ${process.pid}` } });
  const mine = async () => (await findGames({ targets: ['127.0.0.1'], wait: 300 })).find((g) => g.name === `Проверка ${process.pid}`);
  const g = await mine();
  assert.equal(g?.port, sent.find((m) => m.type === 'ready').port);
  assert.equal(g.players, 0);
  await host.handle({ type: 'stop', id: 2 });
  assert.equal(await mine(), undefined);
});

test('лог: только этот запуск, ошибка сверху, имени пользователя нет', () => {
  const j = new Journal(() => new Date(0));
  j.add('подключение к 192.168.1.5:25565');
  j.add('ошибка: x');
  j.add('ошибка: x');
  const log = '[1] Запуск dreamland 1.0\n[1] старое\n[2] Запуск dreamland 1.1, данные: C:\\Users\\Иван П\\AppData\n[2] at file:///C:/Users/Иван П/game/a.js\n[2] упал';
  const text = report.buildReport({ log, report: j.text('Связь потеряна'), version: '1.1', home: 'C:\\Users\\Иван П' });
  assert.ok(text.indexOf('Связь потеряна') < text.indexOf('--- лог игры ---'));
  assert.ok(text.includes('подключение к 192.168.1.5:25565') && text.includes('ошибка: x (×2)') && text.includes('[2] упал'));
  assert.ok(!text.includes('старое') && !text.includes('Иван'), text);
  for (let i = 0; i < 400; i++) j.add(`строка ${i}`);
  assert.equal(j.lines.length, 150);
});

test('Radmin VPN, Hamachi и Tailscale — как локальная сеть, остальной интернет — нет', () => {
  for (const [host, name] of [['26.207.103.114', 'Radmin VPN'], ['::ffff:26.1.2.3', 'Radmin VPN'], ['25.4.5.6', 'Hamachi'], ['100.100.1.1', 'Tailscale']]) {
    assert.ok(isLanHost(host), host);
    assert.equal(vpnOf(host), name);
  }
  for (const host of ['100.63.0.1', '100.128.0.1', '27.0.0.1', '8.8.8.8', '26.1.2', '26.1.2.300', '26.example.com']) assert.ok(!isLanHost(host), host);
  assert.equal(vpnOf('192.168.0.5'), null);
  assert.ok(broadcastAddresses({ r: [{ family: 'IPv4', internal: false, address: '26.147.220.101', netmask: '255.0.0.0' }] }).includes('26.255.255.255'));
});
