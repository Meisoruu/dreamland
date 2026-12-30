//! Дыхание под водой.

use super::Air;
use crate::math::clamp;

#[derive(Clone, Debug, PartialEq)]
pub struct Breath {
    /// Секунд воздуха осталось
    pub air: f64,
    pub damage_t: f64,
}

impl Breath {
    pub fn new(cfg: &Air) -> Self {
        Self { air: cfg.seconds, damage_t: 0.0 }
    }

    pub fn bubbles(&self, cfg: &Air) -> i32 {
        let part = clamp(self.air / cfg.seconds, 0.0, 1.0);
        if part == 0.0 { 0 } else { cfg.bubbles.min((part * f64::from(cfg.bubbles) - 1e-9).ceil() as i32) }
    }

    /// Возвращает уроны по половинкам сердец за этот шаг
    pub fn step(&mut self, dt: f64, submerged: bool, cfg: &Air) -> Vec<i32> {
        let mut out = Vec::new();
        if dt.is_nan() || dt <= 0.0 {
            return out;
        }
        if !submerged {
            self.air = cfg.seconds.min(self.air.max(0.0) + dt * cfg.seconds / cfg.regain);
            self.damage_t = 0.0;
            return out;
        }
        let before = self.air.max(0.0);
        self.air = (before - dt).max(0.0);
        if self.air == 0.0 {
            self.damage_t += if before > 0.0 { (dt - before).max(0.0) } else { dt };
            while self.damage_t + 1e-9 >= cfg.every {
                self.damage_t = (self.damage_t - cfg.every).max(0.0);
                out.push(cfg.damage);
            }
        }
        out
    }
}
