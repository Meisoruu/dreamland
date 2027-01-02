//! Типы блоков. Имя передаётся по сети и хранится в сохранении мира, номер — в сообщениях `chunk` и `blocks`.
//! Таблицы сверяет с игрой на JavaScript тест `tables`.

mod campfire;
mod caves;
pub mod emission;
pub mod farm;
pub mod home;
mod ids;
pub mod land;
mod lantern;
pub mod logs;
pub mod roots;
pub mod saplings;
pub mod shapes;

use std::collections::HashMap;
use std::sync::LazyLock;

use crate::config::{LIGHT_CAMPFIRE, water};
pub use emission::emit_color;
use farm::Farm;
use home::Home;
pub use ids::*;

/// Номер блока
pub type Id = u16;
/// Размер быстрых таблиц: номеров меньше 512
pub const TABLE: usize = 512;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Air,
    /// Непрозрачный куб
    Solid,
    /// С прозрачными точками
    Cutout,
    /// Полупрозрачная вода
    Water,
}

#[derive(Debug)]
pub struct Block {
    pub id: Id,
    pub name: String,
    pub title: String,
    pub kind: Kind,
    /// Плитки: верх, бок, низ
    pub tiles: [u16; 3],
}

/// Коробка модели в шестнадцатых долях блока. Порядок плиток: −X, +X, −Y, +Y, −Z, +Z
#[derive(Clone, Debug)]
pub struct ModelBox {
    pub bounds: [f64; 6],
    pub tiles: [u16; 6],
    /// Подвижная часть (створка, крышка, пламя); 0 — неподвижна
    pub motion: u8,
    /// Один тексель на 1/16 блока, середина бруска — середина плитки
    pub farm_uv: bool,
    /// Место в плитке — как в блоке, плюс сдвиг
    pub block_uv: Option<[f64; 3]>,
}

/// Все таблицы свойств по номеру блока
pub struct Tables {
    pub blocks: Vec<Block>,
    pub by_name: HashMap<String, Id>,
    /// Закрывает соседние грани и даёт затенение
    pub opaque: [u8; TABLE],
    /// Сквозь него нельзя пройти
    pub solid: [u8; TABLE],
    /// Грань между двумя такими блоками не рисуем (стекло)
    pub cull_same: [u8; TABLE],
    /// Вода любого вида
    pub liquid: [u8; TABLE],
    /// Низкий блок: высота модели (доля блока); 0 — полный куб
    pub low: [f32; TABLE],
    /// Уровень света источника
    pub emit: [u8; TABLE],
    pub tile_of: [[u16; 3]; TABLE],
    pub log_kind: [u8; TABLE],
    /// Бревно лежит набок: 1 — вдоль X, 3 — вдоль Z, 0 — всё остальное. Плитка бока у него — торец
    pub lying: [u8; TABLE],
    pub leaf_kind: [u8; TABLE],
    /// Сыплется, на нём растёт кактус
    pub sand_kind: [u8; TABLE],
    /// Держит растения и поддаётся мотыге
    pub soil_kind: [u8; TABLE],
    /// Пучки травы на дёрне: плитка (0 — не растут)
    pub tuft: [u16; TABLE],
    /// Модели из коробок; пусто — обычный куб
    pub models: Vec<Vec<ModelBox>>,
    pub home: Vec<Option<Home>>,
    pub farm: Vec<Option<Farm>>,
    /// Предмет фермы или растение → номера его состояний по порядку
    pub ids: HashMap<&'static str, Vec<Id>>,
    /// Предмет дома → номера по `state · 4 + d`
    pub variants: HashMap<&'static str, Vec<Option<Id>>>,
}

impl Tables {
    pub fn id(&self, name: &str) -> Option<Id> {
        self.by_name.get(name).copied()
    }
}

/// Вода по уровням: ближе к источнику — выше
pub const WATER_FLOW: [Id; 7] =
    [WATER_FLOW_1, WATER_FLOW_2, WATER_FLOW_3, WATER_FLOW_4, WATER_FLOW_5, WATER_FLOW_6, WATER_FLOW_7];
pub const LAVA_FLOW: [Id; 3] = [LAVA_RUN, LAVA_THIN, LAVA_EDGE];
pub const LAVA_IDS: [Id; 5] = [LAVA, LAVA_RUN, LAVA_THIN, LAVA_EDGE, LAVA_FALLING];

#[inline]
pub fn is_lava(id: Id) -> bool {
    matches!(id, LAVA | LAVA_RUN | LAVA_THIN | LAVA_EDGE | LAVA_FALLING)
}

pub fn lava_amount(id: Id) -> i32 {
    match id {
        LAVA | LAVA_FALLING => 8,
        LAVA_RUN => 6,
        LAVA_THIN => 4,
        LAVA_EDGE => 2,
        _ => 0,
    }
}

#[inline]
pub fn lava_height(id: Id, above: Id) -> f64 {
    if is_lava(above) { 1.0 } else { f64::from(lava_amount(id)) / 9.0 }
}

#[inline]
pub fn is_water(id: Id) -> bool {
    matches!(id, WATER | SPRING_WATER | WATER_FALLING) || (WATER_FLOW_1..=WATER_FLOW_7).contains(&id)
}

#[inline]
pub fn is_water_source(id: Id) -> bool {
    id == WATER || id == SPRING_WATER
}

pub fn water_level(id: Id) -> i32 {
    if (WATER_FLOW_1..=WATER_FLOW_7).contains(&id) { i32::from(id - WATER_FLOW_1) + 1 } else { 0 }
}

/// Целый куб: на него можно ставить, за ним не дует. Стекло и лёд прозрачны, но тоже целые
#[inline]
pub fn full(id: Id) -> bool {
    tables().opaque[id as usize] != 0 || matches!(id, GLASS | ICE)
}

/// Высота воды в клетке: 0 — это не вода, 1 — над ней тоже вода или лёд
#[inline]
pub fn liquid_height(id: Id, above: Id) -> f64 {
    if !is_water(id) {
        0.0
    } else if is_water(above) || (above == ICE && water_level(id) == 0) {
        1.0
    } else {
        match water_level(id) {
            0 => 1.0 - water::SURFACE_DROP,
            level => (water::FLOW_NUMERATOR - f64::from(level)) / water::FLOW_DENOMINATOR,
        }
    }
}

/// Держится ли растение на блоке under: обычное — на почве и грядке, сухое — ещё и на песке, кувшинка — на воде
pub fn plant_holds(plant: Id, under: Id) -> bool {
    let t = tables();
    let on = t.farm[plant as usize].as_ref().and_then(|f| f.on);
    if on == Some("water") {
        return is_water_source(under);
    }
    let u = under as usize;
    t.soil_kind[u] == 1 || t.farm[u].as_ref().is_some_and(|f| f.soil) || (on == Some("sand") && t.sand_kind[u] == 1)
}

/// Что остаётся на месте сломанного блока: сверху затекает вода, лёд над водой тает
pub fn left_after(id: Id, above: Id, below: Id) -> Id {
    if land::snow_depth(id).is_some_and(|n| n > 1) {
        id - 1
    } else if is_water(above) {
        WATER_FLOW_1
    } else if id == ICE && is_water(below) {
        WATER
    } else {
        AIR
    }
}

pub fn is_campfire(id: Id) -> bool {
    matches!(id, CAMPFIRE | CAMPFIRE_LIT | CAMPFIRE_WET)
}

/// Предмет — своя маленькая модель: корешки, фонарь, факел, костёр
pub fn is_model_item(id: Id) -> bool {
    is_campfire(id) || id == LANTERN || roots::is_roots(id) || home::variant("torch", 0, 0) == Some(id)
}

/// Пустой номер: такого блока в игре нет, место ждёт нового
pub fn is_free(id: Id) -> bool {
    matches!(id, FREE_1 | FREE_2)
}

/// Порода, руда, рельсы — всё, что игра добавила с пещерами
pub fn is_cave(name: &str) -> bool {
    caves::names().any(|n| n == name)
}

/// Что игрок может поставить (сервер проверяет по этому же списку)
pub fn placeable(id: Id) -> bool {
    static LIST: LazyLock<[bool; TABLE]> = LazyLock::new(|| {
        let t = tables();
        let mut out = [false; TABLE];
        for b in t.blocks.iter().filter(|b| is_cave(&b.name) && !is_lava(b.id)) {
            out[b.id as usize] = true;
        }
        for item in farm::GOODS {
            out[t.ids[item][0] as usize] = true;
        }
        for id in [
            GRASS,
            DIRT,
            STONE,
            SAND,
            GRAVEL,
            CACTUS,
            LOG,
            LEAVES,
            PLANKS,
            GLASS,
            WOOL,
            CAMPFIRE,
            MOSSY_STONE,
            WORKBENCH,
            FURNACE,
        ] {
            out[id as usize] = true;
        }
        for v in t.variants.values() {
            out[v[0].unwrap() as usize] = true;
        }
        for g in land::GROUNDS.iter().map(|g| g.name).chain(land::PLANTS.iter().map(|p| p.0)) {
            out[t.by_name[g] as usize] = true;
        }
        for id in saplings::all() {
            out[id as usize] = true;
        }
        out
    });
    LIST.get(id as usize).copied().unwrap_or(false)
}

/// Падают без опоры
#[inline]
pub fn falls(id: Id) -> bool {
    matches!(id, SAND | GRAVEL | RED_SAND)
}

/// Собирает список блоков в том же порядке, что игра на JavaScript
pub(crate) struct Builder {
    pub blocks: Vec<Block>,
    pub models: Vec<Vec<ModelBox>>,
    pub home: Vec<Option<Home>>,
    pub farm: Vec<Option<Farm>>,
    pub ids: HashMap<&'static str, Vec<Id>>,
    pub variants: HashMap<&'static str, Vec<Option<Id>>>,
    tiles: HashMap<&'static str, u16>,
}

impl Builder {
    fn new() -> Self {
        Self {
            blocks: Vec::new(),
            models: Vec::new(),
            home: Vec::new(),
            farm: Vec::new(),
            ids: HashMap::new(),
            variants: HashMap::new(),
            tiles: TILE_NAMES.iter().enumerate().map(|(i, &n)| (n, i as u16)).collect(),
        }
    }

    pub fn tile(&self, name: &str) -> u16 {
        *self.tiles.get(name).unwrap_or_else(|| panic!("нет плитки {name}"))
    }

    pub fn next_id(&self) -> Id {
        self.blocks.len() as Id
    }

    /// Новый блок: плитки верха, бока и низа
    pub fn def(&mut self, name: impl Into<String>, title: impl Into<String>, kind: Kind, [top, side, bottom]: [&str; 3]) -> Id {
        let id = self.next_id();
        let tiles = [self.tile(top), self.tile(side), self.tile(bottom)];
        self.blocks.push(Block { id, name: name.into(), title: title.into(), kind, tiles });
        self.models.push(Vec::new());
        self.home.push(None);
        self.farm.push(None);
        id
    }
}

static TABLES: LazyLock<Tables> = LazyLock::new(build);

/// Таблицы собираются один раз, при первом обращении
#[inline]
pub fn tables() -> &'static Tables {
    &TABLES
}

fn build() -> Tables {
    use Kind::{Air, Cutout, Solid, Water};
    let mut b = Builder::new();
    let one = |t| [t, t, t];
    b.def("air", "Воздух", Air, one("dirt"));
    b.def("grass", "Трава", Solid, ["grass_top", "grass_side", "dirt"]);
    b.def("dirt", "Земля", Solid, one("dirt"));
    b.def("stone", "Камень", Solid, one("stone"));
    b.def("sand", "Песок", Solid, one("sand"));
    b.def("gravel", "Гравий", Solid, one("gravel"));
    b.def("cactus", "Кактус", Solid, ["cactus_top", "cactus_side", "cactus_top"]);
    b.def("log", "Дерево", Solid, ["log_top", "log_side", "log_top"]);
    b.def("leaves", "Листва", Cutout, one("leaves"));
    b.def("planks", "Доски", Solid, one("planks"));
    b.def("glass", "Стекло", Cutout, one("glass"));
    b.def("water", "Вода", Water, one("water"));
    b.def("bedrock", "Коренная порода", Solid, one("bedrock"));
    b.def("wool", "Шерсть", Solid, one("wool"));
    b.def("spring_water", "Родниковая вода", Water, one("spring_water"));
    b.def("campfire", "Костёр", Cutout, ["campfire_top", "campfire_side", "log_top"]);
    b.def("campfire_lit", "Горящий костёр", Cutout, ["campfire_lit_top", "campfire_lit_side", "log_top"]);
    b.def("coal_ore", "Угольная руда", Solid, one("coal_ore"));
    b.def("mossy_stone", "Мшистый камень", Solid, one("mossy_stone"));
    for i in 1..=7 {
        b.def(format!("water_flow_{i}"), format!("Текучая вода {i}"), Water, one("water"));
    }
    b.def("campfire_wet", "Потухший мокрый костёр", Cutout, ["campfire_wet_top", "campfire_wet_side", "log_top"]);
    b.def("workbench", "Верстак", Solid, ["workbench_top", "workbench_side", "log_top"]);
    b.def("furnace", "Печь", Solid, ["stone", "furnace_front", "stone"]);

    home::install(&mut b);
    farm::install(&mut b);
    b.def("water_falling", "Падающая вода", Water, one("water"));
    caves::install(&mut b);
    roots::install(&mut b);
    land::install(&mut b);
    lantern::install(&mut b);
    campfire::install(&mut b);
    caves::install_newest(&mut b);
    logs::install(&mut b);
    saplings::install(&mut b);
    home::install_rug(&mut b);
    land::install_snow(&mut b);
    finish(b)
}

/// Быстрые таблицы свойств по готовому списку
fn finish(b: Builder) -> Tables {
    let zero = [0u8; TABLE];
    let mut t = Tables {
        by_name: b.blocks.iter().map(|b| (b.name.clone(), b.id)).collect(),
        opaque: zero,
        solid: zero,
        cull_same: zero,
        liquid: zero,
        low: [0.0; TABLE],
        emit: zero,
        tile_of: [[0; 3]; TABLE],
        log_kind: zero,
        lying: zero,
        leaf_kind: zero,
        sand_kind: zero,
        soil_kind: zero,
        tuft: [0; TABLE],
        models: b.models,
        home: b.home,
        farm: b.farm,
        ids: b.ids,
        variants: b.variants,
        blocks: b.blocks,
    };
    for b in &t.blocks {
        let i = b.id as usize;
        if let Some(depth) = land::snow_depth(b.id) {
            t.low[i] = f32::from(depth) / 8.0;
        }
        t.opaque[i] = u8::from(b.kind == Kind::Solid);
        let thin = t.home[i].as_ref().is_some_and(|h| h.torch || h.rug) || t.farm[i].as_ref().is_some_and(|f| f.plant);
        t.solid[i] = u8::from(!thin && matches!(b.kind, Kind::Solid | Kind::Cutout));
        t.liquid[i] = u8::from(b.kind == Kind::Water);
        t.tile_of[i] = b.tiles;
    }
    for id in [WEB, PICK, RAIL, RAIL_X, LANTERN].into_iter().chain(roots::ROOTS) {
        t.solid[id as usize] = 0;
    }
    for id in LAVA_IDS {
        let i = id as usize;
        t.solid[i] = 0;
        t.cull_same[i] = 1;
        t.low[i] = lava_height(id, AIR) as f32;
    }
    t.cull_same[GLASS as usize] = 1;
    t.cull_same[ICE as usize] = 1;
    t.log_kind[LOG as usize] = 1;
    t.leaf_kind[LEAVES as usize] = 1;
    t.sand_kind[SAND as usize] = 1;
    t.soil_kind[GRASS as usize] = 1;
    t.soil_kind[DIRT as usize] = 1;
    t.tuft[GRASS as usize] = tile::WILD_TUFT;
    for g in land::GROUNDS {
        let i = t.by_name[g.name] as usize;
        t.log_kind[i] = u8::from(g.log);
        t.leaf_kind[i] = u8::from(g.leaf);
        t.sand_kind[i] = u8::from(g.sand);
        t.soil_kind[i] = u8::from(g.soil);
        if let Some(tuft) = g.tuft {
            t.tuft[i] = TILE_NAMES.iter().position(|&n| n == tuft).unwrap() as u16;
        }
    }
    for id in 0..t.blocks.len() {
        if let Some(axis) = logs::axis(id as Id) {
            t.log_kind[id] = 1;
            t.lying[id] = axis as u8 + 1;
        }
    }
    // Костёр — низкая куча поленьев
    for id in [CAMPFIRE, CAMPFIRE_LIT, CAMPFIRE_WET] {
        t.low[id as usize] = 7.0 / 16.0;
    }
    emission::install(&mut t, LIGHT_CAMPFIRE);
    t
}
