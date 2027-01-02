//! Рецепты верстака и печи. Сервер и окно рецептов используют одну проверку материалов.

use std::sync::LazyLock;

use super::gear::GEAR;
use super::inventory::Inventory;
use super::{GOODS, Item, Stack, fits};
use crate::blocks::{FURNACE, Id, WORKBENCH};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Station {
    Workbench,
    Furnace,
}

impl Station {
    pub fn name(self) -> &'static str {
        match self {
            Self::Workbench => "workbench",
            Self::Furnace => "furnace",
        }
    }

    pub fn parse(name: &str) -> Option<Self> {
        [Self::Workbench, Self::Furnace].into_iter().find(|s| s.name() == name)
    }

    pub fn of_block(id: Id) -> Option<Self> {
        match id {
            WORKBENCH => Some(Self::Workbench),
            FURNACE => Some(Self::Furnace),
            _ => None,
        }
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct Recipe {
    pub id: String,
    pub station: Station,
    pub title: String,
    pub out: (&'static str, u32),
    pub needs: Vec<(&'static str, u32)>,
}

type Row = (&'static str, &'static str, &'static [(&'static str, u32)]);

/// Ферма: из названия рецепта получается одна штука, кроме пшеницы (9) и семян помидора (2)
const FARM: [Row; 16] = [
    ("wood_hoe", "Деревянная мотыга", &[("stick", 2), ("planks", 2)]),
    ("stone_hoe", "Каменная мотыга", &[("stick", 2), ("cobblestone", 2)]),
    ("iron_bucket", "", &[("iron_ingot", 3)]),
    ("bucket", "", &[("planks", 3), ("stick", 1)]),
    ("hay", "Тюк сена", &[("wheat", 9)]),
    ("wheat", "", &[("hay", 1)]),
    ("barrel", "Бочка", &[("planks", 6), ("stick", 2)]),
    ("composter", "Компостер", &[("planks", 5)]),
    ("trough", "Кормушка", &[("wood_slab", 3), ("stick", 2)]),
    ("pot", "Цветочный горшок", &[("cobblestone", 3)]),
    ("scarecrow", "Чучело", &[("hay", 2), ("stick", 3)]),
    ("bread", "", &[("wheat", 3)]),
    ("salad", "", &[("tomato", 2), ("carrot", 1)]),
    ("soup", "", &[("carrot", 1), ("baked_potato", 1), ("tomato", 1)]),
    ("pie", "", &[("apple", 2), ("milk", 1), ("wheat", 2), ("egg", 1)]),
    ("tomato_seed", "", &[("tomato", 1)]),
];

const IRON: [Row; 5] = [
    ("iron_pickaxe", "Железная кирка", &[("iron_ingot", 3), ("stick", 2)]),
    ("iron_axe", "Железный топор", &[("iron_ingot", 3), ("stick", 2)]),
    ("iron_shovel", "Железная лопата", &[("iron_ingot", 1), ("stick", 2)]),
    ("iron_hoe", "Железная мотыга", &[("iron_ingot", 2), ("stick", 2)]),
    ("iron_sword", "Железный меч", &[("iron_ingot", 2), ("stick", 1)]),
];

const DIAMOND: [Row; 5] = [
    ("diamond_pickaxe", "Алмазная кирка", &[("diamond", 3), ("stick", 2)]),
    ("diamond_axe", "Алмазный топор", &[("diamond", 3), ("stick", 2)]),
    ("diamond_shovel", "Алмазная лопата", &[("diamond", 1), ("stick", 2)]),
    ("diamond_hoe", "Алмазная мотыга", &[("diamond", 2), ("stick", 2)]),
    ("diamond_sword", "Алмазный меч", &[("diamond", 2), ("stick", 1)]),
];

/// Остальное: рецепт, название, что и сколько получается, из чего
type Craft = (&'static str, &'static str, (&'static str, u32), &'static [(&'static str, u32)]);

const LIGHTS: [Craft; 2] = [
    ("lanterns", "Погасшие фонари", ("lantern", 3), &[("copper_ingot", 1), ("torch", 3)]),
    ("gold_blade", "Сумрачный клинок", ("dusk_blade", 1), &[("gold_ingot", 2), ("abyss_ore", 1), ("stick", 1)]),
];

const HOUSE: [Craft; 14] = [
    ("chest", "Сундук", ("chest", 1), &[("planks", 8)]),
    ("door", "Дубовая дверь", ("door", 1), &[("planks", 6)]),
    ("bed", "Кровать", ("bed", 1), &[("planks", 3), ("wool", 3)]),
    ("bear_rug", "Ковёр из шкуры медведя", ("bear_rug", 1), &[("bear_hide", 1), ("wool", 1)]),
    ("torch", "Факел", ("torch", 4), &[("stick", 1), ("coal", 1)]),
    ("fence", "Забор", ("fence", 3), &[("planks", 4), ("stick", 2)]),
    ("gate", "Калитка", ("gate", 1), &[("planks", 2), ("stick", 4)]),
    ("wood_stairs", "Деревянные ступеньки", ("wood_stairs", 4), &[("planks", 6)]),
    ("stone_stairs", "Каменные ступеньки", ("stone_stairs", 4), &[("cobblestone", 6)]),
    ("wood_slab", "Деревянный полублок", ("wood_slab", 6), &[("planks", 3)]),
    ("stone_slab", "Каменный полублок", ("stone_slab", 6), &[("cobblestone", 3)]),
    ("shears", "Каменные ножницы", ("shears", 1), &[("stick", 2), ("cobblestone", 2)]),
    ("furnace", "Каменная печь", ("furnace", 1), &[("cobblestone", 5), ("coal", 1), ("planks", 2)]),
    ("snow_block", "Блок снега", ("snow", 1), &[("snowball", 8)]),
];

const SMELT: [Craft; 2] = [
    ("stone", "Камень из булыжника", ("stone", 4), &[("cobblestone", 4), ("coal", 1)]),
    ("glass", "Стекло из песка", ("glass", 1), &[("sand", 2), ("coal", 1)]),
];

/// Все рецепты по порядку книги
pub static RECIPES: LazyLock<Vec<Recipe>> = LazyLock::new(|| {
    let craft = |station: Station| {
        move |(id, title, out, needs): Craft| Recipe { id: id.into(), station, title: title.into(), out, needs: needs.to_vec() }
    };
    let single = |(id, title, needs): Row| {
        let good = GOODS.iter().find(|g| g.0 == id).map_or("", |g| g.1);
        let n = match id {
            "wheat" => 9,
            "tomato_seed" => 2,
            _ => 1,
        };
        craft(Station::Workbench)((id, if title.is_empty() { good } else { title }, (id, n), needs))
    };
    let gear = GEAR.iter().map(|g| craft(Station::Workbench)((g.id, g.title, (g.id, 1), g.needs)));
    FARM.into_iter()
        .chain(IRON)
        .chain(DIAMOND)
        .map(single)
        .chain(LIGHTS.into_iter().map(craft(Station::Workbench)))
        .chain(gear)
        .chain(HOUSE.into_iter().map(craft(Station::Workbench)))
        .chain(SMELT.into_iter().map(craft(Station::Furnace)))
        .collect()
});

fn recipe(station: Station, id: &str) -> Option<&'static Recipe> {
    RECIPES.iter().find(|r| r.station == station && r.id == id)
}

/// Годится ли предмет: вместо булыжника можно камень (но не камень из камня)
fn suits(r: &Recipe, need: &str, item: Item) -> bool {
    fits(need, item) && item.name() != r.out.0
}

/// Сколько в рюкзаке того, что годится
pub fn count_for(inv: &Inventory, r: &Recipe, need: &str) -> u32 {
    inv.bag().iter().filter_map(|&i| inv.slots[i]).filter(|s| suits(r, need, s.item)).map(|s| s.n).sum()
}

pub fn can_craft(inv: &Inventory, station: Station, id: &str, creative: bool) -> bool {
    recipe(station, id).is_some_and(|r| {
        inv.room(Item::of(r.out.0)) >= r.out.1 && (creative || r.needs.iter().all(|&(need, n)| count_for(inv, r, need) >= n))
    })
}

/// Расходуем только рюкзак, панель и карманы: сетка создания и предмет в руке остаются нетронутыми
pub fn craft(inv: &mut Inventory, station: Station, id: &str, creative: bool) -> bool {
    let Some(r) = recipe(station, id).filter(|_| can_craft(inv, station, id, creative)) else { return false };
    if !creative {
        for &(need, required) in &r.needs {
            let mut left = required;
            for &i in inv.bag() {
                let Some(s) = inv.slots[i].as_mut().filter(|s| left > 0 && suits(r, need, s.item)) else { continue };
                let n = left.min(s.n);
                s.n -= n;
                left -= n;
                if s.n == 0 {
                    inv.slots[i] = None;
                }
            }
        }
    }
    inv.add(Stack::of(r.out.0, r.out.1));
    if !creative && r.id == "pie" {
        inv.add(Stack::of("bucket", 1)); // молоко съедено, ведро осталось
    }
    true
}
