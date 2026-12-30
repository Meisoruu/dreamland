// Щелчки в окне сундука, бочки и печи → golden/chest.json.gz.
import { mulberry32, saveJson, use, useServer } from './lib.mjs';
const { chestMove } = await useServer('homes.mjs');
const { unpackInventory, packInventory, cleanStack } = await use('inventory.js');
const { ITEMS } = await use('items.js');
const r = mulberry32(31), int = (n) => Math.floor(r() * n), pick = (l) => l[int(l.length)];
const names = [...Object.keys(ITEMS)], few = ['coal', 'sand', 'potato', 'stick', 'stone', 'iron_ore', 'wood_pickaxe', 'pocket_pants', 'egg'];
const stack = (full) => (r() < full ? [r() < 0.8 ? pick(few) : pick(names), 1 + int(64), int(3) ? 0 : int(20)] : 0), pack = (s) => (s ? [s.id, s.n, s.d ?? 0] : 0);
const runs = [];
for (let n = 0; n < 60; n++) {
  const full = pick([0.3, 0.8, 1]), raw = { s: Array.from({ length: 54 }, () => stack(full)), c: stack(0.3) }, size = pick([27, 18, 3]);
  raw.s[43] = n % 2 ? ['pocket_pants', 1] : 0;
  const inv = unpackInventory(raw), chest = Array.from({ length: size }, () => cleanStack(stack(size === 3 ? 0.4 : full))), first = chest.map(pack), steps = [];
  for (let k = 0; k < 120; k++) {
    const slot = pick([int(36), 36 + int(size + 2), 60 + int(16)]), op = pick(['click', 'click', 'shift']), button = pick(['left', 'right']), ok = chestMove(inv, chest, { slot, op, button });
    steps.push([slot, op, button, ok, k % 10 === 9 ? [packInventory(inv), chest.map(pack)] : 0]);
  }
  runs.push([raw, first, steps]);
}
console.log('удачных', runs.flatMap((q) => q[2]).filter((s) => s[3]).length, 'из', runs.length * 120);
saveJson('chest.json.gz', runs);
