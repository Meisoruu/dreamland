//! Кисти: шум без швов, оттенки, плавные переходы

use std::cell::RefCell;
use std::rc::Rc;

use dreamland_core::math::{Mulberry32, round};

/// Красный, зелёный, синий, непрозрачность — до округления до байта
pub type Pixel = [f64; 4];
pub type Rgb = [f64; 3];
pub type Paint = Box<dyn FnMut(i32, i32) -> Pixel>;
pub const CLEAR: Pixel = [0.0; 4];

/// Случайные числа одной плитки: все её кисти берут их из общей последовательности по очереди
#[derive(Clone)]
pub struct Rand(Rc<RefCell<Mulberry32>>);

impl Rand {
    pub fn new(seed: u32) -> Self {
        Self(Rc::new(RefCell::new(Mulberry32::new(seed))))
    }
    pub fn next(&self) -> f64 {
        self.0.borrow_mut().next()
    }
    /// n чисел вида from + rand · span
    pub fn list(&self, n: usize, from: f64, span: f64) -> Vec<f64> {
        (0..n).map(|_| from + self.next() * span).collect()
    }
}

pub fn clamp255(v: f64) -> f64 {
    if v < 0.0 {
        0.0
    } else if v > 255.0 {
        255.0
    } else {
        round(v)
    }
}
pub fn shade(c: Rgb, k: f64) -> Pixel {
    [clamp255(c[0] * k), clamp255(c[1] * k), clamp255(c[2] * k), 255.0]
}
/// Плавный шум 0…1, бесшовный на плитке: случайные значения в узлах сетки cells×cells
pub struct TileNoise {
    grid: Vec<f64>,
    cells: usize,
    size: f64,
}

impl TileNoise {
    pub fn new(rand: &Rand, cells: usize, size: i32) -> Self {
        Self { grid: rand.list(cells * cells, 0.0, 1.0), cells, size: f64::from(size) }
    }
    pub fn at(&self, x: i32, y: i32) -> f64 {
        let smooth = |t: f64| t * t * (3.0 - 2.0 * t);
        let cells = self.cells as f64;
        let (fx, fy) = (((f64::from(x) + 0.5) / self.size) * cells, ((f64::from(y) + 0.5) / self.size) * cells);
        let (i, j) = (fx.floor(), fy.floor());
        let (tx, ty) = (smooth(fx - i), smooth(fy - j));
        let g = |i: usize, j: usize| self.grid[(j % self.cells) * self.cells + i % self.cells];
        let (i, j) = (i as usize, j as usize);
        let a = g(i, j) + (g(i + 1, j) - g(i, j)) * tx;
        let b = g(i, j + 1) + (g(i + 1, j + 1) - g(i, j + 1)) * tx;
        a + (b - a) * ty
    }
}

/// Плавный переход цвета
pub fn ramp(a: Rgb, b: Rgb, t: f64) -> Rgb {
    let t = 0f64.max(1f64.min(t));
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}
