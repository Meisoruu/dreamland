// Логика звуков без Web Audio и DOM (работает и в Node, на ней тесты):
// материал блока → какой звук, индекс записей, громкость, шаги по пройденному пути, затухание с расстоянием.
// Сам звук делает sounds.js. Источники записей перечислены в game/audio/CREDITS.md.

import {
  BLOCKS,
  AIR,
  GRASS,
  DIRT,
  STONE,
  SAND,
  GRAVEL,
  CACTUS,
  LOG,
  LEAVES,
  PLANKS,
  GLASS,
  WATER,
  BEDROCK,
  WOOL,
  SPRING_WATER,
  isLiquid,
  CAMPFIRE,
  CAMPFIRE_LIT,
  COAL_ORE,
  MOSSY_STONE,
} from './blocks.js';

// Материал блока (по нему выбирается звук шагов, ломания и установки)
import { RECIPES } from './sound-palette.js';
export { RECIPES };
import { F } from './farm-data.js';
import { HOME } from './home-models.js';
import { grounds } from './land-blocks.js';
const MATERIAL = new Map([
  [GRASS, 'grass'],
  [DIRT, 'dirt'],
  [STONE, 'stone'],
  [BEDROCK, 'stone'],
  [SAND, 'sand'],
  [GRAVEL, 'gravel'],
  [CACTUS, 'cactus'],
  [LOG, 'wood'],
  [PLANKS, 'wood'],
  [LEAVES, 'leaves'],
  [GLASS, 'glass'],
  [WATER, 'water'],
  [WOOL, 'wool'],
  [SPRING_WATER, 'water'],
  [CAMPFIRE, 'wood'],
  [CAMPFIRE_LIT, 'wood'],
  [COAL_ORE, 'stone'],
  [MOSSY_STONE, 'stone'],
]);

export function materialOf(id) {
  if (isLiquid(id)) return 'water';
  const name = BLOCKS[id]?.name;
  if (name === 'workbench' || name === 'campfire_wet') return 'wood';
  if (name === 'clay') return 'dirt';
  if (grounds[name]) return grounds[name].sound;
  if (name?.startsWith('roots')) return 'leaves';
  if (name === 'amethyst' || name === 'crystal') return 'glass';
  if (F[id]) return F[id].plant ? 'leaves' : F[id].soil ? 'dirt' : 'wood';
  if (HOME[id]) return HOME[id].item.startsWith('stone') ? 'stone' : HOME[id].item === 'bed' ? 'wool' : 'wood';
  return MATERIAL.get(id) ?? (id === AIR || !BLOCKS[id] ? null : 'stone');
}

// Проекция направления на правую ось камеры. Ближние источники звучат шире.
export function soundPan(camera, x, y, z) {
  const p = camera.position,
    m = camera.matrixWorld.elements;
  const dx = x - p.x,
    dy = y - p.y,
    dz = z - p.z;
  return (0.86 * (dx * m[0] + dy * m[1] + dz * m[2])) / Math.max(1, Math.hypot(dx, dy, dz));
}

const pick = (action, id) => {
  const m = materialOf(id);
  if (!m || m === 'water') return null;
  return RECIPES[`${action}:${m}`] ? `${action}:${m}` : `${action}:stone`;
};
export const hitSound = (id) => pick('hit', id);
export const stepSound = (id) => pick('step', id);
export const breakSound = (id) => (isLiquid(id) ? 'splash' : pick('break', id));
export const placeSound = (id) => pick('place', id);

// Громкость 0…1 из настроек → множитель для звука. Кривая «на слух»: v² (50% на ползунке ≈ вдвое тише).
export function volumeToGain(volume) {
  const v = Number.isFinite(volume) ? Math.min(1, Math.max(0, volume)) : 0;
  return v * v;
}

// Чужое действие на расстоянии d блоков: 1 рядом, плавно до 0 к maxDist
export function distanceGain(d, maxDist = 16) {
  if (!(d >= 0) || d >= maxDist) return 0;
  const k = 1 - d / maxDist;
  return k * k;
}

// Шаги по пройденному пути: на земле, не в полёте и не в воде, каждые STRIDE блоков — звук.
// Возвращает: null или { volume } — сыграть шаг этой громкости.
export const STRIDE = 1.7;
export class StepTracker {
  constructor() {
    this.dist = STRIDE * 0.6; // первый шаг — вскоре после начала движения
  }

  update(distance, { onGround, flying, inWater, sneaking }) {
    if (!onGround || flying || inWater || !(distance > 0)) {
      if (!onGround || flying || inWater) this.dist = STRIDE * 0.6;
      return null;
    }
    this.dist += distance;
    if (this.dist < STRIDE) return null;
    this.dist -= STRIDE;
    if (this.dist > STRIDE) this.dist = 0; // рывок (телепорт, откат) — один шаг, а не очередь
    return { volume: sneaking ? 0.35 : 1 };
  }
}
