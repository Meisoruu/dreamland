//! Пещеры: проходы, залы, каньоны, провалы, породы, руды. Мир поделён на клетки 96×96, в каждой — узел (зал);
//! от узла к соседям идут тоннели. Столбец считает только то, что проходит рядом с его чанком.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use super::generator::Generator;
use super::{Blocks, block_index};
use crate::blocks::{self as b, Id, tables};
use crate::math::{Line, Mulberry32, cos, hash2, round, sin};

/// Жила: руда, высоты от и до, размер клетки, вероятность, длина
type Vein = (Id, i32, i32, i32, f64, i32);
pub const VEINS: [Vein; 5] = [
    (b::COAL_ORE, 4, 48, 9, 0.68, 16),
    (b::COPPER_ORE, 12, 32, 8, 0.46, 10),
    (b::IRON_ORE, 6, 22, 8, 0.4, 8),
    (b::GOLD_ORE, 2, 10, 8, 0.16, 6),
    (b::ABYSS_ORE, 2, 5, 8, 0.045, 4),
];

/// Полный оборот. В прежней игре он округлён, и от этого зависит форма пещер
#[allow(clippy::approx_constant)]
const TURN: f64 = 6.28;

const DEEP_VEINS: [Vein; 5] = [
    (b::COAL_ORE, 38, 104, 10, 0.68, 15),
    (b::COPPER_ORE, 46, 84, 9, 0.48, 10),
    (b::IRON_ORE, 12, 78, 8, 0.54, 9),
    (b::GOLD_ORE, 4, 38, 9, 0.21, 6),
    (b::ABYSS_ORE, 2, 17, 8, 0.09, 4),
];
/// Миры с четвёртой версии пещер: алмазы — у самого дна, реже золота
const RICH_VEINS: [Vein; 6] = {
    let [a, b, c, d, e] = DEEP_VEINS;
    [a, b, c, d, e, (b::DIAMOND_ORE, 2, 17, 8, 0.08, 5)]
};
/// Алмазы, которые сервер добавляет в прежние миры: те же, что в новых; в мирах без глубины дно тоньше
const LATE: Vein = RICH_VEINS[5];
const LATE_SHALLOW: Vein = (b::DIAMOND_ORE, 2, 9, 8, 0.16, 5);
const CELL: i32 = 96;
pub const CAVE_BIOMES: [&str; 6] = ["Мшистые", "Глинистые", "Каменные", "Известняковые", "Вулканические", "Глубинные"];
const MOSSY: u8 = 0;
const CLAYEY: u8 = 1;
const STONY: u8 = 2;
const LIMESTONE: u8 = 3;
const VOLCANIC: u8 = 4;
const DEEP: u8 = 5;

fn sq(x: f64) -> f64 {
    x * x
}

/// Зал в середине клетки, от него расходятся ходы
#[derive(Clone, Copy)]
struct Node {
    x: f64,
    y: f64,
    z: f64,
    r: f64,
    giant: bool,
    angle: f64,
    kind: f64,
    lake: f64,
    height: f64,
}

#[derive(Clone, Copy)]
struct Point {
    x: f64,
    y: f64,
    z: f64,
}

#[derive(Clone, Copy, PartialEq)]
enum Way {
    Path,
    Canyon,
    /// Выход на поверхность
    Mouth,
    Shaft,
}

enum Piece {
    Hall(Node),
    Line { n: Point, dx: f64, dz: f64, len: f64, end: f64, v: f64, w: f64, way: Way },
}

/// Климат места под землёй
pub struct Climate {
    pub id: u8,
    pub t: f64,
    pub m: f64,
}

/// Что проходит через столбец
pub struct Field {
    a: f64,
    b: f64,
    /// Пустоты: низ, верх, вид (0 — ход, 1 — зал, 2 — открыт сверху)
    bands: Vec<(f64, f64, u8)>,
    ruin: Option<Node>,
    pub name: &'static str,
    lake: f64,
    dry_from: f64,
    shaft: bool,
    pub opening: bool,
}

#[derive(Default)]
pub struct Caves {
    nodes: RefCell<HashMap<(i32, i32), Node>>,
    plans: RefCell<HashMap<(i32, i32), Rc<Vec<Piece>>>>,
}

impl Caves {
    fn node(&self, g: &Generator, i: i32, j: i32) -> Node {
        if let Some(n) = self.nodes.borrow().get(&(i, j)) {
            return *n;
        }
        let mut r = Mulberry32::from_hash(hash2(i, j, g.seed ^ 732));
        let cell = f64::from(CELL);
        let x = ((f64::from(i) + 0.23 + r.next() * 0.54) * cell).floor();
        let z = ((f64::from(j) + 0.23 + r.next() * 0.54) * cell).floor();
        let y = if g.offset != 0 { 55.0 + r.next() * 16.0 } else { 7.0 + r.next() * 9.0 };
        let giant = r.next() < 0.035;
        let radius = if giant { 52.0 + r.next() * 20.0 } else { 9.0 + r.next() * 18.0 };
        let (angle, kind, lake) = (r.next() * TURN, r.next(), r.next());
        let height = f64::from(g.cave_height(x as i32, z as i32));
        let node = Node { x, y, z, r: radius, giant, angle, kind, lake, height };
        let mut nodes = self.nodes.borrow_mut();
        if nodes.len() >= 1024 {
            nodes.clear();
        }
        nodes.insert((i, j), node);
        node
    }

    /// Залы и ходы рядом с чанком, где лежит столбец. Каждый ход принадлежит своему первому узлу
    fn plans(&self, g: &Generator, x: i32, z: i32) -> Rc<Vec<Piece>> {
        let key = (x >> 4, z >> 4);
        if let Some(p) = self.plans.borrow().get(&key) {
            return p.clone();
        }
        let mut list = Vec::new();
        let (mx, mz) = (f64::from(key.0 * 16) + 7.5, f64::from(key.1 * 16) + 7.5);
        let line = |list: &mut Vec<Piece>, n: Point, u: Point, v: f64, w: f64, way: Way| {
            let (dx, dz) = (u.x - n.x, u.z - n.z);
            if (mx - (n.x + u.x) / 2.0).abs() > dx.abs() / 2.0 + 19.0 || (mz - (n.z + u.z) / 2.0).abs() > dz.abs() / 2.0 + 19.0 {
                return;
            }
            list.push(Piece::Line { n, dx, dz, len: dx * dx + dz * dz, end: u.y, v, w, way });
        };
        let (ci, cj) = (x.div_euclid(CELL), z.div_euclid(CELL));
        let deep_world = g.offset != 0;
        for i in ci - 2..=ci + 1 {
            for j in cj - 2..=cj + 1 {
                let n = self.node(g, i, j);
                let at = Point { x: n.x, y: n.y, z: n.z };
                if (mx - n.x).abs() < n.r + 18.0 && (mz - n.z).abs() < n.r + 18.0 {
                    list.push(Piece::Hall(n));
                }
                for k in 0..2 {
                    if k == 1 && n.lake < 0.25 && !deep_world {
                        continue;
                    }
                    let e = self.node(g, i + k, j + 1 - k);
                    let to = Point { x: e.x, y: e.y, z: e.z };
                    let turn = n.angle + f64::from(k);
                    let mid = Point {
                        x: (e.x + n.x) / 2.0 + 16.0 * cos(turn),
                        z: (e.z + n.z) / 2.0 + 16.0 * sin(turn),
                        y: if deep_world { (n.y + e.y) / 2.0 + 5.0 * (n.kind - 0.5) } else { 5.0 + 12.0 * n.kind },
                    };
                    line(&mut list, at, mid, 2.7, 2.5, Way::Path);
                    line(&mut list, mid, to, 2.7, 2.5, Way::Path);
                    if deep_world {
                        // Пологие спуски связывают соседние ярусы, нижние галереи сходятся под залами
                        let lower = |p: Point, depth: f64| Point { y: p.y - depth, ..p };
                        let deep = lower(at, 44.0);
                        if k == 0 && (mx - n.x).abs() < 26.0 && (mz - n.z).abs() < 26.0 {
                            list.push(Piece::Hall(Node { y: deep.y, r: n.r.min(17.0), lake: 0.5, giant: false, ..n }));
                        }
                        let (from, down) = if k == 1 { (22.0, 44.0) } else { (0.0, 22.0) };
                        line(&mut list, lower(at, from), lower(to, down), 3.1, 2.8, Way::Path);
                        line(&mut list, deep, lower(to, 44.0), 2.4, 2.3, Way::Path);
                    }
                }
                let (dx, dz) = (cos(n.angle), sin(n.angle));
                let end = |d: f64, y: f64| Point { x: n.x + d * dx, z: n.z + d * dz, y };
                if n.kind < 0.12 {
                    let (from, to) = if deep_world { (n.y - 4.0, n.y) } else { (3.0, 5.0) };
                    line(&mut list, end(-42.0, from), end(42.0, to), 4.0, 0.0, Way::Canyon);
                } else if n.kind < 0.5 {
                    let mut e = end(46.0, 0.0);
                    e.y = f64::from(g.cave_height(round(e.x) as i32, round(e.z) as i32) + 1);
                    line(&mut list, at, e, 3.2, 3.0, Way::Mouth);
                } else if n.kind < 0.68 {
                    line(&mut list, at, end(2.0, n.height), 2.4, 0.0, Way::Shaft);
                } else {
                    line(&mut list, at, end(32.0, n.y + 7.0), 2.0, 2.0, Way::Path);
                }
            }
        }
        let list = Rc::new(list);
        let mut plans = self.plans.borrow_mut();
        if plans.len() >= 512 {
            plans.clear();
        }
        plans.insert(key, list.clone());
        list
    }

    pub fn climate(&self, g: &Generator, x: i32, y: i32, z: i32) -> Climate {
        let (t, m, q) = climate_noise(g, x, z);
        climate_at(g, y, t, m, q)
    }

    /// Все пустоты столбца (x, z) с поверхностью на высоте h
    pub fn field(&self, g: &Generator, xi: i32, zi: i32, hi: i32) -> Field {
        let n = &g.noises;
        let (x, z, h) = (f64::from(xi), f64::from(zi), f64::from(hi));
        let a = n.hill.at(x / 27.0, z / 27.0);
        let b = n.ridge.at(x / 31.0, z / 31.0);
        let (wx, wz) = (x + a * 7.0, z + b * 7.0);
        let dry_land = hi >= g.sea + 2;
        let mut f = Field {
            a,
            b,
            bands: Vec::new(),
            ruin: None,
            name: "",
            lake: 0.0,
            dry_from: f64::INFINITY,
            shaft: false,
            opening: false,
        };
        for p in self.plans(g, xi, zi).iter() {
            match p {
                Piece::Hall(hall) => {
                    let (u, v) = (wx - hall.x, wz - hall.z);
                    let d = (sq(u) + sq(v * 1.18)) / sq(hall.r);
                    if d > 1.32 {
                        continue;
                    }
                    let open = 1.0 - d + 0.36 * n.cont.at(x / 22.0, z / 22.0);
                    if open <= 0.0 {
                        continue;
                    }
                    let r = open.sqrt() * (hall.r * 0.46).min(17.0);
                    f.bands.push((hall.y - r, hall.y + r, 1));
                    f.name = if hall.giant { "Гигантский зал" } else { "Зал" };
                    if hall.lake < 0.36 {
                        f.lake = f.lake.max(round(hall.y - 2.0 - (d - 0.36).max(0.0) * 17.0));
                    }
                    if hall.lake > 0.94 && hall.height > 21.0 && (x - hall.x).abs() <= 3.0 && (z - hall.z).abs() <= 3.0 {
                        f.ruin = Some(*hall);
                    }
                }
                &Piece::Line { n, dx, dz, len, end, v, w: tall, way } => {
                    let (u, q) = (wx - n.x, wz - n.z);
                    let t = ((u * dx + q * dz) / len).clamp(0.0, 1.0);
                    let d = sq(u - t * dx) + sq(q - t * dz);
                    let w = v * (1.0 + 0.46 * b + 0.15 * sin(t * 13.0));
                    if d > w * w {
                        continue;
                    }
                    if tall == 0.0 {
                        f.shaft = true;
                        f.opening = dry_land;
                        f.name = if way == Way::Shaft { "Провал" } else { "Каньон" };
                        // Под водой сохраняем ту же кровлю, что и у обычных тоннелей
                        f.bands.push((n.y - 1.0, h + 1.0, if dry_land { 2 } else { 0 }));
                        if dry_land {
                            f.dry_from = f.dry_from.min(n.y - 2.0).min(h - 8.0);
                        }
                        continue;
                    }
                    let y = n.y + (end - n.y) * t + 1.35 * sin(t * TURN);
                    let r = tall * (1.0 - d / (w * w)).sqrt() * (1.0 + 0.32 * a);
                    let approach = way == Way::Mouth && dry_land;
                    let mouth = approach && t > 0.58;
                    // Сухим остаётся весь спуск, даже если он пересекает зал с озером
                    if approach {
                        f.dry_from = f.dry_from.min(y - r - 1.0).min(h - 8.0);
                    }
                    if mouth && y + r >= h {
                        f.opening = true;
                    }
                    f.bands.push((y - r, y + r, if mouth { 2 } else { 0 }));
                    if f.name.is_empty() {
                        f.name = "Тоннель";
                    }
                }
            }
        }
        f
    }

    /// Открыт ли здесь ход на поверхность: деревья и постройки такие места обходят
    pub fn opening(&self, g: &Generator, x: i32, z: i32) -> bool {
        self.field(g, x, z, g.column(x, z).h).opening
    }

    /// Вырезает пещеры в готовом столбце и раскладывает породы. k — индекс столбца (x + z·16)
    pub fn carve(&self, g: &Generator, data: &mut Blocks, k: usize, xi: i32, zi: i32, h: i32) {
        let dense = g.dense(xi, zi);
        let n = &g.noises;
        let solid = &tables().solid;
        let Field { a, b: rib, ref bands, ruin, lake, dry_from, opening, shaft, .. } = self.field(g, xi, zi, h);
        let (x, z) = (f64::from(xi), f64::from(zi));
        let deep_world = g.offset != 0;
        let rich = g.features.version >= 4; // магматическую породу разложит lava_rim
        let rand = hash2(xi, zi, g.seed ^ 791);
        let bottom = if rand < 0.32 { 2 } else { 1 };
        let pillar = n.mount.at(x / 13.0 + 7.0, z / 13.0);
        let water = (4.0 + n.moist.at(x / 55.0, z / 55.0) * 9.0).floor();
        let (t, m, q) = climate_noise(g, xi, zi);
        let climate = if deep_world { [12, 36, 68] } else { [4, 11, 21] }.map(|y| climate_at(g, y, t, m, q).id);
        let (low, high) = if deep_world { (26, 54) } else { (8, 17) };
        let zone_at = |y: i32| climate[if y < low { 0 } else { usize::from(y >= high) + 1 }];
        let rise = if deep_world { 0.3 } else { 1.0 };
        let mut rough = Line::new(&n.cave_a, x / 8.0, z / 8.0);
        let (u, w) = (x / 29.0 + a * 0.24, z / 29.0 + rib * 0.24);
        let mut worms = [&n.cave_a, &n.cave_b].map(|n| Line::new(n, u, w));
        let close = |d: f64| d.abs() < 1e-8;
        for yi in 1..=h {
            let i = k + yi as usize * 256;
            if yi <= bottom {
                data[i] = b::BEDROCK;
                continue;
            }
            let y = f64::from(yi);
            let depth = h - yi;
            let zone = zone_at(yi);
            if data[i] == b::STONE && depth > 3 {
                // Волна сдвигает границу пород не больше чем на 0,8: вдали от границ её можно не считать
                let base = y * rise + 4.0 * a + 2.0 * rib;
                let sure = |limit: f64| base + 0.8 < limit || base - 0.8 >= limit;
                let stratum = if sure(8.0) && sure(17.0) { base } else { base + 0.8 * sin(x * 0.19 + y * 0.36) };
                data[i] = if zone == VOLCANIC {
                    b::BASALT
                } else if dense.bedded {
                    b::STONE // пласты новой земли уже лежат
                } else if stratum < 8.0 {
                    b::SLATE
                } else if zone == LIMESTONE {
                    b::LIMESTONE
                } else if stratum < 17.0 {
                    b::GRANITE
                } else if rib > 0.37 {
                    b::CLAY
                } else {
                    b::STONE
                };
            }
            let mut void = false;
            for &(from, to, mode) in bands {
                let roof = [4, 5, 0][mode as usize];
                if y < from - 0.65 || y > to + 0.65 || depth < roof {
                    continue;
                }
                let mut rough_at = rough.near(y / 6.0);
                if close(y - from - rough_at) || close(y - to + rough_at) || close(pillar - 0.39 - 0.13 * rough_at) {
                    rough_at = rough.exact(y / 6.0);
                }
                if y < from + rough_at || y > to - rough_at {
                    continue;
                }
                if mode == 1 && (pillar > 0.39 + 0.13 * rough_at || ((y - 11.0 - a * 5.0).abs() < 1.0 && rib.abs() < 0.045)) {
                    continue;
                }
                if shaft && depth > 1 && rib > 0.23 && sin(y * 1.4 + a * 5.0) > 0.83 {
                    continue;
                }
                void = true;
                break;
            }
            if !void && depth > 5 && yi < 27 {
                let limit = if yi < 14 { 0.014 } else { 0.008 };
                let p = worms[0].near(y / 16.0);
                if p.abs() < 0.125 + 1e-8 {
                    let q = worms[1].near(y / 16.0);
                    void = if close(p.abs() - 0.125) || close(p * p + q * q - limit) {
                        let [p, q] = [&worms[0], &worms[1]].map(|l| l.exact(y / 16.0));
                        p.abs() < 0.125 && p * p + q * q < limit
                    } else {
                        p * p + q * q < limit
                    };
                }
            }
            void = void || dense.hollow(yi, h);
            if void {
                let level = if deep_world && yi < 48 { water } else { water.max(lake) };
                let wet = y < dry_from && y <= level;
                let hot = climate[0] == VOLCANIC;
                data[i] = if hot && yi <= 4 {
                    b::LAVA
                } else if hot && wet {
                    b::BASALT
                } else if wet {
                    b::WATER
                } else {
                    b::AIR
                };
                if yi == bottom + 1 && hot && rand < 0.04 && !rich {
                    data[i] = b::MAGMA;
                }
            } else if depth < 4 && opening {
                data[i] = if rand < 0.3 { b::GRAVEL } else { b::MOSSY_STONE };
            }
        }

        // Украшаем пустоты по высоте, низкие проходы остаются проходимыми
        let mut y = bottom + 1;
        while y < h {
            if data[k + y as usize * 256] != b::AIR {
                y += 1;
                continue;
            }
            let lo = y;
            while y <= h && data[k + y as usize * 256] == b::AIR {
                y += 1;
            }
            if y > h || y - lo < 2 {
                continue;
            }
            let (floor, roof) = (k + (lo as usize - 1) * 256, k + y as usize * 256);
            let id = zone_at(lo);
            if solid[data[floor] as usize] != 0 {
                if id == MOSSY && rand < 0.57 {
                    data[floor] = b::MOSSY_STONE;
                }
                if id == CLAYEY && rand < 0.65 {
                    data[floor] = b::CLAY;
                }
                if id == VOLCANIC && rand < 0.18 && !rich {
                    data[floor] = b::MAGMA;
                }
            }
            if solid[data[roof] as usize] != 0 && (id == MOSSY || h - y < 4) && rand > 0.84 {
                data[roof - 256] = b::ROOTS;
            }
        }
        if let Some(ruin) = ruin {
            let (u, v) = ((x - ruin.x) as i32, (z - ruin.z) as i32);
            let floor = round(ruin.y) as i32 - 1;
            if h > floor + 6 {
                for y in (3..=floor).rev() {
                    let i = k + y as usize * 256;
                    if y < floor && solid[data[i] as usize] != 0 {
                        break;
                    }
                    data[i] = if rand < 0.37 { b::MOSSY_STONE } else { b::GRANITE };
                }
                for y in 1..=5 {
                    let pillar = u.abs() == 2 && v.abs() == 2 && y <= 4;
                    let lintel = v.abs() == 2 && u.abs() <= 2 && y == 5;
                    data[k + (floor + y) as usize * 256] =
                        if pillar || lintel { if rand > 0.6 { b::LIMESTONE } else { b::MOSSY_STONE } } else { b::AIR };
                }
                if u == 0 && v == 0 {
                    data[k + (floor + 1) as usize * 256] = b::CHEST;
                }
            }
        }
    }

    /// Магматическая порода — кайма лавы: вплотную чаще, через блок — реже. Смотрим только внутри чанка
    fn lava_rim(g: &Generator, data: &mut Blocks, x0: i32, z0: i32) {
        for y in 2..=6 {
            for z in 0..16 {
                for x in 0..16 {
                    let i = block_index(x, y, z);
                    if !is_host(data[i]) {
                        continue;
                    }
                    let lava = |u: i32, w: i32, v: i32| {
                        (0..16).contains(&u) && (0..16).contains(&v) && data[block_index(u, w, v)] == b::LAVA
                    };
                    let near = |far: i32| {
                        (-1..=1).any(|dy: i32| {
                            (-far..=far).any(|dz: i32| {
                                (-far..=far).any(|dx: i32| dx.abs() + dy.abs() + dz.abs() == far && lava(x + dx, y + dy, z + dz))
                            })
                        })
                    };
                    let chance = if near(1) {
                        0.1
                    } else if near(2) {
                        0.02
                    } else {
                        continue;
                    };
                    if hash2(x0 + x, z0 + z, g.seed ^ (5077 + y * 131)) < chance {
                        data[i] = b::MAGMA;
                    }
                }
            }
        }
    }

    /// Рудные жилы: каждая начинается в своей клетке и блуждает, поэтому заходит и в соседние чанки
    pub fn ores(&self, g: &Generator, data: &mut Blocks, x0: i32, z0: i32) {
        let rich = g.features.version >= 4;
        if rich {
            Self::lava_rim(g, data, x0, z0);
        }
        let veins: &[Vein] = if rich {
            &RICH_VEINS
        } else if g.offset != 0 {
            &DEEP_VEINS
        } else {
            &VEINS
        };
        for &vein in veins {
            lay(g, data, x0, z0, vein);
        }
    }
}

/// Алмазы поверх готового чанка прежнего мира
pub fn late_diamonds(g: &Generator, data: &mut Blocks, cx: i32, cz: i32) {
    let vein = if g.offset != 0 { LATE } else { LATE_SHALLOW };
    lay(g, data, cx * 16, cz * 16, vein);
}

/// Выше этого алмазов не бывает
pub fn diamond_top(g: &Generator) -> i32 {
    if g.offset != 0 { LATE.2 } else { LATE_SHALLOW.2 }
}

/// Жилы одной руды в чанке
fn lay(g: &Generator, data: &mut Blocks, x0: i32, z0: i32, (id, min, max, s, chance, length): Vein) {
    let margin = (length + 1) / 2;
    for a in (x0 - margin).div_euclid(s)..=(x0 + 15 + margin).div_euclid(s) {
        for c in (z0 - margin).div_euclid(s)..=(z0 + 15 + margin).div_euclid(s) {
            for from in (min..=max).step_by(s as usize) {
                let salt = g.seed ^ (i32::from(id) * 713) ^ (from * 911);
                let mut r = Mulberry32::from_hash(hash2(a, c, salt));
                if r.next() > chance {
                    continue;
                }
                let x = a * s + r.below(s);
                let z = c * s + r.below(s);
                let y = from + r.below(s.min(max - from + 1));
                let (mut u, mut v, mut w) = (x, z, y);
                for j in 0..length {
                    if j == length >> 1 {
                        (u, v, w) = (x, z, y);
                    }
                    if u >= x0 && u < x0 + 16 && v >= z0 && v < z0 + 16 && w >= min && w <= max {
                        let i = block_index(u - x0, w, v - z0);
                        if is_host(data[i]) {
                            data[i] = id;
                        }
                    }
                    u += r.below(3) - 1;
                    v += r.below(3) - 1;
                    w += round(r.next() * 1.5 - 0.75) as i32;
                }
            }
        }
    }
}

/// В какой породе бывают руды
fn is_host(id: Id) -> bool {
    matches!(id, b::STONE | b::GRANITE | b::SLATE | b::BASALT | b::LIMESTONE)
}

fn climate_noise(g: &Generator, x: i32, z: i32) -> (f64, f64, f64) {
    let (x, z, n) = (f64::from(x), f64::from(z), &g.noises);
    (n.temp.at(x / 104.0 + 8.0, z / 104.0), n.moist.at(x / 86.0, z / 86.0 + 3.0), n.mount.at(x / 69.0 + 33.0, z / 69.0))
}

fn climate_at(g: &Generator, y: i32, t: f64, m: f64, q: f64) -> Climate {
    let y = f64::from(y) * if g.offset != 0 { 0.3 } else { 1.0 };
    let t = t + 0.014 * (12.0 - y);
    let id = if y < 8.0 && t > 0.13 {
        VOLCANIC
    } else if q > 0.27 && y < 19.0 {
        STONY
    } else if y < 8.0 {
        DEEP
    } else if m > 0.17 && t < 0.05 {
        CLAYEY
    } else if m > 0.02 {
        MOSSY
    } else {
        LIMESTONE
    };
    Climate { id, t, m }
}
