// Прежний сервер на одном мире: node golden/port/old-server.mjs <папка прежней игры> <папка мира>
// Печатает «порт N»; «stop» или конец ввода — сохранить мир и выйти.
import path from 'node:path';
import { pathToFileURL } from 'node:url';
import readline from 'node:readline';

const [game, worldDir] = process.argv.slice(2).map((p) => path.resolve(p));
const { GameServer } = await import(pathToFileURL(path.join(game, 'server/server.mjs')));
const server = new GameServer({
  port: 0, host: '127.0.0.1', worldDir, gameDir: path.join(game, 'game'),
  threePath: path.join(game, 'node_modules/three/build/three.module.js'), log: (l) => console.error(l),
});
console.log('порт ' + (await server.start()));
const stop = async () => { await server.stop(); process.exit(0); };
readline.createInterface({ input: process.stdin }).on('line', (l) => l.trim() === 'stop' && stop()).on('close', stop);
