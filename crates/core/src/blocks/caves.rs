//! Блоки пещер и шахт. Модели — в шестнадцатых долях блока. Порядок менять нельзя: новые — только в конец

use super::{Builder, Kind, ModelBox};

type Shape = (&'static str, &'static str, &'static [([i32; 6], Option<&'static str>)]);

const ROCKS: [(&str, &str); 13] = [
    ("limestone", "Известняк"),
    ("granite", "Гранит"),
    ("slate", "Глубинный сланец"),
    ("basalt", "Базальт"),
    ("clay", "Глина"),
    ("copper_ore", "Медная руда"),
    ("iron_ore", "Железная руда"),
    ("gold_ore", "Золотая руда"),
    ("abyss_ore", "Ночная руда"),
    ("magma", "Магматическая порода"),
    ("lava", "Лава"),
    ("lava_run", "Поток лавы"),
    ("lava_thin", "Край лавы"),
];

const SHAPES: [Shape; 8] = [
    (
        "crystal",
        "Лазурный кристалл",
        &[
            ([1, 0, 3, 5, 8, 8], None),
            ([5, 0, 5, 11, 15, 11], None),
            ([7, 15, 7, 10, 16, 10], None),
            ([10, 0, 9, 15, 10, 14], None),
        ],
    ),
    ("amethyst", "Аметист", &[([3, 6, 4, 8, 16, 9], None), ([8, 1, 7, 13, 16, 12], None)]),
    ("roots", "Корешки", &[([3, 2, 2, 5, 16, 4], None), ([6, 9, 4, 9, 16, 8], None), ([10, 5, 9, 12, 16, 11], None)]),
    (
        "rail",
        "Старые рельсы",
        &[
            ([0, 0, 2, 16, 1, 5], Some("planks")),
            ([0, 0, 11, 16, 1, 14], Some("planks")),
            ([3, 1, 0, 5, 2, 16], None),
            ([11, 1, 0, 13, 2, 16], None),
        ],
    ),
    // Модель фонаря — своя, из lantern.rs: здесь прежняя заготовка, она её заменяет
    ("lantern", "Погасший фонарь", &[]),
    (
        "rail_x",
        "Старые рельсы поперёк",
        &[
            ([2, 0, 0, 5, 1, 16], Some("planks")),
            ([11, 0, 0, 14, 1, 16], Some("planks")),
            ([0, 1, 3, 16, 2, 5], None),
            ([0, 1, 11, 16, 2, 13], None),
        ],
    ),
    (
        "web",
        "Паутина",
        &[
            ([0, 0, 7, 2, 2, 8], None),
            ([2, 2, 7, 4, 4, 8], None),
            ([4, 4, 7, 6, 6, 8], None),
            ([6, 6, 7, 8, 8, 8], None),
            ([8, 8, 7, 10, 10, 8], None),
            ([10, 10, 7, 12, 12, 8], None),
            ([12, 12, 7, 14, 14, 8], None),
            ([14, 14, 7, 16, 16, 8], None),
            ([0, 7, 7, 16, 8, 8], None),
            ([7, 0, 7, 8, 16, 8], None),
        ],
    ),
    (
        "pick",
        "Старая кирка",
        &[
            ([7, 0, 7, 9, 12, 9], Some("log_side")),
            ([1, 11, 6, 15, 14, 10], None),
            ([0, 9, 6, 3, 11, 10], None),
            ([13, 9, 6, 16, 11, 10], None),
        ],
    ),
];

const LATE: [(&str, &str); 4] =
    [("lava_edge", "Тонкий край лавы"), ("lava_falling", "Падающая лава"), ("obsidian", "Обсидиан"), ("cobblestone", "Булыжник")];

/// Породы новой игры: их номера — после всех блоков прежней
const NEWEST: [(&str, &str); 1] = [("diamond_ore", "Алмазная руда")];

pub(super) fn names() -> impl Iterator<Item = &'static str> {
    ROCKS.iter().map(|r| r.0).chain(SHAPES.iter().map(|s| s.0)).chain(LATE.iter().chain(&NEWEST).map(|r| r.0))
}

pub(super) fn install_newest(b: &mut Builder) {
    for (name, title) in NEWEST {
        b.def(name, title, Kind::Solid, [name; 3]);
    }
}

pub(super) fn install(b: &mut Builder) {
    for (name, title) in ROCKS {
        let kind = if name.starts_with("lava") { Kind::Cutout } else { Kind::Solid };
        b.def(name, title, kind, [name; 3]);
    }
    for (name, title, boxes) in SHAPES {
        let id = b.def(name, title, Kind::Cutout, [name; 3]);
        b.models[id as usize] = boxes
            .iter()
            .map(|(v, tile)| ModelBox {
                bounds: v.map(f64::from),
                tiles: [b.tile(tile.unwrap_or(name)); 6],
                motion: 0,
                farm_uv: false,
                block_uv: None,
            })
            .collect();
    }
    for (name, title) in LATE {
        let (kind, tile) = match name {
            "lava_edge" => (Kind::Cutout, "lava_thin"),
            "lava_falling" => (Kind::Cutout, "lava"),
            _ => (Kind::Solid, name),
        };
        b.def(name, title, kind, [tile; 3]);
    }
}
