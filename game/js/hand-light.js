// Свет на руке, предмете в ней и своей модели — такой же, как там, где стоит игрок: небо и ближайший
// источник с его оттенком. Меняется плавно. Светящийся предмет в руке сам освещает руку и всё вокруг игрока.

import * as THREE from 'three';
import { C } from './blocks.js';
import { EMIT, emitColor } from './emission.js';
import { blockOfItem } from './items.js';
import { GEAR, isGear } from './gear.js';
import { HELD_DROP, blockBrightness, lightBrightness } from './sky-model.js';

const RATE = 7;            // 1/с: свет догоняет новую клетку за ≈0.3 с
const HAND = 0.35;         // светящийся предмет — на столько ниже глаз
const FULL_GLOW = 10;      // предмет с таким уровнем света и ярче сам виден полностью, слабее — тусклее
const SIDES = [[1, 0, 0], [-1, 0, 0], [0, 1, 0], [0, -1, 0], [0, 0, 1], [0, 0, -1]];
const tmp = new THREE.Color();

// Чем светит предмет в руке: блок (факел, кристалл…) или лава из ведра
const glowBlock = (item) => (item === 'lava_bucket' ? C.lava : blockOfItem(item) ?? 0);

// Уровень света предмета; у каски — свой, а не от блока
const glowLevel = (item) => (isGear(item) ? GEAR[item].light ?? 0 : EMIT[glowBlock(item)]);
const glowColor = (item) => (isGear(item) ? GEAR[item].color : emitColor(glowBlock(item)));
// Что светит ярче: предмет в руке или каска на голове
export const brightest = (held, lamp) => (glowLevel(lamp) > glowLevel(held) ? lamp : held);

// Покомпонентно не темнее, чем color · k
export function brighten(c, color, k) {
  if (k > 0) c.setRGB(Math.max(c.r, color.r * k), Math.max(c.g, color.g * k), Math.max(c.b, color.b * k));
  return c;
}

// Цвет предмета при свете light: светящийся виден и в темноте
export function itemLight(out, light, item) {
  const self = Math.min(1, glowLevel(item) / FULL_GLOW);
  return out.setRGB(Math.max(light.r, self), Math.max(light.g, self), Math.max(light.b, self));
}

// Блок, от которого в клетку пришёл свет: уровни растут в сторону источника (0 — не нашли)
export function lightSource(world, x, y, z) {
  let level = world.getBlockLight(x, y, z);
  while (level > 0) {
    const block = world.getBlock(x, y, z);
    if (EMIT[block] >= level) return block;
    let next = null;
    for (const s of SIDES) {
      const l = world.getBlockLight(x + s[0], y + s[1], z + s[2]);
      if (l > level) [level, next] = [l, s];
    }
    if (!next) return 0;
    x += next[0];
    y += next[1];
    z += next[2];
  }
  return 0;
}

// Свет от предмета в руке: плавно загорается, гаснет и движется вместе с игроком
export class HeldGlow {
  constructor() {
    this.level = 0;
    this.color = new THREE.Color();
    this.pos = new THREE.Vector3();
  }

  update(dt, item, x, y, z) {
    const level = glowLevel(item), k = 1 - Math.exp(-dt * RATE);
    if (level) this.color.lerp(tmp.fromArray(glowColor(item)), this.level ? k : 1);
    this.level += (level - this.level) * k;
    if (Math.abs(level - this.level) < 0.05) this.level = level;
    this.pos.set(x, y, z);
  }

  // Добавить этот свет к цвету c места (x, y, z)
  shine(c, x, y, z, flicker) {
    const l = this.level && this.level - HELD_DROP * Math.hypot(x - this.pos.x, y - this.pos.y, z - this.pos.z);
    return brighten(c, this.color, blockBrightness(l) * flicker);
  }
}

export class HandLight {
  constructor() {
    this.color = new THREE.Color(1, 1, 1); // итог — цвет для руки, предмета и модели
    this.glow = new HeldGlow();
    this.sky = this.block = null; // уровни света: небо и блоки (null — ещё не считали, сразу на место)
    this.tint = new THREE.Color();
  }

  // Глаза игрока — в точке (x, y, z); base — оттенок неба, sky — его уровень (null — шейдеры выключены, свет
  // один на весь мир), flicker — мерцание огня, others — светящиеся предметы в руках у других игроков
  update(dt, { world, base, sky, flicker, x, y, z, item, others = [] }) {
    this.glow.update(dt, item, x, y - HAND, z);
    const c = this.color.copy(base);
    if (sky === null) return c;
    const cell = [Math.floor(x), Math.floor(y), Math.floor(z)];
    const k = 1 - Math.exp(-dt * RATE);
    // Рука — у границы двух клеток, где стоит игрок: кристалл или магма на полу ярче освещают нижнюю
    const low = [cell[0], cell[1] - 1, cell[2]];
    const near = world.getBlockLight(...low) > world.getBlockLight(...cell) ? low : cell;
    const skyLevel = world.getLight(...cell), block = world.getBlockLight(...near);
    this.sky = this.sky === null ? skyLevel : this.sky + (skyLevel - this.sky) * k;
    if (block) this.tint.lerp(tmp.fromArray(emitColor(lightSource(world, ...near))), this.block > 0.1 ? k : 1);
    this.block = this.block === null ? block : this.block + (block - this.block) * k;
    c.multiplyScalar(lightBrightness(this.sky, sky));
    brighten(c, this.tint, blockBrightness(this.block) * flicker);
    for (const g of others) g.shine(c, x, y, z, flicker);
    return brighten(c, this.glow.color, blockBrightness(this.glow.level) * flicker);
  }
}
