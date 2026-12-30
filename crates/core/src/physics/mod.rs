//! Движение: игрок, подъём на уступ, падение.

pub mod climb;
pub mod fall;
pub mod player;

use crate::blocks::shapes::Aabb;
use crate::config::PLAYER_HALF_W;
use crate::math::floor;

/// Свободен ли хитбокс игрока высотой h с ногами в (x, y, z). `solid` получает и коробку игрока:
/// у низких блоков и заборов важна форма
pub fn box_free(solid: &impl Fn(i32, i32, i32, Option<&Aabb>) -> bool, x: f64, y: f64, z: f64, h: f64) -> bool {
    const E: f64 = 1e-6;
    let b = [x - PLAYER_HALF_W + E, y + E, z - PLAYER_HALF_W + E, x + PLAYER_HALF_W - E, y + h - E, z + PLAYER_HALF_W - E];
    for by in floor(y - 0.5 + E)..=floor(y + h - E) {
        for bz in floor(b[2])..=floor(b[5]) {
            for bx in floor(b[0])..=floor(b[3]) {
                if solid(bx, by, bz, Some(&b)) {
                    return false;
                }
            }
        }
    }
    true
}
