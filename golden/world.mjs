// Эталон файлов мира: формат регионов, изменения блоков и что после них лежит на диске. Мир пишется в несколько
// заходов: порядок записей в регионе зависит и от порядка изменений, и от повторной загрузки.
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import zlib from 'node:zlib';
import { GONE, mulberry32, saveJson, use, useServer } from './lib.mjs';
const { encodeRegion, decodeRegion } = await useServer('region.mjs');
const { WorldStore } = await useServer('world-store.mjs');
const { seedFrom, cleanName } = await useServer('worlds.mjs');
const { BLOCKS } = await use('blocks.js');
const { crc32 = zlib.crc32 } = {};
const b64 = (b) => Buffer.from(b).toString('base64');
const log = () => {};
const r = mulberry32(2026), below = (n) => Math.floor(r() * n);
const out = { codec: [], broken: [], worlds: [], seeds: [], names: [] };

// Блоки, кроме коренной породы (её в изменениях быть не может) и убранных
const ids = BLOCKS.map((b) => b.id).filter((id) => !['bedrock', ...GONE].includes(BLOCKS[id].name));
for (const [count, kinds] of [[0, 1], [1, 1], [40, 3], [700, 200], [900, 255], [2000, ids.length]]) {
  const few = Array.from({ length: kinds }, (_, i) => ids[(i * 7) % ids.length]);
  const entries = Array.from({ length: count }, (_, i) => [below(1024), 256 + below(124 * 256 - 256), few[i % kinds]]);
  out.codec.push({ entries, file: b64(encodeRegion(entries)) });
}
// Порченые файлы и редкие случаи; сумма у части исправлена, чтобы дойти до проверок внутри
const reseal = (b) => { b.writeUInt32LE(crc32(b.subarray(0, -4)), b.length - 4); return b; };
const files = out.codec.map((c) => Buffer.from(c.file, 'base64'));
const samples = [];
for (let i = 0; i < 600; i++) {
  let b = Buffer.from(files[below(4)]);
  const how = below(5);
  if (how === 0) b = b.subarray(0, below(b.length));
  else for (let k = 0; k <= below(3); k++) b[how === 1 ? below(Math.min(40, b.length)) : below(b.length)] = below(256);
  if (how !== 2 && b.length > 14) b = reseal(Buffer.from(b));
  samples.push(b);
}
const named = (...names) => reseal(Buffer.concat([Buffer.from('KBRG'), Buffer.from([1, names.length, names.length, 0, 0, 0]),
  ...names.map((n) => Buffer.concat([Buffer.from([Buffer.byteLength(n)]), Buffer.from(n)])),
  ...names.map((_, i) => Buffer.from([i, 0, 0, 2, i])), Buffer.alloc(4)]));
samples.push(named('stone', 'stalactite', 'cap', 'mycelium'), named('bedrock'), named('нет такого'), named('air'));
for (const b of samples) {
  let entries = null;
  try { entries = decodeRegion(b); } catch { /* так и надо */ }
  out.broken.push({ file: b64(b), entries });
}

const root = fs.mkdtempSync(path.join(os.tmpdir(), 'kubomir-golden-'));
const spots = [[5, 5], [-7, 18], [530, -520], [-515, 3], [40, -600]];
const WORLDS = [
  { level: { format: 2, seed: 777, land: 2, trees: 2, caves: 3, flora: true, time: 30, players: {} }, max: 1e6 },
  { level: { seed: 31337, time: 700.55, day: 5, difficulty: 'hard', mode: 'creative', pvp: false, sky: { wind: 'e', cover: 0.7 },
      players: { Аня: { x: 1.5, y: 40, z: -2, food: [18, 3], hp: 25, needs: { th: 40, x: 1 }, bed: [1, 2, 3] }, 'плохой\nник': { x: 1, y: 1, z: 1 }, Боб: { x: 1, y: 'а' } } }, max: 60 },
  { level: { seed: -5, caves: 2, trees: 2, flora: true, thirst: false, firstWood: true, time: 30 }, max: 150 },
  { legacy: { seed: 99, time: 100, mods: { '1,40,1': 'stone', '-3,41,7': 'campfire_lit', '5,0,5': 'stone', '5,50,5': 'нет', '99999,50,5': 'stone', '-1000,60,999': 'glass', '2,128,2': 'stone', '1,41,1': 'bedrock' }, players: { Вера: { x: 1, y: 2, z: 3, inv: { v: 1 } } } }, max: 1e6 },
];
for (const [n, { level, legacy, max }] of WORLDS.entries()) {
  const dir = path.join(root, `w${n}`), old = path.join(root, `old${n}.json`), rounds = [];
  if (level) { fs.mkdirSync(dir); fs.writeFileSync(path.join(dir, 'level.json'), JSON.stringify(level)); }
  else fs.writeFileSync(old, JSON.stringify(legacy));
  for (let round = 0; round < 3; round++) {
    const w = new WorldStore(dir, { log, maxMods: max, legacyFile: old });
    const events = [];
    w.onChange = (...e) => events.push(e);
    const ops = [];
    const cell = () => {
      const [x, z] = spots[below(spots.length)];
      return [x + below(5) - 2, 30 + below(5), z + below(5) - 2];
    };
    // Чаще — то, что тут и создано: такая запись должна исчезнуть
    const id = ([x, y, z]) => (below(3) ? ids[below(ids.length)] : w.chunk(x >> 4, z >> 4)[(y << 8) | ((z & 15) << 4) | (x & 15)]);
    for (let i = 0; i < 260; i++) {
      const what = below(20), from = events.length;
      let op, res = null;
      if (what < 14) {
        const c = cell();
        op = ['set', ...c, id(c), below(6) === 0];
        res = w.set(...op.slice(1, 5), { simulation: op[5] });
      } else if (what < 18) {
        const list = Array.from({ length: 1 + below(4) }, () => { const c = cell(); return [...c, id(c)]; });
        op = ['many', list];
        res = w.setMany(list);
      } else if (what === 18) {
        op = ['time', r() * 200];
        w.advanceTime(op[1]);
      } else {
        const p = { x: r() * 90 - 45, y: r() * 99, z: r() * 90, food: below(2) ? [below(20), 5] : null, bed: below(2) ? [below(9), 40, -3] : null };
        op = ['player', 'Игрок' + below(4), p, below(2) ? { slots: [below(9)] } : null, below(2) ? { needs: { th: below(100) }, hp: below(21) } : null];
        w.rememberPlayer(...op.slice(1));
      }
      ops.push([op, res, events.slice(from)]);
    }
    if (!w.saveSync()) throw new Error('не записан');
    const regions = {};
    for (const f of fs.readdirSync(dir)) if (/^r\..*\.bin$/.test(f)) regions[f] = b64(fs.readFileSync(path.join(dir, f)));
    rounds.push({ ops, count: w.modCount, level: JSON.parse(fs.readFileSync(path.join(dir, 'level.json'), 'utf8')), regions, spawn: [w.spawn.x, w.spawn.y, w.spawn.z] });
  }
  out.worlds.push({ level, legacy, max, rounds });
}
fs.rmSync(root, { recursive: true });

for (const s of ['0', '12345', '-12345', '2147483648', '999999999999999', '1234567890123456', ' 42 ', '1.5', 'горы', 'a'.repeat(50), '😀x', '-', '１２'])
  out.seeds.push([s, seedFrom(s)]);
for (const s of ['  Первый  ', 'x'.repeat(100), 'а\u0000б\u001fв\u007f', 'два   слова\t\tтут', '😀'.repeat(20), '', ' \n ', '\u00a0край\ufeff'])
  out.names.push([s, cleanName(s).toWellFormed()]);
saveJson('world.json.gz', out);
