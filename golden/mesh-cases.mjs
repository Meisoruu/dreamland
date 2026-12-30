// Чанки для эталона сборки. Тест на Rust читает этот же список из mesh-cases.json.
const NEW = [true, 3, true, 2];
const nature = (seed, cx, cz, features = NEW) => ({ world: [seed, ...features], at: [cx, cz] });
const mix = (seed, ground, height, density, ...blocks) => ({ mix: { seed, ground, height, density, blocks }, at: [seed % 7 - 3, 2 - seed % 5] });
const WATER = ['water', 'spring_water', 'water_falling', ...[1, 2, 3, 4, 5, 6, 7].map((n) => `water_flow_${n}`)];
export const CASES = {
  oak: nature(20, -14, -1), spruce: nature(20, 5, 16), birch: nature(20, 14, 0), acacia: nature(1234, 16, 2), willow: nature(20, 15, -5),
  snow: nature(20, 0, -12), ice: nature(20, 9, -10), swamp: nature(20, 15, -9), lily: nature(20, 11, 14),
  sea: nature(777, -4, 16), spring: nature(1234, 1, 13), beach: nature(20, -16, 4), red_sand: nature(1234, 10, -8), cactus: nature(777, -16, -16),
  mine: nature(1234, -8, 14), rails: nature(20, 6, -7), lava: nature(20, 12, 11), magma: nature(20, 1, 14),
  old1: nature(20, 0, 0, [false, 1, false, 1]), old3: nature(20, 3, -2, [true, 2, false, 1]), old5: nature(1234, -3, 5, [true, 3, true, 1]),
  // Все 310 блоков вперемешку: россыпью (видны все стороны) и плотно (все сочетания соседей)
  every_sparse: mix(1, 1, 14, 0.2, '*'), every_dense: mix(2, 0, 7, 0.75, '*'),
  edges: mix(3, 2, 2, 0.35, 'grass', 'sand', 'gravel', 'dirt', 'sand', 'grass', 'gravel'),
  water_mix: mix(4, 1, 14, 0.8, ...WATER, 'stone', 'sand', 'glass', 'ice', 'lily_pad'),
  lava_mix: mix(5, 1, 12, 0.7, 'lava', 'lava_run', 'lava_thin', 'lava_edge', 'lava_falling', 'lava', 'lava_falling', 'stone', 'magma', 'glass'),
  leaves: mix(6, 1, 16, 0.7, 'leaves', 'birch_leaves', 'spruce_leaves', 'acacia_leaves', 'willow_leaves', 'leaves', 'log', 'birch_leaves'),
  litter: mix(7, 3, 9, 0.06, 'grass', 'dirt', 'stone', 'gravel', 'mossy_stone', 'mud', 'snowy_grass', 'grass', 'leaves', 'podzol'),
};
