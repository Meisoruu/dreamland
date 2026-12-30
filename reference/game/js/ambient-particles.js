import { LAND, LEAF_KIND, TUFT, SOLID, isLiquid } from './blocks.js';
import { Particles } from './particles.js';

const clamp = n => Math.max(0, Math.min(1, n));

export class AmbientParticles extends Particles {
  constructor(scene, patch, world) {
    super({ scene, patch, max: 160 });
    this.world = world;
    this.credit = 0;
    this.blocked = (x, y, z) => {
      const b = world.getBlock(x, y, z);
      return b < 0 || SOLID[b] || isLiquid(b);
    };
  }

  tick(dt, camera, lightAt, phase, rain, under, wind, mobile) {
    this.setWind(wind?.[0] ?? 0, wind?.[1] ?? 0);
    if (!under) {
      const sun = Math.sin(phase * Math.PI * 2);
      const pollen = clamp((sun - 0.06) * 4) * (1 - rain) ** 2;
      const flies = clamp((0.06 - sun) * 6) * (1 - rain);
      this.credit += Math.min(dt, 0.15) * (mobile ? 11 : 23);
      while (this.credit >= 1) {
        this.credit--;
        // Часть точек оставляем за спиной, чтобы они уже были там при повороте.
        const angle = camera.rotation.y + (Math.random() - 0.5) * (Math.random() < 0.65 ? 1.75 : 2 * Math.PI);
        const r = 1.5 + Math.random() * 8;
        const { x, y, z } = camera.position;
        this.column(x - Math.sin(angle) * r, Math.floor(y), z - Math.cos(angle) * r, pollen, flies);
      }
    }
    this.update(dt, camera, lightAt, this.blocked);
  }

  column(x, y, z, pollen, flies) {
    const i = Math.floor(x), k = Math.floor(z);
    let canopy = false;
    for (let h = y + 10; h >= y - 6; h--) {
      const b = this.world.getBlock(i, h, k);
      if (b < 0) return;
      if (LEAF_KIND[b]) {
        canopy = true;
        continue;
      }
      if (canopy && !SOLID[b] && !isLiquid(b) && this.world.getLight(i, h, k) >= 4 && Math.random() < 0.4) {
        this.emit('leaf', x, h + 0.94, z);
        return;
      }
      canopy = false;
      if (TUFT[b] && b !== LAND.snowy_grass && this.world.getLight(i, h + 1, k) >= 7) {
        const height = h + 1.25 + Math.random() * 1.9;
        const roll = Math.random();
        if (roll < pollen * 0.78) this.emit('pollen', x, height, z);
        else if (roll < flies * 0.44) this.emit('firefly', x, height, z);
        return;
      }
      if (SOLID[b] || isLiquid(b)) return;
    }
  }
}
