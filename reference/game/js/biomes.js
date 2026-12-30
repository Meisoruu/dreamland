// Биомы: номер, название и чем место отличается в игре. Номера 0–5 — прежние (старые миры), новые — в конец.
//   woods — чаща: свои ночные враги;      songs — днём поют птицы, ночью сверчки;
//   cold — вместо дождя идёт снег;        dry — пить хочется чаще.

export const BIOME = {
  OCEAN: 0, BEACH: 1, PLAINS: 2, FOREST: 3, DESERT: 4, HILLS: 5,
  SNOW: 6, SNOW_FOREST: 7, TAIGA: 8, BIRCH: 9, MEADOW: 10, SWAMP: 11, SAVANNA: 12, RED_DESERT: 13, LAKE: 14, SNOW_HILLS: 15,
};

export const BIOMES = [
  { name: 'Океан' },
  { name: 'Пляж' },
  { name: 'Равнины', songs: true },
  { name: 'Лес', songs: true, woods: true },
  { name: 'Пустыня', dry: true },
  { name: 'Холмы' },
  { name: 'Снежная равнина', cold: true },
  { name: 'Снежный лес', cold: true, woods: true },
  { name: 'Тайга', songs: true, woods: true },
  { name: 'Берёзовая роща', songs: true, woods: true },
  { name: 'Цветущий луг', songs: true },
  { name: 'Болото', songs: true, woods: true },
  { name: 'Саванна', songs: true },
  { name: 'Красная пустыня', dry: true },
  { name: 'Озеро', songs: true },
  { name: 'Снежные горы', cold: true },
];
export const BIOME_NAMES = BIOMES.map((b) => b.name);
