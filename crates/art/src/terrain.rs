//! Верх дёрна, песок, трава и кромки между ними. Все размеры здесь — в точках плитки 32×32

use std::f64::consts::PI;

use dreamland_core::math::{hypot, pow, round, sin};
use dreamland_core::mesh::edges::EdgeTile;

use crate::kit::{CLEAR, Paint, Pixel, Rand, TileNoise, ramp, shade};
use crate::painted;

const N: i32 = 32;
const SIZE: f64 = N as f64;

fn field(rand: &Rand, cells: usize) -> TileNoise {
    TileNoise::new(rand, cells, N)
}
fn wave(x: f64) -> f64 {
    sin(x * 2.0 * PI / SIZE)
}
/// Готовые точки плитки
fn picture(pixels: Vec<Pixel>) -> Paint {
    Box::new(move |x, y| pixels[(y * N + x) as usize])
}

fn meadow(rand: &Rand) -> Paint {
    let (patch, strokes, rand) = (field(rand, 6), field(rand, 14), rand.clone());
    Box::new(move |x, y| {
        let light = patch.at(x, y) * 0.44 + strokes.at(x, y) * 0.56;
        let tone = round(light * 7.0) / 7.0;
        shade(ramp([66., 123., 12.], [126., 183., 23.], tone), 0.975 + rand.next() * 0.05)
    })
}

fn sand(rand: &Rand) -> Paint {
    let (drift, dust, rand) = (field(rand, 4), field(rand, 14), rand.clone());
    Box::new(move |x, y| {
        let (u, v) = (f64::from(x), f64::from(y));
        let ripple = wave(2.0 * v + u + 2.5 * wave(u) + 1.6 * wave(v * 2.0));
        let t = 0.25 * ripple + 0.18 * drift.at(x, y) + 0.09 * dust.at(x, y) + 0.37;
        shade(ramp([199., 147., 60.], [236., 199., 85.], round(t * 12.0) / 12.0), 0.987 + rand.next() * 0.026)
    })
}

/// Несколько вееров с общей тенью у земли. Дальние травинки рисуются первыми
pub fn tuft(rand: &Rand, height: f64) -> Paint {
    let mut pixels = vec![CLEAR; (N * N) as usize];
    for _ in 0..19 {
        let root = 5.0 + rand.next() * 22.0;
        let span = round(height * (0.45 + 0.54 * rand.next()) * (1.0 - (root - 16.0).abs() / 40.0)) as i32;
        let lean = (root - 16.0) * 0.36 + (rand.next() - 0.5) * 7.0;
        let (tone, width) = (rand.next() * 0.34, 0.85 + rand.next() * 0.95);
        for h in 0..span {
            let t = f64::from(h) / f64::from(span);
            let center = root + lean * t * t;
            let radius = 0.51f64.max(width * (1.0 - t * 0.7) * if h < 2 { 0.62 } else { 1.0 });
            let mut x = (center - radius).ceil();
            while x <= center + radius {
                if (0.0..SIZE).contains(&x) {
                    let value = 0.55 * t + tone + if x < center { 0.1 } else { 0.0 };
                    let color = shade(ramp([79., 135., 28.], [152., 199., 45.], value), 0.97 + rand.next() * 0.06);
                    pixels[((N - h - 1) * N) as usize + x as usize] = color;
                }
                x += 1.0;
            }
        }
    }
    picture(pixels)
}

/// Вайи папоротника расходятся из одной точки. Свет падает на верхние края листочков
pub fn fern(rand: &Rand) -> Paint {
    const LEAVES: [[f64; 2]; 6] = [[-14., 15.], [14., 17.], [-9., 23.], [8., 25.], [-2., 29.], [3., 19.]];
    let rand = rand.clone();
    Box::new(move |x, y| {
        let mut pixel = CLEAR;
        let (x, up) = (f64::from(x), f64::from(31 - y));
        for [dx, height] in LEAVES {
            let t = up / height;
            if t > 1.0 {
                continue;
            }
            let u = x - 15.5 - dx * pow(t, 1.55);
            let vein = u.abs() < 0.85;
            let notch = ((up + height - u.abs() * 0.65) % 4.0) / 4.0;
            let width = 1f64.min((1.0 - t) * 5.0) * (2.8 + 2.4 * notch);
            if !vein && (u.abs() > width || t < 0.13) {
                continue;
            }
            let tone = if vein { t * 0.36 } else { 0.12 + t * 0.55 + notch * 0.28 };
            pixel = shade(ramp([28., 83., 21.], [137., 184., 37.], tone), 0.93 + rand.next() * 0.14);
        }
        pixel
    })
}

/// Один образец материала для всех стыков: кромка не меняет ни фазу волн, ни положение камешков
fn surface(seed: u32, brush: impl Fn(&Rand) -> Paint) -> Paint {
    let mut paint = brush(&Rand::new(seed));
    picture((0..N * N).map(|i| paint(i % N, i / N)).collect())
}

pub fn brush(name: &str, rand: &Rand) -> Option<Paint> {
    Some(match name {
        "grass_top" => surface(1000, meadow),
        "sand" => surface(32676, sand),
        "wild_tuft" => tuft(rand, 19.0),
        "wild_rush" => tuft(rand, 31.0),
        "wild_fern" => fern(rand),
        _ => return None,
    })
}

/// Плавный переход с неровной точечной границей. На самом стыке остаётся чистый цвет соседа
fn blend(a: Pixel, b: Pixel, t: f64) -> Pixel {
    if t <= 0.0 {
        return a;
    }
    if t >= 1.0 {
        return b;
    }
    let [r, g, b] = ramp([a[0], a[1], a[2]], [b[0], b[1], b[2]], t * t * (3.0 - 2.0 * t));
    [r, g, b, 255.0]
}

fn distance(mask: u8, x: i32, y: i32) -> i32 {
    let side = |bit: u8, d: i32| if mask & bit != 0 { d } else { N };
    side(1, y).min(side(2, N - 1 - x)).min(side(4, N - 1 - y)).min(side(8, x))
}

/// Кромка запекается в верхнюю грань: в мире нет второй поверхности и мерцания на расстоянии
pub fn edge(e: &EdgeTile, rand: &Rand) -> Paint {
    let base = dreamland_core::blocks::TILE_NAMES[e.base.tile() as usize];
    let [mut floor, mut green, mut gold] =
        [base, "grass_top", "sand"].map(|name| painted::brush(name).or_else(|| brush(name, rand)).unwrap());
    let (fray, rand, e) = (field(rand, 6), rand.clone(), *e);
    let corner = move |bit: u8, x: i32, y: i32| {
        if e.corners & bit != 0 { hypot(&[f64::from(x), f64::from(y)]) } else { f64::INFINITY }
    };
    Box::new(move |x, y| {
        let taper = 1f64.min(f64::from(distance(15, x, y)) / 4.0);
        let jitter = ((fray.at(x, y) - 0.5) * 4.0 + (rand.next() - 0.5) * 2.0) * taper;
        let (right, bottom) = (N - 1 - x, N - 1 - y);
        let mut grass = f64::from(distance(e.grass, x, y));
        for d in [corner(1, right, y), corner(2, right, bottom), corner(4, x, bottom), corner(8, x, y)] {
            grass = grass.min(d);
        }
        let ground = blend(floor(x, y), gold(x, y), 1.0 - f64::from(distance(e.sand, x, y)) / (10.0 + jitter));
        blend(ground, green(x, y), 1.0 - grass / (8.0 + jitter))
    })
}
