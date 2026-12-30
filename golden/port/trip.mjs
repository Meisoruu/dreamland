// Мир туда и обратно (7.4): одну и ту же папку данных по очереди открывают обе игры, каждая ставит в ней свой блок.
//   GAME_TOOLS=<папка игры> node golden/port/trip.mjs <reference> <dreamland.exe> <new|old: кто создаёт мир> <пустая папка>
import { spawn } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { pathToFileURL } from 'node:url';

const [, , oldArg, exe, first, dirArg] = process.argv, old = path.resolve(oldArg), dir = path.resolve(dirArg), data = path.join(dir, 'data');
const { WorldStore } = await import(pathToFileURL(path.join(old, 'server/world-store.mjs')).href);
const { BLOCKS } = await import(pathToFileURL(path.join(old, 'game/js/blocks.js')).href);
const env = { ...process.env, KUBOMIR_NICK: 'Проверка', KUBOMIR_DATA_DIR: data, KUBOMIR_BIND: '127.0.0.1' };
fs.mkdirSync(dir, { recursive: true });

const read = () => {
  const root = path.join(data, 'worlds'), [id] = fs.readdirSync(root).filter((d) => fs.existsSync(path.join(root, d, 'level.json')));
  const w = new WorldStore(path.join(root, id), { log: () => {} }), me = w.players.get('Проверка'), blocks = new Map();
  for (const [chunk, list] of w.chunks) for (const [i, b] of list) blocks.set(`${chunk}/${i}`, b);
  return { blocks, me, warnings: w.warnings, day: w.day, seed: w.seed };
};
let bad = 0, last = null;
const say = (what, ok) => { bad += !ok; console.log(`${ok ? 'да ' : 'НЕТ'} ${what}`); };
const other = first === 'new' ? 'old' : 'new', turns = [first, other, first, other];
for (const [n, who] of turns.entries()) {
  const note = path.join(dir, `${n + 1}-${who}.txt`), pic = `${n + 1}-${who}.png`, yaw = [0.4, 1, -0.2, -0.8][n];
  fs.writeFileSync(note, `size 1280 800 1
${n ? 'press Одиночная игра\nwait 0.6\npress Дом\nwait 0.3\npress Играть' : 'world Дом 20 творческий'}
ready
look ${yaw} -0.5
old js void (window.__game.input.locked = true)
key Digit${[4, 5, 7, 8][n]}
wait 0.3
key Mouse2
wait 0.7
look 0 -1.2
wait 0.5
shot ${pic}
`);
  const run = who === 'new' ? spawn(path.resolve(exe), ['--play', note], { env }) : spawn(process.execPath, ['golden/port/old-play.mjs', old, data, note, dir], { env });
  const told = [];
  for (const s of [run.stdout, run.stderr]) s.on('data', (d) => told.push(String(d)));
  const code = await new Promise((ok) => run.on('exit', ok)), now = read(), was = last?.blocks ?? new Map();
  const own = ([, b]) => !/^(lava|water|obsidian|stone$|cobble)/.test(BLOCKS[b]?.name ?? ''); // лава и вода текут сами
  const added = [...now.blocks].filter(([k, b]) => was.get(k) !== b).filter(own), lost = [...was].filter(([k, b]) => now.blocks.get(k) !== b).filter(own);
  say(`${who === 'new' ? 'новая' : 'прежняя'} игра: код ${code}, поставлено ${added.map(([, b]) => BLOCKS[b]?.name).join(', ') || 'ничего'}, пропало ${lost.length}, предупреждений ${now.warnings.length}`,
    code === 0 && added.length >= 1 && !lost.length && !now.warnings.length && now.seed === (last?.seed ?? 20));
  if (last) say('   игрок там же, где вышел', Math.hypot(now.me.x - last.me.x, now.me.y - last.me.y, now.me.z - last.me.z) < 0.05);
  if (code || !added.length) console.log(told.join('').slice(-800));
  last = now;
}
process.exitCode = bad ? 1 : 0;
