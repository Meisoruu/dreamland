//! Предметы, добыча и выпадение — общие правила игры и сервера.
//! Числа (твёрдость, скорости, прочность, рецепты) подобраны под темп dreamland.

pub mod gear;
pub mod inventory;
pub mod stations;
pub mod using;

use std::collections::HashMap;
use std::sync::LazyLock;

use crate::blocks::{Id, TABLE, land, logs, placeable, roots, saplings, tables};
use crate::math::Mulberry32;
use crate::survival::SURVIVAL;
use gear::GEAR;

/// Штук в стопке
pub const STACK: u32 = 64;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ToolKind {
    Pickaxe,
    Axe,
    Shovel,
    Hoe,
    Blade,
    Shears,
}

impl ToolKind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Pickaxe => "pickaxe",
            Self::Axe => "axe",
            Self::Shovel => "shovel",
            Self::Hoe => "hoe",
            Self::Blade => "blade",
            Self::Shears => "shears",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tier {
    Diamond,
    Iron,
    Wood,
    Stone,
}

impl Tier {
    pub fn name(self) -> &'static str {
        match self {
            Self::Diamond => "diamond",
            Self::Iron => "iron",
            Self::Wood => "wood",
            Self::Stone => "stone",
        }
    }

    /// Ступень: чем выше, тем больше руд поддаётся и тем сильнее удар
    pub fn level(self) -> i32 {
        match self {
            Self::Wood => 0,
            Self::Stone => 1,
            Self::Iron => 2,
            Self::Diamond => 3,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Tool {
    pub kind: ToolKind,
    pub tier: Tier,
    pub speed: f64,
    /// Сколько раз можно использовать до поломки
    pub uses: u32,
    /// Урон, если он у оружия свой
    pub damage: Option<i32>,
}

/// Еда: сытость и её запас
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Good {
    pub food: i32,
    pub saturation: i32,
    /// Цвет запасного значка
    pub color: &'static str,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Info {
    pub id: String,
    pub title: String,
    /// Штук в стопке
    pub max: u32,
    /// Блок, если предмет ставится
    pub block: Option<Id>,
    pub tool: Option<Tool>,
    /// Бутылка с водой: Some(true) — с грязной
    pub dirty: Option<bool>,
    pub good: Option<Good>,
    /// Ячейка снаряжения: 0 — голова … 3 — ступни
    pub wear: Option<u8>,
}

impl Info {
    fn new(id: &str, title: impl Into<String>, max: u32) -> Self {
        Self { id: id.into(), title: title.into(), max, block: None, tool: None, dirty: None, good: None, wear: None }
    }
}

/// Предмет — номер в списке [`all`]. По сети и в сохранение уходит имя: номера могут меняться
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct Item(u16);

struct List {
    items: Vec<Info>,
    by_name: HashMap<String, Item>,
}

static ITEMS: LazyLock<List> = LazyLock::new(build);

/// Все предметы по порядку
pub fn all() -> &'static [Info] {
    &ITEMS.items
}

impl Item {
    pub fn find(name: &str) -> Option<Self> {
        ITEMS.by_name.get(name).copied()
    }

    /// Предмет, который точно есть
    pub fn of(name: &str) -> Self {
        Self::find(name).unwrap_or_else(|| panic!("нет предмета {name}"))
    }

    pub fn list() -> impl Iterator<Item = Self> {
        (0..ITEMS.items.len() as u16).map(Self)
    }

    #[inline]
    pub fn info(self) -> &'static Info {
        &ITEMS.items[self.0 as usize]
    }

    #[inline]
    pub fn name(self) -> &'static str {
        &self.info().id
    }

    #[inline]
    pub fn max(self) -> u32 {
        self.info().max
    }

    pub fn block(self) -> Option<Id> {
        self.info().block
    }

    pub fn tool(self) -> Option<Tool> {
        self.info().tool
    }

    /// Секунд горения костра от одной штуки; 0 — не топливо
    pub fn fuel(self) -> f64 {
        SURVIVAL.fire.fuel.iter().find(|f| f.0 == self.name()).map_or(0.0, |f| f.1)
    }

    /// Что выпадает из блока, если сломать его «самим собой»; None — ничего
    pub fn of_block(id: Id) -> Option<Self> {
        let t = tables();
        let name = match &t.farm[id as usize] {
            Some(f) => match f.seed {
                Some(seed) => seed,
                None if f.soil => "dirt",
                None => f.item,
            },
            None => match &t.home[id as usize] {
                Some(h) => h.item,
                None if placeable(id) || roots::is_roots(id) || logs::upright(id).is_some() => name_of(id),
                None => return None,
            },
        };
        Self::find(name)
    }
}

/// Стопка: предмет, сколько штук, износ инструмента
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Stack {
    pub item: Item,
    pub n: u32,
    /// Сколько раз использован
    pub d: u32,
}

impl Stack {
    pub fn new(item: Item, n: u32) -> Self {
        Self { item, n, d: 0 }
    }

    pub fn of(name: &str, n: u32) -> Self {
        Self::new(Item::of(name), n)
    }
}

/// Имя, название, сытость, её запас, цвет значка
pub const GOODS: [(&str, &str, i32, i32, &str); 29] = [
    ("seeds", "Семена пшеницы", 0, 0, "#c9a547"),
    ("tomato_seed", "Семена помидора", 0, 0, "#e09368"),
    ("wheat", "Пшеница", 0, 0, "#eab742"),
    ("carrot", "Морковь", 3, 2, "#eb7b23"),
    ("potato", "Картофель", 2, 1, "#b78141"),
    ("tomato", "Помидор", 3, 1, "#e74a30"),
    ("baked_potato", "Печёный картофель", 6, 5, "#f6c572"),
    ("bread", "Хлеб", 5, 6, "#d89342"),
    ("berries", "Ягоды", 2, 1, "#9c275d"),
    ("mutton", "Сырая баранина", 2, 1, "#d75a6c"),
    ("beef", "Сырая говядина", 3, 1, "#a63748"),
    ("chicken", "Сырая курица", 2, 1, "#f4b39a"),
    ("roast_mutton", "Жареная баранина", 6, 6, "#a7502b"),
    ("roast_beef", "Жареная говядина", 8, 7, "#813522"),
    ("roast_chicken", "Жареная курица", 6, 5, "#ce6b24"),
    ("egg", "Яйцо", 0, 0, "#fff4d5"),
    ("fried_egg", "Жареное яйцо", 4, 3, "#fffcef"),
    ("milk", "Молоко", 3, 3, "#fff9db"),
    ("soup", "Овощной суп", 8, 7, "#ef8936"),
    ("salad", "Салат", 5, 3, "#86c740"),
    ("apple", "Яблоко", 4, 2, "#cb2730"),
    ("pie", "Яблочный пирог", 8, 8, "#f3ac48"),
    ("bucket", "Деревянное ведро", 0, 0, "#694223"),
    ("iron_bucket", "Железное ведро", 0, 0, "#585962"),
    ("lava_bucket", "Ведро лавы", 0, 0, "#ff7822"),
    ("water_bucket", "Ведро воды", 0, 0, "#4da6ef"),
    ("leather", "Кожа", 0, 0, "#ae6237"),
    ("feather", "Перо", 0, 0, "#deddd6"),
    ("fertilizer", "Удобрение", 0, 0, "#846040"),
];

/// Что во что готовится в печи
pub const COOK: [(&str, &str); 10] = [
    ("iron_ore", "iron_ingot"),
    ("copper_ore", "copper_ingot"),
    ("gold_ore", "gold_ingot"),
    ("potato", "baked_potato"),
    ("beef", "roast_beef"),
    ("mutton", "roast_mutton"),
    ("chicken", "roast_chicken"),
    ("egg", "fried_egg"),
    ("sand", "glass"),
    ("red_sand", "glass"),
];

/// Топливо печи, секунд от штуки
pub const FUELS: [(&str, f64); 8] = [
    ("coal", 80.0),
    ("planks", 16.0),
    ("stick", 5.0),
    ("log", 30.0),
    ("birch_log", 30.0),
    ("spruce_log", 30.0),
    ("acacia_log", 30.0),
    ("hay", 20.0),
];

/// Каменный инструмент держится столько использований, алмазный — втрое дольше
const STONE_USES: u32 = 130;
const STURDY: u32 = STONE_USES * 3;

/// Мотыга, кирка, топор и лопата из одного материала
fn tools(tier: Tier, speed: f64, uses: u32, title: &str) -> [Info; 4] {
    [(ToolKind::Hoe, "ая мотыга"), (ToolKind::Pickaxe, "ая кирка"), (ToolKind::Axe, "ый топор"), (ToolKind::Shovel, "ая лопата")]
        .map(|(kind, end)| {
            let tool = Some(Tool { kind, tier, speed, uses, damage: None });
            Info { tool, ..Info::new(&format!("{}_{}", tier.name(), kind.name()), format!("{title}{end}"), 1) }
        })
}

fn build() -> List {
    let mut items: Vec<Info> = Vec::new();
    for b in &tables().blocks {
        if placeable(b.id) {
            items.push(Info { block: Some(b.id), ..Info::new(&b.name, b.title.clone(), STACK) });
        }
    }
    for (metal, title) in [("iron", "Железный"), ("copper", "Медный"), ("gold", "Золотой")] {
        items.push(Info::new(&format!("{metal}_ingot"), format!("{title} слиток"), STACK));
    }
    let blade = |id: &str, title: &str, tier, uses, damage| Info {
        tool: Some(Tool { kind: ToolKind::Blade, tier, speed: 1.0, uses, damage: Some(damage) }),
        ..Info::new(id, title, 1)
    };
    items.push(blade("iron_sword", "Железный меч", Tier::Iron, 260, 7));
    items.push(Info::new("stick", "Палка", STACK));
    for (tier, speed, uses, title) in
        [(Tier::Iron, 6.0, 260, "Железн"), (Tier::Wood, 2.0, 60, "Деревянн"), (Tier::Stone, 4.0, STONE_USES, "Каменн")]
    {
        items.extend(tools(tier, speed, uses, title));
    }
    items.push(Info::new("bottle", "Стеклянная бутылка", SURVIVAL.bottle_stack));
    for (id, title, dirty) in
        [("bottle_dirty", "Бутылка с грязной водой", true), ("bottle_clean", "Бутылка с чистой водой", false)]
    {
        items.push(Info { dirty: Some(dirty), ..Info::new(id, title, SURVIVAL.bottle_stack) });
    }
    items.push(Info::new("coal", "Уголь", STACK));
    let shears = Tool { kind: ToolKind::Shears, tier: Tier::Stone, speed: 3.0, uses: 96, damage: None };
    items.push(Info { tool: Some(shears), ..Info::new("shears", "Каменные ножницы", 1) });
    for (id, title, food, saturation, color) in GOODS {
        let single = matches!(id, "milk" | "bucket" | "water_bucket" | "lava_bucket" | "iron_bucket");
        let good = Some(Good { food, saturation, color });
        items.push(Info { good, ..Info::new(id, title, if single { 1 } else { STACK }) });
    }
    for (id, title) in [
        ("dark_fiber", "Тёмное волокно"),
        ("dusk_shard", "Сумрачный осколок"),
        ("pelt", "Шкура"),
        ("fang", "Клык"),
        ("stone_core", "Каменное ядро"),
    ] {
        items.push(Info::new(id, title, STACK));
    }
    items.push(blade("stone_sword", "Каменный меч", Tier::Stone, STONE_USES, 6));
    items.push(blade("blunt_stone_sword", "Тупой каменный меч", Tier::Stone, 72, 5));
    items.push(blade("fang_knife", "Костяной нож", Tier::Stone, 90, 6));
    items.push(blade("dusk_blade", "Сумрачный клинок", Tier::Stone, 200, 8));
    for g in &GEAR {
        items.push(Info { wear: Some(g.at), ..Info::new(g.id, g.title, 1) });
    }
    items.push(Info::new("diamond", "Алмаз", STACK));
    items.push(blade("diamond_sword", "Алмазный меч", Tier::Diamond, STURDY, 8));
    items.extend(tools(Tier::Diamond, 8.0, STURDY, "Алмазн"));
    items.push(Info::new("bear_hide", "Медвежья шкура", STACK));
    // Не еда: сытости нет
    let good = Some(Good { food: 0, saturation: 0, color: "#6e4031" });
    items.push(Info { good, ..Info::new("poop", "Какашка", STACK) });
    items.push(Info::new("snowball", "Снежок", STACK));
    let by_name = items.iter().enumerate().map(|(i, info)| (info.id.clone(), Item(i as u16))).collect();
    List { items, by_name }
}

/// Имя блока для правил: разновидности (двери, корешки на стене, лежачие брёвна) считаются одним и тем же
pub fn name_of(id: Id) -> &'static str {
    let t = tables();
    let id = logs::upright(id).unwrap_or(id);
    match t.home.get(id as usize) {
        Some(Some(h)) => h.item,
        _ if land::snow_depth(id).is_some() => "snow",
        _ if roots::is_roots(id) => "roots",
        _ => t.blocks.get(id as usize).map_or("", |b| &b.name),
    }
}

/// Как блок ломается
#[derive(Clone, Copy, Debug)]
struct Digging {
    /// Сколько секунд ломать рукой, если инструмент не нужен (×1.5); None — не ломается
    hard: Option<f64>,
    tool: Option<ToolKind>,
    /// Без инструмента ломается долго и ничего не даёт
    needs: bool,
    /// Самый слабый подходящий инструмент; тот, что слабее, не лучше голой руки
    tier: Tier,
}

/// Какая кирка нужна блоку: железо — от каменной, глубокие руды — от железной
fn ore_tier(name: &str) -> Tier {
    match name {
        "iron_ore" => Tier::Stone,
        "gold_ore" | "diamond_ore" | "abyss_ore" => Tier::Iron,
        _ => Tier::Wood,
    }
}

impl Digging {
    fn suits(&self, tool: Tool) -> bool {
        self.tool == Some(tool.kind) && tool.tier.level() >= self.tier.level()
    }
}

static DIGGING: LazyLock<[Digging; TABLE]> = LazyLock::new(|| {
    use ToolKind::{Axe, Pickaxe, Shovel};
    let base: [(&str, f64, Option<ToolKind>); 20] = [
        ("grass", 0.6, Some(Shovel)),
        ("dirt", 0.5, Some(Shovel)),
        ("sand", 0.5, Some(Shovel)),
        ("gravel", 0.6, Some(Shovel)),
        ("cactus", 0.4, None),
        ("log", 2.0, Some(Axe)),
        ("planks", 2.0, Some(Axe)),
        ("leaves", 0.2, None),
        ("glass", 0.3, None),
        ("stone", 1.5, Some(Pickaxe)),
        ("wool", 0.8, None),
        ("campfire", 0.7, Some(Axe)),
        ("campfire_lit", 0.7, Some(Axe)),
        ("campfire_wet", 0.7, Some(Axe)),
        ("coal_ore", 2.0, Some(Pickaxe)),
        ("mossy_stone", 1.6, Some(Pickaxe)),
        ("workbench", 2.0, Some(Axe)),
        ("furnace", 3.0, Some(Pickaxe)),
        ("roots", 0.35, Some(Shovel)),
        ("clay", 0.35, Some(Shovel)),
    ];
    std::array::from_fn(|i| {
        let id = i as Id;
        let none = Digging { hard: None, tool: None, needs: false, tier: Tier::Wood };
        let Some(block) = tables().blocks.get(i) else { return none };
        let name = name_of(id);
        if let Some(h) = &tables().home[i] {
            let stone = h.item.starts_with("stone");
            let hard = if stone {
                1.5
            } else if h.torch {
                0.1
            } else {
                0.7
            };
            if h.rug {
                return Digging { hard: Some(0.3), ..none };
            }
            return Digging { hard: Some(hard), tool: Some(if stone { Pickaxe } else { Axe }), ..none };
        }
        if let Some(&(_, hard, tool)) = base.iter().find(|b| b.0 == name) {
            return Digging { hard: Some(hard), tool, needs: matches!(name, "stone" | "coal_ore" | "mossy_stone"), ..none };
        }
        if let Some(g) = land::GROUNDS.iter().find(|g| g.name == name) {
            return Digging { hard: Some(g.hard), tool: g.tool, ..none };
        }
        if crate::blocks::is_cave(&block.name) && !block.name.starts_with("lava") {
            let hard = if name.ends_with("_ore") { 2.4 } else { 1.6 };
            return Digging { hard: Some(hard), tool: Some(Pickaxe), needs: true, tier: ore_tier(name) };
        }
        none
    })
});

/// Секунд на единицу твёрдости рукой
pub const HAND_TIME: f64 = 1.5;
/// Во столько раз дольше, если блоку нужен инструмент, а его нет
const NO_TOOL_PENALTY: f64 = 3.3;

/// Время ломания блока, с. Бесконечность — не ломается (коренная порода, вода, воздух)
pub fn break_time(id: Id, item: Option<Item>) -> f64 {
    if let Some(Some(f)) = tables().farm.get(id as usize) {
        return if f.plant {
            0.12
        } else if f.soil {
            0.45
        } else {
            0.9
        };
    }
    let Some(d) = DIGGING.get(id as usize) else { return f64::INFINITY };
    let Some(hard) = d.hard else { return f64::INFINITY };
    let base = hard * HAND_TIME;
    match item.and_then(Item::tool) {
        Some(tool) if d.suits(tool) => base / tool.speed,
        _ if d.needs => base * NO_TOOL_PENALTY,
        _ => base,
    }
}

/// Подходит ли инструмент к блоку (для износа и подсказок)
pub fn right_tool(id: Id, item: Option<Item>) -> bool {
    let tool = item.and_then(Item::tool);
    tool.is_some_and(|t| DIGGING.get(id as usize).is_some_and(|d| d.suits(t)))
}

/// Из какой доли листьев выпадает саженец
const SAPLING_CHANCE: f64 = 0.05;

fn sapling(leaf: Id, r: f64) -> Vec<Stack> {
    saplings::of_leaf(leaf).filter(|_| r >= 1.0 - SAPLING_CHANCE).map(|name| Stack::of(name, 1)).into_iter().collect()
}

/// Что выпадает из сломанного блока
pub fn drops(id: Id, item: Option<Item>, random: &mut Mulberry32) -> Vec<Stack> {
    let one = |name: &str| vec![Stack::of(name, 1)];
    if let Some(Some(f)) = tables().farm.get(id as usize) {
        if let (Some(crop), Some(seed)) = (f.crop, f.seed) {
            if !f.ripe {
                return one(seed);
            }
            let mut out = vec![Stack::of(crop, 2 + random.below(2) as u32)];
            if seed != crop {
                out.push(Stack::of(seed, 2));
            }
            return out;
        }
        if f.soil {
            return one("dirt");
        }
        return match f.item {
            "tall_grass" | "steppe_grass" => one("seeds"),
            "dead_bush" => vec![Stack::of("stick", 1 + random.below(2) as u32)],
            "bush" => vec![Stack::of("berries", 2)],
            item => {
                let mut out = one(item);
                out.extend(f.potted.map(|p| Stack::of(p, 1)));
                if f.item == "trough" && f.state != 0 {
                    out.push(Stack::of("wheat", u32::from(f.state)));
                }
                out
            }
        };
    }
    let Some(d) = DIGGING.get(id as usize).filter(|d| d.hard.is_some()) else { return Vec::new() };
    let right = right_tool(id, item);
    if land::snow_depth(id).is_some() {
        return if right { one("snowball") } else { Vec::new() };
    }
    if id == crate::blocks::SNOW && right {
        return vec![Stack::of("snowball", 8)];
    }
    if d.needs && !right {
        return Vec::new();
    }
    let name = name_of(id);
    match name {
        "grass" => return one("dirt"),
        "stone" => return one("cobblestone"),
        "glass" => return Vec::new(),         // стекло бьётся
        "ice" if !right => return Vec::new(), // лёд целым — только киркой
        "leaves" => {
            let r = random.next();
            return if r < 0.12 {
                one("stick") // иногда — веточка
            } else if r < 0.18 {
                one("apple")
            } else {
                sapling(id, r)
            };
        }
        "coal_ore" => return one("coal"),
        "diamond_ore" => return one("diamond"),
        "campfire_lit" | "campfire_wet" => return one("campfire"), // костёр гаснет и выпадает целым
        _ => {}
    }
    if let Some(g) = land::GROUNDS.iter().find(|g| g.name == name) {
        if let Some(drop) = g.drop {
            return one(drop);
        }
        if g.leaf {
            let r = random.next();
            return if r < 0.12 { one("stick") } else { sapling(id, r) };
        }
    }
    one(name)
}

/// Урон удара в половинках сердца: рукой и блоком — 1, инструментом — больше, у клинков свой
pub fn attack_damage(item: Option<Item>) -> i32 {
    let Some(tool) = item.and_then(Item::tool) else { return 1 };
    let base = match tool.kind {
        ToolKind::Shovel => 2,
        ToolKind::Pickaxe => 3,
        ToolKind::Axe => 4,
        ToolKind::Hoe | ToolKind::Shears | ToolKind::Blade => 1,
    };
    tool.damage.unwrap_or(base + tool.tier.level())
}

/// Где в рецепте булыжник, годится и цельный камень, где бревно или песок — любая порода и любой цвет
pub fn fits(need: &str, item: Item) -> bool {
    let kind = |table: &[u8; TABLE]| item.block().is_some_and(|b| table[b as usize] == 1);
    need == item.name()
        || match need {
            "cobblestone" => item.name() == "stone",
            "log" => kind(&tables().log_kind),
            "sand" => kind(&tables().sand_kind),
            _ => false,
        }
}

/// Рецепт сетки 2×2: узор строками, можно зеркалить по горизонтали и сдвигать
pub struct Recipe {
    pub pattern: &'static [&'static [Option<&'static str>]],
    pub out: (&'static str, u32),
    /// Подсказка под рецептом в книге. {use} — клавиша взаимодействия, какая назначена сейчас
    pub hint: Option<&'static str>,
}

const fn recipe(pattern: &'static [&'static [Option<&'static str>]], out: (&'static str, u32)) -> Recipe {
    Recipe { pattern, out, hint: None }
}
const fn hinted(pattern: &'static [&'static [Option<&'static str>]], out: (&'static str, u32), hint: &'static str) -> Recipe {
    Recipe { pattern, out, hint: Some(hint) }
}

pub static RECIPES: [Recipe; 18] = [
    hinted(&[&[Some("cobblestone"), Some("cobblestone")], &[Some("stick"), None]], ("stone_sword", 1), "6 урона"),
    recipe(&[&[Some("dark_fiber"), Some("dark_fiber")]], ("wool", 1)),
    recipe(&[&[Some("pelt")]], ("leather", 2)),
    hinted(&[&[Some("fang")], &[Some("stick")]], ("fang_knife", 1), "6 урона"),
    hinted(&[&[Some("dusk_shard"), Some("fang")], &[Some("dark_fiber"), Some("stick")]], ("dusk_blade", 1), "8 урона"),
    hinted(&[&[Some("stone_core")], &[Some("coal")]], ("furnace", 1), "Печь без верстака"),
    recipe(&[&[Some("log")]], ("planks", 4)),
    recipe(&[&[Some("planks")], &[Some("planks")]], ("stick", 4)),
    recipe(&[&[Some("sand"), Some("sand")], &[Some("sand"), Some("sand")]], ("glass", 1)),
    recipe(&[&[Some("planks"), Some("planks")], &[Some("stick"), Some("stick")]], ("wood_pickaxe", 1)),
    recipe(&[&[Some("planks"), Some("planks")], &[Some("planks"), Some("stick")]], ("wood_axe", 1)),
    recipe(&[&[Some("planks")], &[Some("stick")]], ("wood_shovel", 1)),
    recipe(&[&[Some("cobblestone"), Some("cobblestone")], &[Some("stick"), Some("stick")]], ("stone_pickaxe", 1)),
    recipe(&[&[Some("cobblestone"), Some("cobblestone")], &[Some("cobblestone"), Some("stick")]], ("stone_axe", 1)),
    recipe(&[&[Some("cobblestone")], &[Some("stick")]], ("stone_shovel", 1)),
    hinted(&[&[Some("glass")], &[Some("glass")]], ("bottle", 2), "{use} пустой бутылкой по воде — набрать воду"),
    hinted(
        &[&[Some("stick"), Some("stick")], &[Some("log"), Some("log")]],
        ("campfire", 1),
        "Поставьте и подбросьте топливо ({use} палкой, доской, бревном или углём)",
    ),
    hinted(
        &[&[Some("planks"), Some("log")], &[Some("cobblestone"), Some("planks")]],
        ("workbench", 1),
        "Верстак для печи и особых рецептов",
    ),
];

/// Подсказки в книге рецептов: что делается без сетки создания. Первое — предмет для картинки
pub const HOW_TO: [(Option<&str>, &str); 7] = [
    (Some("bottle"), "Набрать воду: {use} пустой бутылкой по воде. Озеро, река, море — грязная вода, родник — чистая."),
    (
        Some("bottle_clean"),
        "Выпить: удерживайте {use} с бутылкой воды. Грязная вода может отравить, кипячёная и родниковая — нет.",
    ),
    (Some("campfire"), "Разжечь костёр: {use} по костру палкой, доской, бревном или углём (уголь горит дольше всех)."),
    (Some("bottle_dirty"), "Вскипятить: {use} бутылкой грязной воды по горящему костру и постойте рядом, пока не закипит."),
    (Some("coal"), "Уголь — из угольной руды киркой: в камне гор и в стенах заброшенных шахт."),
    (
        Some("miner_helmet"),
        "Снаряжение собирают на верстаке. Надеть: {use} с вещью в руке или положить её в свою ячейку рядом с персонажем.",
    ),
    (None, "Попить без бутылки: удерживайте {use} пустой рукой, глядя на воду. Родник безопасен, морская вода только сушит."),
];

/// Что получится из сетки 2×2
pub fn craft_result(grid: &[Option<Stack>]) -> Option<Stack> {
    let at = |r: usize, c: usize| grid[r * 2 + c].map(|s| s.item);
    // Обрезаем пустые строки и столбцы
    let rows: Vec<usize> = (0..2).filter(|&r| (0..2).any(|c| at(r, c).is_some())).collect();
    let cols: Vec<usize> = (0..2).filter(|&c| (0..2).any(|r| at(r, c).is_some())).collect();
    if rows.is_empty() {
        return None;
    }
    let same = |pattern: &[&[Option<&str>]], mirror: bool| {
        pattern.len() == rows.len()
            && pattern[0].len() == cols.len()
            && pattern.iter().zip(&rows).all(|(line, &r)| {
                cols.iter().enumerate().all(|(i, &c)| {
                    let need = line[if mirror { line.len() - 1 - i } else { i }];
                    match (need, at(r, c)) {
                        (Some(need), Some(item)) => fits(need, item),
                        (need, item) => need.is_none() && item.is_none(),
                    }
                })
            })
    };
    RECIPES.iter().find(|r| same(r.pattern, false) || same(r.pattern, true)).map(|r| Stack::of(r.out.0, r.out.1))
}
