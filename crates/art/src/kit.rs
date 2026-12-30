//! Кисти: шум без швов, земля, дёрн, рисунки по строкам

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
    pub fn below(&self, n: i32) -> i32 {
        self.0.borrow_mut().below(n)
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
pub fn rgb(c: u32) -> Rgb {
    [f64::from(c >> 16), f64::from((c >> 8) & 255), f64::from(c & 255)]
}
pub fn solid(c: u32) -> Pixel {
    let [r, g, b] = rgb(c);
    [r, g, b, 255.0]
}
/// Непрозрачность светящейся точки: угли и пламя рисуются без затенения
pub const GLOW: f64 = 204.0;

const DIRT_COLOR: Rgb = [111., 77., 40.];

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

/// Земля: пятна потемнее и посветлее, редкие камешки. Третье число — свет
pub fn soil(rand: &Rand) -> impl FnMut(i32, i32, f64) -> Pixel + use<> {
    let (earth, grit, rand) = (TileNoise::new(rand, 5, 16), TileNoise::new(rand, 10, 16), rand.clone());
    move |x, y, light| {
        let fleck = grit.at(x, y);
        let tone = 0.81 + earth.at(x, y) * 0.27 + rand.next() * 0.07;
        if fleck > 0.86 {
            return shade([152., 116., 68.], light * tone);
        }
        shade(DIRT_COLOR, light * tone * if fleck < 0.13 { 0.79 } else { 1.0 })
    }
}

/// Дёрн сверху: пятна пяти оттенков от тёмного к светлому
pub fn turf_top(rand: &Rand, tones: [Rgb; 5]) -> Paint {
    let (patches, blades, rand) = (TileNoise::new(rand, 4, 16), TileNoise::new(rand, 8, 16), rand.clone());
    Box::new(move |x, y| {
        let tone = 0.48 * patches.at(x, y) + 0.52 * blades.at(x, y);
        shade(tones[(tone * 5.0).floor() as usize], 0.95 + rand.next() * 0.1)
    })
}

/// Дёрн сбоку: светлый гребень, свисающие пучки и узкая тень на грунте
pub const FRINGE: &[&str] = &[
    "4445544444554444",
    "3344443334444333",
    "2333443233443322",
    "1223342123332232",
    "0122331012321231",
    ".012320.01210221",
    "..0120...010.010",
    "...00.....0...0.",
];
/// Оттенков шесть, от тени к гребню
pub fn turf_side(rand: &Rand, tones: [Rgb; 6], fringe: &'static [&'static str]) -> Paint {
    let mut soil = soil(rand);
    let rand = rand.clone();
    let at = move |x: i32, y: i32| usize::try_from(y).ok().and_then(|y| fringe.get(y)).map_or(b'.', |r| r.as_bytes()[x as usize]);
    Box::new(move |x, y| {
        let leaf = at(x, y);
        if leaf != b'.' {
            return shade(tones[(leaf - b'0') as usize], 0.96 + rand.next() * 0.08);
        }
        let shadow = if at(x, y - 1) == b'0' {
            0.56
        } else if at(x, y - 2) == b'0' {
            0.8
        } else {
            1.0
        };
        soil(x, y, shadow)
    })
}

/// Краски рисунка: буква и цвет
pub type Ink = &'static [(u8, u32)];

pub fn ink(list: Ink, key: u8) -> Pixel {
    list.iter().find(|i| i.0 == key).map_or(CLEAR, |i| solid(i.1))
}

/// Рисунок по строкам из букв, точка — пусто. Нижняя строка — нижний край плитки
pub fn paint_rows(rows: &'static [&'static str], colors: Ink) -> Paint {
    Box::new(move |x, y| {
        let row = usize::try_from(y + rows.len() as i32 - 16).ok().and_then(|y| rows.get(y));
        let Some(&key) = row.and_then(|r| r.as_bytes().get(x as usize)) else { return CLEAR };
        ink(colors, key)
    })
}

/// Плавный переход цвета
pub fn ramp(a: Rgb, b: Rgb, t: f64) -> Rgb {
    let t = 0f64.max(1f64.min(t));
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}
