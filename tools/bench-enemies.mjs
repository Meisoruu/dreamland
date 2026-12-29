// CPU-only benchmark, no player saves or sockets. Run with node tools/bench-enemies.mjs.
import { Enemies } from '../server/enemies.mjs';
import { rules } from '../game/js/enemy-config.js';
import { STONE } from '../game/js/blocks.js';
import { mulberry32 } from '../game/js/noise.js';
const world = {
  time: 450,
  day: 2,
  mode: 'survival',
  get(x, y, z) {
    return y < 24 || (y < 27 && Math.abs(x) === 5 && Math.abs(z) < 5) ? STONE : 0;
  },
};
const players = Array.from({ length: 4 }, (_, i) => ({ id: i + 1, x: 0, y: 24, z: i * 2 - 3 }));
for (const count of [rules.perPlayer, rules.limit]) {
  const e = new Enemies(world, { list: new Map() }, new Map(), { hurt() {}, drop() {} }, mulberry32(91));
  for (let i = 0; i < count; i++) {
    const angle = i * 2.4,
      r = 7 + Math.sqrt(i) * 1.1;
    e.add(['dusk', 'rustle', 'crag'][i % 3], { x: Math.cos(angle) * r, y: 24, z: Math.sin(angle) * r });
  }
  const times = [];
  for (let i = 0; i < 650; i++) {
    for (const p of players) {
      p.x = 3 * Math.sin(i / 10 + p.id);
      p.z = 7 * Math.cos(i / 18 + p.id);
    }
    e.step(0.1, players, false);
    if (i >= 50) times.push(e.ms);
  }
  times.sort((a, b) => a - b);
  console.log({
    enemies: e.list.size,
    players: players.length,
    samples: times.length,
    medianMs: times[300],
    p95Ms: times[570],
    maxMs: times.at(-1),
  });
}
