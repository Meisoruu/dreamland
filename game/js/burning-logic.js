import { SURVIVAL } from './config.js';

export function createBurnState() {
  return { remaining: 0, contactTime: 0, damageTime: 0 };
}

// Контакт с пламенем наносит периодический урон и продлевает горение. Любая жидкость тушит его сразу.
export function stepBurn(state, dt, touching, wet, cfg = SURVIVAL.fire) {
  dt = Math.max(0, Number.isFinite(dt) ? dt : 0);
  const hits = [];
  const wasBurning = state.remaining > 0;
  state.remaining = Math.min(state.remaining, cfg.burnSeconds); // надел панцирь — пламя сразу гаснет
  if (wet) {
    state.remaining = state.contactTime = state.damageTime = 0;
    return { hits, burning: false, extinguished: wasBurning };
  }

  if (touching) {
    state.contactTime += dt;
    while (state.contactTime >= cfg.contactEvery) {
      state.contactTime -= cfg.contactEvery;
      hits.push(cfg.contactDamage);
      state.remaining = cfg.burnSeconds;
    }
  } else state.contactTime = 0;

  if (state.remaining > 0) {
    state.remaining = Math.max(0, state.remaining - dt);
    state.damageTime += dt;
    while (state.damageTime >= cfg.burnEvery && state.remaining > 0) {
      state.damageTime -= cfg.burnEvery;
      hits.push(cfg.burnDamage);
    }
    if (state.remaining === 0) state.damageTime = 0;
  }
  return { hits, burning: state.remaining > 0, extinguished: false };
}
