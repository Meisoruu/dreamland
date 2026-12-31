//! Все шумы земли от одного зерна. Координаты перед ними искажены: берега, хребты и границы климата извилистые.

use super::config::{Config, Wave};
use crate::math::{Mulberry32, Perlin2, Perlin3, clamp};

/// Шумы места, ещё без высот
#[derive(Clone, Copy, Debug)]
pub struct Signals {
    /// Меньше нуля — море
    pub continent: f64,
    /// Мало — горы, много — равнины
    pub erosion: f64,
    /// Гребни: 0…1
    pub ridge: f64,
    pub hills: f64,
    /// Расстояние до середины реки в долях шума
    pub river: f64,
    pub temp: f64,
    pub moist: f64,
    /// Озёра, болотные кочки, столовые горы
    pub detail: f64,
}

/// Порядок создания менять нельзя: на нём держатся миры
pub struct NoiseRouter {
    cfg: &'static Config,
    warp: [Perlin2; 2],
    continents: Perlin2,
    erosion: Perlin2,
    ridges: Perlin2,
    hills: Perlin2,
    river: Perlin2,
    temp: Perlin2,
    moist: Perlin2,
    detail: Perlin2,
    edge: Perlin2,
    pub cliffs: [Perlin3; 2],
    pub rooms: Perlin3,
    pub tunnels: [Perlin3; 2],
}

fn sample(n: &Perlin2, w: Wave, x: f64, z: f64) -> f64 {
    n.fbm(x / w.scale, z / w.scale, w.octaves)
}

impl NoiseRouter {
    pub fn new(r: &mut Mulberry32, cfg: &'static Config) -> Self {
        Self {
            cfg,
            warp: [Perlin2::new(r), Perlin2::new(r)],
            continents: Perlin2::new(r),
            erosion: Perlin2::new(r),
            ridges: Perlin2::new(r),
            hills: Perlin2::new(r),
            river: Perlin2::new(r),
            temp: Perlin2::new(r),
            moist: Perlin2::new(r),
            detail: Perlin2::new(r),
            edge: Perlin2::new(r),
            cliffs: [Perlin3::new(r), Perlin3::new(r)],
            rooms: Perlin3::new(r),
            tunnels: [Perlin3::new(r), Perlin3::new(r)],
        }
    }

    fn warped(&self, x: f64, z: f64) -> (f64, f64) {
        let (far, w) = self.cfg.shape.warp;
        (x + sample(&self.warp[0], w, x, z) * far, z + sample(&self.warp[1], w, x, z) * far)
    }

    /// Гребни (Ridged Multifractal): каждая октава слышна только на хребте предыдущей
    fn ridge(&self, x: f64, z: f64) -> f64 {
        let w = self.cfg.shape.ridges;
        let (mut sum, mut norm, mut amp, mut freq, mut gate) = (0.0, 0.0, 1.0, 1.0 / w.scale, 1.0);
        for _ in 0..w.octaves {
            let v = 1.0 - (self.ridges.at(x * freq, z * freq) * 1.7).abs().min(1.0);
            let v = v * v * gate;
            sum += v * amp;
            norm += amp;
            gate = clamp(v * 1.6, 0.0, 1.0);
            amp *= 0.45;
            freq *= 2.1;
        }
        sum / norm
    }

    pub fn at(&self, x: f64, z: f64) -> Signals {
        let s = &self.cfg.shape;
        let (u, v) = self.warped(x, z);
        Signals {
            continent: sample(&self.continents, s.continents, u, v) + s.land,
            erosion: sample(&self.erosion, s.erosion, u, v),
            ridge: self.ridge(u, v),
            hills: sample(&self.hills, s.hills.1, x, z),
            river: sample(&self.river, s.river, u, v).abs(),
            temp: sample(&self.temp, self.cfg.climate.temp, u, v),
            moist: sample(&self.moist, self.cfg.climate.moist, u, v),
            detail: self.detail.fbm(x / 66.0, z / 66.0, 2),
        }
    }

    /// Материк и эрозия с наветренной стороны
    pub fn upwind(&self, x: f64, z: f64) -> (f64, f64) {
        let s = &self.cfg.shape;
        let (u, v) = self.warped(x - self.cfg.climate.shadow.0, z);
        let two = |w: Wave| Wave { octaves: 2, ..w };
        (sample(&self.continents, two(s.continents), u, v) + s.land, sample(&self.erosion, two(s.erosion), u, v))
    }

    /// Пятна и рваные края: около ±0,5
    pub fn ragged(&self, x: i32, z: i32) -> f64 {
        let (x, z) = (f64::from(x), f64::from(z));
        self.edge.at(x / 17.0, z / 17.0) * 0.7 + self.edge.at(x / 5.0 + 40.0, z / 5.0) * 0.3
    }

    /// Мелкие пятна грунта
    pub fn spots(&self, x: i32, z: i32) -> f64 {
        self.edge.at(f64::from(x) / 8.0, f64::from(z) / 8.0 + 90.0)
    }
}
