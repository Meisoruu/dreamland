//! Прежняя земля в мирах, начатых до 2.3.0: где она осталась и как сменяется новой.
//!
//! Обжитое отмечено клетками 64 × 64. В них, и ещё [`Blend::still`] блоков вокруг, земля прежняя до последнего блока,
//! дальше плотность плавно переходит в новую.

use super::config::{Blend, CONFIG};
use crate::blocks as b;
use crate::hash::FastSet;
use crate::math::{Mulberry32, Perlin2, floor, smoothstep};
use crate::world::biomes::{BEACH, LAKE, OCEAN};
use crate::world::generator::Generator;
use crate::world::land::COLD;
use crate::world::places::Bounds;
use crate::world::{Column, trees};

/// Сторона клетки
pub const CELL: i32 = 64;
/// Столько блоков вокруг всего, что сделал игрок, не меняется ни один
const SAFE: i32 = 192;
/// Клеток в одну сторону, до которых ещё достаёт переход
const REACH: i32 = 3;

pub struct OldLand {
    cells: FastSet<(i32, i32)>,
    wave: Perlin2,
}

impl OldLand {
    pub fn new(cells: impl IntoIterator<Item = (i32, i32)>) -> Self {
        Self { cells: cells.into_iter().collect(), wave: Perlin2::new(&mut Mulberry32::new(0x01d)) }
    }

    /// Клетки по порядку: для сохранения и сети
    pub fn cells(&self) -> Vec<(i32, i32)> {
        let mut list: Vec<_> = self.cells.iter().copied().collect();
        list.sort_unstable();
        list
    }

    /// Блоков до ближайшей обжитой клетки, но не больше предела перехода
    fn distance(&self, x: i32, z: i32) -> f64 {
        let (ci, cj) = (x.div_euclid(CELL), z.div_euclid(CELL));
        if self.cells.contains(&(ci, cj)) {
            return 0.0;
        }
        let mut best = i32::MAX;
        for j in cj - REACH..=cj + REACH {
            for i in ci - REACH..=ci + REACH {
                let side = |v: i32, c: i32| (c * CELL - v).max(v - (c * CELL + CELL - 1)).max(0);
                let (dx, dz) = (side(x, i), side(z, j));
                let d = dx * dx + dz * dz;
                if d < best && self.cells.contains(&(i, j)) {
                    best = d;
                }
            }
        }
        if best == i32::MAX { f64::INFINITY } else { f64::from(best).sqrt() }
    }

    /// Доля новой земли: 0 — целиком прежняя, 1 — целиком новая
    pub fn weight(&self, x: i32, z: i32) -> f64 {
        const B: &Blend = &CONFIG.blend;
        let d = self.distance(x, z) - B.still;
        if d <= 0.0 {
            return 0.0;
        }
        if d >= B.width + 24.0 {
            return 1.0;
        }
        // Полоса чуть волнистая: ровный прямоугольник был бы заметен сверху
        let bend = self.wave.fbm(f64::from(x) / 48.0, f64::from(z) / 48.0, 2) * 40.0 * (d / 30.0).min(1.0);
        smoothstep(0.0, B.width, d + bend)
    }

    /// Целиком прежний чанк — вместе с каймой, откуда залезают кроны
    pub fn holds(&self, cx: i32, cz: i32) -> bool {
        const EDGE: i32 = trees::MARGIN;
        let (x, z) = (cx * 16, cz * 16);
        // Расстояние до клеток из 16 × 16 на краях чанка наибольшее, но углов мало: клетки могут стоять уступом
        (0..=4).all(|j| {
            (0..=4).all(|i| {
                let at = |k: i32| -EDGE + k * (15 + 2 * EDGE) / 4;
                self.distance(x + at(i), z + at(j)) <= CONFIG.blend.still
            })
        })
    }
}

impl OldLand {
    /// Заходит ли сооружение в чанки прежней земли
    pub fn sees(&self, o: &Bounds) -> bool {
        (o.z0 >> 4..=o.z1 >> 4).any(|cz| (o.x0 >> 4..=o.x1 >> 4).any(|cx| self.holds(cx, cz)))
    }
}

/// Прежняя земля мира вместе с прежним генератором
pub struct Past {
    pub land: OldLand,
    pub generator: Box<Generator>,
}

impl Past {
    pub fn new(generator: Generator, cells: &[(i32, i32)]) -> Self {
        Self { land: OldLand::new(cells.iter().copied()), generator: Box::new(generator) }
    }

    /// Прежний столбец на новой высоте
    pub(super) fn restyled(&self, x: i32, z: i32, h: i32) -> Column {
        let (mut col, sea) = (self.generator.column(x, z), self.generator.sea);
        let (was, now) = (col.h < sea, h < sea);
        col.h = h;
        if was != now {
            col.biome = match (now, col.cont < 0.0) {
                (true, true) => OCEAN,
                (true, false) => LAKE,
                _ => BEACH,
            };
            (col.kind, col.top, col.filler) = (col.biome, b::SAND, b::SAND);
            (col.depth, col.layers) = (3, false);
            col.ice = now && col.temp < COLD && self.generator.features.land >= 2;
        }
        col
    }
}

/// Клетки, где земля останется прежней: вокруг обжитых чанков и точки появления. Сооружения не разрезаются
pub fn settle(generator: &Generator, chunks: impl IntoIterator<Item = (i32, i32)>) -> Vec<(i32, i32)> {
    let mut cells = FastSet::default();
    let cover = |cells: &mut FastSet<(i32, i32)>, x0: i32, z0: i32, x1: i32, z1: i32| {
        for j in z0.div_euclid(CELL)..=z1.div_euclid(CELL) {
            cells.extend((x0.div_euclid(CELL)..=x1.div_euclid(CELL)).map(|i| (i, j)));
        }
    };
    let spawn = generator.spawn_point();
    let home = (floor(spawn.x) >> 4, floor(spawn.z) >> 4);
    let chunks: FastSet<(i32, i32)> = chunks.into_iter().chain([home]).collect();
    for (cx, cz) in chunks {
        let (x, z) = (cx * 16, cz * 16);
        cover(&mut cells, x - SAFE, z - SAFE, x + 15 + SAFE, z + 15 + SAFE);
    }
    // Шахта на краю тянет за собой свои клетки, а за ними может оказаться следующая
    for _ in 0..8 {
        let land = OldLand::new(cells.iter().copied());
        let mut more = Vec::new();
        for &(i, j) in &cells {
            let (x, z) = (i * CELL, j * CELL);
            let edge = [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|d| !cells.contains(&(i + d.0, j + d.1)));
            if edge {
                more.extend(generator.places_in((x - 40, z - 40), (x + CELL + 40, z + CELL + 40)));
            }
        }
        let before = cells.len();
        for o in more.iter().map(|p| &p.bounds).filter(|o| land.sees(o)) {
            cover(&mut cells, o.x0, o.z0, o.x1, o.z1);
        }
        if cells.len() == before {
            break;
        }
    }
    OldLand::new(cells).cells()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_land_gives_way_smoothly() {
        let land = OldLand::new([(0, 0), (1, 0), (0, 1)]);
        assert_eq!((land.weight(10, 10), land.weight(127 + 24, 20), land.weight(900, 0)), (0.0, 0.0, 1.0));
        for z in [-90, 0, 30, 100, 170] {
            for x in -400..400 {
                let step = (land.weight(x, z) - land.weight(x + 1, z)).abs();
                assert!(step < 0.05, "{x} {z}: {step}");
            }
        }
        for (cx, cz) in (-20..20).flat_map(|x| (-20..20).map(move |z| (x, z))).filter(|c| land.holds(c.0, c.1)) {
            for (x, z) in (-3..19).flat_map(|x| (-3..19).map(move |z| (cx * 16 + x, cz * 16 + z))) {
                assert_eq!(land.weight(x, z), 0.0, "чанк {cx} {cz}: {x} {z}");
            }
        }
    }
}
