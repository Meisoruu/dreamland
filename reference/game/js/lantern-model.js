// Погасший фонарь: висит на кольце под блоком. Каркас — потемневшая бронза, за закопчённым стеклом — огарок
// с чёрным фитилём. Точка рисунка — 1/16 блока (blockUV в mesh-core.js), поэтому обе плитки нарисованы «на месте».

export const lanternBoxes = [
  [7, 13, 7, 9, 16, 9], // кольцо
  [6, 12, 6, 10, 13, 10], // шапка
  [4, 11, 4, 12, 12, 12], // крышка
  [5, 5, 5, 11, 11, 11], // стекло
  ...[[4, 4], [11, 4], [4, 11], [11, 11]].map(([x, z]) => [x, 5, z, x + 1, 11, z + 1]), // стойки
  [4, 3, 4, 12, 5, 12], // дно
];

const BRONZE = [138, 101, 58];
const PATINA = [84, 122, 104];
const SOOT = [47, 52, 58];
const WAX = [196, 184, 150];
const tone = (c, k) => [...c.map((v) => Math.max(0, Math.min(255, Math.round(v * k)))), 255];

function metal(rand) {
  const spots = Array.from({ length: 256 }, () => [rand() < 0.13, 0.92 + rand() * 0.16]);
  return (x, y, k) => {
    const [green, n] = spots[y * 16 + x];
    return tone(green ? PATINA : BRONZE, k * n);
  };
}

export const lanternPainters = {
  lantern: (rand) => {
    const frame = metal(rand);
    return (x, y) => {
      if (y < 3) return frame(x, y, y === 1 ? 0.7 : 1); // звенья
      if (y === 3) return frame(x, y, 1.2);
      if (y === 4) return frame(x, y, 0.95);
      if (y >= 11) return frame(x, y, y === 11 ? 1.18 : 0.72);
      if (x <= 4 || x >= 11) return frame(x, y, 1.05);
      if (x === 7 || x === 8) {
        if (y === 7 && x === 8) return tone(SOOT, 0.3); // фитиль
        if (y >= 8) return tone(WAX, (x === 7 ? 1 : 0.8) * (y === 8 ? 1.06 : 0.9));
      }
      if (x + y === 12 || (x + y === 13 && y < 7)) return tone(SOOT, 2.1); // блик
      return tone(SOOT, (y === 5 ? 0.62 : y === 10 ? 0.78 : 1) * (0.94 + ((x * 7 + y * 5) % 4) * 0.04)); // копоть сверху
    };
  },
  lantern_top: (rand) => {
    const frame = metal(rand);
    return (x, y) => {
      const r = Math.max(Math.abs(x - 7.5), Math.abs(y - 7.5));
      return frame(x, y, r > 3 ? 1.2 : r > 2 ? 0.86 : r > 1 ? 1.12 : 0.75);
    };
  },
};
