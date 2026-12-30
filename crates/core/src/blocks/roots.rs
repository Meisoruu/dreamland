//! Корешки держатся за блок: свисают с потолка, торчат из пола или из стены

use super::home::DIR;
use super::{
    Builder, CACTUS, Id, Kind, ModelBox, ROOTS as HANGING, ROOTS_EAST, ROOTS_NORTH, ROOTS_SOUTH, ROOTS_UP, ROOTS_WEST, tables,
};

/// Свисают сверху (прежний блок), торчат снизу и из четырёх стен
pub const ROOTS: [Id; 6] = [HANGING, ROOTS_UP, ROOTS_NORTH, ROOTS_EAST, ROOTS_SOUTH, ROOTS_WEST];

pub fn is_roots(id: Id) -> bool {
    ROOTS.contains(&id)
}

/// Где у корешков опора: сверху, снизу, по четырём сторонам
pub fn anchor(id: Id) -> Option<[i32; 3]> {
    let n = ROOTS.iter().position(|&r| r == id)?;
    Some(match n {
        0 => [0, 1, 0],
        1 => [0, -1, 0],
        _ => [DIR[n - 2][0], 0, DIR[n - 2][1]],
    })
}

/// Вид корешков, поставленных на грань с такой нормалью
pub fn on_face(normal: [i32; 3]) -> Option<Id> {
    ROOTS.into_iter().find(|&id| anchor(id) == Some(normal.map(|v| -v)))
}

/// Есть ли опора: целый блок, а сверху и снизу — ещё плита или ступени, прилегающие к корешкам
pub fn held(id: Id, get: impl Fn(i32, i32, i32) -> Id, x: i32, y: i32, z: i32) -> bool {
    let Some([ax, ay, az]) = anchor(id) else { return false };
    let b = get(x + ax, y + ay, z + az);
    let t = tables();
    if ay != 0
        && let Some(h) = t.home[b as usize].as_ref().filter(|h| h.slab || h.stairs)
    {
        return h.up == (ay < 0);
    }
    t.solid[b as usize] != 0 && b != CACTUS && t.models[b as usize].is_empty()
}

pub(super) fn install(b: &mut Builder) {
    let turns: [(&str, fn([f64; 3]) -> [f64; 3]); 5] = [
        ("roots_up", |[x, y, z]| [x, 16.0 - y, z]),
        ("roots_north", |[x, y, z]| [x, z, 16.0 - y]),
        ("roots_east", |[x, y, z]| [y, x, z]),
        ("roots_south", |[x, y, z]| [x, z, y]),
        ("roots_west", |[x, y, z]| [16.0 - y, x, z]),
    ];
    let hanging = b.models[HANGING as usize].clone();
    for (name, turn) in turns {
        let id = b.def(name, "Корешки", Kind::Cutout, ["roots"; 3]);
        b.models[id as usize] = hanging
            .iter()
            .map(|m| {
                let [x, y, z, a, c, d] = m.bounds;
                let (p, q) = (turn([x, y, z]), turn([a, c, d]));
                let lo = |k: usize| p[k].min(q[k]);
                let hi = |k: usize| p[k].max(q[k]);
                ModelBox { bounds: [lo(0), lo(1), lo(2), hi(0), hi(1), hi(2)], ..m.clone() }
            })
            .collect();
    }
}
