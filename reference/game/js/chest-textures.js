// Собственные плитки сундука. Точка рисунка — 1/16 блока: брусок показывает то место плитки, где он стоит
// в блоке (blockUV в mesh-core.js). Рама, доски и щель под крышкой нарисованы — на модели их нет.
// Сундук занимает столбцы 1–14; сбоку крышка — строки 2–6, ящик — 7–15.

const FRAME = [98, 63, 36]; // рама: тёмный орех
const BOARD = [178, 124, 66]; // доски: светлее и теплее обычных
const INSIDE = [84, 56, 35];
const BRASS = [226, 170, 72];

const tone = (c, k) => [...c.map((v) => Math.max(0, Math.min(255, Math.round(v * k)))), 255];

// Волокна: вдоль каждой из 16 линий — штрихи по 3–6 точек
function fibres(rand) {
  return Array.from({ length: 16 }, () => {
    const row = [];
    while (row.length < 16) {
      const k = 0.94 + rand() * 0.12;
      for (let n = 3 + Math.floor(rand() * 4); n > 0; n--) row.push(k);
    }
    return row;
  });
}

function side(rand) {
  const grain = fibres(rand);
  const rows = { 2: 1.28, 6: 0.8, 7: 1.16, 15: 0.72 }; // рама: верх и низ крышки, верх и низ ящика
  const boards = { 3: 0.84, 4: 1.06, 5: 0.97, 8: 0.82, 9: 1.08, 10: 0.98, 11: 0.76, 12: 1.06, 13: 1, 14: 0.9 };
  return (x, y) => {
    y = Math.max(2, y);
    if (rows[y]) return tone(FRAME, rows[y] * grain[y][x]);
    if (x <= 2 || x >= 13) return tone(FRAME, (x <= 1 || x === 13 ? 1.14 : 0.9) * grain[x][y]);
    return tone(BOARD, boards[y] * grain[y][x] * (x === 3 ? 0.88 : 1));
  };
}

function top(rand, turned) {
  const grain = fibres(rand);
  return (x, y) => {
    if (turned) [x, y] = [y, x]; // доски всегда идут вдоль крышки, как бы сундук ни стоял
    if (y <= 1 || y >= 14) return tone(FRAME, (y <= 1 ? 1.24 : 1.1) * grain[y][x]);
    if (x <= 2 || x >= 13) return tone(FRAME, (x <= 1 || x === 13 ? 1.18 : 1) * grain[x][y]);
    const row = (y - 2) % 4; // три доски по четыре точки, между ними щель
    return tone(BOARD, [1.1, 1.03, 1, 0.8][row] * grain[y][x]);
  };
}

export const chestPainters = {
  chest_side: side,
  chest_top: (rand) => top(rand, false),
  chest_top_turned: (rand) => top(rand, true),
  // Внутри: кромка стенок светлая, дальше тёмное дерево
  chest_inner: (rand) => {
    const grain = fibres(rand);
    return (x, y) => {
      if (x <= 1 || x >= 14 || y <= 1 || y >= 14) return tone(FRAME, 1.3 * grain[y][x]);
      return tone(INSIDE, (y % 4 === 1 ? 0.78 : 1) * grain[y][x]);
    };
  },
  // Замок: латунная застёжка 2×4
  chest_lock: () => (x, y) => tone(BRASS, (y <= 5 ? 1.14 : y >= 8 ? 0.7 : 1) * (x === 8 ? 0.92 : 1)),
};
