// Общие константы игры и сервера (сервер импортирует этот же файл)
export const VERSION = '1.23.1';     // версия игры (совпадает с package.json — проверяет тест), видна в главном меню
export const CHUNK = 16;            // чанк 16×16 по X и Z
export const HEIGHT = 124;          // 124 слоя
export const DEPTH = 60;
export const SEA_LEVEL = 24;
export const WORLD_LIMIT = 30000;   // |x| и |z| не больше: дальше мира нет
export const PROTOCOL = 30; // биомы и земля с корнями в новых мирах; снимки врагов с отметкой времени, булыжник в рецептах, урон от падения, корешки на стенах
export const DEFAULT_PORT = 25565;
export const REACH = 5;             // до скольких блоков дотягивается игрок (сервер даёт запас)
export const DAY_LENGTH = 600;      // секунд в игровых сутках
export const TICK_RATE = 20;        // тиков сервера в секунду и отправок позиции клиентом
export const MAX_PLAYERS = 16;
export const CHAT_MAX = 100;        // символов в сообщении чата
export const NICK_MAX = 16;

// Скорости игрока (блоков/с): так двигается клиент, сервер проверяет с запасом
export const SPEED = {
  walk: 4.3, sprint: 5.6, sneak: 1.3, swim: 2.6,
  fly: 11, flySprint: 22,         // полёт (разрешает хост командой /fly)
  flyUp: 8, flyUpSprint: 14,      // вверх и вниз в полёте
};
export const SPRINT_FOV = { k: 0.33, max: 1.2, smoothing: 0.12, effectMin: 0, effectMax: 100, effectDefault: 100 };
export const PAUSE = { inventory: false, chat: false };
import {recipes as farmRecipes} from './farm-data.js';
import { gearRecipes } from './gear.js';
export const STATIONS = {
  recipes: [...farmRecipes,
    ...[['pickaxe','Железная кирка',3,2], ['axe','Железный топор',3,2], ['shovel','Железная лопата',1,2],
      ['hoe','Железная мотыга',2,2], ['sword','Железный меч',2,1]].map(([kind,title,n,sticks]) => ({
      id: 'iron_' + kind, station: 'workbench', title, out: { id: 'iron_' + kind, n: 1 },
      needs: [['iron_ingot', n], ['stick', sticks]],
    })),
    { id: 'lanterns', station: 'workbench', title: 'Погасшие фонари', out: { id: 'lantern', n: 3 }, needs: [['copper_ingot', 1], ['torch', 3]] },
    { id: 'gold_blade', station: 'workbench', title: 'Сумрачный клинок', out: { id: 'dusk_blade', n: 1 }, needs: [['gold_ingot', 2], ['abyss_ore', 1], ['stick', 1]] },
    ...gearRecipes,
    {"id":"chest","station":"workbench","title":"Сундук","out":{"id":"chest","n":1},"needs":[["planks",8]]},
    {"id":"door","station":"workbench","title":"Дубовая дверь","out":{"id":"door","n":1},"needs":[["planks",6]]},
    {"id":"bed","station":"workbench","title":"Кровать","out":{"id":"bed","n":1},"needs":[["planks",3],["wool",3]]},
    {"id":"torch","station":"workbench","title":"Факел","out":{"id":"torch","n":4},"needs":[["stick",1],["coal",1]]},
    {"id":"fence","station":"workbench","title":"Забор","out":{"id":"fence","n":3},"needs":[["planks",4],["stick",2]]},
    {"id":"gate","station":"workbench","title":"Калитка","out":{"id":"gate","n":1},"needs":[["planks",2],["stick",4]]},
    {"id":"wood_stairs","station":"workbench","title":"Деревянные ступеньки","out":{"id":"wood_stairs","n":4},"needs":[["planks",6]]},
    {"id":"stone_stairs","station":"workbench","title":"Каменные ступеньки","out":{"id":"stone_stairs","n":4},"needs":[["cobblestone",6]]},
    {"id":"wood_slab","station":"workbench","title":"Деревянный полублок","out":{"id":"wood_slab","n":6},"needs":[["planks",3]]},
    {"id":"stone_slab","station":"workbench","title":"Каменный полублок","out":{"id":"stone_slab","n":6},"needs":[["cobblestone",3]]},
    {"id":"shears","station":"workbench","title":"Каменные ножницы","out":{"id":"shears","n":1},"needs":[["stick",2],["cobblestone",2]]},
    { id: 'furnace', station: 'workbench', title: 'Каменная печь', out: { id: 'furnace', n: 1 }, needs: [['cobblestone', 5], ['coal', 1], ['planks', 2]] },
    { id: 'stone', station: 'furnace', title: 'Камень из булыжника', out: { id: 'stone', n: 4 }, needs: [['cobblestone', 4], ['coal', 1]] },
    { id: 'glass', station: 'furnace', title: 'Стекло из песка', out: { id: 'glass', n: 1 }, needs: [['sand', 2], ['coal', 1]] },
  ],
  placeDrySeconds: 2,
};
export const CACTUS_KNOCKBACK = 4; // блоков/с: толчок от кактуса (складывается со скоростью бега)

// --- Выживание: жажда, вода, отравление, костёр ---
// Все числа — здесь. Сервер по ним считает жажду и отравление и проверяет действия игрока,
// клиент — рисует шкалы, подсказки и полоски. Жажда — в единицах: 20 единиц = 10 капель на шкале.
// Урон — в половинках сердца (у игрока 20 = 10 сердец).
export const SURVIVAL = {
  thirst: {
    max: 20,             // полная шкала (10 капель)
    secondsPerUnit: 60,  // стоя на месте: −1 единица за столько секунд
    sprint: 2.5,         // бег — во столько раз быстрее
    desert: 1.5,         // в пустыне
    poisoned: 2,         // при отравлении
    damageEvery: 4,      // с: на нуле — по столько секунд между уронами
    damage: 1,           // половинок сердца за раз
    damageFloor: 2,      // ниже этого здоровья жажда не опускает (2 — одно сердце): сама жажда не убивает
    regenFull: 0.7,      // жажда выше этой доли шкалы — здоровье восстанавливается как обычно
    regenSlow: 0.5,      // ниже (но не на нуле) — во столько раз медленнее; на нуле не восстанавливается совсем
  },
  drink: {
    holdTime: 1.2,       // с: удерживать ПКМ, чтобы выпить бутылку
    bottleGain: 6,       // единиц жажды за бутылку (чистую или грязную)
    sipTime: 0.5,        // с: один глоток прямо из воды пустой рукой
    sipGain: 1,          // единиц за глоток
    saltSipGain: -1,     // морская вода не утоляет, а сушит: единиц за глоток (меньше нуля — жажда растёт)
    slack: 0.8,          // сервер принимает «выпил» и «глотнул», если прошло не меньше slack × положенного времени…
    lag: 150,            // …минус столько мс (неровная сеть)
  },
  poison: {
    chanceBottle: 0.7,   // шанс отравиться бутылкой грязной воды
    chanceSip: 0.7,      // и глотком из обычной (не родниковой) воды
    duration: 15,        // с; новое отравление продлевает до полного, а не складывается
    damageEvery: 2,      // с между уронами
    damage: 1,           // половинок сердца за раз
    damageFloor: 1,      // отравление не убивает: остаётся хотя бы половинка сердца
  },
  fall: {                // падение: с height блоков — damage, и ещё по damage за каждый следующий блок
    height: 4,
    damage: 1,           // половинок сердца
  },
  air: {
    seconds: 15,
    damage: 2,
    every: 1,
    regain: 1,
    bubbles: 10,
    bubbleEvery: 0.3,
  },
  fire: {
    fuel: { stick: 15, planks: 45, log: 90, birch_log: 90, spruce_log: 90, acacia_log: 90, coal: 180 }, // секунд горения от одной штуки топлива
    maxBurn: 600,        // с: больше запаса в костёр не набрать
    boilTime: 8,         // с: вскипятить бутылку грязной воды
    boilRange: 4,        // блоков от середины костра до игрока: отошёл дальше — кипячение сбрасывается
    contactDamage: 1,    // половинок сердца за касание
    contactEvery: 0.5,   // с между ударами при касании
    burnSeconds: 5,      // сколько игрок горит после касания
    burnDamage: 1,       // половинок сердца от горения
    burnEvery: 1,        // с между ударами горения
    touchEpsilon: 0.02,  // небольшой допуск, чтобы касание верхней грани тоже считалось
    wetPlacementDrySeconds: 2, // мокрый после установки в воду костёр нельзя зажечь сразу
  },
  bottleStack: 16,       // бутылок в одной стопке (пустых и с водой)
  useRate: 6,            // действий «набрать воду / подбросить топливо / кипятить» в секунду — не больше
};

// --- Родники, заброшенные шахты и уголь (генерация мира) ---
// Мир поделён на клетки: в клетке не больше одного родника (своя сетка) и одной шахты (своя сетка);
// есть ли он и где — решает seed. Сооружение целиком лежит внутри своей клетки, поэтому любой чанк
// собирает свою часть без соседей. Изменение этих чисел меняет миры — без нужды не трогать.
// Пары [a, b] — диапазон «от a до b включительно» (выбирается по хэшу клетки).
export const FEATURES = {
  spawnClear: 64,        // блоков вокруг точки появления — без родников и шахт (там чаще всего строят)
  water: {
    tickMs: 250,
    perTick: 400,
    infiniteSources: true,
    maxLevel: 7,
      maxCatchupSteps: 4,
    surfaceDrop: 1 / 9,
    flowHeightNumerator: 8,
    flowHeightDenominator: 9,
  },
  spring: {
    cell: 96,            // сторона клетки родника, блоков (кратна 16)
    chance: 0.5,         // доля клеток, где родник вообще ищут (место ещё должно подойти)
    tries: 10,           // попыток найти в клетке ровную травяную площадку
    size: [3, 5],        // водоём a × b блоков
    depth: [2, 3],       // глубина водоёма посередине; у края — 1 блок
    maxSlope: 3,         // на площадке перепад высот не больше
    trees: [2, 4],       // деревьев вокруг
  },
  mine: {
    cell: 160,           // сторона клетки шахты, блоков (кратна 16)
    chance: 0.85,        // доля клеток, где шахту ищут (нужен склон высокого холма)
    tries: 14,           // попыток найти вход в клетке (у каждой — 4 направления)
    entrance: 6,         // вход: рама не дальше стольких блоков от подножия — короткий вырез под открытым небом
    length: [20, 34],    // желаемая длина главного туннеля от рамы, блоков (короче, если гора кончилась)
    minLength: 12,       // короче этого туннель не строим — ищем другое место
    branches: [1, 2],    // ответвлений вбок
    branchLength: [8, 14],
    supportEvery: [4, 5], // крепление из брёвен и досок — через столько блоков
    springChance: 0.4,   // доля шахт с камерой подземного родника в конце
    coalWall: 0.07,      // доля блоков стены, с которых начинается угольная жила
    minCover: 2,         // над туннелем не меньше стольких блоков горы (кроме входного выреза)
  },
  coal: {                // угольные жилы в камне гор: 3D-шум выше порога
    scale: 9,            // размер жилы по горизонтали, блоков
    flat: 0.5,           // по высоте — вдвое меньше: плоские линзы, а не столбы
    threshold: 0.42,     // чем выше порог, тем меньше угля
  },
};

// Размеры игрока (блоки): хитбокс 0.6 в ширину, стоя 1.8 в высоту, в приседе 1.5; глаза 1.62 и 1.27.
// Ими пользуются и клиент (движение, камера, прицел), и сервер (проверки движения, ударов, установки блоков).
export const PLAYER_HALF_W = 0.3;
export const PLAYER_HEIGHT = 1.8;
export const CROUCH_HEIGHT = 1.5;
export const PLAYER_EYE = 1.62;
export const CROUCH_EYE = 1.27;
export const EDGE_DROP = 0.6; // в приседе с края можно сойти, если падать не больше этого
export const bodyHeight = (crouching) => (crouching ? CROUCH_HEIGHT : PLAYER_HEIGHT);
export const eyeHeight = (crouching) => (crouching ? CROUCH_EYE : PLAYER_EYE);

// Свободен ли хитбокс игрока высотой h с ногами в (x, y, z): isSolid(bx, by, bz) → true для стены
export function boxFree(isSolid, x, y, z, h) {
  const e = 1e-6;
  const aabb = [x - PLAYER_HALF_W + e, y + e, z - PLAYER_HALF_W + e, x + PLAYER_HALF_W - e, y + h - e, z + PLAYER_HALF_W - e];
  for (let by = Math.floor(y - .5 + e); by <= Math.floor(y + h - e); by++) {
    for (let bz = Math.floor(z - PLAYER_HALF_W + e); bz <= Math.floor(z + PLAYER_HALF_W - e); bz++) {
      for (let bx = Math.floor(x - PLAYER_HALF_W + e); bx <= Math.floor(x + PLAYER_HALF_W - e); bx++) {
        if (isSolid(bx, by, bz, aabb)) return false;
      }
    }
  }
  return true;
}

// Свет блоков (только у клиента, сервер о нём не знает): уровень источника 0…14, убывает на 1 за блок, как свет
// неба. Горящий костёр — 13: светит на 12 блоков. Цвет — тёплый; ночью не гаснет, днём почти не виден
export const LIGHT = { campfire: 13 };
export const BLOCK_LIGHT_COLOR = [1.0, 0.62, 0.3];
