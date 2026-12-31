//! Поверхность и недра: на пологом — грунт, на обрыве — голая порода, под обрывом — осыпь, внизу — волнистые пласты.

use super::config::Config;
use crate::blocks::{self as b, Id};
use crate::math::{Mulberry32, Perlin2};
use crate::world::Column;

/// Пласты снизу вверх: порода и толщина. Повторяются
const STRATA: [(Id, u8); 12] = [
    (b::GRANITE, 6),
    (b::STONE, 8),
    (b::LIMESTONE, 3),
    (b::STONE, 7),
    (b::BASALT, 2),
    (b::STONE, 6),
    (b::GRANITE, 4),
    (b::STONE, 9),
    (b::LIMESTONE, 5),
    (b::STONE, 6),
    (b::SLATE, 2),
    (b::STONE, 6),
];
const PERIOD: usize = {
    let (mut sum, mut i) = (0, 0);
    while i < STRATA.len() {
        sum += STRATA[i].1 as usize;
        i += 1;
    }
    sum
};
static ROCKS: [Id; PERIOD] = {
    let mut out = [b::STONE; PERIOD];
    let (mut at, mut i) = (0, 0);
    while i < STRATA.len() {
        let mut n = 0;
        while n < STRATA[i].1 {
            out[at] = STRATA[i].0;
            at += 1;
            n += 1;
        }
        i += 1;
    }
    out
};

pub struct SurfaceBuilder {
    cfg: &'static Config,
    fold: Perlin2,
    seed: i32,
    offset: i32,
}

impl SurfaceBuilder {
    pub fn new(r: &mut Mulberry32, cfg: &'static Config, seed: i32, offset: i32) -> Self {
        Self { cfg, fold: Perlin2::new(r), seed, offset }
    }

    /// Насколько здесь подняты пласты
    pub fn lift(&self, x: i32, z: i32) -> i32 {
        let (x, z) = (f64::from(x), f64::from(z));
        let folds = self.cfg.rock.folds;
        let sum: f64 = folds.iter().enumerate().map(|(i, &(a, s))| self.fold.at(x / s + i as f64 * 50.0, z / s) * a).sum();
        sum.floor() as i32 + (self.seed & 63)
    }

    /// Порода на высоте `y` при подъёме `lift`; у самого дна — глубинный сланец
    #[inline]
    pub fn rock(&self, y: i32, lift: i32) -> Id {
        let deep = if self.offset != 0 { 24 } else { 7 };
        if y - (lift - (self.seed & 63)) < deep {
            return b::SLATE;
        }
        ROCKS[(y + lift).rem_euclid(PERIOD as i32) as usize]
    }

    /// Уклон: с обрыва грунт осыпается, внизу лежат камни
    pub fn weather(&self, col: &mut Column, h: i32, slope: i32, above: i32, ragged: f64, chance: f64) {
        let c = &self.cfg.rock;
        if h < crate::config::SEA_LEVEL || col.layers {
            return;
        }
        if slope >= c.steep + i32::from(ragged > 0.1) {
            (col.top, col.filler) = (b::STONE, b::STONE);
        } else if above >= c.scree && chance < 0.8 {
            col.top = if chance < 0.55 { b::GRAVEL } else { b::MOSSY_STONE };
        }
    }
}
