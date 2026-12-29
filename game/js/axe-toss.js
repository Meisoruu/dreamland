// Редкое доставание топора: персонаж вынимает его, подкидывает и ловит. Здесь только движение, без three.js.
export const TOSS_SECONDS = 1;
export const TOSS_DRAW = 0.36; // с: топор уже в руке к моменту броска

const THROW = 0.36;   // бросок
const CATCH = 0.8;    // поймал
const HEIGHT = 0.3;   // высота броска
const PALM = 0.05;    // где ладонь отпускает и ловит
const DIP = -0.09;    // проседает перед броском и под весом пойманного топора

const clamp = (v) => Math.max(0, Math.min(1, v));
const smooth = (v) => { v = clamp(v); return v * v * (3 - 2 * v); };

// Высота ладони: присела — толкнула вверх; поймала — просела — вернулась
function palm(t) {
  if (t < THROW - 0.1) return DIP * smooth((t - 0.1) / (THROW - 0.2));
  if (t < THROW) return DIP + (PALM - DIP) * ((t - THROW + 0.1) / 0.1) ** 2;
  if (t < CATCH) return PALM * (1 - smooth((t - THROW) / 0.16) * smooth((CATCH - t) / 0.12));
  if (t < CATCH + 0.07) return DIP + (PALM - DIP) * (1 - (t - CATCH) / 0.07) ** 2;
  return DIP * (1 - smooth((t - CATCH - 0.07) / (TOSS_SECONDS - CATCH - 0.07)));
}

// palm — высота ладони, lift — топор над ладонью, angle — поворот колесом перед собой, air — летит.
// За полёт ровно один оборот, поэтому рукоять возвращается в ладонь.
export function tossPose(t) {
  const hand = palm(t);
  const u = (t - THROW) / (CATCH - THROW);
  if (u >= 0 && u < 1) return { palm: hand, lift: PALM + 4 * HEIGHT * u * (1 - u) - hand, angle: 2 * Math.PI * u, air: true };
  const v = clamp((t - CATCH) / (TOSS_SECONDS - CATCH)); // в ладони топор ещё чуть доворачивается
  return { palm: hand, lift: 0, angle: u < 0 ? 0 : 0.3 * Math.sin(Math.PI * v) * (1 - v), air: false };
}
