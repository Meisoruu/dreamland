//! Костёр: сруб из четырёх брёвен 4×4, между ними угли. Точка рисунка — 1/16 блока. Плитка коры — четыре полосы
//! по 4 строки: 0 и 2 — верх бревна, 1 и 3 — его бока. Сдвиги ведут каждое бревно на свою полосу.

use super::{Builder, CAMPFIRE, CAMPFIRE_LIT, CAMPFIRE_WET, ModelBox};

pub fn install(b: &mut Builder) {
    for (id, lit, wet) in [(CAMPFIRE, false, false), (CAMPFIRE_LIT, true, false), (CAMPFIRE_WET, false, true)] {
        let (bark, turned, end) = if wet {
            ("campfire_wet_side", "campfire_wet_log", "campfire_wet_end")
        } else {
            ("campfire_side", "campfire_log", "campfire_end")
        };
        let inner = if lit { "campfire_lit_side" } else { bark }; // к огню повёрнута тлеющая сторона
        let bed = if lit {
            "campfire_lit_top"
        } else if wet {
            "campfire_wet_top"
        } else {
            "campfire_top"
        };
        let part = |bounds: [i32; 6], tiles: [&str; 6], uv: [i32; 3]| ModelBox {
            bounds: bounds.map(f64::from),
            tiles: tiles.map(|t| b.tile(t)),
            motion: 0,
            farm_uv: false,
            block_uv: Some(uv.map(f64::from)),
        };
        let sides = |near| if near { (bark, inner) } else { (inner, bark) };
        let along = |z, shift, near| {
            let (l, r) = sides(near);
            part([0, 0, z, 16, 4, z + 4], [end, end, bark, bark, l, r], [0, 0, shift])
        };
        let across = |x, shift, near| {
            let (l, r) = sides(near);
            part([x, 3, 0, x + 4, 7, 16], [l, r, turned, turned, end, end], [shift, 5, 0])
        };
        b.models[id as usize] = vec![
            part([0, 0, 5, 16, 1, 11], [bed; 6], [0, 0, 0]),
            along(1, -1, true),
            along(11, -3, false),
            across(1, -1, true),
            across(11, -3, false),
        ];
    }
}
