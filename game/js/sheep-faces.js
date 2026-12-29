// Выражения морды овцы — пиксель-арт данными (без three.js и canvas): имена, по которым лицо ходит по сети,
// и картинки 24×20 (вдвое мельче пикселя модели — иначе не влезают круглые глаза и язык набок).
// Стиль — по листу «Мимика» концепта (docs/sheep-concept-faces.png): тёмные глаза, маленький нос «трапецией»,
// рот «:3», розовый язык набок.
//
// Лицо собирается из глаза (5×5, правый — зеркальная копия левого), рта с носом (16×10) и мелочей (брови,
// румянец, травинка). Чтобы добавить лицо — допишите его в FACE_NAMES (в конец: номер = имя в сети) и в FACES.

// Номер в этом списке и есть «имя» лица в сети. Порядок первых шести совпадает с прежним (обычная, довольная,
// удивлённая, сонная, испуганная, удар), новые — в конце.
export const FACE_NAMES = ['base', 'happy', 'surprised', 'sleepy', 'scared', 'knocked', 'wink', 'yawn', 'blink'];
export const FACE_INDEX = Object.fromEntries(FACE_NAMES.map((n, i) => [n, i]));
export const FACE_TEX = { w: 24, h: 20 };

// Цвета: . — кожа морды, E — глаз, W — белок, N — нос и рот, O — открытый рот внутри, T/t — язык и его тень,
// G/g — травинка, P — румянец, B — бровь
export const FACE_COLORS = {
  '.': [246, 240, 232], E: [43, 36, 34], W: [255, 255, 255], N: [86, 62, 60], O: [120, 52, 58],
  T: [226, 116, 136], t: [196, 92, 112], G: [104, 178, 64], g: [70, 132, 44], P: [240, 196, 196], B: [120, 98, 92],
};

// Глаза 5×5 — левый глаз (столбцы 3–7 лица, строки 5–9); правый — зеркально (столбцы 16–20)
const EYES = {
  half: ['.....', '.....', 'EEEEE', '.EEE.', '.....'],        // полуприкрыт: веко ровной линией сверху
  closed: ['.....', '.....', '.....', 'EEEEE', '.....'],      // моргнул: веко опустилось на строку
  arc: ['.....', '.EEE.', 'E...E', '.....', '.....'],         // закрыт дугой — довольный
  dash: ['.....', '.....', '.....', '.....', 'EEEEE'],        // чёрточка пониже — сонный
  dot: ['.....', '.....', '..EE.', '..EE.', '.....'],         // точка — удивлённый
  open: ['.....', '.EEW.', '.EEE.', '.EEE.', '.....'],        // открытый с бликом — подмигивает этим
  cross: ['E...E', '.E.E.', '..E..', '.E.E.', 'E...E'],       // крестик — получила удар
  round: ['.EEE.', 'EWWWE', 'EWEWE', 'EWWWE', '.EEE.'],       // круглый с точкой зрачка — испуг
  squeeze: ['.....', 'EE...', '..EEE', 'EE...', '.....'],     // зажмурилась «> <» — зевает
};

// Рот с носом 16×10 (столбцы 4–19 лица, строки 10–19)
const MOUTHS = {
  // «:3» и язык набок
  tongue: [
    '................', '......NNNN......', '.......NN.......', '.......NN.......', '.....NN..NN.....',
    '.....TTT........', '.....TTt........', '......Tt........', '................', '................'],
  // тот же рот, язык в другую сторону (подмигивает)
  tongueR: [
    '................', '......NNNN......', '.......NN.......', '.......NN.......', '.....NN..NN.....',
    '........TTT.....', '........tTT.....', '........tT......', '................', '................'],
  // улыбка с травинкой поперёк
  grass: [
    '................', '......NNNN......', '.......NN.......', '.......NN.......', '..g..N....N..g..',
    '...GGGNNNNGGG...', '..G...g..g...G..', '................', '................', '................'],
  // маленький спокойный рот
  calm: [
    '................', '......NNNN......', '.......NN.......', '................', '......NNNN......',
    '................', '................', '................', '................', '................'],
  // открытый «о» с языком внутри
  open: [
    '................', '......NNNN......', '.......NN.......', '......NNNN......', '.....NOOOON.....',
    '.....NOTTON.....', '......NNNN......', '................', '................', '................'],
  // ровный рот и длинный язык набок
  hang: [
    '................', '......NNNN......', '.......NN.......', '.......NN.......', '.....NNNNNN.....',
    '.........TTT....', '.........TTt....', '.........TTt....', '..........t.....', '................'],
  // зевок: рот во всю ширину, нос повыше
  yawn: [
    '......NNNN......', '.......NN.......', '.....NNNNNN.....', '....NOOOOOON....', '....NOOOOOON....',
    '....NOOOOOON....', '....NOTTTTON....', '.....NTTTTN.....', '......NNNN......', '................'],
  // приоткрытый испуганный рот
  gasp: [
    '................', '......NNNN......', '.......NN.......', '................', '......NNNN......',
    '.....NOOOON.....', '......NNNN......', '................', '................', '................'],
};

// Мелочи: [столбец, строка, цвет] — для левой половины; mirror: true — и зеркально справа
const BLUSH = { px: [[2, 11, 'P'], [3, 11, 'P'], [2, 12, 'P'], [3, 12, 'P']], mirror: true };
const WORRY = { px: [[6, 3, 'B'], [7, 3, 'B'], [4, 4, 'B'], [5, 4, 'B']], mirror: true };    // брови «домиком»
const RAISED = { px: [[4, 3, 'B'], [5, 3, 'B'], [6, 3, 'B']], mirror: true };               // брови вверх

export const FACES = {
  base: { eyes: ['half'], mouth: 'tongue' },
  happy: { eyes: ['arc'], mouth: 'grass', extra: [BLUSH] },
  surprised: { eyes: ['dot'], mouth: 'open', extra: [RAISED] },
  sleepy: { eyes: ['dash'], mouth: 'calm' },
  scared: { eyes: ['round'], mouth: 'gasp', extra: [WORRY] },
  knocked: { eyes: ['cross'], mouth: 'hang' },
  wink: { eyes: ['arc', 'open'], mouth: 'tongueR', extra: [BLUSH] },
  yawn: { eyes: ['squeeze'], mouth: 'yawn' },
  blink: { eyes: ['closed'], mouth: 'tongue' }, // как base, только глаза закрыты — моргание без скачка
};

// Картинка лица: массив FACE_TEX.h строк по FACE_TEX.w символов (символы — ключи FACE_COLORS)
export function faceGrid(name) {
  const f = FACES[name] ?? FACES.base;
  const g = Array.from({ length: FACE_TEX.h }, () => Array(FACE_TEX.w).fill('.'));
  const put = (x, y, ch) => { if (ch !== '.' && x >= 0 && y >= 0 && x < FACE_TEX.w && y < FACE_TEX.h) g[y][x] = ch; };
  const mirrorX = (x) => FACE_TEX.w - 1 - x;
  const [left, right = left] = f.eyes;
  EYES[left].forEach((row, y) => [...row].forEach((ch, x) => put(3 + x, 5 + y, ch)));
  EYES[right].forEach((row, y) => [...row].forEach((ch, x) => put(mirrorX(3 + x), 5 + y, ch)));
  MOUTHS[f.mouth].forEach((row, y) => [...row].forEach((ch, x) => put(4 + x, 10 + y, ch)));
  for (const e of f.extra ?? []) {
    for (const [x, y, ch] of e.px) {
      put(x, y, ch);
      if (e.mirror) put(mirrorX(x), y, ch);
    }
  }
  return g.map((r) => r.join(''));
}

// Текстура лиц: ячейки CELL×CELL в сетке COLS×COLS (квадрат степени двойки — для mip-уровней), лицо — в середине
// ячейки, поля — цветом кожи (на дальних mip-уровнях соседние лица не просвечивают)
export const FACE_ATLAS = { cell: 32, cols: 4, size: 128, x: 4, y: 6 };
// Ячейка лица n: левый верхний угол в текстуре
export const faceCell = (n) => [(n % FACE_ATLAS.cols) * FACE_ATLAS.cell, Math.floor(n / FACE_ATLAS.cols) * FACE_ATLAS.cell];

// Моргание и ручная подмена: что показать сейчас. st — овца на экране:
// { shownBy: номер от сервера, override: номер или null, overrideT: сколько ещё секунд (Infinity — пока не снимут),
//   evFace, evFaceT: лицо от события клипа и сколько ещё секунд, sleep: 0…1, blinkT: до моргания,
//   blinkLeft: сколько ещё моргать }. Меняет таймеры в st, возвращает номер лица.
// Порядок: ручная подмена (setFace, F7) > событие клипа > от сервера; моргание — только поверх обычного лица
export const BLINK = { min: 3, max: 6, dur: 0.12 };
export function faceToShow(st, dt, rnd = Math.random) {
  if (st.override != null) {
    st.overrideT -= dt;
    if (st.overrideT <= 0) st.override = null;
  }
  if (st.evFaceT > 0) st.evFaceT -= dt;
  const face = st.override ?? (st.evFaceT > 0 ? st.evFace : null) ?? st.shownBy ?? 0;
  // Моргаем только в спокойном состоянии (обычное лицо, не спит)
  if (face !== FACE_INDEX.base || (st.sleep ?? 0) > 0.5) {
    st.blinkLeft = 0;
    return face;
  }
  if (st.blinkT === undefined) st.blinkT = BLINK.min + rnd() * (BLINK.max - BLINK.min);
  if (st.blinkLeft > 0) {
    st.blinkLeft -= dt;
    if (st.blinkLeft > 0) return FACE_INDEX.blink;
  }
  st.blinkT -= dt;
  if (st.blinkT <= 0) {
    st.blinkT = BLINK.min + rnd() * (BLINK.max - BLINK.min);
    st.blinkLeft = BLINK.dur - dt; // этот кадр уже показывает моргание
    return FACE_INDEX.blink;
  }
  return face;
}
