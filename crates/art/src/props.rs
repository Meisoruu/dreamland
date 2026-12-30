//! Сундук, забор, фонарь и костёр. Точка рисунка — 1/16 блока: брусок показывает то место плитки, где он стоит

use dreamland_core::math::{hypot, round};

use crate::kit::{GLOW, Paint, Pixel, Rand, Rgb, shade};

/// Волокна вдоль бруска: штрихи по нескольку точек, у каждой линии свои
fn fibres(rand: &Rand, lines: usize, (from, span): (f64, f64), shortest: i32) -> Vec<Vec<f64>> {
    (0..lines)
        .map(|_| {
            let mut row = Vec::new();
            while row.len() < 16 {
                let k = from + rand.next() * span;
                row.resize(row.len() + (shortest + rand.below(4)) as usize, k);
            }
            row
        })
        .collect()
}

mod chest {
    //! Рама, доски и щель под крышкой нарисованы — на модели их нет. Сундук занимает столбцы 1–14;
    //! сбоку крышка — строки 2–6, ящик — 7–15
    use super::*;

    const FRAME: Rgb = [98., 63., 36.]; // тёмный орех
    const BOARD: Rgb = [178., 124., 66.];
    const INSIDE: Rgb = [84., 56., 35.];
    const BRASS: Rgb = [226., 170., 72.];

    fn grain(rand: &Rand) -> Vec<Vec<f64>> {
        fibres(rand, 16, (0.94, 0.12), 3)
    }

    pub fn side(rand: &Rand) -> Paint {
        let grain = grain(rand);
        Box::new(move |x, y| {
            let y = y.max(2);
            let (u, v) = (x as usize, y as usize);
            // Рама: верх и низ крышки, верх и низ ящика
            let rail = match y {
                2 => 1.28,
                6 => 0.8,
                7 => 1.16,
                15 => 0.72,
                _ => 0.0,
            };
            if rail != 0.0 {
                return shade(FRAME, rail * grain[v][u]);
            }
            if x <= 2 || x >= 13 {
                return shade(FRAME, if x <= 1 || x == 13 { 1.14 } else { 0.9 } * grain[u][v]);
            }
            let board = [0., 0., 0., 0.84, 1.06, 0.97, 0., 0., 0.82, 1.08, 0.98, 0.76, 1.06, 1., 0.9, 0.][v];
            shade(BOARD, board * grain[v][u] * if x == 3 { 0.88 } else { 1.0 })
        })
    }

    /// Доски всегда идут вдоль крышки, как бы сундук ни стоял
    pub fn top(rand: &Rand, turned: bool) -> Paint {
        let grain = grain(rand);
        Box::new(move |x, y| {
            let (x, y) = if turned { (y, x) } else { (x, y) };
            let (u, v) = (x as usize, y as usize);
            if y <= 1 || y >= 14 {
                return shade(FRAME, if y <= 1 { 1.24 } else { 1.1 } * grain[v][u]);
            }
            if x <= 2 || x >= 13 {
                return shade(FRAME, if x <= 1 || x == 13 { 1.18 } else { 1.0 } * grain[u][v]);
            }
            // Три доски по четыре точки, между ними щель
            shade(BOARD, [1.1, 1.03, 1., 0.8][(v - 2) % 4] * grain[v][u])
        })
    }

    /// Кромка стенок светлая, дальше тёмное дерево
    pub fn inner(rand: &Rand) -> Paint {
        let grain = grain(rand);
        Box::new(move |x, y| {
            let k = grain[y as usize][x as usize];
            if x <= 1 || x >= 14 || y <= 1 || y >= 14 {
                return shade(FRAME, 1.3 * k);
            }
            shade(INSIDE, if y % 4 == 1 { 0.78 } else { 1.0 } * k)
        })
    }

    /// Латунная застёжка 2×4
    pub fn lock() -> Paint {
        Box::new(|x, y| {
            let light = if y <= 5 {
                1.14
            } else if y >= 8 {
                0.7
            } else {
                1.0
            };
            shade(BRASS, light * if x == 8 { 0.92 } else { 1.0 })
        })
    }
}

mod fence {
    //! Столб — столбцы 6–9, перекладины — строки 2–3 и 9–10. Пустые места закрашены цветом соседнего бруска,
    //! чтобы на рёбрах не проступала чужая точка
    use super::*;

    const POST: Rgb = [128., 93., 55.];
    const RAIL: Rgb = [171., 133., 81.];
    const GRAIN: Rgb = [190., 154., 98.];
    const NAIL: Rgb = [62., 62., 66.];

    fn grain(rand: &Rand) -> Vec<Vec<f64>> {
        fibres(rand, 4, (0.93, 0.15), 2)
    }

    pub fn side(rand: &Rand) -> Paint {
        let (post, rail) = (grain(rand), grain(rand));
        Box::new(move |x, y| {
            if (6..=9).contains(&x) {
                let end = match y {
                    0 => 1.24, // стёсанный верх
                    1 | 14 => 0.86,
                    15 => 0.7, // сырой низ
                    _ => 1.0,
                };
                // Сучок и трещина
                let mark = match (x, y) {
                    (8, 5) => 0.68,
                    (8, 6) => 0.6,
                    (7, 6) => 0.8,
                    (7, 11) => 0.76,
                    (7, 12) => 0.7,
                    (7, 13) => 0.8,
                    _ => 1.0,
                };
                let line = (x - 6) as usize;
                let bevel = [1.13, 1.02, 0.95, 0.77][line]; // свет слева, тень справа
                return shade(POST, post[line][y as usize] * bevel * end * mark);
            }
            let upper = y < 6;
            let row = if upper { y.clamp(2, 3) } else { y.clamp(9, 10) };
            let top = row == 2 || row == 9;
            if top && (x == 4 || x == 11) {
                return shade(NAIL, 1.0);
            }
            let shadow = if x == 5 || x == 10 { 0.72 } else { 1.0 }; // тень у столба
            let line = if upper { 0 } else { 2 } + usize::from(!top);
            shade(RAIL, rail[line][x as usize] * if top { 1.08 } else { 0.79 } * shadow)
        })
    }

    pub fn top(rand: &Rand) -> Paint {
        let (rail, rand) = (grain(rand), rand.clone());
        Box::new(move |x, y| {
            if (6..=9).contains(&x) && (6..=9).contains(&y) {
                let rim = x == 6 || x == 9 || y == 6 || y == 9;
                let k = if rim {
                    0.8
                } else if x == 8 && y == 7 {
                    0.66
                } else {
                    1.04
                };
                return shade(GRAIN, k + rand.next() * 0.06);
            }
            // Перекладина идёт поперёк плитки или вдоль
            let across = (f64::from(x) - 7.5).abs() > (f64::from(y) - 7.5).abs();
            let (along, side) = if across { (x, y) } else { (y, x) };
            let line = (side.clamp(7, 8) - 7) as usize;
            let k = rail[if across { 0 } else { 2 } + line][along as usize] * if line != 0 { 0.97 } else { 1.05 };
            shade(RAIL, k * if along == 5 || along == 10 { 0.78 } else { 1.0 })
        })
    }
}

mod lantern {
    //! Каркас — потемневшая бронза, за закопчённым стеклом — огарок с чёрным фитилём
    use super::*;

    const BRONZE: Rgb = [138., 101., 58.];
    const PATINA: Rgb = [84., 122., 104.];
    const SOOT: Rgb = [47., 52., 58.];
    const WAX: Rgb = [196., 184., 150.];

    fn metal(rand: &Rand) -> impl Fn(i32, i32, f64) -> Pixel + use<> {
        let spots: Vec<(bool, f64)> = (0..256).map(|_| (rand.next() < 0.13, 0.92 + rand.next() * 0.16)).collect();
        move |x, y, k| {
            let (green, n) = spots[(y * 16 + x) as usize];
            shade(if green { PATINA } else { BRONZE }, k * n)
        }
    }

    pub fn side(rand: &Rand) -> Paint {
        let frame = metal(rand);
        Box::new(move |x, y| {
            if y < 5 {
                return frame(x, y, [1.0, 0.7, 1.0, 1.2, 0.95][y as usize]); // звенья, шапка, крышка
            }
            if y >= 11 {
                return frame(x, y, if y == 11 { 1.18 } else { 0.72 });
            }
            if x <= 4 || x >= 11 {
                return frame(x, y, 1.05);
            }
            if x == 7 || x == 8 {
                if y == 7 && x == 8 {
                    return shade(SOOT, 0.3); // фитиль
                }
                if y >= 8 {
                    return shade(WAX, if x == 7 { 1.0 } else { 0.8 } * if y == 8 { 1.06 } else { 0.9 });
                }
            }
            if x + y == 12 || (x + y == 13 && y < 7) {
                return shade(SOOT, 2.1); // блик
            }
            let k = match y {
                5 => 0.62, // копоть сверху
                10 => 0.78,
                _ => 1.0,
            };
            shade(SOOT, k * (0.94 + f64::from((x * 7 + y * 5) % 4) * 0.04))
        })
    }

    pub fn top(rand: &Rand) -> Paint {
        let frame = metal(rand);
        Box::new(move |x, y| {
            let r = (f64::from(x) - 7.5).abs().max((f64::from(y) - 7.5).abs());
            let k = if r > 3.0 {
                1.2
            } else if r > 2.0 {
                0.86
            } else if r > 1.0 {
                1.12
            } else {
                0.75
            };
            frame(x, y, k)
        })
    }
}

mod campfire {
    //! Плитка коры — четыре полосы по 4 строки: 0 и 2 — верх бревна, 1 и 3 — его бока; торцы — шестнадцать срезов
    use super::*;

    const BARK: [Rgb; 4] = [[92., 63., 36.], [122., 87., 49.], [150., 111., 64.], [176., 136., 82.]]; // от щелей к свету
    const WOOD: [Rgb; 2] = [[205., 164., 103.], [170., 128., 74.]];
    const COAL: [Rgb; 4] = [[27., 29., 38.], [41., 45., 58.], [58., 64., 80.], [84., 90., 104.]];
    const EMBER: [Rgb; 4] = [[150., 42., 18.], [222., 88., 24.], [250., 152., 38.], [255., 214., 96.]];

    fn hot(c: Rgb) -> Pixel {
        [c[0], c[1], c[2], GLOW]
    }

    /// Длинные штрихи вдоль бревна; у верха полосы светлее, внизу и между брёвнами темнее
    fn bark_map(rand: &Rand) -> impl Fn(i32, i32) -> Rgb + use<> {
        let map: Vec<Vec<i32>> = (0..16)
            .map(|_| {
                let mut row = Vec::new();
                while row.len() < 16 {
                    let r = rand.next();
                    let tone = i32::from(r >= 0.2) + i32::from(r >= 0.52) + i32::from(r >= 0.86);
                    row.resize(row.len() + 2 + rand.below(4) as usize, tone);
                }
                row
            })
            .collect();
        move |x, y| {
            let lift = if (y >> 2) % 2 != 0 { [1, 0, 0, -1] } else { [0, 1, 0, 0] }[(y % 4) as usize];
            BARK[(map[y as usize][x as usize] + lift).clamp(0, 3) as usize]
        }
    }

    pub fn side(rand: &Rand) -> Paint {
        let bark = bark_map(rand);
        Box::new(move |x, y| shade(bark(x, y), 1.0))
    }
    /// Видны только «верхние» полосы
    pub fn log(rand: &Rand) -> Paint {
        let bark = bark_map(rand);
        Box::new(move |x, y| shade(bark(y, if (x >> 2) % 2 == 1 { x - 4 } else { x }), 1.0))
    }
    /// Срез: кора по кругу, внутри светлая древесина с сердцевиной
    pub fn end(rand: &Rand) -> Paint {
        let k = rand.list(256, 0.93, 0.12);
        Box::new(move |x, y| {
            let (i, j) = (x % 4, y % 4);
            let edge = i == 0 || j == 0 || i == 3 || j == 3;
            let c = if edge { BARK[if j == 0 { 2 } else { 1 }] } else { WOOD[usize::from(i == 2 && j == 2)] };
            shade(c, k[(y * 16 + x) as usize])
        })
    }
    /// Угли: комки 2–3 точки, у горящего самые жаркие — в середине
    pub fn coals(rand: &Rand, lit: bool) -> Paint {
        let lumps: Vec<[f64; 3]> = (0..34).map(|_| [rand.next() * 16.0, rand.next() * 16.0, rand.next()]).collect();
        Box::new(move |x, y| {
            let (x, y) = (f64::from(x), f64::from(y));
            let (mut best, mut next, mut hue) = (9.0, 9.0, 0.0);
            for [a, b, c] in &lumps {
                let d = hypot(&[x - a, (y - b) * 1.2]);
                if d < best {
                    (next, best, hue) = (best, d, *c);
                } else if d < next {
                    next = d;
                }
            }
            let gap = next - best < 0.55; // щель между комками
            if !lit {
                let i = if gap { 0 } else { 1 + usize::from(hue >= 0.45) + usize::from(hue >= 0.85) };
                return shade(COAL[i], 1.0);
            }
            let heat = 1.15 - hypot(&[(x - 7.5) / 9.0, (y - 7.5) / 7.0]);
            if gap {
                return hot(EMBER[1 + usize::from(heat > 0.35) + usize::from(heat > 0.75)]);
            }
            if hue < heat * 0.55 {
                return hot(EMBER[if heat > 0.7 { 2 } else { 1 }]);
            }
            if hue < heat { hot(EMBER[0]) } else { shade(COAL[if hue < 0.7 { 1 } else { 2 }], 1.0) }
        })
    }
    /// Сторона к огню: обуглена, снизу и в трещинах жар
    pub fn lit_side(rand: &Rand) -> Paint {
        let bark = bark_map(rand);
        let crack = rand.list(256, 0.0, 1.0);
        Box::new(move |x, y| {
            let row = (y * 16) as usize;
            let low = (y % 4) as usize;
            let c = crack[row + (x >> 1) as usize] * 0.6 + crack[row + x as usize] * 0.4;
            if c < [0.12, 0.2, 0.34, 0.5][low] {
                return hot(EMBER[usize::from(c < 0.3) + usize::from(c < 0.16)]);
            }
            shade(bark(x, y), [0.8, 0.62, 0.5, 0.42][low])
        })
    }
    pub fn damp(mut paint: Paint) -> Paint {
        Box::new(move |x, y| {
            let [r, g, b, a] = paint(x, y);
            [round(r * 0.6), round(g * 0.66), round(b * 0.78 + 5.0), a]
        })
    }
}

pub fn brush(name: &str, rand: &Rand) -> Option<Paint> {
    use campfire::{coals, damp, end, lit_side, log};
    Some(match name {
        "chest_side" => chest::side(rand),
        "chest_top" => chest::top(rand, false),
        "chest_top_turned" => chest::top(rand, true),
        "chest_inner" => chest::inner(rand),
        "chest_lock" => chest::lock(),
        "fence_side" => fence::side(rand),
        "fence_top" => fence::top(rand),
        "lantern" => lantern::side(rand),
        "lantern_top" => lantern::top(rand),
        "campfire_top" => coals(rand, false),
        "campfire_side" => campfire::side(rand),
        "campfire_lit_top" => coals(rand, true),
        "campfire_lit_side" => lit_side(rand),
        "campfire_log" => log(rand),
        "campfire_end" => end(rand),
        "campfire_wet_top" => damp(coals(rand, false)),
        "campfire_wet_side" => damp(campfire::side(rand)),
        "campfire_wet_log" => damp(log(rand)),
        "campfire_wet_end" => damp(end(rand)),
        _ => return None,
    })
}
