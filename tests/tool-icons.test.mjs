// Объёмные иконки инструментов: растеризатор модели без видеокарты
import { test } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import { renderIcon, extrude, ICON_PX } from '../game/js/tool-icons.js';

const texture = { width: 1, height: 1, data: new Uint8ClampedArray([200, 120, 60, 255]) };
const covered = (px) => { let n = 0; for (let i = 3; i < px.length; i += 4) if (px[i] > 127) n++; return n / (px.length / 4); };
const alpha = (px, x, y) => px[(Math.round(y * ICON_PX) * ICON_PX + Math.round(x * ICON_PX)) * 4 + 3];

test('модели инструментов видны, рукоять снизу слева, фон прозрачный', () => {
  for (const name of ['stone_pickaxe', 'stone_axe', 'stone_shovel', 'iron_hoe', 'stone_sword', 'blunt_stone_sword']) {
    const { data } = JSON.parse(fs.readFileSync(new URL(`../game/models/${name}.json`, import.meta.url), 'utf8'));
    const px = renderIcon({ position: data.attributes.position.array, uv: data.attributes.uv.array, index: data.index?.array }, texture);
    assert.equal(px.length, ICON_PX * ICON_PX * 4);
    assert.ok(covered(px) > 0.03 && covered(px) < 0.6, `${name}: ${covered(px)}`);
    assert.equal(alpha(px, 0.95, 0.95), 0, name);
    assert.equal(alpha(px, 0.02, 0.02), 0, name);
  }
});

test('плоская картинка становится объёмной: грани разной яркости, соседние точки без внутренних граней', () => {
  const flat = { width: 2, height: 1, data: new Uint8ClampedArray([200, 120, 60, 255, 200, 120, 60, 255]) };
  const mesh = extrude(flat);
  assert.equal(mesh.index.length / 6, 10); // 2×(перед и зад) + 2 бока + 2×(верх и низ)
  const px = renderIcon(mesh, flat, { yaw: 0.5, tilt: 0.4, roll: 0 }), tones = new Set();
  for (let i = 0; i < px.length; i += 4) if (px[i + 3] === 255) tones.add(px[i]);
  assert.ok(tones.size >= 3, `${tones.size}`);
});
