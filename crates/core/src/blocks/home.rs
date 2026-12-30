//! Дом: двери, кровати, заборы, ступени, полублоки, факелы, сундук — модели и состояния.
//! Оси локальной модели: игрок смотрит на север, петля двери со стороны +Z.

use super::{Builder, Id, Kind, ModelBox};

/// Стороны света: север, восток, юг, запад
pub const DIR: [[i32; 2]; 4] = [[0, -1], [1, 0], [0, 1], [-1, 0]];

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Home {
    pub item: &'static str,
    pub d: u8,
    pub state: u8,
    pub upper: bool,
    pub right: bool,
    pub open: bool,
    pub head: bool,
    /// Мешает пройти, даже если перепрыгивать (забор, закрытая калитка)
    pub barrier: bool,
    /// Полублок или ступени в верхней половине клетки
    pub up: bool,
    pub slab: bool,
    pub stairs: bool,
    /// Полублок затоплен: 1 — водой, 2 — родниковой
    pub wet: u8,
    pub torch: bool,
    pub wall: bool,
}

pub fn rotate_xz(x: f64, z: f64, d: u8) -> [f64; 2] {
    match d {
        0 => [x, z],
        1 => [16.0 - z, x],
        2 => [16.0 - x, 16.0 - z],
        _ => [z, 16.0 - x],
    }
}

#[derive(Clone, Copy)]
enum Skin {
    /// Одна плитка на весь брусок
    One(&'static str),
    /// Свои плитки по граням (−X, +X, −Y, +Y, −Z, +Z) в масштабе блока
    Own([&'static str; 6]),
    /// Общие плитки всей модели
    Shared,
}

#[derive(Clone, Copy)]
struct Part {
    v: [f64; 6],
    skin: Skin,
    motion: u8,
    /// Угол места на плитках, откуда брусок берёт рисунок; нет — там же, где он стоит в блоке
    from: Option<[f64; 3]>,
}

fn part(v: [f64; 6], tile: &'static str) -> Part {
    Part { v, skin: Skin::One(tile), motion: 0, from: None }
}

/// Боковые грани по кругу (запад, юг, восток, север): при повороте детали её плитки сдвигаются по этому кругу
fn turned(faces: [&'static str; 6], d: u8) -> [&'static str; 6] {
    const AROUND: [usize; 4] = [0, 5, 1, 4];
    std::array::from_fn(|f| match AROUND.iter().position(|&a| a == f) {
        Some(at) => faces[AROUND[(at + d as usize) % 4]],
        None => faces[f],
    })
}

fn register(b: &mut Builder, title: &str, home: Home, parts: &[Part], faces: Option<[&'static str; 6]>) {
    let Home { item, d, state, .. } = home;
    let name = if state != 0 || d != 0 { format!("{item}_{state}_{d}") } else { item.to_string() };
    let first = match (faces, parts[0].skin) {
        (Some(f), _) | (None, Skin::Own(f)) => f[0],
        (None, Skin::One(t)) => t,
        (None, Skin::Shared) => unreachable!("у модели нет плиток"),
    };
    let id = b.def(name, title, Kind::Cutout, [first; 3]);
    let list = b.variants.entry(item).or_default();
    let at = state as usize * 4 + d as usize;
    if list.len() <= at {
        list.resize(at + 1, None);
    }
    list[at] = Some(id);
    b.home[id as usize] = Some(home);
    b.models[id as usize] = parts
        .iter()
        .map(|p| {
            let [x, y, z, x1, y1, z1] = p.v;
            let from = p.from.unwrap_or([x, y, z]);
            let own = match p.skin {
                Skin::Own(t) => Some(turned(t, d)),
                _ => faces,
            };
            let (a, c, e) = (rotate_xz(x, z, d), rotate_xz(x1, z1, d), rotate_xz(from[0], from[2], d));
            ModelBox {
                bounds: [a[0].min(c[0]), y, a[1].min(c[1]), a[0].max(c[0]), y1, a[1].max(c[1])],
                tiles: match (own, p.skin) {
                    (Some(t), _) => t.map(|t| b.tile(t)),
                    (None, Skin::One(t)) => [b.tile(t); 6],
                    _ => unreachable!("у детали нет плиток"),
                },
                motion: p.motion,
                farm_uv: false,
                block_uv: own.map(|_| [e[0] - a[0], from[1] - y, e[1] - a[1]]),
            }
        })
        .collect();
}

const OAK: &str = "oak";
const IRON: &str = "iron";
const WOOD: &str = "planks";
const GOLD: &str = "brass";
const FENCE: [&str; 6] = ["fence_side", "fence_side", "fence_top", "fence_top", "fence_side", "fence_side"];

pub(super) fn install(b: &mut Builder) {
    for d in 0..4 {
        chest(b, d);
        for state in 0..8 {
            door(b, d, state);
        }
        for head in [false, true] {
            bed(b, d, head);
        }
        for state in 0..3 {
            gate(b, d, state);
        }
        for (mat, stone) in [(WOOD, false), ("stone", true)] {
            for up in [false, true] {
                slabs_and_stairs(b, d, mat, stone, up);
            }
        }
    }
    for mask in 0..16 {
        fence(b, mask);
    }
    for i in 0..5 {
        torch(b, i);
    }
}

/// Сундук: ящик из дна и четырёх стенок, крышка и замок (рама и доски — на плитках)
fn chest(b: &mut Builder, d: u8) {
    let (side, inner) = ("chest_side", "chest_inner");
    let lid = if d % 2 == 1 { "chest_top_turned" } else { "chest_top" };
    // Стенка: наружу — доски, внутрь (грань k) — тёмное дерево
    let wall = |k: usize| {
        let mut f = [side, side, inner, inner, side, side];
        if k < 6 {
            f[k] = inner;
        }
        Skin::Own(f)
    };
    let p = |v: [i32; 6], skin, motion| Part { v: v.map(f64::from), skin, motion, from: None };
    let parts = [
        p([1, 0, 1, 15, 2, 15], wall(9), 0),
        p([1, 2, 1, 15, 9, 2], wall(5), 0),
        p([1, 2, 14, 15, 9, 15], wall(4), 0),
        p([1, 2, 2, 2, 9, 14], wall(1), 0),
        p([14, 2, 2, 15, 9, 14], wall(0), 0),
        p([1, 9, 1, 15, 14, 15], Skin::Own([side, side, inner, lid, side, side]), 1),
        p([7, 7, 15, 9, 11, 16], Skin::Own(["chest_lock"; 6]), 1),
    ];
    register(b, "Сундук", Home { item: "chest", d, ..Home::default() }, &parts, None);
}

fn door(b: &mut Builder, d: u8, state: u8) {
    let (upper, right, open) = (state & 1 != 0, state & 2 != 0, state & 4 != 0);
    let board = "door_oak";
    let mut panel = vec![
        part([0., 0., 12., 2., 16., 15.], OAK),
        part([14., 0., 12., 16., 16., 15.], OAK),
        part([0., 3., 15., 3., 5., 16.], IRON),
    ];
    if upper {
        panel.extend([
            part([2., 0., 12., 14., 3., 15.], board),
            part([2., 13., 12., 14., 16., 15.], board),
            part([7.5, 3., 13., 8.5, 13., 14.], OAK),
            part([2., 7., 13., 14., 8., 14.], OAK),
        ]);
    } else {
        panel.extend([
            part([2., 0., 12., 14., 16., 15.], board),
            part([2., 1., 15., 14., 3., 16.], OAK),
            part([2., 12., 15., 14., 14., 16.], OAK),
            part([12., 13., 11., 14., 15., 16.], GOLD),
        ]);
    }
    for p in &mut panel {
        let [mut x, y, mut z, mut x1, y1, mut z1] = p.v;
        if open {
            (x, z, x1, z1) = (z - 11., 16. - x1, z1 - 11., 16. - x);
        }
        p.v = if right { [16. - x1, y, z, 16. - x, y1, z1] } else { [x, y, z, x1, y1, z1] };
        p.motion = 1;
    }
    register(b, "Дубовая дверь", Home { item: "door", d, state, upper, right, open, ..Home::default() }, &panel, None);
}

fn bed(b: &mut Builder, d: u8, head: bool) {
    let z = if head { 0. } else { 13. };
    let mut parts = vec![
        part([0., 3., 0., 16., 5., 16.], OAK),
        part([1., 5., 0., 15., 7., 16.], "wool"),
        part([0., 7., if head { 6. } else { 0. }, 16., 9., 16.], "bed_cover"),
        part([1., 0., z, 4., 3., z + 3.], WOOD),
        part([12., 0., z, 15., 3., z + 3.], WOOD),
    ];
    if head {
        parts.extend([
            part([0., 5., 0., 16., 10., 1.], WOOD),
            part([2., 7., 1., 14., 10., 6.], "bed_linen"),
            part([0., 9., 6., 16., 9.3, 8.], "wool"),
        ]);
    } else {
        parts.push(part([0., 9., 12., 16., 9.2, 13.], GOLD));
    }
    register(b, "Кровать", Home { item: "bed", d, state: u8::from(head), head, ..Home::default() }, &parts, None);
}

/// Открытая створка уходит вдоль прохода
fn gate(b: &mut Builder, d: u8, state: u8) {
    let p = |v, motion, from| Part { v, skin: Skin::Shared, motion, from };
    let post = Some([7., 0., 6.]);
    let mut parts = vec![p([0., 0., 6., 2., 16., 10.], 0, post), p([14., 0., 6., 16., 16., 10.], 0, post)];
    // Перекладины идут от столбика до крайней планки и ни на что не заходят: у наложенных деталей одной створки
    // общие грани не рисуются (дырка), а со столбиком они мерцали бы
    let (z, z1) = if state == 1 { (3., 6.) } else { (10., 13.) };
    for y in [5., 12.] {
        if state != 0 {
            let from = Some([7., y, z]);
            parts.push(p([0., y, z, 2., y + 2., z1], 1, from));
            parts.push(p([14., y, z, 16., y + 2., z1], 2, from));
        } else {
            parts.push(p([2., y, 7., 6., y + 2., 9.], 1, None));
            parts.push(p([10., y, 7., 14., y + 2., 9.], 2, None));
        }
    }
    for k in 0..2u8 {
        // На стыке створок тёмный край одной планки к светлому краю другой — видно, где калитка раскрывается
        let kf = f64::from(k);
        parts.push(if state != 0 {
            let x = if k == 1 { 14. } else { 0. };
            let end = if state == 1 { 1. } else { 13. };
            p([x, 4., end, x + 2., 15., end + 2.], k + 1, Some([6., 4., 6.]))
        } else {
            p([6. + 2. * kf, 4., 7., 8. + 2. * kf, 15., 9.], k + 1, Some([8. - 2. * kf, 4., 7.]))
        });
    }
    let home = Home { item: "gate", d, state, open: state != 0, barrier: state == 0, ..Home::default() };
    register(b, "Калитка", home, &parts, Some(FENCE));
}

fn slabs_and_stairs(b: &mut Builder, d: u8, mat: &'static str, stone: bool, up: bool) {
    let y = if up { 8. } else { 0. };
    let h = 8. - y;
    let base = part([0., y, 0., 16., y + 8., 16.], mat);
    let n = u8::from(up);
    if d == 0 {
        for wet in 0..3 {
            let home = Home {
                item: if stone { "stone_slab" } else { "wood_slab" },
                state: n + 2 * wet,
                up,
                slab: true,
                wet,
                ..Home::default()
            };
            register(b, if stone { "Каменный полублок" } else { "Деревянный полублок" }, home, &[base], None);
        }
    }
    // Прямая, два наружных и два внутренних угла
    for corner in 0..5u8 {
        let (x, x1) = (if corner == 2 { 8. } else { 0. }, if corner == 1 { 8. } else { 16. });
        let mut boxes = vec![base, part([x, h, 0., x1, h + 8., 8.], mat)];
        if corner >= 3 {
            let (x, x1) = if corner == 3 { (0., 8.) } else { (8., 16.) };
            boxes.push(part([x, h, 8., x1, h + 8., 16.], mat));
        }
        let home = Home {
            item: if stone { "stone_stairs" } else { "wood_stairs" },
            d,
            state: n + corner * 2,
            up,
            stairs: true,
            ..Home::default()
        };
        register(b, if stone { "Каменные ступеньки" } else { "Деревянные ступеньки" }, home, &boxes, None);
    }
}

fn fence(b: &mut Builder, mask: u8) {
    let p = |v| Part { v, skin: Skin::Shared, motion: 0, from: None };
    let mut parts = vec![p([6., 0., 6., 10., 16., 10.])];
    for i in 0..4 {
        if mask & (1 << i) == 0 {
            continue;
        }
        for y in [5., 12.] {
            parts.push(p(match i {
                0 => [7., y, 0., 9., y + 2., 6.],
                1 => [10., y, 7., 16., y + 2., 9.],
                2 => [7., y, 10., 9., y + 2., 16.],
                _ => [0., y, 7., 6., y + 2., 9.],
            }));
        }
    }
    register(b, "Забор", Home { item: "fence", state: mask, barrier: true, ..Home::default() }, &parts, Some(FENCE));
}

fn torch(b: &mut Builder, i: u8) {
    let wall = i > 0;
    let mut parts = if wall {
        vec![part([7., 2., 0., 9., 6., 2.], OAK), part([7., 5., 2., 9., 9., 4.], OAK), part([7., 8., 4., 9., 11., 6.], OAK)]
    } else {
        vec![part([7., 0., 7., 9., 10., 9.], OAK)]
    };
    let z = if wall { 5. } else { 8. };
    parts.push(part([6.5, 10., z - 1.5, 9.5, 12., z + 1.5], IRON));
    parts.push(Part { motion: 1, ..part([6., 12., z - 2., 10., 14., z + 2.], "ember") });
    parts.push(Part { motion: 2, ..part([7., 14., z - 1., 9., 16., z + 1.], "flame") });
    let home =
        Home { item: "torch", d: if wall { i - 1 } else { 0 }, state: u8::from(wall), torch: true, wall, ..Home::default() };
    register(b, "Факел", home, &parts, None);
}

/// Номер блока дома: предмет, сторона, состояние
pub fn variant(item: &str, d: u8, state: u8) -> Option<Id> {
    super::tables().variants.get(item)?.get(state as usize * 4 + d as usize).copied().flatten()
}
