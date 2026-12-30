//! Первые плитки игры: доски, стекло, вода, верстак, печь и другие, 16×16

use std::f64::consts::PI;

use dreamland_core::math::{cos, hypot, round, sin};

use crate::kit::{CLEAR, Paint, Pixel, Rand, Rgb, TileNoise, clamp255, shade};

const STONE: Rgb = [126., 126., 128.];
const BARK: Rgb = [104., 82., 50.];
const PLANKS: Rgb = [168., 132., 80.];
const CACTUS: Rgb = [76., 138., 50.];
const WATER: Rgb = [48., 104., 166.];
const WOOL: Rgb = [234., 234., 228.];
/// Родник светлее и голубее обычной воды
const SPRING: Rgb = [82., 162., 226.];
const MOSS: Rgb = [80., 128., 52.];
const MOSS_LIGHT: Rgb = [118., 164., 70.];

fn stone(rand: &Rand) -> Pixel {
    if rand.next() < 0.08 { shade(STONE, 0.7) } else { shade(STONE, 0.84 + rand.next() * 0.22) }
}

/// Угольная руда: камень с тёмными угловатыми вкраплениями (светлая грань сверху-слева, блик, тень снизу-справа)
fn coal_ore(rand: &Rand) -> Paint {
    const SHAPES: [&[&str]; 5] = [
        &[".##.", "####", ".##."],
        &["##..", "###.", ".###", "..#."],
        &[".###", "###.", "##.."],
        &["###", ".##", "..#"],
        &[".#.", "###", "##."],
    ];
    let mut map = [false; 256];
    let at = |x: i32, y: i32| (((y + 16) % 16) * 16 + (x + 16) % 16) as usize;
    let (mut n, mut tries) = (0, 0);
    while n < 6 && tries < 80 {
        tries += 1;
        let s = SHAPES[n % SHAPES.len()];
        let (ox, oy) = (rand.below(16), rand.below(16));
        let (w, h) = (s[0].len() as i32, s.len() as i32);
        if (-1..=h).any(|j| (-1..=w).any(|i| map[at(ox + i, oy + j)])) {
            continue;
        }
        for (j, row) in s.iter().enumerate() {
            for (i, ch) in row.bytes().enumerate() {
                if ch == b'#' {
                    map[at(ox + i as i32, oy + j as i32)] = true;
                }
            }
        }
        n += 1;
    }
    let rand = rand.clone();
    Box::new(move |x, y| {
        let (here, up, left) = (map[at(x, y)], map[at(x, y - 1)], map[at(x - 1, y)]);
        match (here, up, left) {
            (true, false, false) => [104., 104., 112., 255.], // блик на углу
            (true, true, true) => shade([34., 32., 36.], 0.9 + rand.next() * 0.2),
            (true, ..) => shade([58., 56., 62.], 0.95 + rand.next() * 0.1), // светлая грань
            (false, false, false) => stone(&rand),
            _ => shade(STONE, 0.68 + rand.next() * 0.06), // тень вкрапления на камне
        }
    })
}

/// Мшистый камень: по камню расползлись пятна мха с неровным краем, в середине мох гуще и светлее
fn mossy_stone(rand: &Rand) -> Paint {
    // По пятну в каждой четверти плитки и одно маленькое где угодно
    let blobs: Vec<[f64; 3]> = (0..5)
        .map(|i| {
            if i < 4 {
                [
                    f64::from((i % 2) * 8 + 1) + rand.next() * 6.0,
                    f64::from((i >> 1) * 8 + 1) + rand.next() * 6.0,
                    2.0 + rand.next() * 1.9,
                ]
            } else {
                [rand.next() * 16.0, rand.next() * 16.0, 1.2 + rand.next() * 0.8]
            }
        })
        .collect();
    let (edge, rand) = (TileNoise::new(rand, 8, 16), rand.clone());
    let wrap = |d: f64| d.abs().min(16.0 - d.abs());
    Box::new(move |x, y| {
        let mut m = f64::INFINITY;
        for [bx, by, r] in &blobs {
            m = m.min(hypot(&[wrap(f64::from(x) + 0.5 - bx), wrap(f64::from(y) + 0.5 - by)]) / r);
        }
        m += (edge.at(x, y) - 0.5) * 0.8;
        if m < 0.75 {
            let c = if m < 0.4 && rand.next() < 0.5 { MOSS_LIGHT } else { MOSS };
            return shade(c, 0.86 + rand.next() * 0.22);
        }
        if m < 1.0 && rand.next() < 0.5 {
            return shade(MOSS, 0.68 + rand.next() * 0.16);
        }
        stone(&rand)
    })
}

/// Родниковая вода: пологие волны ряби и искорки
fn spring_water(rand: &Rand) -> Paint {
    let mut sparks = Vec::new();
    while sparks.len() < 6 {
        let i = rand.below(256);
        if !sparks.contains(&i) {
            sparks.push(i);
        }
    }
    let rand = rand.clone();
    Box::new(move |x, y| {
        if sparks.contains(&(y * 16 + x)) {
            return [214., 246., 255., 255.];
        }
        let w = (y + round(sin(((f64::from(x) + 0.5) / 16.0) * PI * 4.0) * 1.3) as i32 + 16) % 8;
        let k = match w {
            0 => 1.16,
            1 => 0.9,
            4 => 1.06,
            _ => 0.95 + rand.next() * 0.08,
        };
        shade(SPRING, k)
    })
}

/// Материалы дома: цвет и простой узор
fn material(name: &str, rand: &Rand) -> Option<Paint> {
    let c: Rgb = match name {
        "oak" => [132., 74., 39.],
        "iron" => [70., 79., 85.],
        "brass" => [244., 170., 56.],
        "quilt" => [184., 50., 40.],
        "ember" => [255., 113., 21.],
        "flame" => [255., 225., 96.],
        _ => return None,
    };
    let (oak, quilt, rand) = (name == "oak", name == "quilt", rand.clone());
    Some(Box::new(move |x, y| {
        let seam = if oak {
            if x % 5 == 0 { -22.0 } else { 0.0 }
        } else if quilt {
            if (x + y) % 8 == 0 || (x - y) % 8 == 0 { 23.0 } else { 0.0 }
        } else if x == 0 || y == 0 {
            18.0
        } else {
            -5.0
        };
        let v = round(seam + rand.next() * 22.0 - 11.0);
        [c[0] + v, c[1] + v, c[2] + v, 255.0]
    }))
}

pub fn brush(name: &str, rand: &Rand) -> Option<Paint> {
    let r = rand.clone();
    Some(match name {
        "door_oak" => Box::new(move |x, y| {
            let rim = x.min(y).min(15 - x).min(15 - y);
            let frame = match rim {
                0 => -45.0,
                1 => 33.0,
                _ if x % 4 == 0 => -23.0,
                _ => 0.0,
            };
            let k = frame + 10.0 * sin(f64::from(x * 7) + f64::from(y) * 0.4) + r.next() * 13.0;
            [167.0 + k, 98.0 + k, 44.0 + k * 0.7, 255.0]
        }),
        "bed_linen" => Box::new(move |x, y| {
            let k = if x.min(y).min(15 - x).min(15 - y) < 2 { -24.0 } else { r.next() * 10.0 };
            [248.0 + k, 239.0 + k, 217.0 + k, 255.0]
        }),
        "bed_cover" => Box::new(move |x, y| {
            let edge = x.min(15 - x);
            if edge == 1 || y == 13 || (edge == 2 && y % 4 == 0) {
                return [251., 190., 102., 255.];
            }
            let stitch = if (x + y) % 8 == 0 || (x - y) % 8 == 0 { 26.0 } else { 0.0 };
            let k = stitch + r.next() * 14.0 - if edge == 0 { 34.0 } else { 0.0 };
            [166.0 + k, 34.0 + k, 48.0 + k, 255.0]
        }),
        "cactus_side" => Box::new(move |x, y| {
            if x == 0 || x == 15 {
                return shade(CACTUS, 0.7);
            }
            if x % 4 == 2 && y % 5 == 1 {
                return [215., 225., 180., 255.]; // колючки
            }
            shade(CACTUS, if x % 4 == 0 { 0.85 } else { 1.0 } * (0.92 + r.next() * 0.12))
        }),
        "cactus_top" => Box::new(move |x, y| {
            let edge = x == 0 || y == 0 || x == 15 || y == 15;
            let inside = (3..=12).contains(&x) && (3..=12).contains(&y);
            let ring = inside && (x == 3 || x == 12 || y == 3 || y == 12);
            let k = if edge {
                0.7
            } else if ring {
                1.15
            } else {
                0.95 + r.next() * 0.1
            };
            shade(CACTUS, k)
        }),
        "planks" => Box::new(move |x, y| {
            let seam = (x + (y / 4 % 2) * 8) % 16 == 0;
            shade(PLANKS, if y % 4 == 3 || seam { 0.62 } else { 0.9 + r.next() * 0.15 })
        }),
        // Прозрачное стекло: светлая рамка и пара бликов
        "glass" => Box::new(|x, y| {
            if x == 0 || y == 0 || x == 15 || y == 15 {
                return [196., 222., 232., 255.];
            }
            let shine = ((x - y == 4 || x - y == 5) && x > 5 && x < 11) || (x - y == -6 && x > 2 && x < 6);
            if shine { [232., 246., 250., 255.] } else { CLEAR }
        }),
        // Мягкие светлые «завитки» — неровные кольца и редкие тени между ними
        "wool" => Box::new(move |x, y| {
            let (x, y) = (f64::from(x), f64::from(y));
            let curl = sin(x * 1.3 + sin(y * 0.9) * 2.0) + cos(y * 1.1 + sin(x * 0.7) * 2.0);
            let k = if curl > 1.2 {
                0.86
            } else if curl < -1.3 {
                0.9
            } else {
                0.97
            };
            shade(WOOL, k + r.next() * 0.06)
        }),
        "water" => Box::new(move |x, y| shade(WATER, if (x + y / 2 * 3) % 8 == 0 { 1.25 } else { 0.92 + r.next() * 0.12 })),
        "bedrock" => Box::new(move |_, _| {
            let v = clamp255(40.0 + r.next() * 80.0);
            [v, v, v, 255.0]
        }),
        "spring_water" => spring_water(rand),
        "coal_ore" => coal_ore(rand),
        "mossy_stone" => mossy_stone(rand),
        "workbench_top" => Box::new(move |x, y| {
            let line = x == 15 || y == 15 || x % 4 == 0 || y % 4 == 0;
            shade(PLANKS, if line { 0.55 } else { 0.9 + r.next() * 0.13 })
        }),
        "workbench_side" => Box::new(move |x, y| {
            if y == 3 || y == 12 {
                return shade(BARK, 0.8);
            }
            if x % 5 == 0 {
                return shade(BARK, 0.72);
            }
            shade(PLANKS, 0.86 + r.next() * 0.16)
        }),
        "furnace_front" => Box::new(move |x, y| {
            if !(3..=12).contains(&x) || !(2..=13).contains(&y) {
                return shade(STONE, 0.82 + r.next() * 0.14);
            }
            if x == 3 || x == 12 || y == 2 || y == 13 {
                return shade(STONE, 0.5);
            }
            if x == 5 || x == 10 || y == 5 {
                return shade([58., 56., 54.], 0.8);
            }
            shade([39., 36., 34.], 0.75 + r.next() * 0.12)
        }),
        _ => return material(name, rand),
    })
}
