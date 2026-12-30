// Оси локальной модели: игрок смотрит на север, петля двери со стороны +Z.
export const DIR = [
  [0, -1],
  [1, 0],
  [0, 1],
  [-1, 0],
];
export const HOME = [];
export const variants = {};
export const variant = (item, d = 0, state = 0) => variants[item]?.[state * 4 + d];
export const rotateXZ = (x, z, d) =>
  [
    [x, z],
    [16 - z, x],
    [16 - x, 16 - z],
    [z, 16 - x],
  ][d];
// Боковые грани по кругу (запад, юг, восток, север): при повороте детали на d её плитки сдвигаются по этому кругу
const AROUND = [0, 5, 1, 4];
const turned = (faces, d) => faces.map((name, f) => (f === 2 || f === 3 ? name : faces[AROUND[(AROUND.indexOf(f) + d) % 4]]));
export function installHomes(blocks, tile, models, def) {
  // faces — свои плитки по граням (−X, +X, −Y, +Y, −Z, +Z) в масштабе блока; иначе плитка из детали на весь брусок.
  // У детали вместо одной плитки могут быть свои шесть. from — угол места на этих плитках, откуда брусок берёт рисунок; без него — там же, где он стоит в блоке.
  function register(item, title, d, state, parts, props = {}, faces = null) {
    const id = blocks.length;
    if (id >= 256) throw Error('Исчерпана палитра');
    (variants[item] ??= [])[state * 4 + d] = id;
    def(id, state || d ? item + '_' + state + '_' + d : item, title, 'cutout', (faces ?? [parts[0][6]].flat())[0]);
    HOME[id] = { item, d, state, ...props };
    models[id] = parts.map(([x, y, z, X, Y, Z, t, motion, from = [x, y, z]]) => {
      const own = Array.isArray(t) ? turned(t, d) : faces;
      const a = rotateXZ(x, z, d),
        b = rotateXZ(X, Z, d),
        c = rotateXZ(from[0], from[2], d);
      return {
        box: [Math.min(a[0], b[0]), y, Math.min(a[1], b[1]), Math.max(a[0], b[0]), Y, Math.max(a[1], b[1])],
        tiles: own ? own.map((name) => tile[name]) : Array(6).fill(tile[t]),
        motion,
        blockUV: own && [c[0] - a[0], from[1] - y, c[1] - a[1]],
      };
    });
  }
  const oak = 'oak',
    iron = 'iron',
    wood = 'planks',
    gold = 'brass',
    fence = ['fence_side', 'fence_side', 'fence_top', 'fence_top', 'fence_side', 'fence_side'];
  for (let d = 0; d < 4; d++) {
    // Сундук: ящик из дна и четырёх стенок, крышка и замок (рама и доски — на плитках, chest-textures.js)
    const side = 'chest_side',
      inner = 'chest_inner',
      lid = d % 2 ? 'chest_top_turned' : 'chest_top';
    // Стенка: наружу — доски, внутрь (грань k) — тёмное дерево
    const wall = (k) => [side, side, inner, inner, side, side].map((name, f) => (f === k ? inner : name));
    register('chest', 'Сундук', d, 0, [
      [1, 0, 1, 15, 2, 15, wall()],
      [1, 2, 1, 15, 9, 2, wall(5)],
      [1, 2, 14, 15, 9, 15, wall(4)],
      [1, 2, 2, 2, 9, 14, wall(1)],
      [14, 2, 2, 15, 9, 14, wall(0)],
      [1, 9, 1, 15, 14, 15, [side, side, inner, lid, side, side], 1],
      [7, 7, 15, 9, 11, 16, Array(6).fill('chest_lock'), 1],
    ]);
    for (let state = 0; state < 8; state++) {
      const upper = !!(state & 1),
        right = !!(state & 2),
        open = !!(state & 4);
      const panel = [
        [0, 0, 12, 2, 16, 15, oak],
        [14, 0, 12, 16, 16, 15, oak],
        [0, 3, 15, 3, 5, 16, iron],
      ];
      if (upper)
        panel.push(
          [2, 0, 12, 14, 3, 15, wood],
          [2, 13, 12, 14, 16, 15, wood],
          [7.5, 3, 13, 8.5, 13, 14, oak],
          [2, 7, 13, 14, 8, 14, oak],
        );
      else
        panel.push(
          [2, 0, 12, 14, 16, 15, wood],
          [2, 1, 15, 14, 3, 16, oak],
          [2, 12, 15, 14, 14, 16, oak],
          [12, 13, 11, 14, 15, 16, gold],
        );
      const swing = ([x, y, z, X, Y, Z, t]) => {
        if (open) [x, z, X, Z] = [z - 11, 16 - X, Z - 11, 16 - x];
        return right ? [16 - X, y, z, 16 - x, Y, Z, t, 1] : [x, y, z, X, Y, Z, t, 1];
      };
      register('door', 'Дубовая дверь', d, state, panel.map(part => swing(part.map(v => v === wood ? 'door_oak' : v))), { upper, right, open });
    }
    for (let head = 0; head < 2; head++) {
      let z = head ? 0 : 13;
      const bed = [
        [0, 3, 0, 16, 5, 16, oak],
        [1, 5, 0, 15, 7, 16, 'wool'],
        [0, 7, head ? 6 : 0, 16, 9, 16, 'bed_cover'],
        [1, 0, z, 4, 3, z + 3, wood],
        [12, 0, z, 15, 3, z + 3, wood],
      ];
      if (head) bed.push([0, 5, 0, 16, 10, 1, wood], [2, 7, 1, 14, 10, 6, 'bed_linen'], [0, 9, 6, 16, 9.3, 8, 'wool']);
      else bed.push([0, 9, 12, 16, 9.2, 13, gold]);
      register('bed', 'Кровать', d, head, bed, { head: !!head });
    }
    // Открытая створка уходит вдоль прохода.
    for (let state = 0; state < 3; state++) {
      const post = [7, 0, 6];
      const gate = [
        [0, 0, 6, 2, 16, 10, null, 0, post],
        [14, 0, 6, 16, 16, 10, null, 0, post],
      ];
      // Перекладины идут от столбика до крайней планки и ни на что не заходят: у наложенных деталей одной створки
      // общие грани не рисуются (дырка), а со столбиком они мерцали бы
      const [z, Z] = state === 1 ? [3, 6] : [10, 13];
      for (const y of [5, 12])
        if (state) {
          const from = [7, y, z];
          gate.push([0, y, z, 2, y + 2, Z, null, 1, from], [14, y, z, 16, y + 2, Z, null, 2, from]);
        } else gate.push([2, y, 7, 6, y + 2, 9, null, 1], [10, y, 7, 14, y + 2, 9, null, 2]);
      for (let k = 0; k < 2; k++) {
        const x = k ? 14 : 0,
          end = state === 1 ? 1 : 13;
        // На стыке створок тёмный край одной планки к светлому краю другой — видно, где калитка раскрывается
        gate.push(
          state
            ? [x, 4, end, x + 2, 15, end + 2, null, k + 1, [6, 4, 6]]
            : [6 + 2 * k, 4, 7, 8 + 2 * k, 15, 9, null, k + 1, [8 - 2 * k, 4, 7]],
        );
      }
      register('gate', 'Калитка', d, state, gate, { open: state !== 0, barrier: !state }, fence);
    }
    for (const mat of ['planks', 'stone']) {
      const prefix = mat === 'stone' ? 'stone' : 'wood';
      for (let up = 0; up < 2; up++) {
        const y = up * 8,
          h = 8 - y;
        const base = [0, y, 0, 16, y + 8, 16, mat];
        if (!d)
          for (let wet = 0; wet < 3; wet++)
            register(
              prefix + '_slab',
              prefix === 'stone' ? 'Каменный полублок' : 'Деревянный полублок',
              0,
              up + 2 * wet,
              [base],
              { up, slab: true, wet },
            );
        // прямая, два наружных и два внутренних угла
        for (let corner = 0; corner < 5; corner++) {
          const boxes = [base, [corner === 2 ? 8 : 0, h, 0, corner === 1 ? 8 : 16, h + 8, 8, mat]];
          if (corner >= 3) boxes.push([corner === 3 ? 0 : 8, h, 8, corner === 3 ? 8 : 16, h + 8, 16, mat]);
          register(
            prefix + '_stairs',
            prefix === 'stone' ? 'Каменные ступеньки' : 'Деревянные ступеньки',
            d,
            up + corner * 2,
            boxes,
            { up, stairs: true },
          );
        }
      }
    }
  }
  for (let mask = 0; mask < 16; mask++) {
    const parts = [[6, 0, 6, 10, 16, 10]];
    for (let i = 0; i < 4; i++)
      if (mask & (1 << i))
        for (const y of [5, 12])
          parts.push(
            [
              [7, y, 0, 9, y + 2, 6],
              [10, y, 7, 16, y + 2, 9],
              [7, y, 10, 9, y + 2, 16],
              [0, y, 7, 6, y + 2, 9],
            ][i],
          );
    register('fence', 'Забор', 0, mask, parts, { barrier: true }, fence);
  }
  for (let i = 0; i < 5; i++) {
    const wall = i > 0;
    const p = wall
      ? [
          [7, 2, 0, 9, 6, 2, oak],
          [7, 5, 2, 9, 9, 4, oak],
          [7, 8, 4, 9, 11, 6, oak],
        ]
      : [[7, 0, 7, 9, 10, 9, oak]];
    const z = wall ? 5 : 8;
    p.push(
      [6.5, 10, z - 1.5, 9.5, 12, z + 1.5, iron],
      [6, 12, z - 2, 10, 14, z + 2, 'ember', 1],
      [7, 14, z - 1, 9, 16, z + 1, 'flame', 2],
    );
    register('torch', 'Факел', wall ? i - 1 : 0, wall ? 1 : 0, p, { torch: true, wall });
  }
}
