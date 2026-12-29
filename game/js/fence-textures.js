// Собственные плитки забора: «вид сбоку» и «вид сверху». Точка рисунка — 1/16 блока, как у остальных блоков:
// каждый брусок показывает ровно то место плитки, где он стоит в блоке (blockUV в mesh-core.js).
// Столб — столбцы 6–9, перекладины — строки 2–3 и 9–10. Пустые места между ними никогда не видны: они
// закрашены цветом соседнего бруска, чтобы на рёбрах не проступала чужая точка.

const POST = [128, 93, 55];   // тёсаный столб: между корой и древесиной
const RAIL = [171, 133, 81];  // перекладина: в тон доскам
const GRAIN = [190, 154, 98]; // срез
const NAIL = [62, 62, 66];

const tone = (c, k) => [...c.map((v) => Math.max(0, Math.min(255, Math.round(v * k)))), 255];
const clamp = (v, lo, hi) => Math.max(lo, Math.min(hi, v));

// Волокна вдоль бруска: короткие светлые и тёмные штрихи по 2–5 точек, у каждой линии свои
function fibres(rand, lines) {
  return Array.from({ length: lines }, () => {
    const row = [];
    while (row.length < 16) {
      const k = 0.93 + rand() * 0.15;
      for (let n = 2 + Math.floor(rand() * 4); n > 0; n--) row.push(k);
    }
    return row;
  });
}

export const fencePainters = {
  fence_side: (rand) => {
    const post = fibres(rand, 4), rail = fibres(rand, 4);
    const bevel = [1.13, 1.02, 0.95, 0.77]; // грани столба: свет слева, тень справа
    const marks = new Map([['8,5', 0.68], ['8,6', 0.6], ['7,6', 0.8], ['7,11', 0.76], ['7,12', 0.7], ['7,13', 0.8]]); // сучок и трещина
    return (x, y) => {
      if (x >= 6 && x <= 9) {
        const end = y === 0 ? 1.24 : y === 1 ? 0.86 : y === 14 ? 0.86 : y === 15 ? 0.7 : 1; // стёсанный верх, сырой низ
        return tone(POST, post[x - 6][y] * bevel[x - 6] * end * (marks.get(`${x},${y}`) ?? 1));
      }
      const upper = y < 6, row = clamp(y, upper ? 2 : 9, upper ? 3 : 10), top = row === 2 || row === 9;
      if (top && (x === 4 || x === 11)) return tone(NAIL, 1);
      const shadow = x === 5 || x === 10 ? 0.72 : 1; // тень у столба
      return tone(RAIL, rail[(upper ? 0 : 2) + (top ? 0 : 1)][x] * (top ? 1.08 : 0.79) * shadow);
    };
  },
  fence_top: (rand) => {
    const rail = fibres(rand, 4);
    return (x, y) => {
      if (x >= 6 && x <= 9 && y >= 6 && y <= 9) {
        const rim = x === 6 || x === 9 || y === 6 || y === 9;
        const heart = x === 8 && y === 7;
        return tone(GRAIN, (rim ? 0.8 : heart ? 0.66 : 1.04) + rand() * 0.06);
      }
      const across = Math.abs(x - 7.5) > Math.abs(y - 7.5); // перекладина идёт поперёк плитки или вдоль
      const along = across ? x : y, line = clamp(across ? y : x, 7, 8) - 7;
      return tone(RAIL, rail[(across ? 0 : 2) + line][along] * (line ? 0.97 : 1.05) * (along === 5 || along === 10 ? 0.78 : 1));
    };
  },
};
