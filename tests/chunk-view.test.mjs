// Отсечение невидимого: по секциям 16×16×16, через проходимые для взгляда клетки (chunk-view.js, sectionLinks)
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { SECTIONS, markVisible } from '../game/js/chunk-view.js';
import { PAD_SIZE, fillPad, sectionLinks } from '../game/js/mesh-core.js';
import { CHUNK, HEIGHT } from '../game/js/config.js';
import { STONE, AIR } from '../game/js/blocks.js';
import { Generator } from '../game/js/worldgen.js';
import { OPAQUE } from '../game/js/blocks.js';

const R = 4;
// solid(x, y, z) → true; вернёт мир из чанков со связями секций и проверку «видна ли клетка из точки»
function build(blockAt) {
  const chunks = new Map(), key = (x, z) => `${x},${z}`;
  for (let cx = -R; cx <= R; cx++) for (let cz = -R; cz <= R; cz++) {
    const data = new Uint8Array(CHUNK * CHUNK * HEIGHT);
    for (let i = 0; i < data.length; i++) data[i] = blockAt(cx * 16 + (i & 15), i >> 8, cz * 16 + ((i >> 4) & 15));
    chunks.set(key(cx, cz), { cx, cz, data });
  }
  return link(chunks);
}
function link(chunks) {
  const get = (x, z) => chunks.get(`${x},${z}`), pad = new Uint8Array(PAD_SIZE);
  for (const c of chunks.values()) { fillPad(pad, get, c, HEIGHT - 1); c.links = sectionLinks(pad, HEIGHT - 1); }
  const look = (x, y, z) => { for (const c of chunks.values()) { c.lo = 99; c.hi = -1; } markVisible(x, y, z, R, get); };
  const sees = (x, y, z) => { const c = get(x >> 4, z >> 4); return (y >> 4) >= c.lo && (y >> 4) <= c.hi; };
  return { get, look, sees };
}
const cave = (x, y, z) => y >= 10 && y <= 13 && Math.abs(x) < 40 && Math.abs(z) < 40;

test('закрытая пещера с поверхности не видна, и поверхность из неё — тоже; шахта наверх открывает обе', () => {
  const closed = build((x, y, z) => (y < 60 && !cave(x, y, z) ? STONE : AIR));
  closed.look(5, 62, 5);
  assert.ok(closed.sees(30, 60, 30));
  assert.ok(!closed.sees(5, 12, 5) && !closed.sees(30, 12, 30));
  closed.look(5, 12, 5);
  assert.ok(closed.sees(30, 12, 30) && !closed.sees(5, 60, 5));
  const shaft = build((x, y, z) => (y < 60 && !cave(x, y, z) && !(x === 5 && z === 5) ? STONE : AIR));
  shaft.look(5, 62, 5);
  assert.ok(shaft.sees(5, 12, 5));
  shaft.look(5, 12, 5);
  assert.ok(shaft.sees(5, 60, 5));
});

test('из-под неба и выше мира видна вся поверхность', () => {
  const flat = build((x, y) => (y < 60 ? STONE : AIR));
  for (const y of [61, 100, 123, 140]) {
    flat.look(0, y, 0);
    for (const x of [-60, 0, 60]) for (const z of [-60, 0, 60]) assert.ok(flat.sees(x, 59, z), `${x},${z} с высоты ${y}`);
  }
  assert.equal(SECTIONS, Math.ceil(HEIGHT / 16));
});

test('настоящий мир: всё, до чего доходит прямой луч взгляда, попадает в видимое', () => {
  const gen = new Generator(1234), chunks = new Map();
  for (let cx = -R; cx <= R; cx++) for (let cz = -R; cz <= R; cz++) chunks.set(`${cx},${cz}`, { cx, cz, data: gen.generateChunk(cx, cz).data });
  const w = link(chunks);
  const at = (x, y, z) => (y >= HEIGHT ? AIR : w.get(x >> 4, z >> 4).data[(y << 8) | ((z & 15) << 4) | (x & 15)]);
  let seed = 5, rays = 0, under = 0;
  const rnd = () => (seed = (seed * 16807) % 2147483647) / 2147483647;
  for (let n = 0; n < 60; n++) {
    const p = [(rnd() - 0.5) * 30, 3 + rnd() * 110, (rnd() - 0.5) * 30];
    if (OPAQUE[at(...p.map(Math.floor))]) continue;
    if (p[1] < 40) under++;
    w.look(...p);
    for (let r = 0; r < 100; r++) {
      const yaw = rnd() * 6.283, v = rnd() * 2 - 1, h = Math.sqrt(1 - v * v), d = [Math.cos(yaw) * h, v, Math.sin(yaw) * h];
      for (let t = 0; t < 60; t += 0.2) {
        const [x, y, z] = p.map((q, i) => Math.floor(q + d[i] * t));
        if (y < 0 || y >= HEIGHT || Math.abs(x) > 60 || Math.abs(z) > 60) break;
        assert.ok(w.sees(x, y, z), `из ${p.map((q) => q.toFixed(1))} не видно ${x},${y},${z}`);
        if (OPAQUE[at(x, y, z)]) break;
      }
      rays++;
    }
  }
  assert.ok(rays > 2000 && under > 3, `лучей ${rays}, точек под землёй ${under}`);
});
