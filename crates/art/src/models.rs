//! Модели: инструменты, тело игрока по раскладке скина, блоки и вещи из коробок, трещины.

use std::collections::HashMap;
use std::sync::LazyLock;

use dreamland_core::blocks::{Id, TILE_NAMES, tables};
use dreamland_core::items::Item;
use dreamland_core::math::Mulberry32;

use crate::shelf::{Mesh, Picture, Vertex};
use crate::{TILE_BYTES, TILE_PX, all_tiles};

/// Плиток в ряду общей картинки
pub const COLS: usize = 32;

/// Все плитки одной картинкой — для предметов
pub fn atlas() -> Picture {
    let tiles = all_tiles();
    let rows = TILE_NAMES.len().div_ceil(COLS);
    let mut out = Picture::new((COLS * TILE_PX) as u32, (rows * TILE_PX) as u32);
    for (t, tile) in tiles.as_chunks::<TILE_BYTES>().0.iter().enumerate() {
        for (y, row) in tile.as_chunks::<{ TILE_PX * 4 }>().0.iter().enumerate() {
            let at = ((t / COLS * TILE_PX + y) * COLS + t % COLS) * TILE_PX * 4;
            out.pixels[at..at + row.len()].copy_from_slice(row);
        }
    }
    out
}

/// Место на общей картинке: u и v — внутри плитки, v сверху вниз
fn on_atlas(tile: u16, u: f64, v: f64) -> [f32; 2] {
    let (t, rows) = (usize::from(tile), TILE_NAMES.len().div_ceil(COLS));
    [(((t % COLS) as f64 + u) / COLS as f64) as f32, (((t / COLS) as f64 + v) / rows as f64) as f32]
}

/// Грани коробки: −X, +X, −Y, +Y, −Z, +Z; углы — верх-лево, верх-право, низ-лево, низ-право
fn corners(side: usize, [x, y, z, xx, yy, zz]: [f32; 6]) -> [[f32; 3]; 4] {
    match side {
        0 => [[x, yy, z], [x, yy, zz], [x, y, z], [x, y, zz]],
        1 => [[xx, yy, zz], [xx, yy, z], [xx, y, zz], [xx, y, z]],
        2 => [[x, y, zz], [xx, y, zz], [x, y, z], [xx, y, z]],
        3 => [[x, yy, z], [xx, yy, z], [x, yy, zz], [xx, yy, zz]],
        4 => [[xx, yy, z], [x, yy, z], [xx, y, z], [x, y, z]],
        _ => [[x, yy, zz], [xx, yy, zz], [x, y, zz], [xx, y, zz]],
    }
}

const SHADE: [f32; 6] = [0.72, 0.72, 0.5, 1.0, 0.86, 0.86];
/// Чуть внутрь плитки: соседняя не просвечивает
const INSET: f64 = 0.004;

/// Коробка со своей плиткой на каждой грани; `cut` — кусок плитки: середина и размер, 0…1
fn part(m: &mut Mesh, b: [f32; 6], side: usize, tile: u16, [cu, cv, w, h]: [f64; 4]) {
    let (w, h) = (w / 2.0 - INSET, h / 2.0 - INSET);
    let uv = [[-w, -h], [w, -h], [-w, h], [w, h]].map(|[u, v]| on_atlas(tile, cu + u, cv + v));
    m.quad(corners(side, b), uv, [SHADE[side]; 3]);
}

/// Целый блок, середина в нуле
pub fn block(id: Id) -> Mesh {
    let [top, side, bottom] = tables().tile_of[id as usize];
    let mut m = Mesh::default();
    for s in 0..6 {
        let tile = [side, side, bottom, top, side, side][s];
        part(&mut m, [-0.5, -0.5, -0.5, 0.5, 0.5, 0.5], s, tile, [0.5, 0.5, 1.0, 1.0]);
    }
    m
}

/// Вещь из коробок, середина в нуле
pub fn boxes(id: Id) -> Mesh {
    let t = tables();
    let own = t.home[id as usize].is_some();
    let mut m = Mesh::default();
    for p in &t.models[id as usize] {
        let b = p.bounds;
        let size: [f64; 3] = std::array::from_fn(|a| b[a + 3] - b[a]);
        let place = b.map(|v| ((v - 8.0) / 16.0) as f32);
        for side in 0..6 {
            // Кусок плитки по размеру грани: точки не растягиваются
            let full = own && p.block_uv.is_none(); // домашние вещи без своего рисунка — плитка на весь брусок
            let w = if full {
                16.0
            } else if side < 2 {
                size[2]
            } else {
                size[0]
            };
            let h = if full {
                16.0
            } else if side == 2 || side == 3 {
                size[2]
            } else {
                size[1]
            };
            let (mut u, mut v) = (8.0, 8.0);
            if let Some(o) = p.block_uv {
                let mid = |a: usize| (b[a] + b[a + 3]) / 2.0 + o[a];
                u = match side {
                    1 => 16.0 - mid(2),
                    0 => mid(2),
                    4 => 16.0 - mid(0),
                    _ => mid(0),
                };
                v = match side {
                    3 => mid(2),
                    2 => 16.0 - mid(2),
                    _ => 16.0 - mid(1),
                };
            }
            part(&mut m, place, side, p.tiles[side], [u, v, w, h].map(|v| v / 16.0));
        }
    }
    m.center();
    m
}

// --- Инструменты ---

/// Модель инструмента: рукоять в нуле, вверх по Y
#[derive(Clone, Debug, Default)]
pub struct Tool {
    pub at: Vec<[f32; 3]>,
    pub normal: Vec<[f32; 3]>,
    pub uv: Vec<[f32; 2]>,
    pub index: Vec<u16>,
    pub picture: Picture,
    /// Поворот на значке: вокруг рукояти, взгляд сверху, наклон — и во сколько раз короче рукоять
    pub view: [f64; 4],
}

impl Tool {
    pub fn mesh(&self) -> Mesh {
        let list = self.at.iter().zip(&self.normal).zip(&self.uv);
        let vertices = list.map(|((&at, &normal), &uv)| Vertex { at, normal, uv, color: [1.0; 3] }).collect();
        Mesh { vertices, index: self.index.clone() }
    }
}

/// Картинка PNG любого вида → RGBA
pub fn read_png(bytes: &[u8]) -> Option<Picture> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16 | png::Transformations::ALPHA);
    let mut reader = decoder.read_info().ok()?;
    let mut data = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut data).ok()?;
    data.truncate(info.buffer_size());
    let pixels = match info.color_type {
        png::ColorType::Rgba => data,
        png::ColorType::GrayscaleAlpha => data.as_chunks::<2>().0.iter().flat_map(|&[g, a]| [g, g, g, a]).collect(),
        _ => return None,
    };
    Some(Picture { width: info.width, height: info.height, pixels })
}

fn read(bytes: &[u8], png: &[u8]) -> Tool {
    let word = |i: usize| u32::from_le_bytes(std::array::from_fn(|k| bytes[i + k]));
    let (n, count) = (word(0) as usize, word(4) as usize);
    let float = |i: usize| f32::from_bits(word(8 + i * 4));
    let triple = |from: usize| (0..n).map(|i| std::array::from_fn(|k| float(from + i * 3 + k))).collect();
    let from = 8 + n * 32;
    Tool {
        at: triple(0),
        normal: triple(n * 3),
        uv: (0..n).map(|i| [float(n * 6 + i * 2), float(n * 6 + i * 2 + 1)]).collect(),
        index: (0..count).map(|i| u16::from_le_bytes([bytes[from + i * 2], bytes[from + i * 2 + 1]])).collect(),
        picture: read_png(png).expect("картинка инструмента"),
        view: [-0.6, 0.32, -0.8, 1.0],
    }
}

/// Перекрасить точки: цвет 0…255 → новый; None — оставить
fn repaint(t: &Tool, paint: impl Fn([f64; 3]) -> Option<[f64; 3]>) -> Tool {
    let mut out = t.clone();
    for p in out.picture.pixels.as_chunks_mut::<4>().0 {
        if let Some(c) = paint([p[0], p[1], p[2]].map(f64::from)) {
            (p[0], p[1], p[2]) = (crate::byte(c[0]), crate::byte(c[1]), crate::byte(c[2]));
        }
    }
    out
}

fn noise(x: i32, y: i32) -> f64 {
    let mut h = x.wrapping_mul(374_761_393) ^ y.wrapping_mul(668_265_263);
    h = (h ^ (h as u32 >> 13) as i32).wrapping_mul(1_274_126_177);
    f64::from((h ^ (h as u32 >> 16) as i32) as u32) / 4_294_967_296.0
}

/// Головка каменного инструмента, вырезанная из светлого дерева. Она занимает левые 70 точек ниже кожаной обмотки;
/// рукоять, кожу и верёвку не трогаем. У лопаты волокна идут вдоль полотна
fn carve(t: &Tool, upright: bool) -> Tool {
    const BANDS: [(i32, [u32; 4]); 4] = [
        (52, [0x94_6a39, 0xa7_7a44, 0xb6_8950, 0xc4_985e]),  // освещённые грани
        (64, [0x55_3a20, 0x65_4727, 0x73_512d, 0x80_5d34]),  // грани в тени и посадочное место
        (75, [0xcd_a468, 0xdf_bd80, 0xeb_cf95, 0xf5_e0ae]),  // срез по кромке
        (128, [0x74_502b, 0x8a_6034, 0x9b_6f3d, 0xab_7e49]), // плоскость головки
    ];
    const RING: u32 = 0x5b_3c1f;
    const KNOT: u32 = 0x47_2d16;
    const KNOTS: [[i32; 2]; 3] = [[17, 90], [47, 109], [30, 122]];
    let mut out = t.clone();
    for v in 39..128 {
        let (end, tones) = BANDS[BANDS.iter().position(|b| v < b.0).unwrap_or(3)];
        let face = end == 128;
        for u in 0..70 {
            let turn = upright && face;
            let (along, mut across) = if turn { (v, u) } else { (u, v) };
            let mut knot = 9.0f64;
            if face {
                for [ku, kv] in KNOTS {
                    let (a, c) = (along - if turn { kv } else { ku }, across - if turn { ku } else { kv });
                    let r = (f64::from(a) / 1.7).hypot(f64::from(c));
                    knot = knot.min(r);
                    if r < 7.0 {
                        across += c.signum() * ((7.0 - r) * 0.45 + 0.5).floor() as i32; // волокна обтекают сучок
                    }
                }
            }
            let wave = ((f64::from(along) / 13.0 + f64::from(across) / 8.0).sin() * 1.3 + 0.5).floor() as i32;
            let row = across + wave;
            let streak = noise(((f64::from(along) + noise(row, 5) * 9.0) / 9.0).floor() as i32, row); // длинные штрихи
            let tone = ((streak * 0.75 * 4.0 + noise(along, across + 200) * 1.1).floor() as usize).min(3);
            let mut color = tones[tone];
            if face && row % 7 == 0 && noise(along.div_euclid(6), row + 90) > 0.22 {
                color = RING;
            }
            if knot < 1.6 {
                color = KNOT;
            } else if knot < 2.6 {
                color = RING;
            }
            out.picture.set(u as u32, v as u32, [(color >> 16) as u8, (color >> 8) as u8, color as u8, 255]);
        }
    }
    out
}

static TOOLS: LazyLock<HashMap<&'static str, Tool>> = LazyLock::new(|| {
    macro_rules! load {
        ($name:literal) => {
            read(include_bytes!(concat!("../data/", $name, ".bin")), include_bytes!(concat!("../data/", $name, ".png")))
        };
    }
    let iron = |t: &Tool| {
        repaint(t, |[r, g, b]| {
            let v = g * 1.24 + 22.0;
            (r - b <= 26.0).then_some([v * 0.9, v, v * 1.08])
        })
    };
    let mut out = HashMap::new();
    let mut hoe = load!("iron_hoe");
    (hoe.view[0], hoe.view[3]) = (-0.95, 0.5);
    let mut shovel = load!("stone_shovel");
    shovel.view[3] = 0.72;
    let mut sword = load!("stone_sword");
    sword.view[3] = 0.88;
    let all = [
        (load!("stone_axe"), ["stone_axe", "iron_axe", "wood_axe"]),
        (load!("stone_pickaxe"), ["stone_pickaxe", "iron_pickaxe", "wood_pickaxe"]),
        (shovel, ["stone_shovel", "iron_shovel", "wood_shovel"]),
        (hoe, ["stone_hoe", "iron_hoe", "wood_hoe"]),
    ];
    for (t, [stone, metal, wood]) in all {
        out.insert(metal, iron(&t));
        out.insert(wood, carve(&t, wood == "wood_shovel"));
        out.insert(stone, t);
    }
    // Меч: железный, клык и сумеречный клинок — та же форма; рукоять не перекрашиваем
    let blade = |k: [f64; 3]| {
        repaint(&sword, move |[r, g, b]| {
            let v = (r + g + b) / 3.0;
            (r - b <= 32.0).then_some(k.map(|k| v * k))
        })
    };
    let mut fang = blade([1.23, 1.06, 0.78]);
    fang.at.iter_mut().for_each(|p| *p = [p[0] * 0.83, p[1] * 0.7, p[2] * 0.83]);
    out.insert("fang_knife", fang);
    out.insert("dusk_blade", blade([0.84, 0.77, 1.27]));
    out.insert("iron_sword", iron(&sword));
    out.insert("stone_sword", sword);
    out.insert("blunt_stone_sword", load!("blunt_stone_sword"));
    // Алмазные — свои модели (tools/make-diamond-tools.py), ручка и верёвка каменных; на значке повёрнуты как каменные
    macro_rules! diamond {
        ($($name:literal like $twin:literal),*) => {$(
            let bytes = include_bytes!(concat!("../data/", $name, ".bin"));
            let view = out[$twin].view;
            out.insert($name, Tool { view, ..read(bytes, include_bytes!(concat!("../data/", $name, ".png"))) });
        )*};
    }
    diamond!(
        "diamond_pickaxe" like "stone_pickaxe",
        "diamond_axe" like "stone_axe",
        "diamond_shovel" like "stone_shovel",
        "diamond_hoe" like "stone_hoe",
        "diamond_sword" like "stone_sword"
    );
    out.insert("poop", crate::poop::tool());
    out
});

/// Стеклянная бутылка по частям: стекло и пробка. Дно в нуле, вверх по Y
pub fn bottle() -> [Tool; 2] {
    let cork = include_bytes!("../data/bottle_cork.png");
    [
        read(include_bytes!("../data/bottle_glass.bin"), include_bytes!("../data/bottle_glass.png")),
        read(include_bytes!("../data/bottle_cork.bin"), cork),
    ]
}

pub fn tool(item: Item) -> Option<&'static Tool> {
    TOOLS.get(item.name())
}

// --- Игрок ---

/// Пиксель скина в блоках: игрок ростом 32 пикселя — 1,8 блока
pub const PX: f64 = 1.8 / 32.0;

/// Части тела: место на скине [u, v] и второго слоя, ширина, высота, глубина
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Limb {
    Head,
    Body,
    RightArm,
    LeftArm,
    RightLeg,
    LeftLeg,
}

impl Limb {
    pub const ALL: [Self; 6] = [Self::Head, Self::Body, Self::RightArm, Self::LeftArm, Self::RightLeg, Self::LeftLeg];

    fn layout(self) -> ([u32; 2], [u32; 2], [u32; 3]) {
        match self {
            Self::Head => ([0, 0], [32, 0], [8, 8, 8]),
            Self::Body => ([16, 16], [16, 32], [8, 12, 4]),
            Self::RightArm => ([40, 16], [40, 32], [4, 12, 4]),
            Self::LeftArm => ([32, 48], [48, 48], [4, 12, 4]),
            Self::RightLeg => ([0, 16], [0, 32], [4, 12, 4]),
            Self::LeftLeg => ([16, 48], [0, 48], [4, 12, 4]),
        }
    }

    /// Низ части относительно её сустава, пикселей
    fn drop(self) -> f64 {
        match self {
            Self::Head | Self::Body => 0.0,
            Self::RightArm | Self::LeftArm => -10.0,
            Self::RightLeg | Self::LeftLeg => -12.0,
        }
    }

    /// Тело и второй слой чуть больше него. Перед смотрит в −Z, правый бок — в +X, сустав — в нуле
    pub fn mesh(self, slim: bool) -> Mesh {
        let (skin, over, [w, h, d]) = self.layout();
        let w = if slim && matches!(self, Self::RightArm | Self::LeftArm) { 3 } else { w };
        let mut m = Mesh::default();
        limb(&mut m, skin, [w, h, d], 0.0, self.drop());
        limb(&mut m, over, [w, h, d], if self == Self::Head { 0.5 } else { 0.25 }, self.drop());
        m
    }
}

fn limb(m: &mut Mesh, [u, v]: [u32; 2], [w, h, d]: [u32; 3], more: f64, drop: f64) {
    /// Внутрь пикселя: на краях граней нет чужих цветов
    const EPS: f64 = 0.02;
    let [w1, h1, d1] = [w, h, d].map(f64::from);
    let place = |v: f64| (v * PX) as f32;
    let (x0, x1) = (place(-w1 / 2.0 - more), place(w1 / 2.0 + more));
    let (y0, y1) = (place(drop - more), place(drop + h1 + more));
    let (z0, z1) = (place(-d1 / 2.0 - more), place(d1 / 2.0 + more));
    let faces: [([[f32; 3]; 4], [u32; 4], f32); 6] = [
        ([[x1, y1, z0], [x0, y1, z0], [x1, y0, z0], [x0, y0, z0]], [u + d, v + d, w, h], 0.92), // перед
        ([[x0, y1, z1], [x1, y1, z1], [x0, y0, z1], [x1, y0, z1]], [u + d * 2 + w, v + d, w, h], 0.92), // спина
        ([[x1, y1, z1], [x1, y1, z0], [x1, y0, z1], [x1, y0, z0]], [u, v + d, d, h], 0.76),     // правый бок
        ([[x0, y1, z0], [x0, y1, z1], [x0, y0, z0], [x0, y0, z1]], [u + d + w, v + d, d, h], 0.76), // левый бок
        ([[x1, y1, z1], [x0, y1, z1], [x1, y1, z0], [x0, y1, z0]], [u + d, v, w, d], 1.0),      // верх
        ([[x1, y0, z0], [x0, y0, z0], [x1, y0, z1], [x0, y0, z1]], [u + d + w, v, w, d], 0.6),  // низ
    ];
    for (c, r, shade) in faces {
        let [rx, ry, rw, rh] = r.map(f64::from);
        let (l, r) = (((rx + EPS) / 64.0) as f32, ((rx + rw - EPS) / 64.0) as f32);
        let (t, b) = (((ry + EPS) / 64.0) as f32, ((ry + rh - EPS) / 64.0) as f32);
        m.quad(c, [[l, t], [r, t], [l, b], [r, b]], [shade; 3]);
    }
}

/// Тонкие руки: у таких скинов два крайних столбца правой руки пустые
pub fn is_slim(skin: &Picture) -> bool {
    (20..32).all(|y| [54, 55].iter().all(|&x| skin.at(x, y)[3] == 0))
}

/// Первый слой скина непрозрачен, даже если в файле там дырки
pub fn fill_skin(skin: &mut Picture) {
    for limb in Limb::ALL {
        let ([u, v], _, [w, h, d]) = limb.layout();
        for y in v..v + d + h {
            for x in u..u + 2 * (d + w) {
                let c = skin.at(x, y);
                skin.set(x, y, [c[0], c[1], c[2], 255]);
            }
        }
    }
}

/// Лицо 8 × 8 — значок рядом с ником; второй слой (волосы, очки) поверх первого
pub fn face(skin: &Picture) -> Picture {
    let mut out = Picture::new(8, 8);
    for (x, y) in (0..8).flat_map(|y| (0..8).map(move |x| (x, y))) {
        let (under, over) = (skin.at(8 + x, 8 + y), skin.at(40 + x, 8 + y));
        let a = u32::from(over[3]);
        let mix = |i: usize| ((u32::from(over[i]) * a + u32::from(under[i]) * (255 - a) + 127) / 255) as u8;
        out.set(x, y, [mix(0), mix(1), mix(2), 255]);
    }
    out
}

/// Скин из файла: PNG 64 × 64
pub fn read_skin(bytes: &[u8]) -> Option<Picture> {
    read_png(bytes).filter(|p| (p.width, p.height) == (64, 64))
}

/// Цвет одежды из ника — одинаковый у всех игроков
pub fn nick_color(nick: &str) -> [u8; 3] {
    let h = nick.chars().fold(0i32, |h, c| h.wrapping_mul(31).wrapping_add(c as i32));
    let hue = f64::from(h as u32 % 360) / 360.0;
    let (s, l) = (0.55, 0.48);
    [0.0, 8.0, 4.0].map(|n| {
        let k = (n + hue * 12.0) % 12.0;
        (255.0 * (l - s * f64::min(l, 1.0 - l) * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0)) + 0.5).floor() as u8
    })
}

/// Нарисованный кодом скин: у кого нет своего
pub fn default_skin(shirt: [u8; 3]) -> Picture {
    const SKIN: [u8; 3] = [217, 162, 122];
    const HAIR: [u8; 3] = [52, 36, 26];
    const PANTS: [u8; 3] = [59, 63, 74];
    const SHOES: [u8; 3] = [36, 30, 28];
    #[derive(Clone, Copy, PartialEq)]
    enum Face {
        Top,
        Bottom,
        Right,
        Front,
        Left,
        Back,
    }
    use Face::{Back, Bottom, Front, Left, Right, Top};
    let mut rand = Mulberry32::new(42);
    let mut tone = |c: [u8; 3], k: f64| -> [u8; 4] {
        let n = k * (0.94 + rand.next() * 0.1);
        let [r, g, b] = c.map(|v| (f64::from(v) * n + 0.5).floor().min(255.0) as u8);
        [r, g, b, 255]
    };
    let mut out = Picture::new(64, 64);
    let mut paint = |limb: Limb, dot: &mut dyn FnMut(Face, u32, u32, u32) -> [u8; 4]| {
        let ([u, v], _, [w, h, d]) = limb.layout();
        let faces = [
            (Top, [u + d, v, w, d]),
            (Bottom, [u + d + w, v, w, d]),
            (Right, [u, v + d, d, h]),
            (Front, [u + d, v + d, w, h]),
            (Left, [u + d + w, v + d, d, h]),
            (Back, [u + d * 2 + w, v + d, w, h]),
        ];
        for (face, [x0, y0, w, h]) in faces {
            for y in 0..h {
                for x in 0..w {
                    out.set(x0 + x, y0 + y, dot(face, x, y, h));
                }
            }
        }
    };
    paint(Limb::Head, &mut |f, x, y, _| match f {
        Top => tone(HAIR, 1.0),
        Bottom => tone(SKIN, 0.9),
        Back => tone(if y < 7 { HAIR } else { SKIN }, 1.0),
        Right => tone(if y < 3 || (x < 3 && y < 6) { HAIR } else { SKIN }, 1.0),
        Left => tone(if y < 3 || (x > 4 && y < 6) { HAIR } else { SKIN }, 1.0),
        Front if y < 2 || (y == 2 && (x == 0 || x == 7)) => tone(HAIR, 1.0),
        Front if y == 4 && (x == 1 || x == 6) => [0xf4, 0xf4, 0xf4, 255],
        Front if y == 4 && (x == 2 || x == 5) => [0x2f, 0x3f, 0x8f, 255],
        Front if y == 6 && (x == 3 || x == 4) => tone([170, 100, 80], 1.0),
        Front => tone(SKIN, 1.0),
    });
    paint(Limb::Body, &mut |f, x, y, h| {
        if f == Front && y == 0 && (x == 3 || x == 4) {
            tone(SKIN, 1.0)
        } else {
            tone(shirt, if y == h - 1 && f != Top && f != Bottom { 0.8 } else { 1.0 })
        }
    });
    for arm in [Limb::RightArm, Limb::LeftArm] {
        paint(arm, &mut |f, _, y, _| tone(if f == Top || (f != Bottom && y < 4) { shirt } else { SKIN }, 1.0));
    }
    for leg in [Limb::RightLeg, Limb::LeftLeg] {
        paint(leg, &mut |f, _, y, _| tone(if f == Bottom || y >= 10 { SHOES } else { PANTS }, 1.0));
    }
    out
}

// --- Трещины ---

pub const CRACKS: u32 = 10;
const CRACK_PX: u32 = 16;

/// Десять стадий подряд: ветвящиеся линии от середины, с каждой стадией длиннее и гуще
pub fn cracks() -> Picture {
    let mut out = Picture::new(CRACK_PX * CRACKS, CRACK_PX);
    let mut rand = Mulberry32::new(4242);
    let paths: Vec<Vec<[u32; 2]>> = (0..7)
        .map(|_| {
            let mut x = 7.5 + (rand.next() - 0.5) * 3.0;
            let mut y = 7.5 + (rand.next() - 0.5) * 3.0;
            let mut dir = rand.next() * std::f64::consts::TAU;
            (0..12)
                .map(|_| {
                    dir += (rand.next() - 0.5) * 1.1;
                    x = (x + dir.cos()).clamp(0.0, 15.0);
                    y = (y + dir.sin()).clamp(0.0, 15.0);
                    [x, y].map(|v| (v + 0.5).floor() as u32)
                })
                .collect()
        })
        .collect();
    for k in 0..CRACKS {
        let len = (f64::from(k + 1) / 10.0 * 12.0).ceil() as usize;
        for path in &paths[..(2 + (f64::from(k) * 0.6) as usize).min(7)] {
            for &[x, y] in &path[..len] {
                // Линии перекрываются: место, пройденное дважды, темнее
                let had = f64::from(out.at(k * CRACK_PX + x, y)[3]) / 255.0;
                out.set(k * CRACK_PX + x, y, [0, 0, 0, ((0.75 + had * 0.25) * 255.0) as u8]);
            }
        }
    }
    out
}

/// Куб в единицу, у которого на каждой грани вся картинка; середина в нуле
pub fn cube() -> Mesh {
    let mut m = Mesh::default();
    for side in 0..6 {
        let uv = [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0]];
        m.quad(corners(side, [-0.5, -0.5, -0.5, 0.5, 0.5, 0.5]), uv, [1.0; 3]);
    }
    m
}

/// Плоский квадрат в единицу, лицом к +Z
pub fn card() -> Mesh {
    let mut m = Mesh::default();
    let uv = [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0]];
    m.quad([[-0.5, 0.5, 0.0], [0.5, 0.5, 0.0], [-0.5, -0.5, 0.0], [0.5, -0.5, 0.0]], uv, [1.0; 3]);
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn face_takes_both_layers() {
        let mut skin = default_skin([9; 3]);
        let bare = face(&skin);
        assert_eq!((bare.width, bare.height), (8, 8));
        assert_eq!((bare.at(2, 4), bare.at(5, 7)), (skin.at(10, 12), skin.at(13, 15)));
        skin.set(42, 12, [200, 0, 0, 255]);
        skin.set(43, 12, [255, 255, 255, 0]);
        let worn = face(&skin);
        assert_eq!((worn.at(2, 4), worn.at(3, 4)), ([200, 0, 0, 255], bare.at(3, 4)));
    }
}
