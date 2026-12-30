// Предметы, добыча и выпадение — общие правила для клиента и сервера (без three и DOM, проверяются в Node).
//
// Предмет — строка-id: блоки называются как блоки ('dirt', 'stone', …), остальное — 'stick' и инструменты.
// Стопка в инвентаре: { id, n, d } — id предмета, сколько штук, d — износ инструмента (сколько раз использован).
// Числа (твёрдость, скорости, прочность, рецепты) — свои, подобраны под темп Кубомира.

import {F,goods} from './farm-data.js';
import { HOME } from './home-models.js';
import { BLOCKS, BLOCK_BY_NAME, PLACEABLE, ROOTS, LOG_KIND, SAND_KIND } from './blocks.js';
import { grounds } from './land-blocks.js';
import { SURVIVAL } from './config.js';
import { GEAR } from './gear.js';

export const STACK = 64;

// Инструменты: тип (что быстрее добывает), материал, скорость и прочность (сколько блоков до поломки)
const TOOL_TIERS = { iron: { speed: 6, uses: 260, title: 'Железн' }, wood: { speed: 2, uses: 60, title: 'Деревянн' }, stone: { speed: 4, uses: 130, title: 'Каменн' } };
const TOOL_KINDS = {hoe:{title:t=>t+'ая мотыга'},
  pickaxe: { title: (t) => `${t}ая кирка` },
  axe: { title: (t) => `${t}ый топор` },
  shovel: { title: (t) => `${t}ая лопата` },
};

export const ITEMS = {};
for (const b of BLOCKS) {
  if (!PLACEABLE.has(b.id)) continue;
  ITEMS[b.name] = { id: b.name, title: b.title, block: b.id, max: STACK };
}
for (const [metal, title] of [['iron','Железный'],['copper','Медный'],['gold','Золотой']]) {
  const id = metal + '_ingot';
  ITEMS[id] = {id, title: title + ' слиток', max: STACK};
}
ITEMS.iron_sword = {id:'iron_sword', title:'Железный меч', max:1, tool:{kind:'blade',tier:'iron',speed:1,uses:260,damage:7}};
ITEMS.stick = { id: 'stick', title: 'Палка', max: STACK };
for (const [tier, t] of Object.entries(TOOL_TIERS)) {
  for (const [kind, k] of Object.entries(TOOL_KINDS)) {
    const id = `${tier}_${kind}`;
    ITEMS[id] = { id, title: k.title(t.title), max: 1, tool: { kind, tier, speed: t.speed, uses: t.uses } };
  }
}
// Вода и костёр (выживание). drink — что в бутылке: 'dirty' (может отравить) или 'clean' (кипячёная, родниковая)
ITEMS.bottle = { id: 'bottle', title: 'Стеклянная бутылка', max: SURVIVAL.bottleStack };
ITEMS.bottle_dirty = { id: 'bottle_dirty', title: 'Бутылка с грязной водой', max: SURVIVAL.bottleStack, drink: 'dirty' };
ITEMS.bottle_clean = { id: 'bottle_clean', title: 'Бутылка с чистой водой', max: SURVIVAL.bottleStack, drink: 'clean' };
ITEMS.coal = { id: 'coal', title: 'Уголь', max: STACK };
ITEMS.shears={id:'shears',title:'Каменные ножницы',max:1,tool:{kind:'shears',tier:'stone',speed:3,uses:96}};
for(const [id,[title,food,sat,color]] of Object.entries(goods))ITEMS[id]={id,title,food,sat,color,max:['milk','bucket','water_bucket'].includes(id)?1:STACK};
for(const [id,title] of Object.entries({dark_fiber:'Тёмное волокно',dusk_shard:'Сумрачный осколок',pelt:'Шкура',fang:'Клык',stone_core:'Каменное ядро'}))ITEMS[id]={id,title,max:STACK};
for(const [id,title,damage,uses] of [['stone_sword','Каменный меч',6,130],['blunt_stone_sword','Тупой каменный меч',5,72],['fang_knife','Костяной нож',6,90],['dusk_blade','Сумрачный клинок',8,200]]){
  ITEMS[id]={id,title,max:1,tool:{kind:'blade',tier:'stone',speed:1,uses,damage}};
}
ITEMS.lava_bucket.max=ITEMS.iron_bucket.max=1;
// Снаряжение: wear — в какую ячейку надевается (0 — голова … 3 — ступни); что даёт — gear.js
for (const [id, g] of Object.entries(GEAR)) ITEMS[id] = { id, title: g.title, max: 1, wear: g.at };
export const ITEM_IDS = Object.keys(ITEMS);
export const isItem = (id) => typeof id === 'string' && Object.hasOwn(ITEMS, id);
export const maxStack = (id) => ITEMS[id]?.max ?? STACK;
export const blockOfItem = (id) => ITEMS[id]?.block; // id блока, если предмет ставится; иначе undefined
// Имя блока для правил: разновидности (двери, корешки на стене) считаются одним и тем же
const nameOf = (blockId) => HOME[blockId]?.item ?? (ROOTS.includes(blockId) ? 'roots' : BLOCKS[blockId]?.name);
export const itemOfBlock = (blockId) => (F[blockId]?.seed??(F[blockId]?.soil?"dirt":F[blockId]?.item)??HOME[blockId]?.item ?? (PLACEABLE.has(blockId) || ROOTS.includes(blockId) ? nameOf(blockId) : null));
export const drinkOf = (id) => ITEMS[id]?.drink ?? null; // 'dirty' | 'clean' | null — бутылка ли это с водой
export const fuelTime = (id) => SURVIVAL.fire.fuel[id] ?? 0; // секунд горения костра от одной штуки (0 — не топливо)

// --- Добыча ---

// Твёрдость: сколько секунд ломать рукой, если инструмент не нужен (×1.5 — общий множитель темпа)
const HARDNESS = {
  grass: 0.6, dirt: 0.5, sand: 0.5, gravel: 0.6, cactus: 0.4, log: 2, planks: 2, leaves: 0.2, glass: 0.3, stone: 1.5, wool: 0.8,
  campfire: 0.7, campfire_lit: 0.7, campfire_wet: 0.7, coal_ore: 2, mossy_stone: 1.6, workbench: 2, furnace: 3,
};
const TOOL_FOR = {
  grass: 'shovel', dirt: 'shovel', sand: 'shovel', gravel: 'shovel', log: 'axe', planks: 'axe', stone: 'pickaxe',
  campfire: 'axe', campfire_lit: 'axe', campfire_wet: 'axe', coal_ore: 'pickaxe', mossy_stone: 'pickaxe', workbench: 'axe', furnace: 'pickaxe',
};
for(const h of HOME)if(h){const stone=h.item.startsWith('stone'); HARDNESS[h.item]=stone?1.5:h.torch?0.1:0.7; TOOL_FOR[h.item]=stone?'pickaxe':'axe';}
const NEEDS_TOOL = new Set(['stone', 'coal_ore', 'mossy_stone']); // без кирки ломаются долго и ничего не дают
import {palette} from './cave-blocks.js'
for(const name of Object.keys(palette)){
 if(name.startsWith('lava'))continue
 const soft=['roots','clay'].includes(name)
 HARDNESS[name]=soft?.35:name.endsWith('_ore')?2.4:1.6
 TOOL_FOR[name]=soft?'shovel':'pickaxe'
 if(!soft)NEEDS_TOOL.add(name)
}
for (const [name, b] of Object.entries(grounds)) {
  HARDNESS[name] = b.hard;
  if (b.tool) TOOL_FOR[name] = b.tool;
}
export const HAND_TIME = 1.5;          // секунд на единицу твёрдости рукой
const NO_TOOL_PENALTY = 3.3;           // во столько раз дольше, если блоку нужен инструмент, а его нет

// Время ломания блока (секунды). blockId — id блока, item — предмет в руке (id или null).
// Infinity — не ломается (коренная порода, вода, воздух).
export function breakTime(blockId, item) {
  const name = nameOf(blockId);
  if(F[blockId])return F[blockId].plant?.12:F[blockId].soil?.45:.9;
  const h = HARDNESS[name];
  if (h === undefined) return Infinity;
  const tool = ITEMS[item]?.tool;
  const base = h * HAND_TIME;
  if (tool && TOOL_FOR[name] === tool.kind) return base / tool.speed;
  return NEEDS_TOOL.has(name) ? base * NO_TOOL_PENALTY : base;
}

// Подходит ли инструмент к блоку (для износа и подсказок)
export const rightTool = (blockId, item) => !!ITEMS[item]?.tool && TOOL_FOR[nameOf(blockId)] === ITEMS[item].tool.kind;

// Что выпадает из сломанного блока: [{ id, n }]. random() — 0…1 (сервер передаёт свой генератор)
export function dropsFor(blockId, item, random = Math.random) {
  const name = nameOf(blockId);
  const f=F[blockId];
  if(f){
    const stack=(id,n=1)=>({id,n});
    if(f.crop){
      if(!f.ripe)return [stack(f.seed)];
      const out=[stack(f.crop,2+Math.floor(random()*2))];
      if(f.seed!==f.crop)out.push(stack(f.seed,2));return out;
    }
    if(f.soil)return [stack('dirt')];
    if(f.item==='tall_grass'||f.item==='steppe_grass')return [stack('seeds')];
    if(f.item==='dead_bush')return [stack('stick',1+Math.floor(random()*2))];
    if(f.item==='bush')return [stack('berries',2)];
    return [stack(f.item),...(f.potted?[stack(f.potted)]:[]),...(f.item==='trough'&&f.state?[stack('wheat',f.state)]:[])];
  }
  if (!name || HARDNESS[name] === undefined) return [];
  if (NEEDS_TOOL.has(name) && !rightTool(blockId, item)) return [];
  if (name === 'grass') return [{ id: 'dirt', n: 1 }];
  if (name === 'stone') return [{ id: 'cobblestone', n: 1 }];
  if (name === 'glass') return [];                                      // стекло бьётся
  if (name === 'ice' && !rightTool(blockId, item)) return [];           // лёд целым — только киркой
  if (grounds[name]?.drop) return [{ id: grounds[name].drop, n: 1 }];
  if (grounds[name]?.leaf) return random() < 0.12 ? [{ id: 'stick', n: 1 }] : [];
  if (name === 'leaves') {const r=random();return r<.12?[{id:'stick',n:1}]:r<.18?[{id:'apple',n:1}]:[];} // иногда — веточка
  if (name === 'coal_ore') return [{ id: 'coal', n: 1 }];                // руда — уголь (только киркой)
  if (name === 'campfire_lit') return [{ id: 'campfire', n: 1 }];        // горящий костёр гаснет и выпадает целым
  if (name === 'campfire_wet') return [{ id: 'campfire', n: 1 }];
  return [{ id: name, n: 1 }];
}

// --- Бои между игроками ---
// Урон удара (в половинках сердца; у игрока 20 — 10 сердец): рукой и блоком — 1, инструментом — больше,
// каменный сильнее деревянного. У клинков урон задан отдельно.
const TOOL_DAMAGE = {hoe:1, shears: 1, shovel: 2, pickaxe: 3, axe: 4 };
export function attackDamage(item) {
  const tool = ITEMS[item]?.tool;
  if (!tool) return 1;
  return tool.damage ?? TOOL_DAMAGE[tool.kind] + (tool.tier === 'iron' ? 2 : tool.tier === 'stone' ? 1 : 0);
}

// Где в рецепте булыжник, годится и цельный камень, где бревно или песок — любая порода и любой цвет
const KINDS = { log: LOG_KIND, sand: SAND_KIND };
export const fits = (need, id) => need === id || (need === 'cobblestone' && id === 'stone') || KINDS[need]?.[ITEMS[id]?.block] === 1;

// --- Рецепты (сетка 2×2). Узор — строки из id или null; можно зеркалить по горизонтали и сдвигать ---
export const RECIPES = [
  { pattern: [['cobblestone', 'cobblestone'], ['stick', null]], out: { id: 'stone_sword', n: 1 }, hint: '6 урона' },
  {pattern:[['dark_fiber','dark_fiber']],out:{id:'wool',n:1}},
  {pattern:[['pelt']],out:{id:'leather',n:2}},
  {pattern:[['fang'],['stick']],out:{id:'fang_knife',n:1},hint:'6 урона'},
  {pattern:[['dusk_shard','fang'],['dark_fiber','stick']],out:{id:'dusk_blade',n:1},hint:'8 урона'},
  {pattern:[['stone_core'],['coal']],out:{id:'furnace',n:1},hint:'Печь без верстака'},
  { pattern: [['log']], out: { id: 'planks', n: 4 } },
  { pattern: [['planks'], ['planks']], out: { id: 'stick', n: 4 } },
  { pattern: [['sand', 'sand'], ['sand', 'sand']], out: { id: 'glass', n: 1 } },
];
for (const [tier, mat] of [['wood', 'planks'], ['stone', 'cobblestone']]) {
  RECIPES.push(
    { pattern: [[mat, mat], ['stick', 'stick']], out: { id: `${tier}_pickaxe`, n: 1 } },
    { pattern: [[mat, mat], [mat, 'stick']], out: { id: `${tier}_axe`, n: 1 } },
    { pattern: [[mat], ['stick']], out: { id: `${tier}_shovel`, n: 1 } },
  );
}
// Выживание: бутылки (два стекла столбиком) и костёр (палки на брёвнах).
// hint — подсказка под рецептом в книге (что с этим делать)
RECIPES.push(
  { pattern: [['glass'], ['glass']], out: { id: 'bottle', n: 2 }, hint: '{use} пустой бутылкой по воде — набрать воду' },
  { pattern: [['stick', 'stick'], ['log', 'log']], out: { id: 'campfire', n: 1 }, hint: 'Поставьте и подбросьте топливо ({use} палкой, доской, бревном или углём)' },
  { pattern: [['planks', 'log'], ['cobblestone', 'planks']], out: { id: 'workbench', n: 1 }, hint: 'Верстак для печи и особых рецептов' },
);

// Подсказки в книге рецептов: что делается без сетки создания (icon — предмет для картинки).
// {use} — клавиша взаимодействия, какая назначена сейчас (binds.js)
export const HOW_TO = [
  { icon: 'bottle', text: 'Набрать воду: {use} пустой бутылкой по воде. Озеро, река, море — грязная вода, родник — чистая.' },
  { icon: 'bottle_clean', text: 'Выпить: удерживайте {use} с бутылкой воды. Грязная вода может отравить, кипячёная и родниковая — нет.' },
  { icon: 'campfire', text: 'Разжечь костёр: {use} по костру палкой, доской, бревном или углём (уголь горит дольше всех).' },
  { icon: 'bottle_dirty', text: 'Вскипятить: {use} бутылкой грязной воды по горящему костру и постойте рядом, пока не закипит.' },
  { icon: 'coal', text: 'Уголь — из угольной руды киркой: в камне гор и в стенах заброшенных шахт.' },
  { icon: 'miner_helmet', text: 'Снаряжение собирают на верстаке. Надеть: {use} с вещью в руке или положить её в свою ячейку рядом с персонажем.' },
  { icon: null, text: 'Попить без бутылки: удерживайте {use} пустой рукой, глядя на воду. Родник безопасен, морская вода только сушит.' },
];

// Сетка 2×2 (массив из 4 стопок или null) → результат { id, n } или null
export function craftResult(grid) {
  const cells = [[grid[0]?.id ?? null, grid[1]?.id ?? null], [grid[2]?.id ?? null, grid[3]?.id ?? null]];
  // Обрезаем пустые строки и столбцы
  let rows = cells.filter((r) => r.some(Boolean));
  if (!rows.length) return null;
  const used = [0, 1].filter((c) => rows.some((r) => r[c]));
  rows = rows.map((r) => used.map((c) => r[c]));
  const same = (a, b) => a.length === b.length && a.every((r, i) => r.length === b[i].length && r.every((v, j) => fits(b[i][j], v)));
  for (const rec of RECIPES) {
    const mirror = rec.pattern.map((r) => [...r].reverse());
    if (same(rows, rec.pattern) || same(rows, mirror)) return { ...rec.out };
  }
  return null;
}
