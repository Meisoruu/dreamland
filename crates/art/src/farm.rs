//! Ферма, дом и простые материалы: 16×16

use dreamland_core::math::{round, sin};

use crate::kit::{Paint, Rand, rgb};

const PALETTE: [(&str, u32); 40] = [
    ("loam", 0x97613b),
    ("moist", 0x67432f),
    ("soilWall", 0x825336),
    ("wetWall", 0x503424),
    ("haySide", 0xdca33a),
    ("hayEnd", 0xe9b641),
    ("twine", 0x996031),
    ("cask", 0x985434),
    ("lid", 0xa76437),
    ("band", 0x494653),
    ("tap", 0xcf8939),
    ("slats", 0x9b603e),
    ("cedar", 0xb76e42),
    ("compost", 0x65502b),
    ("feed", 0xc89243),
    ("terracotta", 0xb85538),
    ("glaze", 0xe8814c),
    ("humus", 0x512e24),
    ("pole", 0x8d542e),
    ("smock", 0x397880),
    ("scarf", 0xb53936),
    ("sacking", 0xe5ac55),
    ("stitch", 0x38232b),
    ("brim", 0xb77932),
    ("crown", 0x956129),
    ("grain", 0xffce47),
    ("stem", 0x5c922e),
    ("sprout", 0x8ec942),
    ("root", 0xee7124),
    ("tuber", 0xc19757),
    ("berry", 0xe4382a),
    ("petal", 0xfff7da),
    ("poppyRed", 0xde2936),
    ("bluepetal", 0x456bdd),
    ("sun", 0xffb727),
    ("disk", 0x653422),
    ("frond", 0x397e42),
    ("shrub", 0x538537),
    ("wild", 0x79a83a),
    ("fruit", 0x992e57),
];

/// Узор материала: на сколько точка светлее или темнее; salt — случайное число точки
fn detail(name: &str, x: i32, y: i32, salt: f64) -> f64 {
    let pick = |yes: bool, a: i32, b: i32| f64::from(if yes { a } else { b });
    let (a, b) = ((x - 7).abs(), (y - 7).abs());
    match name {
        "loam" | "moist" => {
            f64::from([-34, -9, 22, 14][(x % 4) as usize])
                + if salt < 0.1 {
                    19.0
                } else if salt > 0.92 {
                    -18.0
                } else {
                    0.0
                }
        }
        "soilWall" | "wetWall" => match y {
            0..3 => f64::from([-25, 4, 17, 9][(x % 4) as usize]),
            3 => -24.0,
            _ => pick((x + 3 * y) % 7 == 1, 13, -5),
        },
        "haySide" => {
            let row = (y + i32::from((x + 3 * y) % 14 == 0)) % 8;
            f64::from([6, -10, 24, 0, -23, 9, 18, -11][row as usize]) + pick(salt < 0.1, 32, 0)
        }
        "hayEnd" => {
            if (x + 3 * y) % 7 == 0 {
                -39.0
            } else if salt < 0.22 {
                31.0
            } else {
                f64::from((x % 3) * 9 - 4)
            }
        }
        "twine" => pick((x + y * 2) % 3 == 0, -31, 25),
        "band" => {
            if x % 5 == 2 {
                42.0
            } else {
                pick(y % 2 == 0, 9, -9)
            }
        }
        "tap" => pick(x == 7, 49, -17),
        "cask" => match x % 4 {
            0 => -38.0,
            1 => 24.0,
            _ => sin(f64::from(y) * 0.56 + f64::from(x)) * 10.0 + pick(salt < 0.09, -21, 4),
        },
        "lid" => {
            if a.max(b) >= 6 {
                -45.0
            } else {
                match y % 4 {
                    1 => -25.0,
                    2 => 19.0,
                    _ => pick((x * 7 + y) % 15 == 1, 26, 0),
                }
            }
        }
        "slats" | "cedar" => {
            let w = if name == "slats" { 5 } else { 4 };
            if (x == 2 || x == 13) && y % w == 2 {
                -59.0
            } else if y % w == 0 {
                -37.0
            } else if y % w == 1 {
                26.0
            } else {
                pick((x + y / 2) % 8 < 4, 10, -8) + pick(salt < 0.12, -26, 0)
            }
        }
        "feed" => {
            if (x + y * 2) % 4 < 2 {
                34.0
            } else {
                pick(salt < 0.4, -44, -9)
            }
        }
        "compost" | "humus" => {
            if salt < 0.12 {
                49.0
            } else if salt > 0.8 {
                -26.0
            } else {
                pick((x + y) % 3 == 1, 12, -5)
            }
        }
        "terracotta" => {
            if y == 6 {
                26.0
            } else if y > 8 {
                -17.0
            } else {
                pick(x == 6, 19, 0)
            }
        }
        "glaze" => pick(x % 3 == 1, -26, 21),
        "pole" => pick((x + y * 4) % 5 == 2, 23, -9),
        "smock" => {
            if x == 7 || x == 8 {
                -39.0
            } else {
                pick(x % 4 < 2, 19, -7) + pick(y % 4 == 1, 12, -7)
            }
        }
        "sacking" => pick(x % 2 != 0, 6, -9) + pick(y % 3 != 0, 6, -13) + pick(salt < 0.1, 22, 0),
        "scarf" => pick((x + y) % 4 == 1, 33, -6),
        "brim" | "crown" => {
            if (x + 2 * y) % 4 == 1 {
                26.0
            } else {
                pick(y == 9, -28, -6)
            }
        }
        "stitch" => pick(x % 2 != 0, -8, 6),
        "root" | "tuber" => {
            if x == 7 && y == 7 {
                39.0
            } else if y == 9 {
                -27.0
            } else {
                pick(salt < 0.15, -21, 6)
            }
        }
        "fruit" | "berry" => {
            if x == 7 && y == 7 {
                55.0
            } else {
                pick(x < 8, 13, -9) + pick(y < 8, 14, -18)
            }
        }
        "grain" => pick((x + y) % 2 == 1, 23, -27),
        "frond" | "shrub" | "sprout" | "wild" | "stem" => {
            if x == 7 || y == 7 {
                22.0
            } else {
                pick((x + y) % 3 == 1, -25, 8)
            }
        }
        "disk" => pick((x + y) % 2 == 1, 21, -13),
        _ => {
            if a + b < 3 {
                -19.0
            } else {
                pick((x + y) % 3 == 1, 19, 1)
            }
        }
    }
}

pub fn brush(name: &str, rand: &Rand) -> Option<Paint> {
    let &(name, color) = PALETTE.iter().find(|p| p.0 == name)?;
    let (c, rand) = (rgb(color), rand.clone());
    Some(Box::new(move |x, y| {
        let salt = rand.next();
        let v = round(detail(name, x, y, salt) + rand.next() * 16.0 - 8.0);
        [c[0] + v, c[1] + v, c[2] + v, 255.0]
    }))
}
