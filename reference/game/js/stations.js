// Рецепты верстака и печи Кубомира. Сервер и интерфейс используют одну проверку материалов.
import { STATIONS } from './config.js';
import { WORKBENCH, FURNACE } from './blocks.js';
import { fits } from './items.js';
import { addItem, bagCells, roomFor } from './inventory.js';

export const STATION_RECIPES = STATIONS.recipes;
export const stationForBlock = (id) => id === WORKBENCH ? 'workbench' : id === FURNACE ? 'furnace' : null;
const recipeAt = (station, id) => STATION_RECIPES.find((r) => r.station === station && r.id === id);

// Сколько в рюкзаке того, что годится: вместо булыжника можно камень (но не камень из камня)
const suits = (recipe, need, id) => fits(need, id) && id !== recipe.out.id;
export const countFor = (inv, recipe, need) =>
  bagCells(inv).reduce((n, i) => n + (inv.slots[i] && suits(recipe, need, inv.slots[i].id) ? inv.slots[i].n : 0), 0);

function hasIngredients(inv, recipe) {
  return recipe.needs.every(([id, count]) => countFor(inv, recipe, id) >= count);
}

export function canCraftStation(inv, station, recipeId, creative = false) {
  const recipe = recipeAt(station, recipeId);
  return !!recipe && roomFor(inv, recipe.out.id) >= recipe.out.n && (creative || hasIngredients(inv, recipe));
}

// Расходуем только рюкзак, панель и карманы; сетка создания и предмет в курсоре остаются нетронутыми.
export function craftAtStation(inv, station, recipeId, creative = false) {
  const recipe = recipeAt(station, recipeId);
  if (!recipe || !canCraftStation(inv, station, recipeId, creative)) return false;
  if (!creative) {
    for (const [id, required] of recipe.needs) {
      let left = required;
      for (const i of bagCells(inv)) {
        const stack = inv.slots[i];
        if (!left || !stack || !suits(recipe, id, stack.id)) continue;
        const n = Math.min(left, stack.n);
        stack.n -= n;
        left -= n;
        if (!stack.n) inv.slots[i] = null;
      }
    }
  }
  addItem(inv, recipe.out);
  if(!creative&&recipe.id==='pie')addItem(inv,{id:'bucket',n:1});
  return true;
}
