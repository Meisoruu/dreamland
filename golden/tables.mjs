// Таблицы игры на JavaScript → golden/tables.json. Тест Rust сверяет с ними свои.
//   ELECTRON_RUN_AS_NODE=1 electron.exe golden/tables.mjs reference
import fs from 'node:fs';
import path from 'node:path';
import { pathToFileURL } from 'node:url';
const root = process.argv[2];
const use = (f) => import(pathToFileURL(path.resolve(root, 'game/js', f)).href);
const B = await use('blocks.js'), { HOME, variants } = await use('home-models.js'), farm = await use('farm-data.js');
const { EMIT, emitColor } = await use('emission.js'), atlas = await use('atlas.js'), items = await use('items.js');
const stations = await use('stations.js'), gear = await use('gear.js'), config = await use('config.js'), biomes = await use('biomes.js');
const list = (a) => Array.from(a, (v) => v ?? null);
const out = {
  tileNames: B.TILE_NAMES,
  blocks: B.BLOCKS,
  opaque: list(B.OPAQUE), solid: list(B.SOLID), cullSame: list(B.CULL_SAME), liquid: list(B.LIQUID), low: list(B.LOW), emit: list(EMIT),
  tileOf: list(B.TILE_OF), logKind: list(B.LOG_KIND), leafKind: list(B.LEAF_KIND), sandKind: list(B.SAND_KIND), soilKind: list(B.SOIL_KIND), tuft: list(B.TUFT),
  models: list(B.BOX_MODELS), home: list(HOME), variants: Object.fromEntries(Object.entries(variants).map(([k, v]) => [k, list(v)])),
  farm: list(farm.F), ids: farm.IDs, base: farm.base, crops: farm.crops, flowers: farm.flowers, goods: farm.goods, cook: farm.cook, fuels: farm.fuels, titles: farm.titles, farmRecipes: farm.recipes,
  placeable: [...B.PLACEABLE], hotbar: B.HOTBAR, falls: [...B.FALLS], roots: B.ROOTS, modelItems: [...B.MODEL_ITEMS], lavaIds: B.LAVA_IDS,
  liquidHeight: B.BLOCKS.map((b) => [B.liquidHeight(b.id), B.liquidHeight(b.id, B.WATER)]), lavaHeight: B.BLOCKS.map((b) => B.lavaHeight(b.id)),
  emitColor: B.BLOCKS.map((b) => emitColor(b.id)),
  edges: Object.fromEntries(Object.entries(atlas.EDGES).map(([k, v]) => [k, list(v)])), edgeTiles: atlas.EDGE_TILES,
  stripCorners: Object.fromEntries(Object.entries(atlas.STRIP_CORNERS).map(([k, v]) => [k, list(v)])),
  biome: biomes.BIOME, biomes: biomes.BIOMES,
  items: { ...items }, stations: { ...stations }, gear: { ...gear }, config: { ...config },
};
fs.writeFileSync(path.join(import.meta.dirname, 'tables.json'), JSON.stringify(out, (k, v) => (v instanceof Map ? Object.fromEntries(v) : v instanceof Set ? [...v] : typeof v === 'function' ? undefined : ArrayBuffer.isView(v) ? Array.from(v) : v)));
console.log('плиток', B.TILE_NAMES.length, 'блоков', B.BLOCKS.length, 'моделей', B.BOX_MODELS.filter(Boolean).length, 'items:', Object.keys(items).join(' '));
