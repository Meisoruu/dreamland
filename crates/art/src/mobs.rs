//! Рисунки и модели мобов и частиц: шерсть и лица овец, зерно врагов, кости, пламя, пыль и искры, столб над вещами.

use std::f64::consts::TAU;

use dreamland_core::math::{Mulberry32, round};
use dreamland_core::mobs::cow::COW;
use dreamland_core::mobs::sheep::faces::{self, Face};
use dreamland_core::mobs::sheep::rig::{ATLAS, FACE, PARTS, Paint, Shape, box_faces, palette};

use crate::kit::clamp255;
use crate::models::{read_png, tool};
use crate::shelf::{Jointed, Mesh, Picture, Puppet, PuppetId, Shelf};

/// Корова из Blender — как в файле: ни одна вершина, развёртка и точка картинки не меняется. Куски с одной картинкой
/// идут подряд и рисуются вместе
pub fn cow(shelf: &mut Shelf) -> PuppetId {
    let mut out = Puppet { joints: COW.joints.len() as u32, ..Puppet::default() };
    for (n, material) in COW.materials.iter().enumerate() {
        let from = out.index.len() as u32;
        for part in COW.parts.iter().filter(|p| p.material == n) {
            let first = out.vertices.len() as u16;
            out.index.extend(part.index.iter().map(|i| first + i));
            out.vertices.extend(part.vertices.iter().map(|v| Jointed {
                at: v.at,
                normal: v.normal,
                uv: v.uv,
                joints: v.joints,
                weights: v.weights,
            }));
        }
        let picture = read_png(material.png).unwrap_or_else(|| panic!("{}: картинка не читается", material.name));
        out.parts.push((shelf.picture(picture), from, out.index.len() as u32 - from));
    }
    shelf.puppet(out)
}

/// Случайные числа рисунков овцы
struct Dice(u32);

impl Dice {
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_mul(1_103_515_245).wrapping_add(12345);
        f64::from(self.0) / 4_294_967_296.0
    }
}

fn dot(p: &mut Picture, x: u32, y: u32, c: [u8; 3], k: f64) {
    let [r, g, b] = c.map(|v| round(clamp255(f64::from(v) * k)) as u8);
    p.set(x, y, [r, g, b, 255]);
}

/// Шерсть «комочками» 2×2 разной светлоты; `holes` — доля прозрачных комочков: сквозь них виден первый слой
fn wool(p: &mut Picture, [x0, y0, w, h]: [u32; 4], base: [u8; 3], holes: f64, dice: &mut Dice) {
    for y in (0..h).step_by(2) {
        for x in (0..w).step_by(2) {
            if holes > 0.0 && dice.next() < holes {
                continue;
            }
            let k = 0.87 + dice.next() * 0.19;
            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                if x + dx < w && y + dy < h {
                    dot(p, x0 + x + dx, y0 + y + dy, base, k - if dx + dy == 2 { 0.04 } else { 0.0 });
                }
            }
        }
    }
}

fn each(w: u32, h: u32) -> impl Iterator<Item = (u32, u32)> {
    (0..h).flat_map(move |y| (0..w).map(move |x| (x, y)))
}

/// Развёртка всех частей овцы
pub fn fleece() -> Picture {
    const DOWN: usize = 3;
    const BACK: usize = 4;
    const FRONT: usize = 5;
    let mut p = Picture::new(ATLAS.0, ATLAS.1);
    let mut dice = Dice(7);
    let mut done = Vec::new();
    for part in &PARTS {
        let Shape::Box { size, uv, .. } = part.shape else { continue };
        if done.contains(&uv) {
            continue;
        }
        done.push(uv);
        for (side, area) in box_faces(size, uv).into_iter().enumerate() {
            let [x0, y0, w, h] = area;
            let rim = |x: u32, y: u32| x == 0 || y == 0 || x == w - 1 || y == h - 1;
            match part.paint {
                Paint::BodyInner => wool(&mut p, area, palette::WOOL_SHADE, 0.0, &mut dice),
                Paint::WoolOuter => wool(&mut p, area, palette::WOOL, if side == DOWN { 0.0 } else { 0.1 }, &mut dice),
                // Тёмная кайма на торце: хвост читается и на фоне туловища
                Paint::Tail => {
                    wool(&mut p, area, palette::WOOL, 0.0, &mut dice);
                    for (x, y) in each(w, h).filter(|&(x, y)| side == BACK && rim(x, y)) {
                        dot(&mut p, x0 + x, y0 + y, palette::WOOL_SHADE, 0.93);
                    }
                }
                // Морда и бока — гладкая кожа, макушка и затылок — шерсть; спереди прозрачно: там плоскость лица
                Paint::Head if side == FRONT => {}
                Paint::Head if side == 2 || side == BACK => wool(&mut p, area, palette::WOOL, 0.0, &mut dice),
                Paint::Head => {
                    for (x, y) in each(w, h) {
                        dot(&mut p, x0 + x, y0 + y, palette::SKIN, 1.0 - 0.02 + dice.next() * 0.02 * 2.0);
                    }
                }
                Paint::Ear => {
                    for (x, y) in each(w, h) {
                        let c = if rim(x, y) && w > 2 && h > 2 { palette::EAR_DARK } else { palette::EAR };
                        dot(&mut p, x0 + x, y0 + y, c, 0.97 + dice.next() * 0.05);
                    }
                }
                // Сверху шерсть, под ней нога, внизу копыто
                Paint::Leg => {
                    for (x, y) in each(w, h) {
                        let c = match side {
                            2 => palette::WOOL,
                            DOWN => palette::HOOF,
                            _ if y < 2 => palette::WOOL,
                            _ if y >= h - 2 => palette::HOOF,
                            _ => palette::LEG,
                        };
                        dot(&mut p, x0 + x, y0 + y, c, 0.95 + dice.next() * 0.08);
                    }
                }
                Paint::Tuft | Paint::None => wool(&mut p, area, palette::WOOL, 0.0, &mut dice),
            }
        }
    }
    p
}

/// Лица овец сеткой: клетка 32×32, в ряду четыре, лицо в середине клетки
const CELL: u32 = 32;
const FACE_COLS: u32 = 4;
const SHEET: u32 = 128;
const MARGIN: (u32, u32) = (4, 6);

pub fn faces() -> Picture {
    let mut p = Picture::new(SHEET, SHEET);
    let skin = faces::color('.');
    each(SHEET, SHEET).for_each(|(x, y)| dot(&mut p, x, y, skin, 1.0));
    let mut dice = Dice(11);
    for (n, &face) in Face::ALL.iter().enumerate() {
        let (cx, cy) = (n as u32 % FACE_COLS * CELL + MARGIN.0, n as u32 / FACE_COLS * CELL + MARGIN.1);
        for (y, row) in faces::grid(face).iter().enumerate() {
            for (x, &c) in row.iter().enumerate() {
                let k = if c == '.' { 0.985 + dice.next() * 0.03 } else { 1.0 };
                dot(&mut p, cx + x as u32, cy + y as u32, faces::color(c), k);
            }
        }
    }
    p
}

/// Где на листе лицо: сдвиг развёртки
pub fn face_spot(face: Face) -> [f32; 4] {
    let n = Face::ALL.iter().position(|&f| f == face).unwrap_or(0) as u32;
    let step = CELL as f32 / SHEET as f32;
    [(n % FACE_COLS) as f32 * step, (n / FACE_COLS) as f32 * step, 1.0, 1.0]
}

/// Углы грани коробки: верх-лево, верх-право, низ-лево, низ-право; грани +X, −X, +Y, −Y, +Z, −Z
fn face_of([x, y, z]: [f32; 3], [w, h, d]: [f32; 3], side: usize) -> [[f32; 3]; 4] {
    let (xx, yy, zz) = (x + w, y + h, z + d);
    match side {
        0 => [[xx, yy, zz], [xx, yy, z], [xx, y, zz], [xx, y, z]],
        1 => [[x, yy, z], [x, yy, zz], [x, y, z], [x, y, zz]],
        2 => [[x, yy, z], [xx, yy, z], [x, yy, zz], [xx, yy, zz]],
        3 => [[x, y, zz], [xx, y, zz], [x, y, z], [xx, y, z]],
        4 => [[x, yy, zz], [xx, yy, zz], [x, y, zz], [xx, y, zz]],
        _ => [[xx, yy, z], [x, yy, z], [xx, y, z], [x, y, z]],
    }
}

/// Части овцы в точках модели, каждая — от своего пивота. Верх светлее, бока и низ темнее
pub fn sheep() -> [Option<Mesh>; PARTS.len()] {
    const SHADE: [f32; 6] = [0.8, 0.8, 1.0, 0.62, 0.9, 0.9];
    std::array::from_fn(|i| {
        let mut m = Mesh::default();
        match PARTS[i].shape {
            Shape::None => return None,
            Shape::Box { from, size, uv } => {
                for (side, [x, y, w, h]) in box_faces(size, uv).into_iter().enumerate() {
                    let u = [x, x + w].map(|v| v as f32 / ATLAS.0 as f32);
                    let v = [y, y + h].map(|v| v as f32 / ATLAS.1 as f32);
                    let uv = [[u[0], v[0]], [u[1], v[0]], [u[0], v[1]], [u[1], v[1]]];
                    m.quad(face_of(from.map(|v| v as f32), size.map(|v| v as f32), side), uv, [SHADE[side]; 3]);
                }
            }
            Shape::Plane { .. } => {
                let (w, h) = (FACE.0 as f32 / 2.0, FACE.1 as f32 / 2.0);
                let u = [MARGIN.0, MARGIN.0 + faces::W as u32].map(|v| v as f32 / SHEET as f32);
                let v = [MARGIN.1, MARGIN.1 + faces::H as u32].map(|v| v as f32 / SHEET as f32);
                let uv = [[u[0], v[0]], [u[1], v[0]], [u[0], v[1]], [u[1], v[1]]];
                m.quad([[w, h, 0.0], [-w, h, 0.0], [w, -h, 0.0], [-w, -h, 0.0]], uv, [SHADE[5]; 3]);
            }
        }
        Some(m)
    })
}

/// Линейный цвет 0…1 → байт sRGB
fn encoded(v: f64) -> u8 {
    let c = if v <= 0.003_130_8 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 };
    round(clamp255(c * 255.0)) as u8
}

/// Зернистая кожа врагов. Числа прежней картинки были линейными
pub fn grain() -> Picture {
    const SIDE: u32 = 8;
    let mut p = Picture::new(SIDE, SIDE);
    let mut r = Mulberry32::new(4951);
    for (x, y) in each(SIDE, SIDE) {
        let v = r.next();
        let k = match v {
            v if v < 0.1 => 108.0,
            v if v < 0.35 => 166.0,
            v if v < 0.7 => 208.0,
            _ => 253.0,
        };
        let g = (k + r.next() * 13.0).min(255.0).floor();
        let b = (k + if v < 0.2 { 32.0 } else { 2.0 }).min(255.0);
        let [r, g, b] = [k, g, b].map(|v| encoded(v / 255.0));
        p.set(x, SIDE - 1 - y, [r, g, b, 255]); // первая строка — нижняя
    }
    p
}

/// Картинки моделей из Blockbench: ячеек по стороне и сам рисунок
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Skin {
    Skeleton,
    Dusk,
    Crag,
    Bear,
}

/// Силуэт человека в разной величине: вдали картинка ложится на экран без сжатия и не рябит
pub fn far() -> Vec<Picture> {
    let whole = read_png(include_bytes!("../data/far.png")).expect("силуэт");
    [10, 12, 14, 16, 18, 20, 23, 26, 30, 35, 41, 48, 56, 66, 78, 92, 128, 256].map(|high| shrink(&whole, high)).into()
}

/// Уменьшить по прозрачности: каждая точка — среднее по своему куску
fn shrink(p: &Picture, high: u32) -> Picture {
    let k = f64::from(p.height) / f64::from(high);
    let mut out = Picture::new((f64::from(p.width) / k).round().max(1.0) as u32, high);
    let wide = f64::from(p.width) / f64::from(out.width);
    let cover = |from: f64, to: f64, i: u32| (to.min(f64::from(i) + 1.0) - from.max(f64::from(i))).max(0.0);
    for y in 0..out.height {
        for x in 0..out.width {
            let ([l, r], [t, b]) = ([x, x + 1].map(|v| f64::from(v) * wide), [y, y + 1].map(|v| f64::from(v) * k));
            let mut sum = 0.0;
            for v in t as u32..(b.ceil() as u32).min(p.height) {
                for u in l as u32..(r.ceil() as u32).min(p.width) {
                    sum += f64::from(p.at(u, v)[3]) * cover(l, r, u) * cover(t, b, v);
                }
            }
            out.set(x, y, [255, 255, 255, (sum / (wide * k)).round() as u8]);
        }
    }
    out
}

impl Skin {
    pub const ALL: [Self; 4] = [Self::Skeleton, Self::Dusk, Self::Crag, Self::Bear];

    pub fn picture(self) -> Picture {
        let png: &[u8] = match self {
            Self::Skeleton => include_bytes!("../data/skeleton.png"),
            Self::Dusk => include_bytes!("../data/dusk.png"),
            Self::Crag => include_bytes!("../data/crag.png"),
            Self::Bear => include_bytes!("../data/bear.png"),
        };
        read_png(png).expect("картинка моба")
    }

    fn side(self) -> u32 {
        [11, 8, 9, 8][self as usize]
    }

    /// Где на картинке ячейка коробки
    pub fn spot(self, tile: u32) -> [f32; 4] {
        let step = 1.0 / self.side() as f32;
        [(tile % self.side()) as f32 * step, (tile / self.side()) as f32 * step, step, step]
    }
}

/// Куб врагов: грани затенены по направлению
pub fn foe_cube() -> Mesh {
    shaded_cube(|_| [0.0, 0.0, 1.0, 1.0])
}

/// Куб, у которого в ячейке картинки у каждой грани своё место: три в ряд, два ряда. Чуть внутрь, соседняя не просвечивает
pub fn skin_cube() -> Mesh {
    const IN: f32 = 0.0035;
    shaded_cube(|side| {
        let (x, y) = ((side % 3) as f32, (side / 3) as f32);
        [(x + IN) / 3.0, (y + IN) / 2.0, (x + 1.0 - IN) / 3.0, (y + 1.0 - IN) / 2.0]
    })
}

fn shaded_cube(spot: impl Fn(usize) -> [f32; 4]) -> Mesh {
    const SHADE: [f32; 6] = [0.78, 0.66, 1.0, 0.48, 0.91, 0.71];
    let mut m = Mesh::default();
    for (side, k) in SHADE.into_iter().enumerate() {
        let [x0, y0, x1, y1] = spot(side);
        m.quad(face_of([-0.5; 3], [1.0; 3], side), [[x0, y0], [x1, y0], [x0, y1], [x1, y1]], [k; 3]);
    }
    m
}

/// Тупой меч скелета: та же модель, что в руке, но освещена как кости; размеры — в 1/16 блока
pub fn bone_blade() -> (Mesh, Picture) {
    let item = dreamland_core::items::Item::find("blunt_stone_sword").expect("тупой меч");
    let t = tool(item).expect("модель тупого меча");
    let mut m = t.mesh();
    for v in &mut m.vertices {
        let [x, y, z] = v.normal;
        let pick = |a: f32, up: f32, down: f32| a * a * if a > 0.0 { up } else { down };
        v.color = [pick(x, 0.78, 0.66) + pick(y, 1.0, 0.48) + pick(z, 0.91, 0.71); 3];
        v.at = v.at.map(|c| c * 16.0);
    }
    (m, t.picture.clone())
}

/// Узкий ореол в плоскости глазниц; белый, цвет — у каждого свой
pub fn halo() -> (Mesh, Picture) {
    const SIDE: u32 = 32;
    let mut p = Picture::new(SIDE, SIDE);
    for (x, y) in each(SIDE, SIDE) {
        let far = (f64::from(x) - 15.5).hypot(f64::from(y) - 15.5) / 16.0;
        p.set(x, y, [255, 255, 255, (255.0 * (1.0 - far).max(0.0).powf(2.5)) as u8]);
    }
    let mut m = Mesh::default();
    let uv = [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0]];
    m.quad([[-5.0, 3.5, 0.6], [5.0, 3.5, 0.6], [-5.0, -3.5, 0.6], [5.0, -3.5, 0.6]], uv, [1.0; 3]);
    (m, p)
}

/// Картинок частиц в ряд
pub const SPRITES: u32 = 19;
/// Сторона картинки частицы
const SPRITE: u32 = 8;

/// Рисунки частиц по строкам; буквы — цвета ниже
const ART: [[&str; 8]; SPRITES as usize] = [
    // Пыль, травинка, «!», Z, капля пота, звёздочка, зигзаг удара
    ["........", "..aaa...", ".aabaa..", ".abbbaa.", ".aabbba.", "..aaaa..", "...aa...", "........"],
    ["........", ".....g..", "....gg..", "...gG...", "...G....", "..gG....", "..G.....", "........"],
    ["..kkk...", "..krk...", "..krk...", "..krk...", "..kkk...", "..krk...", "..kkk...", "........"],
    ["........", ".kkkkkk.", ".kzzzzk.", ".kkkzk..", "..kzk...", ".kzkkkk.", ".kzzzzk.", ".kkkkkk."],
    ["...w....", "...w....", "..wsw...", "..wsw...", ".wsssw..", ".wsSsw..", "..www...", "........"],
    ["...y....", "...y....", ".yyYyy..", "..yYy...", "..y.y...", ".y...y..", "........", "........"],
    [".....yk.", "....yYk.", "...yYk..", "..yYYYk.", "..kkYy..", "...yYk..", "..yYk...", "..yk...."],
    // Пламя: три кадра
    ["....o...", "...oo...", "...oyo..", "..oyyo..", "..yYYyo.", ".oYWWYo.", ".oyWWyo.", "..ryyr.."],
    ["...o....", "...oo...", "..oyo...", "..oyyo..", ".oyYYy..", ".oYWWYo.", ".oyWWyo.", "..ryyr.."],
    ["..o..o..", "..o.oo..", "..oyoyo.", ".oyyyyo.", ".oyYYyo.", ".oYWWYo.", "..yWWy..", "..ryyr.."],
    // Дым, пар, пузырёк, капля воды, искра
    ["........", "..mmm...", ".mnnnm..", "mnnpnnm.", "mnpppnm.", ".mnnnnm.", "..mmmm..", "........"],
    ["........", ".mm.mm..", "mnnmnnm.", "mnppnnm.", ".mnppnm.", ".mnnnm..", "..mmm...", "........"],
    ["........", "...qq...", "..qQQq..", ".qQWWQq.", ".qQWWQq.", "..qQQq..", "...qq...", "........"],
    ["..vvvv..", ".vhH..v.", "vH....Vv", "vh....Vv", "v.....Vv", "v....VVv", ".vVVVVv.", "..vvvv.."],
    ["...d....", "...d....", "..dDd...", "..dDd...", ".dDlDd..", ".dDlDd..", ".dDDDd..", "..ddd..."],
    ["........", "........", "...oo...", "..oYYo..", "..oYYo..", "...oo...", "........", "........"],
    // Пыльца, лист, светлячок
    ["........", "........", "........", "...WY...", "...YY...", "........", "........", "........"],
    ["......G.", "...GhGG.", "..GhGGg.", ".GhGGgg.", ".GGGgg..", ".Gggg...", "g.......", "........"],
    ["........", "........", "...LL...", "..LYYL..", "..LYYL..", "...LL...", "........", "........"],
];

fn ink(c: u8) -> Option<[u8; 3]> {
    Some(match c {
        b'L' => [169, 201, 43],
        b'a' => [196, 182, 160],
        b'b' => [222, 210, 190],
        b'g' => [92, 160, 56],
        b'G' => [120, 190, 70],
        b'k' => [40, 30, 28],
        b'r' => [232, 64, 52],
        b'z' => [120, 170, 240],
        b'w' => [110, 160, 220],
        b's' => [170, 214, 250],
        b'S' => [235, 248, 255],
        b'y' => [250, 210, 60],
        b'Y' => [255, 250, 200],
        b'o' => [246, 132, 34],
        b'W' => [255, 253, 236],
        b'm' => [92, 92, 98],
        b'n' => [124, 124, 130],
        b'p' => [156, 156, 162],
        b'q' => [208, 216, 224],
        b'Q' => [234, 239, 244],
        b'v' => [62, 140, 44],
        b'V' => [116, 196, 76],
        b'h' => [176, 236, 140],
        b'H' => [226, 255, 206],
        b'd' => [36, 98, 198],
        b'D' => [84, 156, 234],
        b'l' => [206, 238, 255],
        _ => return None,
    })
}

pub fn sprites() -> Picture {
    let mut p = Picture::new(SPRITE * SPRITES, SPRITE);
    for (i, rows) in ART.iter().enumerate() {
        for (y, row) in rows.iter().enumerate() {
            for (x, c) in row.bytes().enumerate() {
                if let Some([r, g, b]) = ink(c) {
                    p.set(i as u32 * SPRITE + x as u32, y as u32, [r, g, b, 255]);
                }
            }
        }
    }
    p
}

/// Пламя костра: кадры в ряд, языки растут снизу
pub const FLAME_FRAMES: u32 = 8;
const FLAME: (u32, u32) = (16, 20);
const FLAME_COLORS: [[u8; 3]; 5] = [[196, 70, 8], [232, 118, 14], [248, 172, 34], [255, 216, 84], [255, 246, 190]];
/// Место, полуширина, высота, фаза, сколько раз качнётся за круг
const TONGUES: [[f64; 5]; 4] =
    [[7.6, 5.2, 18.5, 0.0, 1.0], [4.2, 3.4, 11.5, 2.1, 2.0], [11.4, 3.3, 13.0, 4.2, 1.0], [8.8, 3.2, 14.5, 5.3, 2.0]];

fn flame_dot(frame: u32, x: u32, y: u32) -> Option<[u8; 3]> {
    let turn = f64::from(frame) / f64::from(FLAME_FRAMES) * TAU;
    let (x, y) = (f64::from(x), f64::from(y));
    let mut heat = -1.0f64;
    for [at, half, tall, phase, beat] in TONGUES {
        let q = (y + 0.5) / (tall * (1.0 + 0.1 * (turn * beat + phase).sin()));
        if q >= 1.0 {
            continue;
        }
        let mid = at + (y * 0.55 - turn * beat + phase).sin() * 1.9 * q;
        let wide = half * (1.0 - q).sqrt() * (0.72 + 1.1 * q * (1.0 - q));
        let v = 1.0 - (x - mid).abs() / (wide + 0.35);
        if v > 0.0 {
            heat = heat.max(v * 0.8 + (1.0 - q) * 0.45);
        }
    }
    let step = [0.27, 0.5, 0.78, 1.1].iter().position(|&h| heat < h).unwrap_or(4);
    (heat >= 0.0).then(|| FLAME_COLORS[step])
}

pub fn flame() -> Picture {
    let (w, h) = FLAME;
    let mut p = Picture::new(w * FLAME_FRAMES, h);
    for frame in 0..FLAME_FRAMES {
        for (x, y) in each(w, h) {
            if let Some([r, g, b]) = flame_dot(frame, x, y) {
                p.set(frame * w + x, h - 1 - y, [r, g, b, 255]);
            }
        }
    }
    p
}

/// Две плоскости крест-накрест, середина костра в нуле
pub fn flame_cross() -> Mesh {
    let (low, top, r) = (1.0 / 16.0, (1 + FLAME.1) as f32 / 16.0, 0.45);
    let mut m = Mesh::default();
    for (x, z) in [(r, r), (r, -r)] {
        let uv = [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0]];
        m.quad([[-x, top, -z], [x, top, z], [-x, low, -z], [x, low, z]], uv, [1.0; 3]);
    }
    m
}

/// Столб света над вещами погибшего: 0,55 × 48 блоков, низ в нуле
pub fn beam() -> (Mesh, Picture) {
    /// Прежний рисунок 16 × 64 карта сглаживала сама; здесь он сразу нарисован гладким и мельче
    const FINE: u32 = 4;
    let texel = |x: f64, y: f64| {
        let (x, y) = (x.clamp(0.0, 15.0), y.clamp(0.0, 63.0));
        let side = 1.0 - ((x - 7.5) / 8.0).abs();
        let up = y / 63.0;
        let a = side.powf(1.6) * 0.75 * up.powf(0.8) + if side > 0.75 { 0.25 * up } else { 0.0 };
        [255.0, 176.0 + side * 60.0, 84.0 + side * 110.0, a * 255.0]
    };
    let mut p = Picture::new(16 * FINE, 64 * FINE);
    for (x, y) in each(p.width, p.height) {
        let [u, v] = [x, y].map(|n| (f64::from(n) + 0.5) / f64::from(FINE) - 0.5);
        let (i, j) = (u.floor(), v.floor());
        let four = [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0]].map(|[a, b]: [f64; 2]| {
            let near = |far: f64, side: f64| if side > 0.0 { far } else { 1.0 - far };
            texel(i + a, j + b).map(|c| c * near(u - i, a) * near(v - j, b))
        });
        p.set(x, y, std::array::from_fn(|k| crate::byte(four.iter().map(|c| c[k]).sum())));
    }
    let mut m = Mesh::default();
    let (w, h) = (0.275, 48.0);
    m.quad(
        [[-w, h, 0.0], [w, h, 0.0], [-w, 0.0, 0.0], [w, 0.0, 0.0]],
        [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0]],
        [1.0; 3],
    );
    (m, p)
}

/// Мягкая тень: круг, к краю прозрачный
pub fn shadow() -> Picture {
    const SIDE: u32 = 128;
    let mut p = Picture::new(SIDE, SIDE);
    for (x, y) in each(SIDE, SIDE) {
        let at = |v: u32| (f64::from(v) + 0.5) / f64::from(SIDE / 2) - 1.0;
        let a = (1.0 - at(x).powi(2) - at(y).powi(2)).max(0.0);
        p.set(x, y, [0, 0, 0, round(a * a * 255.0) as u8]);
    }
    p
}

/// Квадрат на полу, лицом вверх; на картинке вправо — X, вниз — Z
pub fn floor() -> Mesh {
    let mut m = Mesh::default();
    let uv = [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0]];
    m.quad([[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 1.0]], uv, [1.0; 3]);
    m
}

#[cfg(test)]
mod tests {
    use super::cow;
    use crate::shelf::Shelf;

    /// Корова доезжает до видеокарты целиком: 900 треугольников, две картинки 256 × 256
    #[test]
    fn whole_cow_goes_to_the_shelf() {
        let mut shelf = Shelf::default();
        let id = cow(&mut shelf);
        let p = &shelf.puppets[id.0 as usize];
        assert_eq!((p.index.len() / 3, p.joints, p.parts.len()), (900, 47, 2));
        assert_eq!(p.parts.iter().map(|&(_, _, n)| n as usize).sum::<usize>(), p.index.len());
        assert!(p.index.iter().all(|&i| usize::from(i) < p.vertices.len()));
        assert!(shelf.pictures.iter().all(|p| (p.width, p.height) == (256, 256)));
    }
}
