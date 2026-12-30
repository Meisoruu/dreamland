// Типы блоков. Имя (name) передаётся по сети и хранится в сохранении мира.
import {farmPalette} from './farm-textures.js';
import {F,installFarm,base} from './farm-data.js';
import { HOME, installHomes, variants } from './home-models.js';
import { FEATURES } from './config.js';

export const AIR = 0;
export const GRASS = 1;
export const DIRT = 2;
export const STONE = 3;
export const SAND = 4;
export const GRAVEL = 5;
export const CACTUS = 6;
export const LOG = 7;
export const LEAVES = 8;
export const PLANKS = 9;
export const GLASS = 10;
export const WATER = 11;
export const BEDROCK = 12;
export const WOOL = 13;
// Выживание: вода, костёр, шахты (новые — только в конец: номера старых не меняются)
export const SPRING_WATER = 14; // родниковая вода: как обычная, но чистая
export const CAMPFIRE = 15;     // костёр (не горит); горение хранит сервер
export const CAMPFIRE_LIT = 16; // горящий костёр (при загрузке мира — снова не горит)
export const COAL_ORE = 17;
export const MOSSY_STONE = 18;  // мшистый камень: края родников
export const WATER_FLOW_1 = 19;
export const WATER_FLOW_2 = 20;
export const WATER_FLOW_3 = 21;
export const WATER_FLOW_4 = 22;
export const WATER_FLOW_5 = 23;
export const WATER_FLOW_6 = 24;
export const WATER_FLOW_7 = 25;
export const WATER_FLOW = [WATER_FLOW_1, WATER_FLOW_2, WATER_FLOW_3, WATER_FLOW_4, WATER_FLOW_5, WATER_FLOW_6, WATER_FLOW_7];
export const CAMPFIRE_WET = 26;
export const WORKBENCH = 27;
export const FURNACE = 28;

// Плитки текстурного атласа (порядок = номер плитки; новые — в конец)
import {palette,shapes} from './cave-blocks.js';
import {flowerPainters} from './flower-sprites.js';
import {fencePainters} from './fence-textures.js';
import {chestPainters} from './chest-textures.js';
import { campfireParts } from './campfire-model.js';
import { lanternBoxes } from './lantern-model.js';
import { landPainters } from './land-textures.js';
import { installLand, grounds } from './land-blocks.js';
import { EDGE_TILES } from './atlas.js';
export const TILE_NAMES = [
  'grass_top', 'grass_side', 'dirt', 'stone', 'sand', 'gravel', 'cactus_side', 'cactus_top',
  'log_side', 'log_top', 'leaves', 'planks', 'glass', 'water', 'bedrock', 'wool',
  'spring_water', 'campfire_top', 'campfire_side', 'campfire_lit_top', 'campfire_lit_side', 'coal_ore', 'mossy_stone',
  'campfire_wet_top', 'campfire_wet_side', 'workbench_top', 'workbench_side', 'furnace_front','oak','iron','brass','quilt','ember','flame',...Object.keys(farmPalette),...Object.keys(palette),...Object.keys(flowerPainters),'door_oak','bed_linen','bed_cover',
  ...Object.keys(fencePainters),...Object.keys(chestPainters),'lantern_top','campfire_log','campfire_end','campfire_wet_log','campfire_wet_end',
  ...Object.keys(landPainters),
  'oak_spray', 'birch_spray', 'acacia_spray', ...EDGE_TILES.map(edge => edge.name),
];
export const TILE = Object.fromEntries(TILE_NAMES.map((n, i) => [n, i]));

// kind: solid — непрозрачный куб; cutout — с прозрачными пикселями; water — полупрозрачная вода
export const BLOCKS = [];
function def(id, name, title, kind, top, side = top, bottom = top) {
  BLOCKS[id] = { id, name, title, kind, tiles: [TILE[top], TILE[side], TILE[bottom]] };
}

def(AIR, 'air', 'Воздух', 'air', 'dirt');
def(GRASS, 'grass', 'Трава', 'solid', 'grass_top', 'grass_side', 'dirt');
def(DIRT, 'dirt', 'Земля', 'solid', 'dirt');
def(STONE, 'stone', 'Камень', 'solid', 'stone');
def(SAND, 'sand', 'Песок', 'solid', 'sand');
def(GRAVEL, 'gravel', 'Гравий', 'solid', 'gravel');
def(CACTUS, 'cactus', 'Кактус', 'solid', 'cactus_top', 'cactus_side', 'cactus_top');
def(LOG, 'log', 'Дерево', 'solid', 'log_top', 'log_side', 'log_top');
def(LEAVES, 'leaves', 'Листва', 'cutout', 'leaves');
def(PLANKS, 'planks', 'Доски', 'solid', 'planks');
def(GLASS, 'glass', 'Стекло', 'cutout', 'glass');
def(WATER, 'water', 'Вода', 'water', 'water');
def(BEDROCK, 'bedrock', 'Коренная порода', 'solid', 'bedrock');
def(WOOL, 'wool', 'Шерсть', 'solid', 'wool');
def(SPRING_WATER, 'spring_water', 'Родниковая вода', 'water', 'spring_water');
def(CAMPFIRE, 'campfire', 'Костёр', 'cutout', 'campfire_top', 'campfire_side', 'log_top');
def(CAMPFIRE_LIT, 'campfire_lit', 'Горящий костёр', 'cutout', 'campfire_lit_top', 'campfire_lit_side', 'log_top');
def(COAL_ORE, 'coal_ore', 'Угольная руда', 'solid', 'coal_ore');
def(MOSSY_STONE, 'mossy_stone', 'Мшистый камень', 'solid', 'mossy_stone');
for (let i = 0; i < WATER_FLOW.length; i++) def(WATER_FLOW[i], `water_flow_${i + 1}`, `Текучая вода ${i + 1}`, 'water', 'water');
def(CAMPFIRE_WET, 'campfire_wet', 'Потухший мокрый костёр', 'cutout', 'campfire_wet_top', 'campfire_wet_side', 'log_top');
def(WORKBENCH, 'workbench', 'Верстак', 'solid', 'workbench_top', 'workbench_side', 'log_top');
def(FURNACE, 'furnace', 'Печь', 'solid', 'stone', 'furnace_front', 'stone');

export const BOX_MODELS = [];
installHomes(BLOCKS,TILE,BOX_MODELS,def);
installFarm(BLOCKS,TILE,BOX_MODELS,def);
export const WATER_FALLING = BLOCKS.length;
def(WATER_FALLING, 'water_falling', 'Падающая вода', 'water', 'water');
export const C={}
for(const [name,[title,,boxes]] of Object.entries(palette)){
 const id=C[name]=BLOCKS.length
 def(id,name,title,shapes[name]||name.startsWith('lava')?'cutout':'solid',name==='lava_edge'?'lava_thin':name==='lava_falling'?'lava':name)
 if(shapes[name])BOX_MODELS[id]=boxes.map(b=>({box:b.slice(0,6),tiles:Array(6).fill(TILE[b[6]??name])}))
}
// Корешки: свисают сверху (прежний блок), торчат снизу и из стен — опора по DIR. Новые номера — только в конец
export const ROOTS = [C.roots];
{
  const turn = [([x, y, z]) => [x, 16 - y, z], ([x, y, z]) => [x, z, 16 - y], ([x, y, z]) => [y, x, z], ([x, y, z]) => [x, z, y], ([x, y, z]) => [16 - y, x, z]];
  ['up', 'north', 'east', 'south', 'west'].forEach((side, i) => {
    const id = BLOCKS.length;
    ROOTS.push(id);
    def(id, `roots_${side}`, 'Корешки', 'cutout', 'roots');
    BOX_MODELS[id] = BOX_MODELS[C.roots].map(({ box, tiles }) => {
      const a = turn[i](box.slice(0, 3)), b = turn[i](box.slice(3));
      return { box: [...a.map((v, k) => Math.min(v, b[k])), ...a.map((v, k) => Math.max(v, b[k]))], tiles };
    });
  });
}
// Земли, деревья и растения биомов: имя → номер
export const LAND = installLand(BLOCKS, TILE, BOX_MODELS, def);
BOX_MODELS[C.lantern] = lanternBoxes.map((box) => ({ box, tiles: ['lantern', 'lantern', 'lantern_top', 'lantern_top', 'lantern', 'lantern'].map((t) => TILE[t]), blockUV: [0, 0, 0] }));
// Эти блоки на земле, в руке и на значке — своей моделью, а не кубиком
export const MODEL_ITEMS = new Set([...ROOTS, C.lantern, variants.torch[0], CAMPFIRE, CAMPFIRE_LIT, CAMPFIRE_WET]);
export const LAVA_FLOW = [C.lava_run, C.lava_thin, C.lava_edge];
export const LAVA_IDS = [C.lava, ...LAVA_FLOW, C.lava_falling];
export const isLava=id=>LAVA_IDS.includes(id);
export const lavaAmount=id=>id===C.lava||id===C.lava_falling?8:LAVA_FLOW.includes(id)?6-2*LAVA_FLOW.indexOf(id):0;
export const flowingLava=amount=>amount>0?LAVA_FLOW[Math.min(2,Math.max(0,(6-amount)/2))]:AIR;
export const lavaHeight=(id,above=AIR)=>isLava(above)?1:lavaAmount(id)/9;
// Быстрые таблицы свойств по id
export const OPAQUE = new Uint8Array(512);    // закрывает соседние грани и даёт затенение
export const SOLID = new Uint8Array(512);     // сквозь него нельзя пройти
export const CULL_SAME = new Uint8Array(512); // грань между двумя такими блоками не рисуем (стекло)
export const LIQUID = new Uint8Array(512);    // вода любого вида: в ней плавают, сквозь неё идёт луч прицела
export const LOW = new Float32Array(512);     // низкий блок: высота модели (доля блока); 0 — полный куб
export const TILE_OF = new Uint8Array(512 * 3);

for (const b of BLOCKS) {
  OPAQUE[b.id] = b.kind === 'solid' ? 1 : 0;
  SOLID[b.id] = HOME[b.id]?.torch||F[b.id]?.plant ? 0 : b.kind === 'solid' || b.kind === 'cutout' ? 1 : 0;
  LIQUID[b.id] = b.kind === 'water' ? 1 : 0;
  TILE_OF.set(b.tiles, b.id * 3);
}
for(const id of [C.web,C.pick,...ROOTS,C.rail,C.rail_x,C.lantern,C.lava,C.lava_run,C.lava_thin])SOLID[id]=0
for(const id of LAVA_IDS){SOLID[id]=0;CULL_SAME[id]=1;LOW[id]=lavaHeight(id)}
CULL_SAME[GLASS] = 1;

// Разновидности одного и того же (1 — да): правила спрашивают «это листва?», а не «это тот самый номер?»
const kind = (flag, ...ids) => {
  const table = new Uint8Array(512);
  for (const name of Object.keys(grounds)) if (grounds[name][flag]) ids.push(LAND[name]);
  for (const id of ids) table[id] = 1;
  return table;
};
export const LOG_KIND = kind('log', LOG);
export const LEAF_KIND = kind('leaf', LEAVES);
export const SAND_KIND = kind('sand', SAND);           // сыплется, на нём растёт кактус
export const SOIL_KIND = kind('soil', GRASS, DIRT);    // держит растения и поддаётся мотыге
// Пучки травы на дёрне: плитка (0 — не растут)
export const TUFT = new Uint8Array(512);
TUFT[GRASS] = TILE.wild_tuft;
for (const name of Object.keys(grounds)) if (grounds[name].tuft) TUFT[LAND[name]] = TILE[grounds[name].tuft];
LOW[CAMPFIRE] = LOW[CAMPFIRE_LIT] = LOW[CAMPFIRE_WET] = 7 / 16; // костёр — низкая куча поленьев

// Модели из нескольких коробок в шестнадцатых долях блока. Порядок плиток: −X, +X, −Y, +Y, −Z, +Z.
// Этот набор используется мешем, прицелом и проверкой столкновений и общий для клиента и сервера.
for (const [id, state] of [[CAMPFIRE, 'dry'], [CAMPFIRE_LIT, 'lit'], [CAMPFIRE_WET, 'wet']]) {
  BOX_MODELS[id] = campfireParts(state).map((p) => ({ ...p, tiles: p.tiles.map((t) => TILE[t]) }));
}

export const isLiquid = (id) => LIQUID[id] === 1;
export const isWater = (id) => id === WATER || id === SPRING_WATER || id === WATER_FALLING || WATER_FLOW.includes(id);
export const isWaterFlow = (id) => id === WATER_FALLING || WATER_FLOW.includes(id);
export const isWaterSource = (id) => id === WATER || id === SPRING_WATER;
export const waterLevel = (id) => isWaterSource(id) || id === WATER_FALLING ? 0 : (WATER_FLOW.indexOf(id) + 1);
export const flowingWater = (level) => WATER_FLOW[Math.max(0, Math.min(6, Math.floor(level) - 1))];
export function liquidHeight(id, above = AIR) {
  if (!isLiquid(id)) return 0;
  if (isLiquid(above)) return 1;
  const level = waterLevel(id);
  return level === 0 ? 1 - FEATURES.water.surfaceDrop
    : (FEATURES.water.flowHeightNumerator - level) / FEATURES.water.flowHeightDenominator;
}
export function liquidContainsPoint(getBlock, x, y, z) {
  const bx = Math.floor(x), by = Math.floor(y), bz = Math.floor(z);
  const id = getBlock(bx, by, bz);
  if(HOME[id]?.wet)return HOME[id].up?y-by<.5:y-by>=.5&&y-by<liquidHeight(WATER,getBlock(bx,by+1,bz));
  if (!isLiquid(id)) return false;
  const above = getBlock(bx, by + 1, bz);
  return y - by < liquidHeight(id, above);
}
// Держится ли растение на блоке under: обычное — на почве и грядке, сухое — ещё и на песке, кувшинка — на воде
export const plantHolds = (plant, under) => {
  const on = F[plant]?.on;
  if (on === 'water') return isWaterSource(under);
  return SOIL_KIND[under] === 1 || !!F[under]?.soil || (on === 'sand' && SAND_KIND[under] === 1);
};
// Что остаётся на месте сломанного блока: сверху затекает вода, лёд над водой тает
export const leftAfter = (id, above, below) => (isLiquid(above) ? WATER_FLOW_1 : id === LAND.ice && isLiquid(below) ? WATER : AIR);
export const isCampfire = (id) => id === CAMPFIRE || id === CAMPFIRE_LIT || id === CAMPFIRE_WET;

export const BLOCK_BY_NAME = new Map(BLOCKS.map((b) => [b.name, b.id]));

// Что игрок может поставить (сервер проверяет по этому же списку)
export const PLACEABLE = new Set([...Object.values(C).filter(id=>!isLava(id)),...base,GRASS, DIRT, STONE, SAND, GRAVEL, CACTUS, LOG, LEAVES, PLANKS, GLASS, WOOL, CAMPFIRE, MOSSY_STONE, WORKBENCH, FURNACE, ...Object.values(variants).map(a=>a[0]), ...Object.values(LAND)]);
export const HOTBAR = [GRASS, DIRT, STONE, SAND, GRAVEL, CACTUS, LOG, PLANKS, GLASS]; // 9 слотов
export const FALLS = new Set([SAND, GRAVEL, LAND.red_sand]); // падают без опоры
