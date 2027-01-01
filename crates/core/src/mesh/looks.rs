//! Всё, что сборщику нужно знать о блоке: таблицы и грани моделей, посчитанные один раз.
//! В прежней игре модель разрезалась заново для каждого блока, здесь остаётся только сдвинуть готовое.

use std::sync::LazyLock;

use crate::blocks::home::Home;
use crate::blocks::*;

use super::quads::{FACES, Quad};

/// Закрывает соседей
pub const OPAQUE: u8 = 1;
/// Вода
pub const LIQUID: u8 = 2;
/// Блок рисуется, даже если закрыт со всех сторон: модели, растения, низкие блоки
pub const ALWAYS: u8 = 4;
/// Полублок в нижней и в верхней половине клетки
pub const SLAB: u8 = 8;
pub const SLAB_UP: u8 = 16;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Wild {
    No,
    TallGrass,
    Fern,
    Bush,
}

/// Готовая грань детали: место внутри клетки
pub struct Piece {
    pub quad: Quad,
    pub local: [[f64; 3]; 4],
    /// С какими соседями перед гранью её не видно (биты OPAQUE, SLAB, SLAB_UP)
    pub hidden: u8,
}

pub struct Part {
    pub motion: u8,
    pub pieces: Vec<Piece>,
}

pub struct Looks {
    pub flags: [u8; TABLE],
    /// Плитка веера у края кроны; 0 — не листва
    pub spray: [u16; TABLE],
    /// На блоке лежат камешки, веточки и мох
    pub litter: [bool; TABLE],
    /// Земля и камень: соседние блоки плавно переходят друг в друга
    pub merge: [bool; TABLE],
    pub wild: Vec<Wild>,
    pub parts: Vec<Vec<Part>>,
    /// Цветок или растение в горшке: плитка и стоит ли оно в горшке
    pub bloom: Vec<Option<(u16, bool)>>,
    /// Только цветок, без модели
    pub flower: [bool; TABLE],
    pub pebbles: [Vec<Part>; 3],
}

static LOOKS: LazyLock<Looks> = LazyLock::new(build);

pub fn looks() -> &'static Looks {
    &LOOKS
}

/// Сложил ли такой блок сам мир: земля, песок, снег, камень
pub fn natural(id: Id) -> bool {
    id == ICE || LOOKS.merge[id as usize]
}

fn build() -> Looks {
    let t = tables();
    let tile = |name: &str| TILE_NAMES.iter().position(|&n| n == name).unwrap_or_else(|| panic!("нет плитки {name}")) as u16;
    let count = t.blocks.len();
    let mut l = Looks {
        flags: [0; TABLE],
        spray: [0; TABLE],
        litter: [false; TABLE],
        merge: [false; TABLE],
        wild: vec![Wild::No; TABLE],
        parts: Vec::with_capacity(count),
        bloom: vec![None; TABLE],
        flower: [false; TABLE],
        pebbles: PEBBLES.map(|group| {
            let boxes: Vec<_> = group
                .iter()
                .map(|b| ModelBox { bounds: b.map(f64::from), tiles: [tile::STONE; 6], motion: 0, farm_uv: true, block_uv: None })
                .collect();
            parts(&boxes, &Default::default())
        }),
    };
    for id in 0..count {
        let (home, farm) = (t.home[id].clone().unwrap_or_default(), t.farm[id].clone().unwrap_or_default());
        let mut model = &t.models[id][..];
        if farm.flower || farm.potted.is_some() {
            let name = farm.potted.map_or_else(|| format!("bloom_{}", farm.item), |p| format!("pot_{p}"));
            l.bloom[id] = Some((tile(&name), farm.potted.is_some()));
            l.flower[id] = farm.flower;
            // От горшка с растением остаётся только сам горшок
            model = if farm.flower { &[] } else { &model[..3] };
        }
        l.parts.push(parts(model, &Whose { plant: farm.plant, top: farm.top, home: &home }));
        l.wild[id] = match farm.item {
            "tall_grass" => Wild::TallGrass,
            "fern" => Wild::Fern,
            "bush" => Wild::Bush,
            _ => Wild::No,
        };
        l.litter[id] = t.soil_kind[id] == 1;
        let special = !t.models[id].is_empty() || l.wild[id] != Wild::No || t.low[id] > 0.0 || id == LILY_PAD as usize;
        l.flags[id] = (t.opaque[id] * OPAQUE)
            | (t.liquid[id] * LIQUID)
            | (u8::from(special) * ALWAYS)
            | (u8::from(home.slab) * if home.up { SLAB_UP } else { SLAB });
    }
    for id in [STONE, GRAVEL, MOSSY_STONE] {
        l.litter[id as usize] = true;
    }
    for id in [SNOWY_GRASS, MUD, ROOTED_DIRT] {
        l.litter[id as usize] = false;
    }
    for id in NATURAL {
        l.merge[id as usize] = true;
    }
    l.spray[LEAVES as usize] = tile::OAK_SPRAY;
    l.spray[BIRCH_LEAVES as usize] = tile::BIRCH_SPRAY;
    l.spray[ACACIA_LEAVES as usize] = tile::ACACIA_SPRAY;
    l
}

/// Из чего мир сложен сам. Доски, кирпич, брёвна и стекло остаются с ровными краями. Лёд прозрачный — тоже
const NATURAL: [Id; 29] = [
    GRASS,
    DIRT,
    ROOTED_DIRT,
    PODZOL,
    DRY_GRASS,
    BOG_GRASS,
    SNOWY_GRASS,
    SNOW,
    MUD,
    SAND,
    RED_SAND,
    GRAVEL,
    CLAY,
    CLAY_RED,
    CLAY_ORANGE,
    CLAY_PALE,
    STONE,
    MOSSY_STONE,
    LIMESTONE,
    GRANITE,
    SLATE,
    BASALT,
    BEDROCK,
    COAL_ORE,
    COPPER_ORE,
    IRON_ORE,
    GOLD_ORE,
    ABYSS_ORE,
    DIAMOND_ORE,
];

const PEBBLES: [&[[u8; 6]]; 3] = [
    &[[3, 0, 5, 8, 2, 9], [10, 0, 9, 13, 1, 12]],
    &[[6, 0, 7, 12, 3, 12], [3, 0, 3, 6, 1, 5], [10, 0, 4, 13, 1, 6]],
    &[[7, 0, 4, 11, 2, 9]],
];

/// Чья это модель: от этого зависят покачивание и пламя
struct Whose<'a> {
    plant: bool,
    top: bool,
    home: &'a Home,
}
impl Default for Whose<'_> {
    fn default() -> Self {
        static NONE: LazyLock<Home> = LazyLock::new(Home::default);
        Self { plant: false, top: false, home: &NONE }
    }
}

const EPS: f64 = 1e-8;

/// Режет грани коробок по краям соседних и выбрасывает куски, которые закрыты другой коробкой
fn parts(model: &[ModelBox], whose: &Whose) -> Vec<Part> {
    model
        .iter()
        .enumerate()
        .map(|(n, entry)| {
            let others: Vec<[f64; 6]> = model
                .iter()
                .enumerate()
                .filter(|&(m, other)| m != n && other.motion == entry.motion)
                .map(|(_, other)| other.bounds.map(|v| v / 16.0))
                .collect();
            let mut pieces = Vec::new();
            for f in 0..6 {
                side(entry, &others, f, whose, &mut pieces);
            }
            Part { motion: entry.motion, pieces }
        })
        .collect()
}

fn side(entry: &ModelBox, others: &[[f64; 6]], f: usize, whose: &Whose, out: &mut Vec<Piece>) {
    let face = &FACES[f];
    let bounds = entry.bounds.map(|v| v / 16.0);
    let (axis, forward) = (f / 2, f % 2 == 1);
    let plane = bounds[if forward { axis + 3 } else { axis }];
    let tangent = [[1, 2], [0, 2], [0, 1]][axis];
    let ranges = tangent.map(|a| [bounds[a], bounds[a + 3]]);
    let beside = |b: &&[f64; 6]| plane >= b[axis] - EPS && plane <= b[axis + 3] + EPS;
    let cuts = [0, 1].map(|t| {
        let (a, [lo, hi]) = (tangent[t], ranges[t]);
        let mut list = vec![lo, hi];
        list.extend(
            others.iter().filter(beside).flat_map(|b| [b[a], b[a + 3]]).filter(|&edge| edge > lo + EPS && edge < hi - EPS),
        );
        list.sort_by(f64::total_cmp);
        list
    });
    let mut hidden = 0;
    if entry.motion == 0 && if forward { bounds[axis + 3] == 1.0 } else { bounds[axis] == 0.0 } {
        // Полублок закрывает грань, если она вся в его половине или прижата к нему сверху или снизу
        let half = |up: bool| {
            tangent.iter().zip(ranges).all(|(&a, [lo, hi])| a != 1 || if up { lo >= 0.5 } else { hi <= 0.5 })
                && (axis != 1 || up != forward)
        };
        hidden = OPAQUE | (u8::from(half(false)) * SLAB) | (u8::from(half(true)) * SLAB_UP);
    }
    for a in cuts[0].windows(2) {
        for b in cuts[1].windows(2) {
            let ([lo0, hi0], [lo1, hi1]) = ([a[0], a[1]], [b[0], b[1]]);
            if hi0 - lo0 < EPS || hi1 - lo1 < EPS {
                continue;
            }
            let mid = [(lo0 + hi0) / 2.0, (lo1 + hi1) / 2.0];
            let inside = |b: &[f64; 6]| (0..2).all(|t| mid[t] > b[tangent[t]] + EPS && mid[t] < b[tangent[t] + 3] - EPS);
            if others.iter().filter(beside).any(inside) {
                continue;
            }
            let mut quad = Quad { tile: entry.tiles[f], side: f as u8, ao: [3; 4], ..Quad::default() };
            let mut place = [[0.0; 3]; 4];
            for (k, c) in face.corners.iter().enumerate() {
                let mut local = [0.0; 3];
                local[axis] = plane;
                local[tangent[0]] = if c.at[tangent[0]] == 1 { hi0 } else { lo0 };
                local[tangent[1]] = if c.at[tangent[1]] == 1 { hi1 } else { lo1 };
                quad.uv[k] = uv(entry, &bounds, f, c.uv, local);
                let sway = if whose.plant {
                    local[1].max(0.0) * 0.13
                } else if whose.top {
                    0.04
                } else {
                    0.0
                };
                let flame = if whose.home.torch && entry.motion == 2 { local[1] - 0.86 } else { 0.0 };
                quad.aux[k] = [sway as f32, flame as f32];
                place[k] = local;
            }
            out.push(Piece { quad, local: place, hidden });
        }
    }
}

/// Место вершины на плитке. При разрезании грани рисунок продолжается: один тексель — 1/16 блока
fn uv(entry: &ModelBox, bounds: &[f64; 6], f: usize, corner: [u8; 2], local: [f64; 3]) -> [f32; 2] {
    if !entry.farm_uv && entry.block_uv.is_none() {
        return corner.map(|t| if t == 1 { 0.99 } else { 0.01 });
    }
    let axes = [if f / 2 == 0 { 2 } else { 0 }, if f / 2 == 1 { 2 } else { 1 }];
    let shift = axes.map(|a| {
        let mid = (bounds[a] + bounds[a + 3]) * 0.5;
        match entry.block_uv {
            // Брусок чуть сжат к своей середине, чтобы на ребро не попала соседняя точка
            Some(from) => (local[a] - mid) * 0.995 + mid + from[a] / 16.0 - 0.5,
            None => local[a] - mid,
        }
    });
    let place = |v: f64| (0.5 + v).clamp(0.01, 0.99) as f32;
    [place(if f == 1 || f == 4 { -shift[0] } else { shift[0] }), place(if f == 3 { -shift[1] } else { shift[1] })]
}
