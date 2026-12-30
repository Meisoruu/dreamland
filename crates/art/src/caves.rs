//! Породы, руды, лава и находки пещер

use dreamland_core::math::{cos, hypot, round, sin};

use crate::kit::{Paint, Rand, rgb};

/// Плитка, цвет и порода вокруг руды
const PALETTE: [(&str, u32, Option<u32>); 25] = [
    ("limestone", 0xbdb59e, None),
    ("granite", 0x966e61, None),
    ("slate", 0x414956, None),
    ("basalt", 0x38323b, None),
    ("clay", 0x88959f, None),
    ("copper_ore", 0x62ad91, Some(0x99847a)),
    ("iron_ore", 0xe9b699, Some(0x807b79)),
    ("gold_ore", 0xffca42, Some(0x454854)),
    ("abyss_ore", 0xca85ff, Some(0x322c40)),
    ("magma", 0xf25a17, Some(0x3f323a)),
    ("lava", 0xff7212, None),
    ("lava_run", 0xff7212, None),
    ("lava_thin", 0xff7212, None),
    ("crystal", 0x62daff, None),
    ("amethyst", 0xb496ff, None),
    ("roots", 0x628447, None),
    ("rail", 0x766663, None),
    ("rail_x", 0x766663, None),
    ("web", 0xa4a6af, None),
    ("pick", 0x635c55, None),
    ("lava_edge", 0xff7212, None),
    ("lava_falling", 0xff7212, None),
    ("obsidian", 0x302238, None),
    ("cobblestone", 0x77797c, None),
    ("diamond_ore", 0x58e0e4, Some(0x4a5262)),
];

/// Булыжник: округлые камни разного тона, между ними тёмные щели; сверху-слева светлее. Края плитки сходятся
fn cobbles(rand: &Rand) -> Paint {
    let mut stones = Vec::new();
    for row in 0..4 {
        for i in 0..3 {
            stones.push([
                (f64::from(i) + f64::from(row % 2) * 0.5 + 0.25 + (rand.next() - 0.5) * 0.35) * 5.33,
                (f64::from(row) + 0.5 + (rand.next() - 0.5) * 0.4) * 4.0,
                0.8 + rand.next() * 0.34,
            ]);
        }
    }
    let rand = rand.clone();
    let near = |d: f64| d - round(d / 16.0) * 16.0;
    Box::new(move |x, y| {
        let (mut a, mut b, mut best) = (99.0, 99.0, [0.0; 3]);
        for s in &stones {
            let (dx, dy) = (near(f64::from(x) + 0.5 - s[0]), near(f64::from(y) + 0.5 - s[1]));
            let d = hypot(&[dx * 0.82, dy]);
            if d < a {
                b = a;
                a = d;
                best = [dx, dy, s[2]];
            } else if d < b {
                b = d;
            }
        }
        let k = if b - a < 0.75 {
            0.5 + rand.next() * 0.08
        } else {
            best[2] * (1.0 - (best[0] + best[1]) * 0.035) + (rand.next() - 0.5) * 0.07
        };
        [122.0 * k, 124.0 * k, 127.0 * k, 255.0]
    })
}

pub fn brush(name: &str, rand: &Rand) -> Option<Paint> {
    let &(name, color, host) = PALETTE.iter().find(|p| p.0 == name)?;
    if name == "cobblestone" {
        return Some(cobbles(rand));
    }
    let seeds: Vec<[f64; 2]> = (0..7).map(|_| [rand.next() * 16.0, rand.next() * 16.0]).collect();
    let rand = rand.clone();
    Some(Box::new(move |px, py| {
        let (x, y) = (f64::from(px), f64::from(py));
        let mut c = color;
        let mut k = 0.79 + rand.next() * 0.33 + 0.06 * sin(y * 1.45 + x * 0.3);
        if let Some(host) = host {
            let ore = seeds.iter().any(|[a, b]| (a - x) * (a - x) + 1.5 * ((b - y) * (b - y)) < 1.0 + rand.next() * 4.0);
            if !ore {
                c = host;
            } else if name == "copper_ore" && rand.next() < 0.55 {
                c = 0xdf8353;
            } else if name == "diamond_ore" && rand.next() < 0.3 {
                c = 0xdffffb; // грань поймала свет
            }
        }
        if name.starts_with("lava") {
            let bright = sin(x * 0.8 + cos(y * 0.83) * 2.0) + cos(y * 0.6 + x * 0.24) > 0.42;
            c = if bright { 0xffcf39 } else { 0xf4540b };
        }
        if name == "crystal" || name == "amethyst" {
            k += if px % 5 == 1 { 0.42 } else { -0.1 };
        }
        let [r, g, b] = rgb(c);
        [r * k, g * k, b * k, 255.0]
    }))
}
