// Мир, записанный новой игрой (его оставляет проверка `store`), читает старая. Аргументы: reference, папка миров.
// Сравнивается с тем, что записала бы она сама: блоки, игроки, настройки.
import fs from 'node:fs';
import path from 'node:path';
import zlib from 'node:zlib';
import assert from 'node:assert/strict';
import { here, use, useServer } from './lib.mjs';
const { WorldStore } = await useServer('world-store.mjs');
const { decodeRegion } = await useServer('region.mjs');
const { CAMPFIRE, CAMPFIRE_LIT } = await use('blocks.js');
const { worlds } = JSON.parse(zlib.gunzipSync(fs.readFileSync(here('world.json.gz'))));
for (const [n, { rounds }] of worlds.entries()) {
  const dir = path.join(process.argv[3], `w${n}`), last = rounds.at(-1);
  const w = new WorldStore(dir, { log: () => {} });
  assert.deepEqual(w.warnings, []);
  assert.equal(w.modCount, last.count);
  assert.equal(w.seed, last.level.seed);
  assert.deepEqual(Object.fromEntries(w.players), last.level.players);
  assert.deepEqual([w.day, w.sky, w.mode, w.pvp, w.thirst], [last.level.day, last.level.sky, last.level.mode ?? null, last.level.pvp ?? null, last.level.thirst ?? null]);
  let blocks = 0;
  for (const [name, file] of Object.entries(last.regions)) {
    const [rx, rz] = name.split('.').slice(1, 3).map(Number);
    for (const [chunk, index, id] of decodeRegion(Buffer.from(file, 'base64'))) {
      const x = (rx * 32 + (chunk % 32)) * 16 + (index & 15), z = (rz * 32 + Math.floor(chunk / 32)) * 16 + ((index >> 4) & 15);
      assert.equal(w.get(x, index >> 8, z), id === CAMPFIRE_LIT ? CAMPFIRE : id); // горящий костёр загружается погасшим
      blocks++;
    }
  }
  console.log(`w${n}: блоков ${blocks}, игроков ${w.players.size} — старая игра читает`);
}
