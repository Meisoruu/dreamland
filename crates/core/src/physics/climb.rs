//! Подъём на уступ: до стены в два блока прыжок (1.3) не достаёт — игрок хватается за край и подтягивается.
//! Здесь только счёт: где край, путь вверх по времени и куда ложатся ладони.

use super::box_free;
use crate::blocks::shapes::Aabb;
use crate::config::PLAYER_HALF_W;
use crate::math::{Point, clamp, cos, floor, round};

/// Край не выше стольких блоков над местом, откуда прыгнули, и над ногами
pub const HEIGHT: f64 = 2.0;
/// Блоков до стены: ближе — можно хвататься
pub const REACH: f64 = 0.2;
/// Насколько прямо идём в стену: 1 — прямо, 0 — вдоль неё
pub const PRESS: f64 = 0.35;
/// Падаем быстрее — за край уже не ухватиться
pub const FALL: f64 = 12.0;
/// Подъём длится BASE + PER_BLOCK · высота, с
pub const BASE: f64 = 0.17;
pub const PER_BLOCK: f64 = 0.17;
/// Прижимается к стене, а над краем с той же скоростью шагает вперёд
pub const PUSH: f64 = 3.4;

const END: f64 = 0.75 * std::f64::consts::PI;

/// Путь вверх, доля высоты за долю времени: трогается мягко, к краю приходит на ходу
pub fn curve(t: f64) -> f64 {
    if t <= 0.0 {
        0.0
    } else if t >= 1.0 {
        1.0
    } else {
        (1.0 - cos(END * t)) / (1.0 - cos(END))
    }
}

/// Поза в сети одним числом: 0 — стоит, 1 — присел, 2…4 — лезет, сверх двойки — на сколько край ещё выше ног
pub fn pose(top: f64, y: f64) -> f64 {
    2.0 + round(clamp(top - y, 0.0, HEIGHT) * 100.0) / 100.0
}

pub fn is_pose(v: f64) -> bool {
    v == 0.0 || v == 1.0 || (2.0..=2.0 + HEIGHT).contains(&v)
}

/// Высота, на которой ноги встанут на стену в сторону (dx, dz). None — стены нет, край выше max или там не поместиться
pub fn ledge_at(
    solid: &impl Fn(i32, i32, i32, Option<&Aabb>) -> bool,
    p: Point,
    h: f64,
    dx: f64,
    dz: f64,
    max: f64,
) -> Option<f64> {
    let (x, z) = (p.x + dx * REACH, p.z + dz * REACH);
    if box_free(solid, x, p.y, z, h) {
        return None; // сюда и так можно пройти
    }
    let mut y = (p.y * 2.0 + 1.0).floor() / 2.0;
    while y <= max + 1e-3 {
        if !box_free(solid, p.x, (p.y + y) / 2.0, p.z, h) || !box_free(solid, p.x, y, p.z, h) {
            return None; // потолок над головой
        }
        if box_free(solid, x, y, z, h) {
            return Some(y);
        }
        y += 0.5;
    }
    None
}

/// Плоскость стены по оси движения: перед забором и дверью она дальше края клетки
pub fn wall_face(solid: &impl Fn(i32, i32, i32, Option<&Aabb>) -> bool, p: Point, h: f64, dx: f64, dz: f64) -> f64 {
    let mut gap = 0.0;
    while gap < REACH && box_free(solid, p.x + dx * (gap + 0.01), p.y, p.z + dz * (gap + 0.01), h) {
        gap += 0.01;
    }
    if dx != 0.0 { p.x + dx * (PLAYER_HALF_W + gap) } else { p.z + dz * (PLAYER_HALF_W + gap) }
}

/// Куда ложатся ладони: левая и правая. Там, где блока сбоку уже нет, рука берётся ближе к середине
pub fn hand_spots(
    solid: &impl Fn(i32, i32, i32, Option<&Aabb>) -> bool,
    p: Point,
    dx: f64,
    dz: f64,
    face: f64,
    top: f64,
) -> [Point; 2] {
    [-1.0, 1.0].map(|side| {
        for off in [0.26, 0.13] {
            let at = spot(p, dx, dz, face, top, side * off);
            let y = floor(top - 0.06);
            let touch = [at.x - 0.01, top - 0.12, at.z - 0.01, at.x + 0.01, top - 0.06, at.z + 0.01];
            if [y, y - 1].into_iter().any(|k| solid(floor(at.x), k, floor(at.z), Some(&touch))) {
                return at;
            }
        }
        spot(p, dx, dz, face, top, side * 0.0)
    })
}

fn spot(p: Point, dx: f64, dz: f64, face: f64, top: f64, off: f64) -> Point {
    Point {
        x: if dx != 0.0 { face + dx * 0.05 } else { p.x - dz * off },
        y: top,
        z: if dz != 0.0 { face + dz * 0.05 } else { p.z + dx * off },
    }
}
