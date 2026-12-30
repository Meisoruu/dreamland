//! Кто светится и каким цветом

use super::{AMETHYST, CAMPFIRE_LIT, CRYSTAL, Id, LAVA, LAVA_EDGE, LAVA_FALLING, LAVA_RUN, LAVA_THIN, MAGMA, Tables, is_lava};
use crate::config::BLOCK_LIGHT_COLOR;

pub fn install(t: &mut Tables, campfire: u8) {
    for (id, level) in [
        (LAVA, 13),
        (LAVA_FALLING, 13),
        (LAVA_RUN, 11),
        (LAVA_THIN, 9),
        (LAVA_EDGE, 9),
        (MAGMA, 5),
        (CRYSTAL, 4),
        (AMETHYST, 4),
        (CAMPFIRE_LIT, campfire),
    ] {
        t.emit[id as usize] = level;
    }
    for (id, h) in t.home.iter().enumerate() {
        if h.as_ref().is_some_and(|h| h.torch) {
            t.emit[id] = 12;
        }
    }
}

/// Оттенок света источника: огонь — тёплый, лава — краснее, у кристаллов — свой цвет
pub fn emit_color(id: Id) -> [f64; 3] {
    match id {
        MAGMA => [1.0, 0.36, 0.12],
        CRYSTAL => [0.35, 0.8, 1.0],
        AMETHYST => [0.72, 0.5, 1.0],
        _ if is_lava(id) => [1.0, 0.45, 0.13],
        _ => BLOCK_LIGHT_COLOR,
    }
}
