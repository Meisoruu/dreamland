//! Блоки, вещи и растения. Нарисованы в Blockbench: проект — `art/blocks.bbmodel`, лист из него собирает
//! `node tools/blocks-art.mjs`: `crates/art/data/blocks.png` (по 16 плиток в ряду) и имена по порядку в `blocks.txt`.

use std::collections::HashMap;
use std::sync::LazyLock;

use crate::TILE_PX;
use crate::kit::Paint;
use crate::models::read_png;
use crate::shelf::Picture;

const COLS: usize = 16;

static SHEET: LazyLock<Picture> = LazyLock::new(|| read_png(include_bytes!("../data/blocks.png")).expect("лист блоков"));
static PLACE: LazyLock<HashMap<&str, usize>> =
    LazyLock::new(|| include_str!("../data/blocks.txt").lines().enumerate().map(|(i, name)| (name, i)).collect());

pub fn brush(name: &str) -> Option<Paint> {
    let i = *PLACE.get(name)?;
    let (left, top) = (i % COLS * TILE_PX, i / COLS * TILE_PX);
    Some(Box::new(move |x, y| SHEET.at((left + x as usize) as u32, (top + y as usize) as u32).map(f64::from)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use dreamland_core::blocks::TILE_NAMES;

    /// Опечатка в имени текстуры не должна пройти незаметно
    #[test]
    fn every_picture_has_its_tile() {
        assert_eq!(SHEET.width as usize, COLS * TILE_PX);
        assert_eq!(SHEET.height as usize, PLACE.len().div_ceil(COLS) * TILE_PX);
        for name in PLACE.keys() {
            assert!(TILE_NAMES.contains(name), "в игре нет плитки {name}");
        }
    }

    /// Полоска земли под дёрном — та же, что у блока земли: иначе на обрыве виден стык.
    /// Перерисовал `dirt` — перерисуй и низ этих плиток
    #[test]
    fn soil_under_the_turf_is_the_same() {
        let row = |name: &str| {
            let mut paint = brush(name).unwrap();
            (0..TILE_PX as i32).map(|x| paint(x, TILE_PX as i32 - 1)).collect::<Vec<_>>()
        };
        for name in ["grass_side", "dry_side", "bog_side", "podzol_side", "snow_side", "soilWall"] {
            assert_eq!(row(name), row("dirt"), "{name}");
        }
    }
}
