// Дыхание под водой: чистая логика без DOM и three.js.
import { SURVIVAL } from './config.js';

const clamp = (value, min, max) => Math.max(min, Math.min(max, value));

export function createAir(cfg = SURVIVAL.air) {
  return { air: cfg.seconds, damageT: 0 };
}

export function airBubbles(state, cfg = SURVIVAL.air) {
  const fraction = clamp(state.air / cfg.seconds, 0, 1);
  if (fraction === 0) return 0;
  return Math.min(cfg.bubbles, Math.ceil(fraction * cfg.bubbles - 1e-9));
}

// state изменяется на месте; возвращает список урона по половинкам сердец.
export function stepAir(state, dt, submerged, cfg = SURVIVAL.air) {
  if (!(dt > 0)) return [];
  const damage = [];
  if (submerged) {
    const before = Math.max(0, state.air);
    state.air = Math.max(0, before - dt);
    const atZero = before > 0 ? Math.max(0, dt - before) : dt;
    if (state.air === 0) {
      state.damageT += atZero;
      while (state.damageT + 1e-9 >= cfg.every) {
        state.damageT = Math.max(0, state.damageT - cfg.every);
        damage.push({ cause: 'drown', amount: cfg.damage });
      }
    }
  } else {
    state.air = Math.min(cfg.seconds, Math.max(0, state.air) + dt * cfg.seconds / cfg.regain);
    state.damageT = 0;
  }
  return damage;
}
