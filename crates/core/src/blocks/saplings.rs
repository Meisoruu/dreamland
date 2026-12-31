//! Саженцы: по одному на породу дерева. Растут на обычной земле, как цветы; вырастает из них то же дерево, что в мире.

use super::farm::Farm;
use super::{
    ACACIA_LEAVES, ACACIA_SAPLING, BIRCH_LEAVES, BIRCH_SAPLING, Builder, Id, Kind, LEAVES, ModelBox, OAK_SAPLING, SNOWY_GRASS,
    SNOWY_LEAVES, SPRUCE_LEAVES, SPRUCE_SAPLING, WILLOW_LEAVES, WILLOW_SAPLING,
};
use crate::world::trees::Wood;

/// Имя, название, плитка
const SAPLINGS: [(&str, &str, &str); 5] = [
    ("oak_sapling", "Саженец дуба", "bloom_oak_sapling"),
    ("birch_sapling", "Саженец берёзы", "bloom_birch_sapling"),
    ("spruce_sapling", "Саженец ели", "bloom_spruce_sapling"),
    ("acacia_sapling", "Саженец акации", "bloom_acacia_sapling"),
    ("willow_sapling", "Саженец ивы", "bloom_willow_sapling"),
];

pub fn is_sapling(id: Id) -> bool {
    (OAK_SAPLING..=WILLOW_SAPLING).contains(&id)
}

pub(super) fn all() -> impl Iterator<Item = Id> {
    OAK_SAPLING..=WILLOW_SAPLING
}

/// Какое дерево вырастет. Ель на земле под снегом — заснеженная
pub fn wood(sapling: Id, under: Id) -> Option<Wood> {
    Some(match sapling {
        OAK_SAPLING => Wood::Oak,
        BIRCH_SAPLING => Wood::Birch,
        SPRUCE_SAPLING if under == SNOWY_GRASS => Wood::Snowy,
        SPRUCE_SAPLING => Wood::Spruce,
        ACACIA_SAPLING => Wood::Acacia,
        WILLOW_SAPLING => Wood::Willow,
        _ => return None,
    })
}

/// Саженец, который выпадает из такой листвы
pub fn of_leaf(leaf: Id) -> Option<&'static str> {
    let i = match leaf {
        LEAVES => 0,
        BIRCH_LEAVES => 1,
        SPRUCE_LEAVES | SNOWY_LEAVES => 2,
        ACACIA_LEAVES => 3,
        WILLOW_LEAVES => 4,
        _ => return None,
    };
    Some(SAPLINGS[i].0)
}

/// Номера — после всех прежних блоков
pub(super) fn install(b: &mut Builder) {
    for (name, title, art) in SAPLINGS {
        let id = b.def(name, title, Kind::Cutout, [art; 3]) as usize;
        b.farm[id] = Some(Farm { plant: true, flower: true, ..Farm::new(name, 0) });
        let tiles = [b.tile(art); 6];
        b.models[id] = vec![ModelBox { bounds: [3., 0., 3., 13., 14., 13.], tiles, motion: 0, farm_uv: true, block_uv: None }];
    }
}
