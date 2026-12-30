//! Снаряжение на персонаже: коробки поверх частей тела и общая картинка к ним, нарисованная кодом, — у каждой грани
//! свой рисунок. Размеры — в пикселях скина: перед смотрит в −Z, вверх — +Y. Рука и нога описаны правые (наружу — +X),
//! левые — их отражение.

use dreamland_core::math::round;

use crate::models::PX;
use crate::shelf::{Mesh, Picture};

/// Точек картинки на пиксель скина
const DOTS: f64 = 2.0;
const SHEET: [u32; 2] = [512, 128];
/// Внутрь точки: на краях граней нет чужих цветов
const EPS: f64 = 0.04;
/// Тонкие руки уже во столько раз
const SLIM: f64 = 0.8;

/// К чему крепится
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Part {
    Head,
    Torso,
    Cape,
    RightArm,
    LeftArm,
    RightLeg,
    LeftLeg,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum On {
    Head,
    Torso,
    Cape,
    Arm,
    Leg,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Stuff {
    Copper,
    CopperLight,
    CopperDark,
    Steel,
    Crystal,
    Leather,
    LeatherLight,
    LeatherDark,
    Fur,
    FurLight,
    Obsidian,
    ObsidianLight,
    Gold,
    Bone,
    Feather,
}

/// Особенность рисунка: ничего, заклёпки, строчка, рваный край, пуговица
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Trim {
    Plain,
    Rivets,
    Stitch,
    Ragged,
    Button,
}

#[derive(Debug)]
struct Piece {
    on: On,
    from: [f64; 3],
    to: [f64; 3],
    stuff: Stuff,
    trim: Trim,
}

const fn piece(on: On, from: [f64; 3], to: [f64; 3], stuff: Stuff, trim: Trim) -> Piece {
    Piece { on, from, to, stuff, trim }
}

use On::{Arm, Cape, Head, Leg, Torso};
use Stuff::*;
use Trim::{Button, Plain, Ragged, Rivets, Stitch};

static MODELS: &[(&str, &[Piece])] = &[
    (
        "miner_helmet",
        &[
            piece(Head, [-4.8, 5.5, -4.8], [4.8, 8.9, 4.8], Copper, Rivets),
            piece(Head, [-3.7, 8.9, -3.7], [3.7, 9.8, 3.7], Copper, Plain),
            piece(Head, [-0.9, 8.6, -5.1], [0.9, 10.4, 5.1], CopperLight, Plain),
            piece(Head, [-5.7, 5.0, -6.1], [5.7, 5.7, 5.6], CopperDark, Plain),
            piece(Head, [-2.1, 5.9, -6.3], [2.1, 9.3, -4.8], Steel, Rivets),
            piece(Head, [-1.4, 6.6, -6.8], [1.4, 8.6, -6.2], Crystal, Plain),
            piece(Head, [-1.8, 5.7, 4.7], [1.8, 7.9, 5.9], Leather, Stitch),
            piece(Head, [4.55, -0.2, -1.1], [4.95, 5.1, 0.3], LeatherDark, Plain),
            piece(Head, [-4.95, -0.2, -1.1], [-4.55, 5.1, 0.3], LeatherDark, Plain),
        ],
    ),
    (
        "pelt_cloak",
        &[
            piece(Cape, [-5.2, -14.2, 0.0], [5.2, 0.3, 1.1], Fur, Plain),
            piece(Cape, [-5.2, -17.4, 0.05], [-1.9, -14.2, 1.05], Fur, Ragged),
            piece(Cape, [-1.9, -16.0, 0.05], [1.5, -14.2, 1.05], Fur, Ragged),
            piece(Cape, [1.5, -17.9, 0.05], [5.2, -14.2, 1.05], Fur, Ragged),
            piece(Torso, [-4.7, 9.7, -3.0], [4.7, 12.0, 3.4], FurLight, Plain),
            piece(Torso, [-4.1, 8.5, -2.7], [-1.6, 9.7, -2.3], FurLight, Ragged),
            piece(Torso, [1.6, 8.5, -2.7], [4.1, 9.7, -2.3], FurLight, Ragged),
            piece(Torso, [-1.2, 9.4, -3.6], [1.2, 11.2, -2.9], Bone, Plain),
            piece(Arm, [-2.5, -0.6, -2.7], [2.75, 2.5, 2.7], Fur, Plain),
            piece(Arm, [-2.4, -1.9, -2.6], [2.65, -0.6, 2.6], Fur, Ragged),
        ],
    ),
    (
        "obsidian_plate",
        &[
            piece(Torso, [-4.6, 3.4, -2.8], [4.6, 12.05, 2.8], Obsidian, Plain),
            piece(Torso, [-3.9, 6.4, -3.5], [-0.35, 10.9, -2.8], ObsidianLight, Plain),
            piece(Torso, [0.35, 6.4, -3.5], [3.9, 10.9, -2.8], ObsidianLight, Plain),
            piece(Torso, [-2.6, 3.9, -3.3], [2.6, 5.9, -2.8], ObsidianLight, Plain),
            piece(Torso, [-1.2, 4.6, 2.8], [1.2, 11.4, 3.4], ObsidianLight, Plain),
            piece(Torso, [-4.45, 0.9, -2.55], [4.45, 3.4, 2.55], Leather, Stitch),
            piece(Torso, [-1.3, 1.2, -3.0], [1.3, 3.1, -2.5], Gold, Plain),
            piece(Arm, [-2.35, 0.1, -2.8], [2.9, 2.9, 2.8], ObsidianLight, Plain),
            piece(Arm, [-2.3, -1.9, -2.6], [2.65, 0.1, 2.6], Obsidian, Plain),
            piece(Arm, [0.7, 2.9, -1.3], [2.5, 4.3, 1.3], Obsidian, Plain),
        ],
    ),
    (
        "pocket_pants",
        &[
            piece(Torso, [-4.45, -0.3, -2.45], [4.45, 1.5, 2.45], LeatherDark, Stitch),
            piece(Torso, [-1.0, -0.1, -2.9], [1.0, 1.3, -2.4], Gold, Plain),
            piece(Leg, [-2.02, -9.4, -2.4], [2.4, 0.1, 2.4], Leather, Plain),
            piece(Leg, [-2.03, -10.4, -2.6], [2.6, -9.2, 2.6], LeatherLight, Stitch),
            piece(Leg, [2.35, -6.9, -1.9], [3.6, -3.2, 1.9], LeatherLight, Stitch),
            piece(Leg, [2.35, -4.1, -2.1], [3.95, -2.5, 2.1], LeatherDark, Button),
            piece(Leg, [-1.2, -5.2, -3.2], [1.7, -2.6, -2.35], LeatherLight, Stitch),
            piece(Leg, [-1.4, -3.3, -3.45], [1.9, -2.0, -2.3], LeatherDark, Button),
        ],
    ),
    (
        "feather_boots",
        &[
            piece(Leg, [-2.04, -11.4, -2.75], [2.75, -7.8, 2.75], Leather, Plain),
            piece(Leg, [-2.04, -11.4, -3.7], [2.5, -9.7, -2.5], Leather, Stitch),
            piece(Leg, [-2.05, -12.04, -3.9], [2.9, -11.3, 2.9], LeatherDark, Plain),
            piece(Leg, [-2.05, -8.3, -2.95], [2.95, -6.9, 2.95], LeatherLight, Stitch),
            piece(Leg, [2.7, -9.6, -1.1], [3.15, -8.2, 3.6], Feather, Ragged),
            piece(Leg, [2.75, -8.4, -0.7], [3.25, -6.9, 4.7], Feather, Ragged),
            piece(Leg, [2.8, -7.1, -0.3], [3.3, -5.4, 5.9], Feather, Ragged),
        ],
    ),
];

fn noise(x: i32, y: i32, s: i32) -> f64 {
    let h = (x + 101).wrapping_mul(374_761_393) ^ (y + 57).wrapping_mul(668_265_263) ^ (s + 13).wrapping_mul(1_442_695_041);
    let h = (h ^ (h as u32 >> 13) as i32).wrapping_mul(1_274_126_177) as u32;
    f64::from(h ^ h >> 16) / 4_294_967_296.0
}

impl Stuff {
    /// Оттенки от тёмного к светлому
    fn tones(self) -> [u32; 5] {
        match self {
            Copper => [0x7c_3d28, 0xa3_553a, 0xc0_6d48, 0xd5_845a, 0xed_a679],
            CopperLight => [0xa3_553a, 0xc6_724c, 0xdd_8d62, 0xf0_ab80, 0xff_cfa6],
            CopperDark => [0x5e_2f22, 0x7c_3d28, 0x96_503a, 0xad_6445, 0xcd_8258],
            Steel => [0x23_2b33, 0x35_414c, 0x47_5663, 0x5d_6e7c, 0x87_99a5],
            Crystal => [0x58_cfff, 0x8e_e4ff, 0xc2_f4ff, 0xea_ffff, 0xff_ffff],
            Leather => [0x5a_3320, 0x74_452a, 0x8b_5735, 0xa1_6b42, 0xbd_8655],
            LeatherLight => [0x7a_4d2e, 0x96_633c, 0xb0_7c4d, 0xc7_9462, 0xdf_b07d],
            LeatherDark => [0x3a_2118, 0x4b_2c1e, 0x5d_3926, 0x70_4831, 0x8a_5d41],
            Fur => [0x3b_2a31, 0x52_3a3a, 0x6d_4d45, 0x8b_6550, 0xb5_8a62],
            FurLight => [0x6d_4d45, 0x8f_6a53, 0xb0_8863, 0xcf_a87c, 0xec_ca9c],
            Obsidian => [0x10_0c1a, 0x19_1327, 0x24_1b38, 0x35_284f, 0x5a_4582],
            ObsidianLight => [0x19_1327, 0x26_1d3b, 0x38_2b56, 0x51_3f7a, 0x8a_72bd],
            Gold => [0x8a_5a1e, 0xb5_7d2a, 0xdb_a23c, 0xf3_c45a, 0xff_e796],
            Bone => [0x8f_7a63, 0xb7_a083, 0xd7_c3a2, 0xec_dcbd, 0xff_f6dd],
            Feather => [0x8f_98a5, 0xc3_cad3, 0xe3_e6e6, 0xf6_f5ee, 0xff_ffff],
        }
    }

    /// Светлота точки 0…1. `side` — бок, перед или спина: у верха и низа ворс не висит
    fn light(self, [x, y]: [i32; 2], [w, h]: [i32; 2], s: i32, side: bool) -> f64 {
        let edge = x == w - 1 || y == h - 1;
        let [fx, fy, fw, fh] = [x, y, w, h].map(f64::from);
        match self {
            Copper | CopperLight | CopperDark | Steel | Gold | Bone => match () {
                () if x == 0 || y == 0 => 0.9,
                () if edge => 0.12,
                () => 0.62 - 0.26 * (fy / fh) + (noise(x, y, s) - 0.5) * 0.3,
            },
            Obsidian | ObsidianLight => {
                let facet = noise((x + y) >> 2, (x - y + 64) >> 2, s); // косые сколы
                match () {
                    () if x == 0 || y == 0 => 0.95,
                    () if edge => 0.05,
                    () if (x + 2 * y + s) % 11 == 0 && facet > 0.45 => 0.85,
                    () => 0.12 + facet * 0.5,
                }
            }
            Leather | LeatherLight | LeatherDark => match () {
                () if y == 0 => 0.85,
                () if edge || x == 0 => 0.12,
                () => 0.22 + (noise(x, y, s) * 0.3 + noise(x >> 1, y >> 1, s + 5) * 0.35),
            },
            Fur | FurLight if side => {
                // Прядь: тёмный корень, светлый кончик
                let lock = (noise(x, 3, s) * 6.0).floor() as i32;
                0.12 + f64::from((y + lock) % 6) * 0.13 + noise(x, (y + lock) / 6, s) * 0.25
            }
            Fur | FurLight => 0.3 + noise(x, y, s) * 0.45,
            Crystal => 1.0 - ((fx + 0.5) / fw - 0.5).hypot((fy + 0.5) / fh - 0.5) * 1.5,
            Feather if y == h >> 1 => 0.12,
            Feather => {
                let comb = if (x + y) % 3 != 0 { 0.3 } else { -0.12 };
                0.5 + comb + noise(x, y, s) * 0.15 - if fx > fw * 0.75 { 0.35 } else { 0.0 }
            }
        }
    }
}

fn paint(out: &mut Picture, p: &Piece, [px, py, w, h]: [i32; 4], s: i32, side: bool) {
    let tones = p.stuff.tones();
    for (x, y) in (0..h).flat_map(|y| (0..w).map(move |x| (x, y))) {
        // Рваный край: у меха — снизу, у пера — сзади
        if p.trim == Ragged && side {
            let hole = if p.stuff == Feather {
                (y == 0 || y == h - 1) && f64::from(x) > f64::from(w) * 0.6
            } else {
                f64::from(y) > f64::from(h - 1) - noise(x >> 1, 9, s) * f64::from(4.min(h - 1))
            };
            if hole {
                continue;
            }
        }
        let (in_x, in_y) = (x.min(w - 1 - x), y.min(h - 1 - y));
        let near = |v: i32, n: i32, most: f64| (f64::from(v) - f64::from(n - 1) / 2.0).abs() <= most;
        let tone = |t: f64| tones[((t * 5.0).floor() as i32).clamp(0, 4) as usize];
        let c = match p.trim {
            Stitch if in_x.min(in_y) == 1 && w > 5 && h > 3 && (x + y) % 3 != 0 => 0xe6_c48f,
            Rivets if in_x % 5 == 2 && y == h - 2 && w > 5 => tone(1.0),
            Button if side && near(x, w, 1.0) && near(y, h, 0.6) => 0xf3_c45a,
            _ => tone(p.stuff.light([x, y], [w, h], s, side)),
        };
        out.set((px + x) as u32, (py + y) as u32, [(c >> 16) as u8, (c >> 8) as u8, c as u8, 255]);
    }
}

/// Грани: углы верх-лево, верх-право, низ-лево, низ-право, стороны картинки, тень
type Face = ([[u8; 3]; 4], [usize; 2], f32);
const FACES: [Face; 6] = [
    ([[1, 1, 0], [0, 1, 0], [1, 0, 0], [0, 0, 0]], [0, 1], 0.92), // перед
    ([[0, 1, 1], [1, 1, 1], [0, 0, 1], [1, 0, 1]], [0, 1], 0.92), // спина
    ([[1, 1, 1], [1, 1, 0], [1, 0, 1], [1, 0, 0]], [2, 1], 0.76), // правый бок
    ([[0, 1, 0], [0, 1, 1], [0, 0, 0], [0, 0, 1]], [2, 1], 0.76), // левый бок
    ([[1, 1, 1], [0, 1, 1], [1, 1, 0], [0, 1, 0]], [0, 2], 1.0),  // верх
    ([[1, 0, 0], [0, 0, 0], [1, 0, 1], [0, 0, 1]], [0, 2], 0.6),  // низ
];

/// Место каждой грани на общей картинке: x, y, ширина, высота — подряд рядами
fn layout() -> Vec<(&'static Piece, [[i32; 4]; 6])> {
    let (mut x, mut y, mut row) = (0, 0, 0);
    let all = MODELS.iter().flat_map(|m| m.1);
    all.map(|p| {
        let size: [i32; 3] = std::array::from_fn(|k| (round((p.to[k] - p.from[k]) * DOTS) as i32).max(1));
        let rects = FACES.map(|(_, sides, _)| {
            let [w, h] = sides.map(|k| size[k]);
            if x + w > SHEET[0] as i32 {
                (x, y, row) = (0, y + row, 0);
            }
            let rect = [x, y, w, h];
            x += w;
            row = row.max(h);
            rect
        });
        (p, rects)
    })
    .collect()
}

/// Общая картинка всего снаряжения
pub fn sheet() -> Picture {
    let mut out = Picture::new(SHEET[0], SHEET[1]);
    let mut seed = 1;
    for (p, rects) in layout() {
        for (k, rect) in rects.into_iter().enumerate() {
            paint(&mut out, p, rect, seed, k < 4);
            seed += 1;
        }
    }
    out
}

/// Часть вещи
pub struct Worn {
    pub part: Part,
    /// Светится сама и в темноте не тускнеет
    pub glow: bool,
    pub mesh: Mesh,
}

/// Части вещи; `slim` — тонкие руки
pub fn worn(id: &str, slim: bool) -> Vec<Worn> {
    let Some((_, boxes)) = MODELS.iter().find(|m| m.0 == id) else { return Vec::new() };
    let places = layout();
    let mut out = Vec::new();
    for (on, parts) in [
        (Head, &[Part::Head][..]),
        (Torso, &[Part::Torso]),
        (Cape, &[Part::Cape]),
        (Arm, &[Part::RightArm, Part::LeftArm]),
        (Leg, &[Part::RightLeg, Part::LeftLeg]),
    ] {
        for glow in [false, true] {
            let list: Vec<&Piece> = boxes.iter().filter(|p| p.on == on && (p.stuff == Crystal) == glow).collect();
            if list.is_empty() {
                continue;
            }
            for (k, &part) in parts.iter().enumerate() {
                let mut mesh = Mesh::default();
                for p in &list {
                    let rects = places.iter().find(|l| std::ptr::eq(l.0, *p)).map_or([[0; 4]; 6], |l| l.1);
                    let squeeze = if on == Arm && slim { SLIM } else { 1.0 };
                    add(&mut mesh, p, &rects, k == 1, squeeze);
                }
                out.push(Worn { part, glow, mesh });
            }
        }
    }
    out
}

fn add(m: &mut Mesh, p: &Piece, rects: &[[i32; 4]; 6], mirror: bool, squeeze: f64) {
    let (mut lo, mut hi) = (p.from, p.to);
    (lo[0], hi[0]) = (lo[0] * squeeze, hi[0] * squeeze);
    if mirror {
        (lo[0], hi[0]) = (-hi[0], -lo[0]);
    }
    for (k, (corners, _, shade)) in FACES.into_iter().enumerate() {
        // У отражённой части наружный рисунок остаётся наружу, а перед и спина — зеркальны
        let [x, y, w, h] = rects[if mirror && (k == 2 || k == 3) { 5 - k } else { k }].map(f64::from);
        let mut u = [(x + EPS) / f64::from(SHEET[0]), (x + w - EPS) / f64::from(SHEET[0])];
        if mirror {
            u.reverse();
        }
        let [u0, u1] = u.map(|v| v as f32);
        let [v0, v1] = [(y + EPS) / f64::from(SHEET[1]), (y + h - EPS) / f64::from(SHEET[1])].map(|v| v as f32);
        let at = corners.map(|c| std::array::from_fn(|a| ((if c[a] == 1 { hi[a] } else { lo[a] }) * PX) as f32));
        m.quad(at, [[u0, v0], [u1, v0], [u0, v1], [u1, v1]], [shade; 3]);
    }
}
