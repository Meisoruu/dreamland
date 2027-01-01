//! Ковёр из медвежьей шкуры. Нарисован в Blockbench: проект — `art/bear-rug.bbmodel`, картинки из него — `crates/art/data`.

use crate::TILE_PX;
use crate::kit::Paint;
use crate::models::read_png;

pub fn brush(name: &str) -> Option<Paint> {
    let name = name.strip_prefix("bear_rug_")?;
    // «head_2» — голова, повёрнутая вместе с ковром дважды на четверть круга
    let (part, turns) = name.split_once('_').map_or((name, 0), |(part, n)| (part, n.parse().expect("поворот ковра")));
    let bytes: &[u8] = match part {
        "head" => include_bytes!("../data/bear_rug_head.png"),
        "tail" => include_bytes!("../data/bear_rug_tail.png"),
        "fur" => include_bytes!("../data/bear_rug_fur.png"),
        "dark" => include_bytes!("../data/bear_rug_dark.png"),
        _ => return None,
    };
    let art = read_png(bytes).filter(|p| (p.width, p.height) == (TILE_PX as u32, TILE_PX as u32)).expect("картинка ковра");
    Some(Box::new(move |x, y| {
        let (x, y) = (0..turns).fold((x as usize, y as usize), |(x, y), _| (y, TILE_PX - 1 - x));
        let at = (y * TILE_PX + x) * 4;
        std::array::from_fn(|i| f64::from(art.pixels[at + i]))
    }))
}
