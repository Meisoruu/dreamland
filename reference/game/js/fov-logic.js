import { SPRINT_FOV, SPEED } from './config.js';

export function sprintFovTarget({ baseFov = 75, speed = SPEED.walk, walk = SPEED.walk, effect = 1, config = SPRINT_FOV } = {}) {
  const ratio = Math.max(1, speed / Math.max(0.001, walk));
  const scale = Math.min(config.max, 1 + config.k * (ratio - 1));
  const amount = Math.max(0, Math.min(1, effect));
  return baseFov * (1 + (scale - 1) * amount);
}

export function smoothFov(current, target, dt, seconds = SPRINT_FOV.smoothing) {
  if (!(dt > 0) || !(seconds > 0)) return current;
  return current + (target - current) * (1 - Math.exp(-dt / seconds));
}
