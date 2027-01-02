//! Блоки биомов: земли, деревья и растения. Порядок = порядок номеров: новые — только в конец

use super::farm::Farm;
use super::{Builder, Kind, ModelBox};
use crate::items::ToolKind;

pub struct Ground {
    pub name: &'static str,
    pub title: &'static str,
    /// Плитки: верх, бок, низ
    pub tiles: [&'static str; 3],
    /// Держит растения и поддаётся мотыге
    pub soil: bool,
    /// Пучки травы, что растут на дёрне
    pub tuft: Option<&'static str>,
    /// Сыплется, на нём растёт кактус
    pub sand: bool,
    pub log: bool,
    pub leaf: bool,
    /// Сквозь него видно
    pub clear: bool,
    /// Сколько ломать рукой и чем быстрее
    pub hard: f64,
    pub tool: Option<ToolKind>,
    /// Что выпадает, если не сам блок
    pub drop: Option<&'static str>,
}

const fn ground(name: &'static str, title: &'static str, tiles: [&'static str; 3]) -> Ground {
    Ground {
        name,
        title,
        tiles,
        soil: false,
        tuft: None,
        sand: false,
        log: false,
        leaf: false,
        clear: false,
        hard: 0.8,
        tool: Some(ToolKind::Shovel),
        drop: None,
    }
}
const fn turf(name: &'static str, title: &'static str, tiles: [&'static str; 3], tuft: Option<&'static str>) -> Ground {
    Ground { soil: true, tuft, hard: 0.6, drop: Some("dirt"), ..ground(name, title, tiles) }
}
const fn log(name: &'static str, title: &'static str, top: &'static str, side: &'static str) -> Ground {
    Ground { log: true, hard: 2.0, tool: Some(ToolKind::Axe), ..ground(name, title, [top, side, top]) }
}
const fn leaf(name: &'static str, title: &'static str, tiles: [&'static str; 3]) -> Ground {
    Ground { leaf: true, hard: 0.2, tool: None, ..ground(name, title, tiles) }
}

pub static GROUNDS: &[Ground] = &[
    Ground {
        drop: None, ..turf("rooted_dirt", "Земля с корнями", ["rooted_top", "rooted_dirt", "rooted_dirt"], None)
    },
    turf("snowy_grass", "Земля под снегом", ["snow", "snow_side", "dirt"], Some("frost_tuft")),
    Ground { hard: 0.3, ..ground("snow", "Снег", ["snow"; 3]) },
    Ground { clear: true, hard: 0.5, tool: Some(ToolKind::Pickaxe), ..ground("ice", "Лёд", ["ice"; 3]) },
    turf("podzol", "Лесная подстилка", ["podzol_top", "podzol_side", "dirt"], None),
    turf("dry_grass", "Сухая трава", ["dry_top", "dry_side", "dirt"], Some("dry_tuft")),
    turf("bog_grass", "Болотный дёрн", ["bog_top", "bog_side", "dirt"], Some("sedge")),
    Ground { hard: 0.5, drop: None, ..turf("mud", "Ил", ["mud"; 3], None) },
    Ground { sand: true, hard: 0.5, ..ground("red_sand", "Красный песок", ["red_sand"; 3]) },
    ground("clay_red", "Красная глина", ["clay_red"; 3]),
    ground("clay_orange", "Рыжая глина", ["clay_orange"; 3]),
    ground("clay_pale", "Светлая глина", ["clay_pale"; 3]),
    log("birch_log", "Берёзовое бревно", "birch_top", "birch_side"),
    log("spruce_log", "Еловое бревно", "spruce_top", "spruce_side"),
    log("acacia_log", "Бревно акации", "acacia_top", "acacia_side"),
    leaf("birch_leaves", "Листва берёзы", ["birch_leaves"; 3]),
    leaf("spruce_leaves", "Хвоя", ["spruce_leaves"; 3]),
    leaf("snowy_leaves", "Хвоя под снегом", ["snow_leaves_top", "snow_leaves_side", "spruce_leaves"]),
    leaf("acacia_leaves", "Листва акации", ["acacia_leaves"; 3]),
    leaf("willow_leaves", "Листва ивы", ["acacia_leaves", "willow_leaves", "acacia_leaves"]),
];

/// Растение: имя, название, прицельная коробка и где ещё растёт, кроме обычной земли
type Plant = (&'static str, &'static str, &'static str, [i32; 6], Option<&'static str>);

/// Рисунок каждого — плитка bloom_<имя>, кувшинка лежит на воде
pub const PLANTS: [Plant; 7] = [
    ("steppe_grass", "Степная трава", "bloom_steppe_grass", [2, 0, 2, 14, 14, 14], None),
    ("dead_bush", "Сухой куст", "bloom_dead_bush", [3, 0, 3, 13, 12, 13], Some("sand")),
    ("reeds", "Камыш", "bloom_reeds", [3, 0, 3, 13, 16, 13], Some("sand")),
    ("lavender", "Лаванда", "bloom_lavender", [3, 0, 3, 13, 13, 13], None),
    ("tulip", "Тюльпан", "bloom_tulip", [5, 0, 5, 11, 12, 11], None),
    ("fly_agaric", "Мухомор", "bloom_fly_agaric", [4, 0, 4, 12, 10, 12], None),
    ("lily_pad", "Кувшинка", "bloom_lily_pad", [1, -2, 1, 15, -1, 15], Some("water")),
];

fn picture(b: &Builder, bounds: [i32; 6], tile: &str) -> ModelBox {
    ModelBox { bounds: bounds.map(f64::from), tiles: [b.tile(tile); 6], motion: 0, farm_uv: true, block_uv: None }
}

/// От одной восьмой до половины блока — на сугроб можно шагнуть без прыжка.
pub const FIRST_LAYER: super::Id = super::BEAR_RUG_3_3 + 1;
pub const LAYERS: u16 = 4;
/// Предел осадков, независимо от числа поддерживаемых моделей и полного блока.
pub const MAX_NATURAL_LAYERS: u16 = 4;
const _: () = assert!(MAX_NATURAL_LAYERS > 0 && MAX_NATURAL_LAYERS <= LAYERS);

pub fn supports_snow(id: super::Id) -> bool {
    super::full(id) || super::tables().leaf_kind[id as usize] != 0
}

pub fn turf_under(id: super::Id, above: super::Id) -> super::Id {
    if !matches!(id, super::GRASS | super::SNOWY_GRASS) {
        return id;
    }
    if above == super::SNOW || snow_depth(above).is_some() { super::SNOWY_GRASS } else { super::GRASS }
}

/// Установка сверху заменяет снег. При боковом клике проверяется соседняя клетка.
pub fn replaces_snow(block: super::Id, target: super::Id) -> bool {
    snow_depth(target).is_some() && supports_snow(block)
}

pub fn snow_depth(id: super::Id) -> Option<u16> {
    (FIRST_LAYER..FIRST_LAYER + LAYERS).contains(&id).then(|| id - FIRST_LAYER + 1)
}

pub(super) fn install_snow(b: &mut Builder) {
    for depth in 1..=LAYERS {
        let id = b.def(format!("snow_layer_{depth}"), "Слой снега", Kind::Cutout, ["snow"; 3]);
        debug_assert_eq!(snow_depth(id), Some(depth));
        b.models[id as usize] = vec![picture(b, [0, 0, 0, 16, 2 * i32::from(depth), 16], "snow")];
    }
}

pub(super) fn install(b: &mut Builder) {
    for g in GROUNDS {
        b.def(g.name, g.title, if g.leaf || g.clear { Kind::Cutout } else { Kind::Solid }, g.tiles);
    }
    for (name, title, art, bounds, on) in PLANTS {
        let id = b.def(name, title, Kind::Cutout, [art; 3]);
        b.ids.insert(name, vec![id]);
        b.farm[id as usize] = Some(Farm { plant: true, flower: on != Some("water"), on, ..Farm::new(name, 0) });
        b.models[id as usize] = vec![picture(b, bounds, art)];
    }
    // Эти цветы можно посадить в горшок
    for (name, art) in [("lavender", "pot_lavender"), ("tulip", "pot_tulip")] {
        let state = b.ids["pot"].len();
        let empty = b.ids["pot"][0] as usize;
        let title = b.blocks[empty].title.clone();
        let id = b.def(format!("pot_{state}"), title, Kind::Cutout, ["terracotta"; 3]);
        b.ids.get_mut("pot").unwrap().push(id);
        b.farm[id as usize] = Some(Farm { potted: Some(name), ..Farm::new("pot", state as u8) });
        let mut model = b.models[empty].clone();
        model.push(picture(b, [5, 6, 5, 11, 14, 11], art));
        b.models[id as usize] = model;
    }
}
