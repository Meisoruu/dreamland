// Снаряжение: четыре ячейки — голова, тело, ноги, ступни. Это не броня с процентами защиты: каждая вещь меняет
// то, что умеет игрок. Чистая логика для клиента и сервера (без three и DOM); все числа — здесь.
//
// at — номер ячейки (0 — голова … 3 — ступни); hint — что даёт (подпись в игре); needs — рецепт верстака;
// sound — звук, когда надели. Дальше — сами умения, чего нет — то обычное:
//   light, color — светит: уровень света (факел — 12) и оттенок;
//   sight — во сколько раз ближе враги замечают;   noise — во сколько раз ближе слышат бег и прыжки;
//   speed — во сколько раз быстрее шаг и бег;      armor — доля урона, которая проходит (врагов и игроков);
//   push — доля отбрасывания;                      fireproof — не горит, костёр не жжёт, лава жжёт реже;
//   pockets — открыты ячейки карманов.

export const WORN_NAMES = ['Голова', 'Тело', 'Ноги', 'Ступни'];
export const POCKETS = 9;

export const GEAR = {
  miner_helmet: {
    title: 'Шахтёрская каска', at: 0, hint: 'Светит как факел, рука свободна',
    light: 12, color: [0.78, 0.94, 1], sound: 'place:stone',
    needs: [['copper_ingot', 4], ['lantern', 1], ['glass', 1]],
  },
  pelt_cloak: {
    title: 'Плащ из шкур', at: 1, hint: 'Враги замечают вас почти вдвое ближе',
    sight: 0.55, sound: 'place:wool',
    needs: [['pelt', 4], ['leather', 2]],
  },
  obsidian_plate: {
    title: 'Обсидиановый панцирь', at: 1, hint: 'Удары вдвое слабее, огонь не жжёт, но вы медленнее',
    armor: 0.5, push: 0.5, fireproof: true, speed: 0.85, sound: 'place:stone',
    needs: [['obsidian', 6], ['leather', 3]],
  },
  pocket_pants: {
    title: 'Штаны с карманами', at: 2, hint: 'Ещё девять ячеек для вещей',
    pockets: true, sound: 'place:wool',
    needs: [['leather', 6]],
  },
  feather_boots: {
    title: 'Сапоги с перьями', at: 3, hint: 'Бег и шаг быстрее, враги хуже вас слышат',
    speed: 1.15, noise: 0.5, sound: 'place:wool',
    needs: [['feather', 6], ['leather', 3]],
  },
};
export const isGear = (id) => typeof id === 'string' && Object.hasOwn(GEAR, id);

// Рецепты для верстака (config.js собирает их вместе с остальными)
export const gearRecipes = Object.entries(GEAR).map(([id, g]) => ({ id, station: 'workbench', title: g.title, out: { id, n: 1 }, needs: g.needs }));

// Что дают вместе надетые вещи worn — [голова, тело, ноги, ступни], id или null
const NOTHING = Object.freeze({ light: null, sight: 1, noise: 1, speed: 1, armor: 1, push: 1, fireproof: false, pockets: false });
const cache = new Map();
export function abilities(worn) {
  const key = worn.map((id) => id ?? '').join();
  if (key === ',,,') return NOTHING;
  if (!cache.has(key)) {
    const sum = { ...NOTHING };
    for (const id of worn) {
      const g = isGear(id) ? GEAR[id] : null;
      if (!g) continue;
      for (const k of ['sight', 'noise', 'speed', 'armor', 'push']) sum[k] *= g[k] ?? 1;
      if (g.light) sum.light = id;
      sum.fireproof ||= !!g.fireproof;
      sum.pockets ||= !!g.pockets;
    }
    cache.set(key, Object.freeze(sum));
  }
  return cache.get(key);
}

// Список надетого из сети: четыре места, на каждом — своя вещь или null
export const cleanWorn = (raw) => WORN_NAMES.map((_, k) => (Array.isArray(raw) && isGear(raw[k]) && GEAR[raw[k]].at === k ? raw[k] : null));

// Урон после панциря: половинками сердца, хотя бы одна проходит всегда
export const softened = (amount, able) => (able.armor === 1 ? amount : Math.max(1, Math.ceil(amount * able.armor)));

// Правила горения: в панцире игрок не загорается, а лава жжёт втрое реже
export const fireRules = (able, cfg) => (able.fireproof ? { ...cfg, burnSeconds: 0, contactEvery: cfg.contactEvery * 3 } : cfg);
