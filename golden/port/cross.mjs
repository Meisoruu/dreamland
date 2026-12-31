// Крест-накрест (7.4): клиент одной игры играет на сервере другой, как человек, — меню, клавиши и мышь.
//   GAME_TOOLS=<папка игры> node golden/port/cross.mjs <reference> <server.exe> <dreamland.exe> <old|new клиент> <old|new сервер> <пустая папка>
// Между ними — провод, который рвётся посреди игры. Потом мир открывает прежняя игра и смотрит, что в нём осталось.
import { spawn } from 'node:child_process';
import fs from 'node:fs';
import net from 'node:net';
import path from 'node:path';
import { pathToFileURL } from 'node:url';

const [, , oldArg, serverExe, gameExe, client, host, dirArg] = process.argv, old = path.resolve(oldArg), dir = path.resolve(dirArg);
const load = (f) => import(pathToFileURL(path.join(old, f)).href);
const { WorldStore } = await load('server/world-store.mjs');
const { packInventory, createInventory, unpackInventory } = await load('game/js/inventory.js');
const { BLOCKS } = await load('game/js/blocks.js');
const id = (n) => BLOCKS.findIndex((b) => b?.name === n), world = path.join(dir, 'world'), Y = 112;
fs.mkdirSync(dir, { recursive: true });

fs.mkdirSync(world, { recursive: true });
fs.writeFileSync(path.join(world, 'level.json'), JSON.stringify({ format: 2, seed: 20, land: 2, trees: 2, caves: 3, flora: true, time: 300, day: 0, players: {} }));
// Площадка высоко над землёй: сундук впереди, земля справа, слева — край
let w = new WorldStore(world, { log: () => {} });
w.mode = 'survival';
w.difficulty = 'peaceful';
w.firstWood = true;
const box = (x0, y0, z0, x1, y1, z1, b) => { for (let x = x0; x <= x1; x++) for (let y = y0; y <= y1; y++) for (let z = z0; z <= z1; z++) w.set(x, y, z, b); };
box(-5, Y - 1, -5, 5, Y - 1, 5, id('stone'));
w.set(0, Y, -2, id('chest'));
box(2, Y, 0, 2, Y + 1, 0, id('dirt'));
const inv = createInventory();
inv.slots[0] = { id: 'planks', n: 12 };
inv.slots[1] = { id: 'coal', n: 7 };
w.rememberPlayer('Проверка', { x: 0.5, y: Y, z: 0.5 }, packInventory(inv), { hp: 10 });
w.saveSync();

const lines = (child, seen, all) => child.on('data', (d) => { all.push(String(d)); for (const m of String(d).matchAll(/порт (\d+)/g)) seen(+m[1]); });
const server = host === 'new' ? spawn(path.resolve(serverExe), ['--world', world, '--port', '0']) : spawn(process.execPath, ['golden/port/old-server.mjs', old, world]);
const said = [], port = await new Promise((ok, no) => { lines(server.stdout, ok, said); lines(server.stderr, () => {}, said); server.on('exit', () => no(new Error(said.join('')))); });
const wires = new Set();
const wire = net.createServer((a) => {
  const b = net.connect(port, '127.0.0.1');
  for (const s of [a, b]) { s.on('error', () => {}); wires.add(s); s.on('close', () => { a.destroy(); b.destroy(); wires.delete(s); }); }
  a.pipe(b).pipe(a);
}).listen(0, '127.0.0.1');
await new Promise((ok) => wire.once('listening', ok));

// Окно прежней игры за краем экрана не держит курсор: говорим ей, что он пойман
const hold = 'old js void (window.__game.input.locked = true)';
const half = Math.PI / 2, note = path.join(dir, 'a.txt');
fs.writeFileSync(note, `size 1280 800 1
press ${client === 'new' ? 'Сетевая игра' : 'Подключиться'}
wait 0.4
type 127.0.0.1:${wire.address().port}
key Enter
ready
look 0 -0.45
wait 0.5
shot 1-begin.png
${hold}
key Mouse2
wait 0.8
shot 2-chest.png
down ShiftLeft
click ${process.env.COAL ?? '466 620'}
up ShiftLeft
wait 0.5
shot 3-moved.png
key Escape
wait 0.4
look ${-half} 0
wait 0.3
${hold}
down Mouse0
wait 1.6
up Mouse0
wait 0.4
shot 4-dug.png
look ${-half} -0.33
wait 0.3
key Digit1
wait 0.2
${hold}
key Mouse2
wait 0.6
shot 5-built.png
chat Привет с другой стороны
wait 0.6
shot 6-chat.png
say рвём провод
wait 1.5
shot 7-lost.png
wait 6
chat Я снова тут
wait 0.8
shot 8-back.png
look ${half} 0
down KeyW
wait 3.2
up KeyW
wait 3
shot 9-dead.png
wait 3
shot 10-again.png
`);
const env = { ...process.env, KUBOMIR_NICK: 'Проверка', KUBOMIR_DATA_DIR: path.join(dir, 'data'), KUBOMIR_BIND: '127.0.0.1' };
const play = client === 'new' ? spawn(path.resolve(gameExe), ['--play', note], { env }) : spawn(process.execPath, ['golden/port/old-play.mjs', old, path.join(dir, 'data'), note, dir], { env });
const told = [];
// Обрыв — по снимку: у обеих игр он появляется в одном месте записки
const cut = setInterval(() => { if (fs.existsSync(path.join(dir, '6-chat.png'))) { clearInterval(cut); setTimeout(() => { for (const s of wires) s.destroy(); }, 300); } }, 50);
play.stdout.on('data', (d) => told.push(String(d)));
play.stderr.on('data', (d) => told.push(String(d)));
await new Promise((ok) => play.on('exit', ok));
clearInterval(cut);
server.stdin.write('stop\n');
await new Promise((ok) => { server.removeAllListeners('exit'); server.on('exit', ok); });
wire.close();

w = new WorldStore(world, { log: () => {} });
const me = w.players.get('Проверка'), bag = unpackInventory(me?.inv), count = (list, n) => list.filter((s) => s?.id === n).reduce((a, s) => a + s.n, 0);
const chest = Object.values(w.homeSaved?.boxes ?? {}).flat().map((s) => (Array.isArray(s) ? { id: s[0], n: s[1] } : s));
const rows = [
  ['верхняя земля выкопана, на её месте доски', w.get(2, Y + 1, 0) === id('planks')],
  ['нижняя земля на месте', w.get(2, Y, 0) === id('dirt')],
  ['уголь лежит в сундуке', count(chest, 'coal') === 7],
  ['после падения вещи остались на месте смерти, игрок жив и на земле', me && me.y < Y - 5 && count(bag?.slots ?? [], 'planks') === 0],
  ['сервер не ругался', !/ошибк|error|panick/i.test(said.join(''))],
];
console.log(`${client} клиент → ${host} сервер`);
for (const [what, ok] of rows) console.log(`${ok ? 'да ' : 'НЕТ'} ${what}`);
if (rows.some((r) => !r[1])) { console.log(JSON.stringify(me).slice(0, 400), JSON.stringify(w.homeSaved?.boxes).slice(0, 300), said.join('').slice(-1500), told.join('').slice(-1500)); process.exitCode = 1; }
