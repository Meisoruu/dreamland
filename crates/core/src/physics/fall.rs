//! Падение овец и врагов — по тем же правилам, что у игрока: высота считается от самой верхней точки до земли,
//! вода обрывает падение, сено спасает.

use crate::blocks::shapes::{Blocks, wet_at};
use crate::blocks::tables;
use crate::math::Point;
use crate::survival::fall_damage;

/// Каждый шаг. `top` — самая высокая точка с тех пор, как стоял на земле. Возвращает урон, если только что приземлился
pub fn landing(w: &(impl Blocks + ?Sized), p: Point, top: &mut Option<f64>, ground: bool) -> i32 {
    let Some(high) = top.filter(|_| !wet_at(w, p.x, p.y + 0.12, p.z)) else {
        *top = Some(p.y);
        return 0;
    };
    if !ground {
        *top = Some(high.max(p.y));
        return 0;
    }
    *top = Some(p.y);
    let n = fall_damage(high - p.y);
    let hay = |id: u16| tables().farm[id as usize].as_ref().is_some_and(|f| f.item == "hay");
    if n > 0 && !hay(w.at(p.x, p.y - 0.1, p.z)) { n } else { 0 }
}
