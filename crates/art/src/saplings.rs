//! Саженцы. Нарисованы в Blockbench: проект — `art/saplings.bbmodel`, картинки из него — `crates/art/data`, 32×32.

use crate::TILE_PX;
use crate::kit::Paint;
use crate::models::read_png;

pub fn brush(name: &str) -> Option<Paint> {
    let bytes: &[u8] = match name.strip_prefix("bloom_")? {
        "oak_sapling" => include_bytes!("../data/oak_sapling.png"),
        "birch_sapling" => include_bytes!("../data/birch_sapling.png"),
        "spruce_sapling" => include_bytes!("../data/spruce_sapling.png"),
        "acacia_sapling" => include_bytes!("../data/acacia_sapling.png"),
        "willow_sapling" => include_bytes!("../data/willow_sapling.png"),
        _ => return None,
    };
    let art = read_png(bytes).filter(|p| (p.width, p.height) == (TILE_PX as u32, TILE_PX as u32)).expect("картинка саженца");
    Some(Box::new(move |x, y| {
        let at = (y as usize * TILE_PX + x as usize) * 4;
        std::array::from_fn(|i| f64::from(art.pixels[at + i]))
    }))
}
