// Падение овец и врагов — по тем же правилам, что у игрока (player.js): высота считается от самой верхней точки до
// земли, вода обрывает падение, сено спасает. Без three и DOM: этим пользуется сервер.

import { liquidContainsPoint } from './blocks.js';
import { F } from './farm-data.js';
import { fallDamage } from './survival.js';

// Каждый шаг: m — { x, y, z, top }, ground — стоит на земле. Возвращает урон, если только что приземлился, иначе 0
export function landing(world, m, ground) {
  const get = (x, y, z) => world.get(x, y, z);
  if (m.top === undefined || liquidContainsPoint(get, m.x, m.y + 0.12, m.z)) {
    m.top = m.y;
    return 0;
  }
  if (!ground) {
    m.top = Math.max(m.top, m.y);
    return 0;
  }
  const n = fallDamage(m.top - m.y);
  m.top = m.y;
  return n && F[get(Math.floor(m.x), Math.floor(m.y - 0.1), Math.floor(m.z))]?.item !== 'hay' ? n : 0;
}
