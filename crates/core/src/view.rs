//! Угол обзора: на бегу немного шире.

use crate::config::speed::WALK;
use crate::math::exp;

/// Насколько расширяется на бегу, не больше скольки раз, за сколько секунд
const K: f64 = 0.33;
const MAX: f64 = 1.2;
const SMOOTHING: f64 = 0.12;

/// effect — сила эффекта из настроек, 0…1
pub fn sprint_fov(base: f64, speed: f64, effect: f64) -> f64 {
    let ratio = (speed / WALK.max(0.001)).max(1.0);
    let scale = (1.0 + K * (ratio - 1.0)).min(MAX);
    base * (1.0 + (scale - 1.0) * effect.clamp(0.0, 1.0))
}

pub fn smooth_fov(current: f64, target: f64, dt: f64) -> f64 {
    if dt.is_nan() || dt <= 0.0 { current } else { current + (target - current) * (1.0 - exp(-dt / SMOOTHING)) }
}
