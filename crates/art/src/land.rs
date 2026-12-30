//! Биомы: земля с корнями, снег, лёд, дёрн, глины, стволы и листва

use std::f64::consts::PI;

use dreamland_core::math::{hypot, round, sin};

use crate::kit::{CLEAR, Paint, Rand, Rgb, TileNoise, paint_rows, shade, soil, turf_side, turf_top};
use crate::sprites::{
    ACACIA_BARK, BIRCH_MARKS, ICE_LINES, PODZOL_FRINGE, ROOTS_SIDE, ROOTS_TOP, SNOW_FRINGE, SPRITES, SPRUCE_BARK,
};
use crate::terrain::{ACACIA_LEAF, BIRCH_LEAF, canopy};

type Rows = &'static [&'static str];

fn at(rows: Rows, x: i32, y: i32) -> u8 {
    rows[y as usize].as_bytes()[x as usize]
}

/// Земля с корнями: та же земля, что и везде, по ней — светлые корни (L — свет, M — середина, d — тень)
fn rooted(rand: &Rand, rows: Rows, tone: f64) -> Paint {
    let (mut soil, rand) = (soil(rand), rand.clone());
    Box::new(move |x, y| {
        let c = match at(rows, x, y) {
            b'L' => [186., 145., 94.],
            b'M' => [147., 108., 66.],
            b'd' => [70., 47., 28.],
            _ => return soil(x, y, tone),
        };
        shade(c, 0.92 + rand.next() * 0.14)
    })
}

fn rings(rand: &Rand, bark: Rgb, wood: [Rgb; 2]) -> Paint {
    let rand = rand.clone();
    Box::new(move |x, y| {
        let d = hypot(&[f64::from(x) - 7.5, f64::from(y) - 7.5]);
        if d > 6.8 {
            return shade(bark, 0.9 + rand.next() * 0.2);
        }
        shade(wood[(d * 0.9).floor() as usize % 2], 0.93 + rand.next() * 0.1)
    })
}

/// Береста: светлая, с тёмными чёрточками и парой «глазков»
fn birch_side(rand: &Rand) -> Paint {
    let (stain, rand) = (TileNoise::new(rand, 4, 16), rand.clone());
    Box::new(move |x, y| match at(BIRCH_MARKS, x, y) {
        b'k' => shade([54., 50., 47.], 0.85 + rand.next() * 0.3),
        b'g' => shade([148., 143., 132.], 0.92 + rand.next() * 0.12),
        _ => {
            let c = if stain.at(x, y) > 0.66 { [209., 203., 188.] } else { [231., 227., 215.] };
            shade(c, 0.95 + rand.next() * 0.07)
        }
    })
}

/// Кора: k — трещина, h — светлый край чешуйки, остальное — продольные волокна
fn bark(rand: &Rand, rows: Rows, crack: Rgb, wood: Rgb, edge: Rgb) -> Paint {
    let fibre = rand.list(16, 0.9, 0.17);
    let (tone, rand) = (TileNoise::new(rand, 4, 16), rand.clone());
    Box::new(move |x, y| {
        let m = at(rows, x, y);
        if m == b'k' {
            return shade(crack, 0.88 + rand.next() * 0.24);
        }
        let k = fibre[x as usize] * (0.88 + tone.at(x, y) * 0.18 + rand.next() * 0.08);
        shade(if m == b'h' { edge } else { wood }, k)
    })
}

/// Хвоя: короткие косые иголки, между ними темно
fn needles(rand: &Rand) -> Paint {
    let rand = rand.clone();
    Box::new(move |x, y| {
        let k = (x + y * 3 + (y >> 2) * 5) % 7;
        if rand.next() < 0.13 {
            return CLEAR;
        }
        let c = match k {
            0..2 => [84., 131., 86.],
            2..5 => [49., 93., 62.],
            _ => [32., 66., 48.],
        };
        shade(c, 0.86 + rand.next() * 0.26)
    })
}

/// Свисающие ветви ивы: длинные светлые нити
fn willow(rand: &Rand) -> Paint {
    let strand: Vec<[f64; 2]> = (0..16).map(|_| [rand.next(), rand.next() * 6.0]).collect();
    let rand = rand.clone();
    Box::new(move |x, y| {
        let [a, b] = strand[x as usize];
        let y = f64::from(y) + b;
        if a < 0.16 || y % 9.0 < 1.1 {
            return CLEAR;
        }
        let c = if a > 0.7 {
            [146., 170., 78.]
        } else if a > 0.42 {
            [108., 143., 62.]
        } else {
            [71., 106., 50.]
        };
        shade(c, 0.88 + (y % 5.0) * 0.05 + rand.next() * 0.1)
    })
}

fn snow(rand: &Rand) -> Paint {
    let (drift, rand) = (TileNoise::new(rand, 4, 16), rand.clone());
    Box::new(move |x, y| {
        let v = drift.at(x, y) * 0.75 + rand.next() * 0.25;
        let c = if v > 0.72 {
            [253., 254., 255.]
        } else if v < 0.3 {
            [219., 230., 243.]
        } else {
            [238., 244., 250.]
        };
        shade(c, 0.985 + rand.next() * 0.02)
    })
}

/// Снег лежит на верхних ветках, снизу — хвоя
fn snow_cap(rand: &Rand) -> Paint {
    const RIM: [i32; 16] = [5, 4, 5, 6, 4, 3, 4, 5, 6, 5, 4, 4, 6, 5, 3, 4];
    let (mut base, mut snow) = (needles(rand), snow(rand));
    Box::new(move |x, y| match y.cmp(&RIM[x as usize]) {
        std::cmp::Ordering::Less => snow(x, y),
        std::cmp::Ordering::Equal => shade([150., 176., 196.], 1.0),
        std::cmp::Ordering::Greater => base(x, y),
    })
}
fn snow_branches(rand: &Rand) -> Paint {
    let (mut base, mut snow, clump) = (needles(rand), snow(rand), TileNoise::new(rand, 5, 16));
    Box::new(move |x, y| if clump.at(x, y) > 0.33 { snow(x, y) } else { base(x, y) })
}

/// Лёд: голубые разводы, пара тонких трещин
fn ice(rand: &Rand) -> Paint {
    let (depth, frost, rand) = (TileNoise::new(rand, 4, 16), TileNoise::new(rand, 8, 16), rand.clone());
    Box::new(move |x, y| {
        let v = depth.at(x, y) * 0.7 + frost.at(x, y) * 0.3;
        let c = if at(ICE_LINES, x, y) == b'w' {
            [190., 220., 242.]
        } else if v > 0.62 {
            [163., 203., 234.]
        } else if v < 0.36 {
            [138., 183., 223.]
        } else {
            [150., 194., 229.]
        };
        shade(c, 0.98 + rand.next() * 0.03)
    })
}

fn mud(rand: &Rand) -> Paint {
    let (wet, lump, rand) = (TileNoise::new(rand, 4, 16), TileNoise::new(rand, 8, 16), rand.clone());
    Box::new(move |x, y| {
        if wet.at(x, y) > 0.74 {
            return shade([87., 73., 57.], 0.94 + rand.next() * 0.1); // подсохшие кочки
        }
        shade([76., 61., 47.], 0.8 + lump.at(x, y) * 0.34 + rand.next() * 0.07)
    })
}

/// Обожжённая солнцем глина: тонкие волнистые прослойки
fn clay(rand: &Rand, rgb: Rgb) -> Paint {
    let vein = rand.list(16, 0.93, 0.13);
    let (blot, rand) = (TileNoise::new(rand, 4, 16), rand.clone());
    Box::new(move |x, y| {
        let row = (y + round(sin(((f64::from(x) + 0.5) / 16.0) * PI * 2.0) * 1.2) as i32 + 16) % 16;
        shade(rgb, vein[row as usize] * (0.95 + blot.at(x, y) * 0.09) * (0.97 + rand.next() * 0.06))
    })
}

pub fn brush(name: &str, rand: &Rand) -> Option<Paint> {
    const SNOW_TONES: [Rgb; 6] =
        [[142., 165., 194.], [173., 194., 217.], [200., 216., 234.], [224., 235., 246.], [240., 246., 251.], [252., 254., 255.]];
    Some(match name {
        "rooted_dirt" => rooted(rand, ROOTS_SIDE, 0.94),
        "rooted_top" => rooted(rand, ROOTS_TOP, 0.9),
        "snow" => snow(rand),
        "snow_side" => turf_side(rand, SNOW_TONES, SNOW_FRINGE),
        "ice" => ice(rand),
        "podzol_top" => turf_top(rand, [[78., 52., 28.], [96., 65., 34.], [113., 78., 39.], [94., 86., 41.], [143., 101., 52.]]),
        "podzol_side" => turf_side(
            rand,
            [[54., 36., 20.], [74., 50., 27.], [94., 64., 34.], [113., 79., 40.], [134., 95., 49.], [150., 110., 58.]],
            PODZOL_FRINGE,
        ),
        "dry_top" => {
            turf_top(rand, [[150., 124., 50.], [168., 141., 57.], [184., 156., 65.], [199., 172., 77.], [214., 190., 97.]])
        }
        "dry_side" => turf_side(
            rand,
            [[94., 73., 28.], [116., 92., 35.], [139., 113., 44.], [162., 134., 54.], [186., 158., 67.], [206., 181., 86.]],
            crate::kit::FRINGE,
        ),
        "bog_top" => turf_top(rand, [[50., 69., 36.], [60., 81., 40.], [71., 93., 44.], [83., 104., 48.], [98., 116., 55.]]),
        "bog_side" => turf_side(
            rand,
            [[27., 39., 21.], [37., 51., 26.], [47., 64., 31.], [59., 79., 37.], [72., 94., 44.], [88., 108., 50.]],
            crate::kit::FRINGE,
        ),
        "mud" => mud(rand),
        "red_sand" => {
            let rand = rand.clone();
            Box::new(move |_, _| shade([193., 104., 55.], if rand.next() < 0.08 { 0.83 } else { 0.92 + rand.next() * 0.11 }))
        }
        "clay_red" => clay(rand, [157., 73., 50.]),
        "clay_orange" => clay(rand, [187., 108., 60.]),
        "clay_pale" => clay(rand, [211., 176., 137.]),
        "birch_side" => birch_side(rand),
        "birch_top" => rings(rand, [222., 217., 203.], [[214., 190., 138.], [192., 166., 114.]]),
        "birch_leaves" => canopy(rand, BIRCH_LEAF, false),
        "spruce_side" => bark(rand, SPRUCE_BARK, [53., 35., 24.], [97., 66., 44.], [128., 91., 61.]),
        "spruce_top" => rings(rand, [72., 47., 31.], [[152., 113., 70.], [126., 91., 55.]]),
        "spruce_leaves" => needles(rand),
        "snow_leaves_top" => snow_branches(rand),
        "snow_leaves_side" => snow_cap(rand),
        "acacia_side" => bark(rand, ACACIA_BARK, [88., 69., 57.], [139., 117., 99.], [168., 145., 122.]),
        "acacia_top" => rings(rand, [110., 92., 78.], [[203., 119., 63.], [177., 98., 50.]]),
        "acacia_leaves" => canopy(rand, ACACIA_LEAF, false),
        "willow_leaves" => willow(rand),
        _ => {
            let s = SPRITES.iter().find(|s| s.0 == name)?;
            paint_rows(s.1, s.2)
        }
    })
}
