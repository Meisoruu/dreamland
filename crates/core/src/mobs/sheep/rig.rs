//! Модель овцы — данными: части-боксы, их пивоты (точки вращения), иерархия, раскладка текстуры, поза.
//!
//! Единицы — «пиксели» модели (1/16 блока). Начало — точка овцы на земле, нос смотрит в −Z, +X — правый бок овцы.

use std::f64::consts::PI;
use std::sync::LazyLock;

use crate::math::{Point, cos, sin};
use crate::mobs::anim::Joint;

pub const PX: f64 = 1.0 / 16.0;
/// Текстура частей: ширина и высота
pub const ATLAS: (u32, u32) = (128, 64);
/// Лицо — отдельная плоскость на передней грани головы
pub const FACE: (f64, f64) = (12.0, 10.0);

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Shape {
    None,
    /// Бокс относительно своего пивота и левый верхний угол его развёртки в текстуре
    Box {
        from: [f64; 3],
        size: [f64; 3],
        uv: [u32; 2],
    },
    Plane {
        size: [f64; 2],
    },
}

/// Как раскрасить часть
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Paint {
    None,
    BodyInner,
    WoolOuter,
    Head,
    Tuft,
    Ear,
    Tail,
    Leg,
}

pub struct Part {
    pub name: &'static str,
    /// Номер родителя: он всегда раньше детей
    pub parent: Option<usize>,
    /// Точка вращения в системе родителя
    pub pivot: [f64; 3],
    /// Поворот в покое
    pub rest: [f64; 3],
    pub shape: Shape,
    pub paint: Paint,
}

const PLAIN: Part = Part { name: "", parent: None, pivot: [0.0; 3], rest: [0.0; 3], shape: Shape::None, paint: Paint::None };
const fn cube(from: [f64; 3], size: [f64; 3], uv: [u32; 2]) -> Shape {
    Shape::Box { from, size, uv }
}
/// Уши в покое чуть свисают
const DROOP: f64 = 0.21;
const EAR: Shape = cube([-3.0, -1.5, -1.0], [3.0, 3.0, 2.0], [56, 27]);
const LEG: Part =
    Part { parent: Some(0), shape: cube([-2.0, -6.0, -2.0], [4.0, 6.0, 4.0], [40, 27]), paint: Paint::Leg, ..PLAIN };

pub const ROOT: usize = 0;
pub const BODY: usize = 1;
pub const WOOL: usize = 2;
pub const HEAD: usize = 3;
pub const EAR_L: usize = 6;
pub const EAR_R: usize = 7;
pub const FACE_PART: usize = 8;

pub static PARTS: [Part; 14] = [
    Part { name: "root", ..PLAIN },
    // Туловище: пивот внизу по центру (сжатие и растяжение — от «пола» туловища)
    Part {
        name: "body",
        parent: Some(ROOT),
        pivot: [0.0, 6.0, 0.0],
        shape: cube([-6.0, 0.0, -7.0], [12.0, 9.0, 14.0], [0, 0]),
        paint: Paint::BodyInner,
        ..PLAIN
    },
    // Второй слой шерсти — на пиксель крупнее со всех сторон, с «проплешинами»
    Part {
        name: "wool",
        parent: Some(BODY),
        shape: cube([-7.0, -1.0, -8.0], [14.0, 11.0, 16.0], [52, 0]),
        paint: Paint::WoolOuter,
        ..PLAIN
    },
    Part {
        name: "head",
        parent: Some(BODY),
        pivot: [0.0, 6.0, -5.0],
        shape: cube([-6.0, -3.0, -8.0], [12.0, 10.0, 8.0], [0, 27]),
        paint: Paint::Head,
        ..PLAIN
    },
    // Пара шерстяных пучков на макушке: большой и поменьше на нём
    Part {
        name: "tuft",
        parent: Some(HEAD),
        pivot: [0.0, 7.0, -4.0],
        shape: cube([-4.5, 0.0, -3.5], [9.0, 2.0, 7.0], [78, 27]),
        paint: Paint::Tuft,
        ..PLAIN
    },
    Part {
        name: "tuftTop",
        parent: Some(4),
        pivot: [-1.0, 2.0, -0.5],
        shape: cube([-2.5, 0.0, -2.0], [5.0, 2.0, 4.0], [110, 27]),
        paint: Paint::Tuft,
        ..PLAIN
    },
    // Уши: правое — та же геометрия, развёрнутая на 180°
    Part { name: "earL", parent: Some(HEAD), pivot: [-6.0, 4.5, -4.5], rest: [0.0, 0.0, DROOP], shape: EAR, paint: Paint::Ear },
    Part { name: "earR", parent: Some(HEAD), pivot: [6.0, 4.5, -4.5], rest: [0.0, PI, DROOP], shape: EAR, paint: Paint::Ear },
    Part { name: "face", parent: Some(HEAD), pivot: [0.0, 2.0, -8.0], shape: Shape::Plane { size: [FACE.0, FACE.1] }, ..PLAIN },
    Part {
        name: "tail",
        parent: Some(BODY),
        pivot: [0.0, 7.5, 7.0],
        shape: cube([-1.5, -3.0, 0.0], [3.0, 3.0, 3.0], [66, 27]),
        paint: Paint::Tail,
        ..PLAIN
    },
    // Ноги: пивот в бедре; сверху шерсть, снизу тёмно-коричневые копыта
    Part { name: "legFL", pivot: [-3.5, 6.0, -4.5], ..LEG },
    Part { name: "legFR", pivot: [3.5, 6.0, -4.5], ..LEG },
    Part { name: "legBL", pivot: [-3.5, 6.0, 4.5], ..LEG },
    Part { name: "legBR", pivot: [3.5, 6.0, 4.5], ..LEG },
];

/// Прямоугольники граней бокса в текстуре: +X, −X, +Y, −Y, +Z, −Z (x, y, ширина, высота)
pub fn box_faces(size: [f64; 3], uv: [u32; 2]) -> [[u32; 4]; 6] {
    let [w, h, d] = size.map(|v| v as u32);
    let [u, v] = uv;
    [
        [u + d + w, v + d, d, h],
        [u, v + d, d, h],
        [u + d, v, w, d],
        [u + d + w, v, w, d],
        [u + 2 * d + w, v + d, w, h],
        [u + d, v + d, w, h],
    ]
}

pub type Pose = [Joint; PARTS.len()];

/// Лёгкое отличие оттенка шерсти у разных овец: множители цвета около 1
pub fn wool_tint(id: i32) -> [f64; 3] {
    let mut h = (id as u32 ^ 0x9e37_79b9).wrapping_mul(0x85eb_ca6b);
    h = (h ^ (h >> 13)).wrapping_mul(0xc2b2_ae35);
    let (a, b) = (f64::from(h & 0xff) / 255.0, f64::from((h >> 8) & 0xff) / 255.0);
    let k = 0.955 + a * 0.06; // светлее или темнее
    let warm = (b - 0.5) * 0.03; // чуть теплее или холоднее
    [k * (1.0 + warm), k, k * (1.0 - warm)]
}

type Matrix = [f64; 9];

/// R = Ry · Rx · Rz, по строкам
fn rotation([x, y, z]: [f64; 3]) -> Matrix {
    let (cx, sx, cy, sy, cz, sz) = (cos(x), sin(x), cos(y), sin(y), cos(z), sin(z));
    [
        cy * cz + sy * sx * sz,
        -cy * sz + sy * sx * cz,
        sy * cx,
        cx * sz,
        cx * cz,
        -sx,
        -sy * cz + cy * sx * sz,
        sy * sz + cy * sx * cz,
        cy * cx,
    ]
}

fn times(a: &Matrix, b: &Matrix) -> Matrix {
    std::array::from_fn(|i| {
        let (r, c) = (i / 3 * 3, i % 3);
        a[r] * b[c] + a[r + 1] * b[3 + c] + a[r + 2] * b[6 + c]
    })
}

fn apply(m: &Matrix, v: [f64; 3]) -> [f64; 3] {
    std::array::from_fn(|r| m[r * 3] * v[0] + m[r * 3 + 1] * v[1] + m[r * 3 + 2] * v[2])
}

/// Часть в системе овцы: поворот, сдвиг в пикселях, масштаб самой детали
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Placed {
    pub turn: Matrix,
    pub at: [f64; 3],
    pub scl: [f64; 3],
}

/// Масштаб родителя сдвигает пивоты детей, но не растягивает сами детали: уши не плющатся вместе с туловищем
pub fn solve(pose: &Pose) -> [Placed; PARTS.len()] {
    let mut out = [Placed { turn: [0.0; 9], at: [0.0; 3], scl: [1.0; 3] }; PARTS.len()];
    for (i, (p, q)) in PARTS.iter().zip(pose).enumerate() {
        let turn = rotation(std::array::from_fn(|k| p.rest[k] + q.rot[k]));
        let local: [f64; 3] = std::array::from_fn(|k| p.pivot[k] + q.pos[k]);
        out[i] = match p.parent.map(|n| out[n]) {
            None => Placed { turn, at: local, scl: q.scl },
            Some(par) => {
                let off = apply(&par.turn, std::array::from_fn(|k| local[k] * par.scl[k]));
                Placed { turn: times(&par.turn, &turn), at: std::array::from_fn(|k| par.at[k] + off[k]), scl: q.scl }
            }
        };
    }
    out
}

/// Границы частей в позе (пиксели, система овцы). skip — части, которые не учитывать
pub fn bounds(pose: &Pose, skip: &[usize]) -> ([f64; 3], [f64; 3]) {
    let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for (i, placed) in solve(pose).iter().enumerate() {
        let (from, size) = match PARTS[i].shape {
            Shape::Box { from, size, .. } if !skip.contains(&i) => (from, size),
            Shape::Plane { size: [w, h] } if !skip.contains(&i) => ([-w / 2.0, -h / 2.0, 0.0], [w, h, 0.0]),
            _ => continue,
        };
        for corner in 0..8 {
            let c = std::array::from_fn(|k| (from[k] + f64::from((corner >> k) & 1) * size[k]) * placed.scl[k]);
            let w = apply(&placed.turn, c);
            for k in 0..3 {
                lo[k] = lo[k].min(w[k] + placed.at[k]);
                hi[k] = hi[k].max(w[k] + placed.at[k]);
            }
        }
    }
    (lo, hi)
}

/// Хитбокс в блоках, в системе овцы: по модели в покое, без тонких ушей, наружу до пикселя
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Hitbox {
    pub x: [f64; 2],
    pub y: [f64; 2],
    pub z: [f64; 2],
}

pub static HITBOX: LazyLock<Hitbox> = LazyLock::new(|| {
    let (lo, hi) = bounds(&Pose::default(), &[EAR_L, EAR_R]);
    let side = |k: usize| [lo[k].floor() * PX, hi[k].ceil() * PX];
    Hitbox { x: side(0), y: [0.0, side(1)[1]], z: side(2) }
});

/// Точка мира → система овцы, которая стоит в at с поворотом yaw
pub fn to_local(p: Point, at: Point, yaw: f64) -> Point {
    turned(Point::new(p.x - at.x, p.y - at.y, p.z - at.z), yaw)
}

/// Направление мира → система овцы
pub fn turned(d: Point, yaw: f64) -> Point {
    let (c, s) = (cos(yaw), sin(yaw));
    Point::new(d.x * c - d.z * s, d.y, d.x * s + d.z * c)
}

/// Цвета модели: кремово-белая шерсть, розовые уши и язык, тёмно-коричневые копыта
pub mod palette {
    pub const WOOL: [u8; 3] = [242, 236, 226];
    pub const WOOL_SHADE: [u8; 3] = [232, 224, 213];
    pub const SKIN: [u8; 3] = [246, 240, 232];
    pub const EAR: [u8; 3] = [232, 166, 172];
    pub const EAR_DARK: [u8; 3] = [206, 138, 148];
    pub const LEG: [u8; 3] = [214, 204, 196];
    pub const HOOF: [u8; 3] = [76, 54, 46];
    pub const TONGUE: [u8; 3] = [222, 112, 132];
    pub const EYE: [u8; 3] = [43, 36, 34];
    pub const NOSE: [u8; 3] = [86, 62, 60];
    pub const GRASS: [u8; 3] = [96, 170, 62];
    pub const WHITE: [u8; 3] = [255, 255, 255];
}
