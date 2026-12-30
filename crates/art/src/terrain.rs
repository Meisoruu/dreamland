//! Природные блоки. Все размеры здесь — в точках плитки 32×32

use std::f64::consts::PI;

use dreamland_core::math::{cos, hypot, pow, round, sin};
use dreamland_core::mesh::edges::EdgeTile;

use crate::kit::{CLEAR, Paint, Pixel, Rand, Rgb, TileNoise, ramp, shade};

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

/// Длина свисающих пучков. По краям плитки высота совпадает
const SOD_DEPTH: [i32; 32] = [
    18, 18, 19, 22, 23, 23, 21, 20, 21, 22, 22, 23, 21, 17, 17, 20, 21, 23, 24, 24, 23, 22, 19, 18, 22, 23, 23, 24, 23, 20, 19,
    18,
];

fn bank(rand: &Rand) -> Paint {
    let (moss, blades) = (field(rand, 6), field(rand, 13));
    let (clay, grit, rand) = (field(rand, 5), field(rand, 16), rand.clone());
    Box::new(move |x, y| {
        let depth = y - SOD_DEPTH[x as usize];
        if depth >= 0 {
            let tone = 0.7 * clay.at(x, y) + 0.3 * grit.at(x, y);
            let shadow = [0.56, 0.73, 0.88, 1.0][depth.min(3) as usize];
            return shade(ramp([96., 64., 34.], [139., 98., 52.], tone), shadow * (0.96 + rand.next() * 0.08));
        }
        let texture = 0.55 * moss.at(x, y) + 0.45 * blades.at(x, y >> 1);
        let light = texture + 0.13 - f64::from(y) * 0.011 + if y == 0 { 0.22 } else { 0.0 };
        let edge = depth == -1 || y >= SOD_DEPTH[((x + 31) % N) as usize];
        shade(ramp([36., 74., 10.], [95., 148., 22.], light), if edge { 0.78 } else { 0.96 + rand.next() * 0.08 })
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

/// Каменистый берег, скальная порода и комья грунта. Светлая грань — на верхней кромке каждого скола
fn rock(rand: &Rand, base: Rgb, columns: usize, rows: usize, relief: f64) -> Paint {
    let chip = field(rand, 12);
    let (cols, lines) = (columns as f64, rows as f64);
    let stones: Vec<[f64; 3]> = (0..rows * columns)
        .map(|i| {
            [
                ((i % columns) as f64 + rand.next() * 0.82) * SIZE / cols,
                ((i / columns) as f64 + rand.next() * 0.82) * SIZE / lines,
                (rand.next() - 0.5) * relief,
            ]
        })
        .collect();
    let rand = rand.clone();
    let wrap = |d: f64| d - round(d / SIZE) * SIZE;
    Box::new(move |x, y| {
        let (mut nearest, mut next, mut tone, mut dy) = (f64::INFINITY, f64::INFINITY, 0.0, 0.0);
        for s in &stones {
            let u = wrap(f64::from(x) - s[0]).abs() * cols / SIZE;
            let v = wrap(f64::from(y) - s[1]) * lines / SIZE;
            let d = u.max(v.abs()) + 0.48 * u.min(v.abs());
            if d < nearest {
                next = nearest;
                nearest = d;
                tone = s[2];
                dy = v;
            } else if d < next {
                next = d;
            }
        }
        let gap = next - nearest;
        let rim = if gap < 0.065 {
            -0.17
        } else if gap < 0.24 && dy < -0.1 {
            0.085
        } else {
            0.0
        };
        shade(base, 1.0 + tone + rim - dy * 0.1 + (chip.at(x, y) - 0.5) * 0.13 + (rand.next() - 0.5) * 0.055)
    })
}

fn oak(rand: &Rand) -> Paint {
    let (fibre, stain, rand) = (field(rand, 13), field(rand, 4), rand.clone());
    Box::new(move |x, y| {
        let (fx, fy) = (f64::from(x), f64::from(y));
        let bend = 0.83 * wave(fy + fx * 2.0) + 0.43 * wave(2.0 * fy - fx);
        let u = x + round(bend) as i32;
        let groove = wave(f64::from(u * 5) + 1.8 * wave(fx * 2.0) + 0.65 * wave(fy));
        let tone = 0.19 + 0.52 * stain.at(x, y) + 0.23 * groove + 0.35 * (fibre.at(u + N, y >> 2) - 0.5);
        shade(ramp([51., 29., 21.], [115., 75., 43.], tone), 0.95 + rand.next() * 0.1)
    })
}

fn end_grain(rand: &Rand) -> Paint {
    let (grain, rand) = (field(rand, 6), rand.clone());
    Box::new(move |x, y| {
        let d = hypot(&[f64::from(x - 15), f64::from(y - 16)]) + (grain.at(x, y) - 0.5) * 2.0;
        if d > 14.0 {
            return shade([81., 48., 28.], 0.79 + grain.at(x, y) * 0.4 + rand.next() * 0.12);
        }
        let line = d % 3.5;
        let k = if line < 0.93 {
            0.78
        } else if line < 1.6 {
            1.07
        } else {
            1.0
        };
        shade([183., 133., 74.], k * (0.96 + rand.next() * 0.08))
    })
}

/// Отдельные листья с прожилкой и двумя разными по яркости половинами
const OAK_LEAF: [Rgb; 2] = [[36., 84., 17.], [135., 190., 35.]];
pub const BIRCH_LEAF: [Rgb; 2] = [[147., 72., 10.], [255., 203., 39.]];
pub const ACACIA_LEAF: [Rgb; 2] = [[60., 87., 23.], [179., 193., 53.]];

pub fn canopy(rand: &Rand, [dark, light]: [Rgb; 2], spray: bool) -> Paint {
    let mut pixels = vec![CLEAR; (N * N) as usize];
    let mut leaf = |cx: f64, cy: f64, angle: f64| {
        let (c, s, tone) = (cos(angle), sin(angle), rand.next() * 0.37);
        let (length, width) = (4.7 + rand.next() * 1.6, 3.2 + rand.next() * 1.35);
        for y in 0..N {
            for x in 0..N {
                let (dx, dy) = (f64::from(x) - cx, f64::from(y) - cy);
                let u = dx * c - dy * s;
                let v = (dy * c + dx * s) / length;
                let dist = u.abs() / width + pow(v.abs(), 1.55);
                if dist > 1.0 + rand.next() * 0.11 {
                    continue;
                }
                let shine = if u.abs() < 0.52 {
                    0.27
                } else if u < 0.0 {
                    0.15
                } else {
                    0.0
                };
                let value = 0.33 + tone - 0.28 * dist - 0.17 * v + shine - if dist > 0.84 { 0.16 } else { 0.0 };
                pixels[(y * N + x) as usize] = shade(ramp(dark, light, value), 0.94 + rand.next() * 0.12);
            }
        }
    };
    if spray {
        // Кончики направлены наружу. Неровный силуэт скрывает прямые края грани
        for (radius, count) in [(10.2, 14), (6.0, 9), (2.0, 4)] {
            for i in 0..count {
                let angle = (f64::from(i) + rand.next() * 0.45) * 2.0 * PI / f64::from(count);
                let d = radius + rand.next() * 2.0 - 1.0;
                leaf(15.5 - d * sin(angle), 15.5 - d * cos(angle), angle + rand.next() * 0.8 - 0.4);
            }
        }
    } else {
        for row in 0..5 {
            for col in 0..5 {
                let cx = (f64::from(col) + 0.5) * 6.4 + (rand.next() - 0.5) * 3.0;
                let cy = (f64::from(row) + 0.5) * 6.4 + (rand.next() - 0.5) * 3.0;
                leaf(cx, cy, (rand.next() - 0.5) * 2.7);
            }
        }
    }
    picture(pixels)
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

pub fn berry_bush(rand: &Rand) -> Paint {
    const BERRIES: [[i32; 2]; 6] = [[8, 16], [11, 18], [23, 15], [20, 16], [18, 23], [9, 24]];
    let mut leaves = canopy(rand, OAK_LEAF, true);
    Box::new(move |x, y| {
        if y < 4 {
            return CLEAR;
        }
        let [r, g, b, a] = leaves(x, y - 4);
        if a == 0.0 {
            return if y >= 24 && (x - 16).abs() < 2 { [86., 58., 33., 255.] } else { CLEAR };
        }
        for [cx, cy] in BERRIES {
            let (dx, dy) = (x - cx, y - cy);
            if dx * dx + dy * dy <= 3 {
                let k = if dy > 0 {
                    0.58
                } else if dx + dy < 0 {
                    1.25
                } else {
                    0.93
                };
                return shade([229., 50., 37.], k);
            }
        }
        shade([r, g, b], 1.15 - f64::from(y) * 0.012)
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
        "grass_side" => bank(rand),
        "dirt" => surface(16838, |r| rock(r, [131., 87., 51.], 6, 8, 0.31)),
        "stone" => rock(rand, [130., 132., 135.], 3, 5, 0.19),
        "gravel" => surface(40595, |r| rock(r, [183., 174., 149.], 8, 11, 0.29)),
        "sand" => surface(32676, sand),
        "log_side" => oak(rand),
        "log_top" => end_grain(rand),
        "leaves" => canopy(rand, OAK_LEAF, false),
        "oak_spray" => canopy(rand, OAK_LEAF, true),
        "birch_spray" => canopy(rand, BIRCH_LEAF, true),
        "acacia_spray" => canopy(rand, ACACIA_LEAF, true),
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
    let [mut floor, mut green, mut gold] = [base, "grass_top", "sand"].map(|name| brush(name, rand).unwrap());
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
