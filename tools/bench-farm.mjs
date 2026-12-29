// Изолированный временный мир, три настоящих локальных WebSocket-подключения.
import { startServer, sleep } from '../tests/helpers.mjs';
import { IDs } from '../game/js/farm-data.js';
import { createSheep } from '../game/js/sheep-logic.js';
const a = await startServer({ mode: 'survival' });
try {
  const bots = [];
  for (const nick of ['Север', 'Юг', 'Запад']) bots.push(await a.join(nick, { load: 2 }));
  const { farm, sheep, simClock } = a.server;
  const s = a.session(bots[0]),
    x = Math.floor(s.x),
    z = Math.floor(s.z);
  farm.auto = false;
  farm.weather = 5;
  a.world.time = 410;
  for (const bot of bots) a.session(bot).y = 46;
  for (let i = 0; i < 2000; i++) {
    const X = x + (i % 40) - 20,
      Z = z + Math.floor(i / 40) - 25;
    a.world.set(X, 45, Z, IDs.soil[1]);
    a.world.set(X, 46, Z, IDs.crop_wheat[i % 5]);
  }
  for (let id = 1; id <= 100; id++)
    sheep.list.set(
      id,
      Object.assign(
        createSheep({ id, herd: Math.ceil(id / 5), x: x + (id % 10), y: 46, z: z - Math.floor(id / 10), yaw: 0 }),
        { kind: id % 3, coat: id },
      ),
    );
  sheep.nextId = 101;
  await sleep(1000);
  const ticks = [],
    bytes = [0, 0, 0];
  bots.forEach((b, i) => b.ws.on('message', (m) => (bytes[i] += m.length)));
  const step = simClock.step.bind(simClock);
  simClock.step = (...args) => {
    const t = performance.now();
    queueMicrotask(() => ticks.push(performance.now() - t));
    return step(...args);
  };
  const start = performance.now();
  await sleep(16200);
  const duration = (performance.now() - start) / 1000;
  ticks.sort((a, b) => a - b);
  console.log({
    duration,
    plots: farm.plots.size,
    animals: sheep.list.size,
    ticks: ticks.length,
    mean: ticks.reduce((a, b) => a + b) / ticks.length,
    p95: ticks[Math.floor(0.95 * ticks.length)],
    max: ticks.at(-1),
    bytesPerSec: bytes.map((n) => Math.round(n / duration)),
    heapMB: process.memoryUsage().heapUsed / 1e6,
  });
} finally {
  await a.stop();
}
