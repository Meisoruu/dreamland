//! Значки предметов: объёмный кубик из плиток, домашние вещи из их деталей, пиксельные рисунки 16 × 16 и снимки
//! моделей инструментов. Рисует процессор, любого размера.

use dreamland_core::blocks::home::variant;
use dreamland_core::blocks::{Id, is_campfire, is_model_item, roots, tables};
use dreamland_core::items::{Item, ToolKind};

use crate::drawings::{self as d, Ink};
use crate::models::{Tool, read_png, tool};
use crate::shelf::Picture;
use crate::{TILE_PX, tile_pixels};

/// Сторона пиксельного рисунка
const FLAT: usize = 16;

/// Лист, на котором рисуют: цвета умножены на прозрачность
struct Sheet {
    side: usize,
    dots: Vec<[f32; 4]>,
}

impl Sheet {
    fn new(side: usize) -> Self {
        Self { side, dots: vec![[0.0; 4]; side * side] }
    }

    fn over(&mut self, i: usize, [r, g, b, a]: [f32; 4]) {
        for (d, s) in self.dots[i].iter_mut().zip([r * a, g * a, b * a, a]) {
            *d = s + *d * (1.0 - a);
        }
    }

    fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, color: [u8; 4]) {
        let side = self.side as i32;
        for j in y.max(0)..(y + h).min(side) {
            for i in x.max(0)..(x + w).min(side) {
                self.over((j * side + i) as usize, color.map(|c| f32::from(c) / 255.0));
            }
        }
    }

    fn rows(&mut self, rows: &[&str], ink: Ink, shift: i32) {
        for (y, row) in rows.iter().enumerate() {
            for (x, key) in row.bytes().enumerate() {
                if let Some(c) = ink.iter().find(|c| c.0 == key) {
                    self.rect(x as i32 + shift, y as i32 + shift, 1, 1, c.1);
                }
            }
        }
    }

    /// Параллелограмм: угол и две стороны в точках листа; цвет — по месту на нём, 0…1
    fn skew(&mut self, at: [f64; 2], u: [f64; 2], v: [f64; 2], paint: impl Fn(f64, f64) -> [f32; 4]) {
        let area = u[0] * v[1] - u[1] * v[0];
        if area.abs() < 1e-9 {
            return;
        }
        let span = |k: usize| {
            let list = [at[k], at[k] + u[k], at[k] + v[k], at[k] + u[k] + v[k]];
            let (lo, hi) = list.iter().fold((f64::MAX, f64::MIN), |(lo, hi), &p| (lo.min(p), hi.max(p)));
            (lo.floor().max(0.0) as usize, (hi.ceil().max(0.0) as usize).min(self.side))
        };
        let ((x0, x1), (y0, y1)) = (span(0), span(1));
        for y in y0..y1 {
            for x in x0..x1 {
                let p = [x as f64 + 0.5 - at[0], y as f64 + 0.5 - at[1]];
                let a = (p[0] * v[1] - p[1] * v[0]) / area;
                let b = (u[0] * p[1] - u[1] * p[0]) / area;
                if (0.0..1.0).contains(&a) && (0.0..1.0).contains(&b) {
                    self.over(y * self.side + x, paint(a, b));
                }
            }
        }
    }

    /// Уменьшить или увеличить: каждая точка — среднее того, что под ней
    fn picture(&self, side: usize) -> Picture {
        let k = self.side as f64 / side as f64;
        // Какие строки попадают под точку и с каким весом
        let under = |i: usize| {
            let (from, to) = (i as f64 * k, (i + 1) as f64 * k);
            (from as usize..(to.ceil() as usize).min(self.side))
                .map(move |j| (j, ((j + 1) as f64).min(to) - (j as f64).max(from)))
                .filter(|p| p.1 > 1e-9)
        };
        let mut pixels = Vec::with_capacity(side * side * 4);
        for y in 0..side {
            for x in 0..side {
                let mut sum = [0.0f64; 4];
                for (j, wy) in under(y) {
                    for (i, wx) in under(x) {
                        for (s, c) in sum.iter_mut().zip(self.dots[j * self.side + i]) {
                            *s += f64::from(c) * wx * wy;
                        }
                    }
                }
                let a = sum[3] / (k * k);
                let part = |s: f64| if sum[3] > 1e-6 { (s / sum[3] * 255.0).round() as u8 } else { 0 };
                pixels.extend([part(sum[0]), part(sum[1]), part(sum[2]), (a * 255.0).round() as u8]);
            }
        }
        Picture { width: side as u32, height: side as u32, pixels }
    }
}

const fn grey(c: u32) -> [u8; 4] {
    [(c >> 16) as u8, (c >> 8) as u8, c as u8, 255]
}

fn css(c: &str) -> [u8; 4] {
    grey(u32::from_str_radix(&c[1..], 16).expect("цвет"))
}

/// Еда, семена, вёдра
fn farm(s: &mut Sheet, id: &str, color: &str) {
    let color = css(color);
    let (shade, light, leaf) = (grey(0x46_2a25), grey(0xff_dfa4), grey(0x70_ac39));
    let blob = |s: &mut Sheet, x: i32, y: i32, r: i32, h: i32, c| {
        for j in -h..=h {
            let part = f64::from(j) / (f64::from(h) + 0.35);
            let w = (f64::from(r) * (1.0 - part * part).sqrt() + 0.5).floor() as i32;
            s.rect(x - w, y + j, 2 * w + 1, 1, c);
        }
    };
    if id == "snowball" {
        blob(s, 8, 8, 7, 7, grey(0x72_94b4));
        blob(s, 8, 8, 6, 6, grey(0xb6_d6ed));
        blob(s, 7, 7, 5, 5, color);
        s.rect(5, 4, 3, 2, grey(0xff_ffff));
        return;
    }
    if ["bucket", "milk", "iron_bucket", "lava_bucket", "water_bucket"].contains(&id) {
        s.rect(4, 1, 8, 1, shade);
        s.rect(3, 2, 1, 5, shade);
        s.rect(12, 2, 1, 5, shade);
        s.rect(2, 5, 12, 6, shade);
        s.rect(3, 7, 10, 8, shade);
        let iron = id == "iron_bucket" || id == "lava_bucket";
        for x in 3..13 {
            let c = match (iron, x % 3 != 0) {
                (true, true) => 0xac_b6c1,
                (true, false) => 0x66_6979,
                (false, true) => 0xac_6838,
                (false, false) => 0x7c_422c,
            };
            s.rect(x, 7, 1, 7, grey(c));
        }
        s.rect(3, 5, 10, 2, color);
        for y in [7, 12] {
            s.rect(2, y, 12, 1, grey(0xb6_a392));
        }
        return s.rect(4, 5, 4, 1, light);
    }
    if ["seeds", "tomato_seed", "berries", "fertilizer"].contains(&id) {
        for (x, y) in [(7, 5), (4, 9), (10, 8), (12, 12), (7, 12)] {
            blob(s, x, y, 2, 2, shade);
            blob(s, x, y - 1, 2, 1, color);
            s.rect(x - 1, y - 2, 1, 1, light);
        }
        return;
    }
    if ["carrot", "wheat", "feather"].contains(&id) {
        for j in 0..11 {
            let r = if id == "carrot" {
                j / 4
            } else if j > 2 && j < 10 {
                2
            } else {
                0
            };
            s.rect(2 + j, 14 - j - r, 2, 2 * r + 2, shade);
            s.rect(2 + j, 13 - j - r, 1, 2 * r + 2, color);
            if j % 2 != 0 {
                s.rect(2 + j, 13 - j - r, 1, 2, light);
            }
        }
        if id == "carrot" {
            s.rect(10, 1, 2, 4, leaf);
            s.rect(12, 2, 3, 2, leaf);
        }
        return;
    }
    let (fruit, egg, dish) = (["apple", "tomato"].contains(&id), id == "egg", ["soup", "salad", "pie"].contains(&id));
    let h = if egg {
        6
    } else if fruit {
        5
    } else if dish {
        3
    } else {
        4
    };
    blob(s, 8, 9, if egg { 5 } else { 7 }, h + 1, shade);
    blob(s, 8, 8, if egg { 4 } else { 6 }, h, color);
    s.rect(5, 6, 2, 2, light);
    s.rect(7, 5, 2, 1, light);
    if dish {
        s.rect(2, 10, 13, 2, grey(0xca_8c4c));
        s.rect(4, 12, 9, 2, shade);
        for i in (3..=12).step_by(3) {
            let c = if id == "pie" {
                light
            } else if i % 2 != 0 {
                grey(0xce_432c)
            } else {
                leaf
            };
            s.rect(i, 6 + i % 2, 2, 3, c);
        }
    }
    if fruit {
        s.rect(8, 1, 1, 4, shade);
        s.rect(5, 2, 3, 2, leaf);
        s.rect(9, 3, 3, 1, leaf);
    }
    if id == "fried_egg" {
        blob(s, 9, 8, 3, 3, grey(0xff_b72d));
    }
    if id == "bread" || id == "baked_potato" {
        for i in [4, 7, 10] {
            s.rect(i, 5, 1, 4, light);
        }
    }
    if id.contains("mutton") || id.contains("chicken") {
        s.rect(1, 12, 5, 2, grey(0xec_e5ca));
        s.rect(1, 11, 2, 4, grey(0xec_e5ca));
    }
    if id.ends_with("beef") {
        blob(s, 11, 9, 1, 1, light);
    }
    if id == "leather" {
        for x in [2, 12] {
            for y in [3, 11] {
                s.rect(x, y, 2, 4, color);
            }
        }
    }
}

const GLASS: [u8; 4] = [205, 235, 245, 140];
const HANDLE: Ink = &[(b'0', grey(0xa8_793f)), (b'1', grey(0x80_572f)), (b'2', grey(0x4c_351f))];

fn flat(item: Item) -> Sheet {
    let (id, info) = (item.name(), item.info());
    let mut s = Sheet::new(FLAT);
    if let Some((rows, ink)) = d::loot(id) {
        s.rows(rows, ink, 1);
    } else if let Some((rows, ink)) = d::gear(id) {
        s.rows(rows, ink, 0);
    } else if let Some([top, water, dark]) = match id {
        "bottle" => Some([GLASS, GLASS, [160, 205, 222, 153]]),
        "bottle_dirty" => Some([0x9a_9450, 0x70_6b36, 0x50_4b25].map(grey)),
        "bottle_clean" => Some([0xc8_efff, 0x5a_b6ef, 0x3a_8bd0].map(grey)),
        _ => None,
    } {
        for (y, row) in d::BOTTLE.iter().enumerate() {
            for (x, key) in row.bytes().enumerate() {
                let c = match key {
                    b'o' => grey(0x2f_4552),
                    b'g' => GLASS,
                    b'h' => grey(0xf4_fbff),
                    b'k' => grey(0xb9_8a55),
                    b'K' => grey(0x86_592f),
                    b's' => top,
                    b'x' => water,
                    b'X' => dark,
                    _ => continue,
                };
                s.rect(x as i32, y as i32, 1, 1, c);
            }
        }
    } else if id.ends_with("_ingot") {
        let metal = grey(match id {
            "iron_ingot" => 0xc5_dfeb,
            "gold_ingot" => 0xff_c746,
            _ => 0xe4_8b58,
        });
        for (y, row) in d::INGOT.iter().enumerate() {
            for (x, key) in row.bytes().enumerate().filter(|c| c.1 != b'.') {
                let c = [grey(0x37_2e32), metal, metal, grey(0xff_f8dc)][usize::from(key - b'0')];
                s.rect(x as i32 + 1, y as i32 + 4, 1, 1, c);
            }
        }
        s.rect(2, 9, 10, 1, [0x30, 0x19, 0x23, 0x55]);
    } else if id == "diamond" {
        s.rows(d::DIAMOND.0, d::DIAMOND.1, 0);
    } else if id == "coal" {
        s.rows(d::COAL.0, d::COAL.1, 0);
    } else if let Some(good) = info.good.map(|g| g.color).or_else(|| color_of(id)) {
        farm(&mut s, id, good);
    } else if id == "bear_hide" {
        // Нарисована в Blockbench: art/bear-rug.bbmodel
        let art = read_png(include_bytes!("../data/bear_hide.png")).expect("картинка шкуры");
        for (i, c) in art.pixels.as_chunks::<4>().0.iter().enumerate().filter(|(_, c)| c[3] > 0) {
            s.rect((i % FLAT) as i32, (i / FLAT) as i32, 1, 1, *c);
        }
    } else if id == "shears" {
        s.rows(d::SHEARS.0, d::SHEARS.1, 1);
    } else {
        s.rows(d::STICK, HANDLE, 0);
        if let Some(t) = info.tool {
            let [edge, dark, mid, light, glint] = match t.tier.name() {
                "diamond" => [0x1f_5a68, 0x2f_b2c6, 0x68_e3e5, 0xa5_f7f2, 0xff_ffff],
                "iron" => [0x39_4854, 0x73_889a, 0xb5_cfdb, 0xe1_f5ff, 0xff_ffff],
                "wood" => [0x49_351f, 0x76_542f, 0xa7_7a42, 0xd0_a45f, 0xea_d091],
                _ => [0x41_474a, 0x68_6f70, 0x92_999a, 0xc1_c5bd, 0xe1_dfcf],
            }
            .map(grey);
            for (y, row) in d::head(t.kind.name()).iter().enumerate() {
                for (x, key) in row.bytes().enumerate() {
                    let c = match key {
                        b'd' => dark,
                        b'e' => edge,
                        b'l' => light,
                        b'm' => mid,
                        _ => continue,
                    };
                    s.rect(x as i32, y as i32, 1, 1, c);
                }
            }
            let (x, grain) = match t.kind {
                ToolKind::Axe => (9, [10, 3]),
                ToolKind::Hoe => (6, [12, 2]),
                ToolKind::Pickaxe => (4, [12, 2]),
                _ => (11, [11, 2]),
            };
            s.rect(x, 1, 1, 1, glint);
            if t.kind != ToolKind::Pickaxe {
                s.rect(13, 4, 1, 2, dark);
            }
            if t.tier.name() == "wood" {
                s.rect(grain[0], grain[1], 1, 1, grey(0xe1_bd79));
            }
        }
    }
    s
}

fn color_of(id: &str) -> Option<&'static str> {
    if id == "snowball" {
        return Some("#e7f5ff");
    }
    dreamland_core::items::GOODS.iter().find(|g| g.0 == id).map(|g| g.4)
}

/// Плоская картинка 16 × 16: такой предмет лежит на земле
pub fn flat_icon(item: Item) -> Picture {
    flat(item).picture(FLAT)
}

fn texel(tile: &[u8], x: f64, y: f64) -> [f32; 4] {
    let at = |v: f64| (v as usize).min(TILE_PX - 1);
    let i = (at(y) * TILE_PX + at(x)) * 4;
    std::array::from_fn(|k| f32::from(tile[i + k]) / 255.0)
}

/// Кубик: верх и два бока, левый темнее. Низкий блок — низкий кубик с нижней частью плитки на боках
fn cube(id: Id, side: usize) -> Sheet {
    let mut s = Sheet::new(side);
    let size = side as f64;
    let half = size / 2.0 * 0.84;
    let [top_tile, side_tile, _] = tables().tile_of[id as usize].map(|t| tile_pixels(usize::from(t)));
    let px = TILE_PX as f64;
    let low = match tables().low[id as usize] {
        0.0 => 1.0,
        h => f64::from(h),
    };
    let from = ((1.0 - low) * px).round();
    let rows = px - from;
    let (cx, top) = (size / 2.0, size * 0.08 + (1.0 - low) * half);
    let face = |tile: &[u8; crate::TILE_BYTES], from: f64, rows: f64, shade: f32, u: f64, v: f64| {
        let [r, g, b, a] = texel(tile, u * px, from + v * rows);
        [r * shade, g * shade, b * shade, a]
    };
    let tall = half * rows / px;
    s.skew([cx, top], [half, half / 2.0], [-half, half / 2.0], |u, v| face(&top_tile, 0.0, px, 1.0, u, v));
    s.skew([cx - half, top + half / 2.0], [half, half / 2.0], [0.0, tall], |u, v| face(&side_tile, from, rows, 0.68, u, v));
    s.skew([cx, top + half], [half, -half / 2.0], [0.0, tall], |u, v| face(&side_tile, from, rows, 0.84, u, v));
    s
}

/// Домашняя вещь из тех же деталей, что в мире; у кровати, двери и пугала — обе половины
fn home(id: Id, side: usize) -> Sheet {
    struct Part {
        b: [f64; 6],
        tiles: [u16; 3],
        shift: Option<[f64; 3]>,
        order: f64,
    }
    let t = tables();
    let (home, farm) = (t.home[id as usize].as_ref(), t.farm[id as usize].as_ref());
    let item = home.map(|h| h.item).or(farm.map(|f| f.item)).unwrap_or("");
    let mut parts: Vec<Part> = Vec::new();
    let mut add = |id: Id, dy: f64, dz: f64| {
        for m in &t.models[id as usize] {
            let b: [f64; 6] = std::array::from_fn(|i| m.bounds[i] + [0.0, dy, dz][i % 3]);
            let [x, y, z, xx, yy, zz] = b;
            let low = if is_campfire(id) { y * 99.0 } else { 0.0 }; // верхние брёвна костра — после всех нижних
            let own = m.block_uv.is_some();
            parts.push(Part {
                b,
                tiles: if own { [m.tiles[1], m.tiles[5], m.tiles[3]] } else { [m.tiles[0], m.tiles[0], m.tiles[3]] },
                shift: m.block_uv.map(|o| [o[0], o[1] - dy, o[2] - dz]),
                order: x + xx + (z + zz) * 1.4 + y + yy + low,
            });
        }
    };
    if item == "scarecrow"
        && let Some(&top) = t.ids["scarecrow"].get(1)
    {
        add(top, 16.0, 0.0);
    }
    add(if item == "fence" { variant(item, 0, 10).unwrap_or(id) } else { id }, 0.0, 0.0);
    if item == "bed" || item == "bear_rug" {
        add(variant(item, 0, 1).unwrap_or(id), 0.0, -16.0);
    }
    if item == "door" {
        add(variant(item, 0, 1).unwrap_or(id), 16.0, 0.0);
    }
    // На ковёр смотрим почти сверху: сбоку от него видна одна полоска
    let (lie, rise) = if item == "bear_rug" { (0.85, 0.53) } else { (0.45, 0.9) };
    let project = |[x, y, z]: [f64; 3]| [x * 0.89 - z * 0.54, (x * 0.54 + z * 0.89) * lie - y * rise];
    let (mut min, mut max) = ([f64::MAX; 2], [f64::MIN; 2]);
    for p in &parts {
        for k in 0..8 {
            let q = project(std::array::from_fn(|i| p.b[i + if k >> i & 1 == 1 { 3 } else { 0 }]));
            for i in 0..2 {
                (min[i], max[i]) = (min[i].min(q[i]), max[i].max(q[i]));
            }
        }
    }
    let size = side as f64;
    let scale = size * 0.91 / (max[0] - min[0]).max(max[1] - min[1]);
    let place = |p: [f64; 3]| -> [f64; 2] {
        let q = project(p);
        std::array::from_fn(|i| size / 2.0 + (q[i] - (max[i] + min[i]) / 2.0) * scale)
    };
    let natural = farm.is_some() || roots::is_roots(id);
    let mut s = Sheet::new(side);
    parts.sort_by(|a, b| a.order.total_cmp(&b.order));
    for p in &parts {
        let [x, y, z, xx, yy, zz] = p.b;
        // crop — место на плитке; без него плитка ложится на грань целиком
        let mut face = |tile: u16, a: [f64; 3], b: [f64; 3], c: [f64; 3], dark: f32, crop: Option<[f64; 4]>| {
            let span = |p: [f64; 3]| {
                let d = (0..3).map(|i| (p[i] - a[i]).powi(2)).sum::<f64>().sqrt();
                if natural { d.round().max(1.0) } else { 16.0 }
            };
            let [sx, sy, w, h] = crop.unwrap_or_else(|| {
                let (w, h) = (span(b), span(c));
                [((16.0 - w) / 2.0).floor(), ((16.0 - h) / 2.0).floor(), w, h]
            });
            let k = TILE_PX as f64 / 16.0;
            let (at, bb, cc) = (place(a), place(b), place(c));
            let (u, v) = ([bb[0] - at[0], bb[1] - at[1]], [cc[0] - at[0], cc[1] - at[1]]);
            let pixels = tile_pixels(usize::from(tile));
            s.skew(at, u, v, |i, j| texel(&pixels, (sx + i * w) * k, (sy + j * h) * k));
            if dark > 0.0 {
                s.skew(at, u, v, |_, _| [15.0 / 255.0, 8.0 / 255.0, 3.0 / 255.0, dark]);
            }
        };
        let o = p.shift;
        let crop = o.map(|o| [16.0 - zz - o[2], 16.0 - yy - o[1], zz - z, yy - y]);
        face(p.tiles[0], [xx, yy, zz], [xx, yy, z], [xx, y, zz], 0.32, crop);
        let crop = o.map(|o| [x + o[0], 16.0 - yy - o[1], xx - x, yy - y]);
        face(p.tiles[1], [x, yy, zz], [xx, yy, zz], [x, y, zz], 0.11, crop);
        let crop = o.map(|o| [x + o[0], z + o[2], xx - x, zz - z]);
        face(p.tiles[2], [x, yy, z], [xx, yy, z], [x, yy, zz], 0.0, crop);
    }
    s
}

fn block_sheet(id: Id, side: usize) -> Sheet {
    let t = tables();
    // Растение — его же рисунок целиком
    if let Some(f) = &t.farm[id as usize] {
        let wild = if f.item == "tall_grass" { "wild_rush".into() } else { format!("wild_{}", f.item) };
        let name = [format!("bloom_{}", f.item), wild];
        let found = dreamland_core::blocks::TILE_NAMES.iter().position(|n| name.iter().any(|m| m == n));
        if let Some(tile) = found {
            let (pixels, mut s) = (tile_pixels(tile), Sheet::new(side));
            let (n, px) = (side as f64, TILE_PX as f64);
            s.skew([0.0; 2], [n, 0.0], [0.0, n], |u, v| texel(&pixels, u * px, v * px));
            return s;
        }
    }
    if t.home[id as usize].is_some() || t.farm[id as usize].is_some() || is_model_item(id) {
        home(id, side)
    } else {
        cube(id, side)
    }
}

/// Во столько раз крупнее рисуем кубики и вещи: края ровные
const FINE: usize = 4;

/// Блок картинкой: значок или вещь на земле
pub fn block_icon(id: Id, side: usize) -> Picture {
    block_sheet(id, side * FINE).picture(side)
}

/// Значок предмета для ячейки
pub fn icon(item: Item, side: usize) -> Picture {
    if let Some(id) = item.block() {
        return block_icon(id, side);
    }
    if let Some(t) = tool(item) {
        return shot(t, side);
    }
    let sheet = flat(item);
    if item.name() == "shears" {
        return shot(&extruded(&sheet.picture(FLAT)), side);
    }
    sheet.picture(side)
}

/// Еда в руке, от которой откусили `bites` раз: объёмная, высотой в один блок
pub fn morsel(item: Item, bites: usize) -> Tool {
    /// Середина и радиус укуса в долях самой еды: сверху и сбоку, где рот
    const HOLES: [[f32; 3]; 4] = [[0.18, 0.08, 0.34], [0.62, 0.0, 0.36], [0.22, 0.5, 0.34], [0.72, 0.42, 0.36]];
    let mut p = flat_icon(item);
    let w = p.width as usize;
    let full: Vec<usize> = (0..p.pixels.len() / 4).filter(|i| p.pixels[i * 4 + 3] > 127).collect();
    let span = |list: &mut dyn Iterator<Item = usize>| list.fold((usize::MAX, 0), |(a, b), v| (a.min(v), b.max(v + 1)));
    let ((x0, x1), (y0, y1)) = (span(&mut full.iter().map(|i| i % w)), span(&mut full.iter().map(|i| i / w)));
    for &i in &full {
        let at = |v: usize, lo: usize, hi: usize| (v as f32 + 0.5 - lo as f32) / (hi - lo) as f32;
        let (x, y) = (at(i % w, x0, x1), at(i / w, y0, y1));
        let far = |h: &[f32; 3]| (x - h[0]).hypot(y - h[1]) - h[2];
        let edge = HOLES[..bites.min(4)].iter().map(far).fold(f32::MAX, f32::min);
        let px = &mut p.pixels[i * 4..i * 4 + 4];
        if edge < 0.0 {
            px[3] = 0;
        } else if edge < 0.09 {
            // Свежий край светлее
            px[..3].iter_mut().zip([255u16, 246, 214]).for_each(|(c, to)| *c = ((u16::from(*c) + to) / 2) as u8);
        }
    }
    let mut t = extruded(&p);
    t.at.iter_mut().flatten().for_each(|v| *v /= w as f32);
    t.normal =
        t.at.chunks(4)
            .flat_map(|q| {
                let d = |a: usize, b: usize| -> [f32; 3] { std::array::from_fn(|k| q[b][k] - q[a][k]) };
                let (u, v) = (d(0, 1), d(0, 2));
                let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
                let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-9);
                [n.map(|c| c / len); 4]
            })
            .collect();
    t
}

/// Плоская картинка → объёмная: каждая непустая точка — кубик, без граней между соседями
fn extruded(p: &Picture) -> Tool {
    let (w, h, deep) = (p.width as i32, p.height as i32, 2.0);
    let full = |x: i32, y: i32| (0..w).contains(&x) && (0..h).contains(&y) && p.pixels[((y * w + x) * 4 + 3) as usize] > 127;
    let mut t = Tool { view: [0.45, 0.3, 0.0, 1.0], picture: p.clone(), ..Tool::default() };
    let mut quad = |x: i32, y: i32, corners: [[i32; 3]; 4]| {
        let at = t.at.len() as u16;
        for [a, b, c] in corners {
            let place =
                [f64::from(x + a) - f64::from(w) / 2.0, f64::from(h) / 2.0 - f64::from(y + b), (f64::from(c) - 0.5) * deep];
            t.at.push(place.map(|v| v as f32));
            t.uv.push([(x as f32 + 0.5) / w as f32, (y as f32 + 0.5) / h as f32]);
        }
        t.index.extend([0, 1, 2, 0, 2, 3].map(|k| at + k));
    };
    for y in 0..h {
        for x in (0..w).filter(|&x| full(x, y)) {
            quad(x, y, [[0, 1, 1], [1, 1, 1], [1, 0, 1], [0, 0, 1]]);
            quad(x, y, [[1, 1, 0], [0, 1, 0], [0, 0, 0], [1, 0, 0]]);
            if !full(x - 1, y) {
                quad(x, y, [[0, 1, 0], [0, 1, 1], [0, 0, 1], [0, 0, 0]]);
            }
            if !full(x + 1, y) {
                quad(x, y, [[1, 1, 1], [1, 1, 0], [1, 0, 0], [1, 0, 1]]);
            }
            if !full(x, y - 1) {
                quad(x, y, [[0, 0, 1], [1, 0, 1], [1, 0, 0], [0, 0, 0]]);
            }
            if !full(x, y + 1) {
                quad(x, y, [[0, 1, 0], [1, 1, 0], [1, 1, 1], [0, 1, 1]]);
            }
        }
    }
    t
}

/// Снимок модели: свет сверху-слева, как у кубиков
fn shot(t: &Tool, side: usize) -> Picture {
    const LIGHT: [f64; 3] = [-0.42, 0.62, 0.66];
    let n = side * 2;
    let [yaw, tilt, roll, short] = t.view;
    let turn = |[x, y, z]: [f64; 3]| {
        // Сначала поворот вокруг рукояти, затем наклон рукояти вправо, затем взгляд чуть сверху
        let [(sa, ca), (sb, cb), (sc, cc)] = [yaw, tilt, roll].map(f64::sin_cos);
        let (x, z) = (x * ca + z * sa, z * ca - x * sa);
        let (x, y) = (x * cc - y * sc, x * sc + y * cc);
        [x, y * cb - z * sb, y * sb + z * cb]
    };
    let points: Vec<[f64; 3]> = t.at.iter().map(|p| turn([f64::from(p[0]), f64::from(p[1]) * short, f64::from(p[2])])).collect();
    let (mut min, mut max) = ([f64::MAX; 2], [f64::MIN; 2]);
    for p in &points {
        for k in 0..2 {
            (min[k], max[k]) = (min[k].min(p[k]), max[k].max(p[k]));
        }
    }
    let scale = n as f64 * 0.94 / (max[0] - min[0]).max(max[1] - min[1]);
    let place = |p: [f64; 3]| {
        let mid = |k: usize| (p[k] - (min[k] + max[k]) / 2.0) * scale;
        [n as f64 / 2.0 + mid(0), n as f64 / 2.0 - mid(1)]
    };
    let mut depth = vec![f64::MIN; n * n];
    let mut sheet = Sheet::new(n);
    let (w, h) = (t.picture.width as usize, t.picture.height as usize);
    for tri in t.index.as_chunks::<3>().0 {
        let [a, b, c] = tri.map(|i| points[usize::from(i)]);
        let [pa, pb, pc] = [a, b, c].map(place);
        let area = (pb[0] - pa[0]) * (pc[1] - pa[1]) - (pc[0] - pa[0]) * (pb[1] - pa[1]);
        if area >= 0.0 {
            continue; // задняя сторона
        }
        let (u, v): ([f64; 3], [f64; 3]) = (std::array::from_fn(|k| b[k] - a[k]), std::array::from_fn(|k| c[k] - a[k]));
        let normal = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
        let len = normal.iter().map(|v| v * v).sum::<f64>().sqrt();
        let facing = (0..3).map(|k| normal[k] * LIGHT[k]).sum::<f64>() / if len > 0.0 { len } else { 1.0 };
        let shade = 0.62 + 0.62 * facing.max(0.0);
        let span = |k: usize| {
            let list = [pa[k], pb[k], pc[k]];
            let lo = list.iter().copied().fold(f64::MAX, f64::min).floor().max(0.0) as usize;
            let hi = list.iter().copied().fold(f64::MIN, f64::max).ceil().max(0.0) as usize;
            lo..=hi.min(n - 1)
        };
        for y in span(1) {
            for x in span(0) {
                let (px, py) = (x as f64 + 0.5, y as f64 + 0.5);
                let wb = ((px - pa[0]) * (pc[1] - pa[1]) - (pc[0] - pa[0]) * (py - pa[1])) / area;
                let wc = ((pb[0] - pa[0]) * (py - pa[1]) - (px - pa[0]) * (pb[1] - pa[1])) / area;
                let wa = 1.0 - wb - wc;
                if wa < -1e-6 || wb < -1e-6 || wc < -1e-6 {
                    continue;
                }
                let (z, i) = (wa * a[2] + wb * b[2] + wc * c[2], y * n + x);
                if z <= depth[i] {
                    continue;
                }
                let uv = |k: usize| -> f64 {
                    let at = |j: usize| f64::from(t.uv[usize::from(tri[j])][k]);
                    wa * at(0) + wb * at(1) + wc * at(2)
                };
                let wrap = |q: f64, s: usize| ((q - q.floor()) * s as f64).floor().min(s as f64 - 1.0) as usize;
                let j = (wrap(uv(1), h) * w + wrap(uv(0), w)) * 4;
                let p = &t.picture.pixels[j..j + 4];
                if p[3] < 128 {
                    continue;
                }
                depth[i] = z;
                let c = |k: usize| (f64::from(p[k]) * shade / 255.0).min(1.0) as f32;
                sheet.dots[i] = [c(0), c(1), c(2), 1.0];
            }
        }
    }
    sheet.picture(side)
}
