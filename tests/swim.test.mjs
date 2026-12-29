// Плавание: игрок держится выше у поверхности и не застревает на блоках в воде
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { Player } from '../game/js/player.js';
import { STONE, AIR, WATER } from '../game/js/blocks.js';

const input = (o = {}) => ({ forward: 0, strafe: 0, jump: true, sneak: false, sprint: false, ...o });
const run = (p, inp, seconds, fps, each) => { for (let t = 0; t < seconds; t += 1 / fps) { p.update(1 / fps, inp); each?.(p); } };
// Бассейн: дно — 10, вода — 11…16 (поверхность чуть ниже 17); block(x, y, z) — что стоит в воде
function swimmer(block, fps, z = 0.5) {
  const p = new Player({ getBlock: (x, y, zz) => (y <= 10 || block(x, y, zz) ? STONE : y <= 16 ? WATER : AIR) });
  p.pos.set(0.5, 13, z);
  run(p, input(), 2, fps);
  return p;
}
const FPS = [30, 60, 144];

test('с пробелом голова и плечи над водой, но игрок всё ещё плывёт, а не стоит на воде', () => {
  for (const fps of FPS) {
    const p = swimmer(() => false, fps);
    run(p, input(), 4, fps, () => {
      assert.ok(p.pos.y > 16 && p.pos.y < 16.3, `ноги ${p.pos.y}`);
      assert.equal(p.inWater, true);
    });
  }
});

test('блок в воде на любой глубине не останавливает: проплываем или перелезаем', () => {
  for (const fps of FPS) for (let top = 11; top <= 16; top++) for (const pillar of [true, false]) {
    const p = swimmer((x, y) => x === 4 && (pillar ? y <= top : y === top), fps);
    run(p, input({ strafe: 1 }), 5, fps);
    assert.ok(p.pos.x > 5.3, `${pillar ? 'столб' : 'блок'} ${top}, ${fps} FPS: x ${p.pos.x}`);
  }
});

test('на берег вылезаем и прямо, и наискосок; на стену выше воды — нет', () => {
  for (const fps of FPS) {
    for (const forward of [0, 1, -0.4]) {
      const p = swimmer((x, y) => x >= 4 && y <= 16, fps);
      run(p, input({ strafe: 1, forward }), 5, fps);
      assert.ok(p.pos.x > 4.5 && p.pos.y >= 17, `наклон ${forward}: x ${p.pos.x}, y ${p.pos.y}`);
    }
    const wall = swimmer((x, y) => x >= 4 && y <= 18, fps);
    run(wall, input({ strafe: 1 }), 4, fps);
    assert.ok(wall.pos.x < 4 && wall.pos.y < 16.5);
  }
});

test('под низким потолком на блок не выталкивает', () => {
  const p = swimmer((x, y) => (x >= 4 && y <= 16) || (x >= 3 && y === 18), 60); // над берегом — одна свободная клетка
  run(p, input({ strafe: 1 }), 4, 60, () => assert.ok(p.pos.y < 16.5, `ноги ${p.pos.y}`));
});
