//! Земля новых миров: климат → биом, рельеф, деревья, растения и дикие грядки у воды.
//! Старые миры сюда не заходят: у них свой столбец в generator.rs.

use std::cell::RefCell;
use std::collections::HashMap;

use super::biomes::*;
use super::generator::Noises;
use super::trees::Wood;
use super::{Blocks, Column};
use crate::blocks::{self as b, Id, tables};
use crate::config::{DEPTH, HEIGHT, SEA_LEVEL};
use crate::math::{Mulberry32, Perlin2, clamp, hash2, round, smoothstep};

const SEA: f64 = SEA_LEVEL as f64;
/// Климат: пояса от мороза к жаре
pub(super) const COLD: f64 = -0.195;
pub(super) const HOT: f64 = 0.19;

/// Биом по климату: в каждом поясе — от сухого к влажному
pub(super) fn climate(temp: f64, moist: f64) -> u8 {
    if temp < COLD {
        if moist < 0.02 { SNOW } else { SNOW_FOREST }
    } else if temp < -0.08 {
        if moist < -0.05 { PLAINS } else { TAIGA }
    } else if temp < 0.085 {
        match moist {
            m if m < -0.1 => PLAINS,
            m if m < -0.01 => MEADOW,
            m if m < 0.075 => BIRCH,
            m if m < 0.2 => FOREST,
            _ => SWAMP,
        }
    } else if temp < HOT {
        match moist {
            m if m < 0.05 => SAVANNA,
            m if m < 0.2 => FOREST,
            _ => SWAMP,
        }
    } else {
        match moist {
            m if m < -0.07 => RED_DESERT,
            m if m < 0.08 => DESERT,
            _ => SAVANNA,
        }
    }
}

/// Столбцы земли, на которой растут растения: прежней или новой
pub type Ground<'a> = &'a dyn Fn(i32, i32) -> Column;

/// Что растёт в столбце крупного
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Plant {
    Cactus,
    Tree(Wood),
}

/// Деревья биома: доля столбцов, порода и примесь другой породы
fn woods(kind: u8) -> Option<(f64, Plant, Option<(Plant, f64)>)> {
    use Plant::{Cactus, Tree};
    use Wood::*;
    Some(match kind {
        PLAINS => (0.005, Tree(Oak), None),
        MEADOW => (0.002, Tree(Oak), Some((Tree(Birch), 0.4))),
        FOREST => (0.042, Tree(Oak), Some((Tree(Birch), 0.12))),
        BIRCH => (0.042, Tree(Birch), Some((Tree(Oak), 0.06))),
        TAIGA => (0.034, Tree(Spruce), None),
        SNOW_FOREST => (0.03, Tree(Snowy), None),
        SNOW => (0.0015, Tree(Snowy), None),
        SWAMP => (0.009, Tree(Willow), None),
        SAVANNA => (0.006, Tree(Acacia), None),
        DESERT => (0.008, Cactus, None),
        RED_DESERT => (0.004, Cactus, None),
        HILLS => (0.012, Tree(Spruce), Some((Tree(Oak), 0.3))),
        SNOW_HILLS => (0.009, Tree(Snowy), None),
        _ => return None,
    })
}

/// Цветок своей поляны — выбирается отдельно
const BLOOM: Id = 0;

/// Что растёт на земле биома: накопленная доля столбцов и растение
fn flora(kind: u8) -> &'static [(f64, Id)] {
    use b::{BUSH, DEAD_BUSH, FERN, FLY_AGARIC, STEPPE_GRASS, TALL_GRASS};
    match kind {
        PLAINS => &[(0.085, TALL_GRASS), (0.11, BLOOM)],
        MEADOW => &[(0.12, TALL_GRASS), (0.32, BLOOM)],
        FOREST => &[(0.06, TALL_GRASS), (0.085, FERN), (0.1, BUSH), (0.103, FLY_AGARIC)],
        BIRCH => &[(0.07, TALL_GRASS), (0.095, BLOOM), (0.103, BUSH), (0.108, FLY_AGARIC)],
        TAIGA => &[(0.06, FERN), (0.075, BUSH), (0.083, FLY_AGARIC)],
        SNOW | SNOW_FOREST => &[(0.004, DEAD_BUSH)],
        SWAMP => &[(0.06, TALL_GRASS), (0.08, FERN), (0.09, FLY_AGARIC)],
        SAVANNA => &[(0.2, STEPPE_GRASS), (0.204, DEAD_BUSH)],
        DESERT => &[(0.007, DEAD_BUSH)],
        RED_DESERT => &[(0.015, DEAD_BUSH)],
        HILLS => &[(0.05, TALL_GRASS), (0.065, BLOOM)],
        _ => &[],
    }
}

fn blooms(kind: u8) -> &'static [Id] {
    use b::{CORNFLOWER, DAISY, LAVENDER, POPPY, SUNFLOWER, TULIP};
    match kind {
        MEADOW => &[DAISY, POPPY, CORNFLOWER, SUNFLOWER, LAVENDER, TULIP],
        BIRCH => &[DAISY, TULIP, CORNFLOWER],
        HILLS => &[LAVENDER, DAISY],
        _ => &[DAISY, POPPY, CORNFLOWER, SUNFLOWER],
    }
}

/// Прослойки красных гор снизу вверх
const LAYERS: [Id; 18] = {
    const R: Id = b::CLAY_RED;
    const O: Id = b::CLAY_ORANGE;
    const P: Id = b::CLAY_PALE;
    [O, O, R, R, O, P, O, R, R, R, O, O, P, P, O, R, O, O]
};

/// Дикие грядки: земля с корнями у самой воды. Мир поделён на клетки, в клетке — не больше одной
const PLOT_CELL: i32 = 12;
const PLOT_CHANCE: f64 = 0.6;
const PLOT_TRIES: i32 = 5;
const PLOT_WATER: i32 = 5;
const PLOT_CROPS: f64 = 0.62;
const ROUND: [(i32, i32); 8] = [(1, 0), (1, 1), (0, 1), (-1, 1), (-1, 0), (-1, -1), (0, -1), (1, -1)];

/// Спелые культуры: холоднее — картофель, жарче — помидоры
fn crops(temp: f64) -> [Id; 3] {
    use b::{CROP_CARROT_4 as CARROT, CROP_POTATO_4 as POTATO, CROP_TOMATO_5 as TOMATO};
    if temp < -0.08 {
        [POTATO, POTATO, CARROT]
    } else if temp < 0.085 {
        [CARROT, POTATO, TOMATO]
    } else {
        [TOMATO, TOMATO, CARROT]
    }
}

/// Грядка: середина, уровень, квадраты полуосей и что растёт
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plot {
    pub x: i32,
    pub z: i32,
    pub h: i32,
    pub water: i32,
    a: f64,
    b: f64,
    pub crop: Id,
}

pub struct LandGen {
    seed: i32,
    sea: i32,
    offset: i32,
    /// Болотные озерца, столовые горы, песчаные берега
    shape: Perlin2,
    /// Рваные границы, пятна на земле
    edge: Perlin2,
    plots: RefCell<HashMap<(i32, i32), Option<Plot>>>,
}

impl LandGen {
    /// rand — продолжение последовательности генератора: прежние шумы уже созданы
    pub fn new(seed: i32, sea: i32, offset: i32, rand: &mut Mulberry32) -> Self {
        Self { seed, sea, offset, shape: Perlin2::new(rand), edge: Perlin2::new(rand), plots: RefCell::default() }
    }

    pub fn column(&self, n: &Noises, xi: i32, zi: i32) -> Column {
        let (x, z) = (f64::from(xi), f64::from(zi));
        let cont = n.cont.fbm(x / 260.0 + 0.5, z / 260.0 + 0.5, 4) + 0.15; // меньше 0 — море
        let land = clamp(cont * 5.0, 0.0, 1.0);
        // Климат берём чуть в стороне, каждый раз по-разному: границы биомов извилистые, без прямых отрезков
        let u = x + self.shape.at(x / 130.0, z / 130.0 + 70.0) * 60.0;
        let v = z + self.shape.at(x / 130.0 + 70.0, z / 130.0) * 60.0;
        let temp = n.temp.fbm(u / 300.0, v / 300.0, 2);
        let moist = n.moist.fbm(u / 280.0, v / 280.0, 2);
        // Болото — ровное, у самой воды; красная пустыня — уступами. Доли плавные: на границе нет обрыва
        let bog = smoothstep(0.15, 0.24, moist) * smoothstep(-0.13, -0.06, temp) * (1.0 - smoothstep(0.17, 0.25, temp)) * land;
        let mesa = smoothstep(0.15, 0.23, temp) * (1.0 - smoothstep(-0.11, -0.04, moist)) * land;

        let mut h = SEA + cont * 24.0 + n.hill.fbm(x / 70.0, z / 70.0, 3) * 8.0 * land;
        let hills = smoothstep(0.08, 0.3, n.mount.fbm(x / 200.0, z / 200.0, 2)) * land * (1.0 - bog) * (1.0 - mesa);
        if hills > 0.0 {
            let ridge = 1.0 - (n.ridge.fbm(x / 90.0, z / 90.0, 3).abs() * 2.5).min(1.0);
            h += hills * (5.0 + ridge * ridge * 20.0);
        }
        // Озёра — в низинах, с пологими берегами
        let pool = smoothstep(0.24, 0.4, self.shape.fbm(x / 62.0 + 30.0, z / 62.0, 2))
            * land
            * (1.0 - mesa)
            * (1.0 - smoothstep(6.0, 11.0, h - SEA));
        if pool > 0.0 {
            h += (SEA - 3.5 - h) * pool;
        }
        if bog > 0.0 {
            h += (SEA + 0.5 + self.shape.fbm(x / 24.0, z / 24.0, 2) * 5.0 - h) * bog;
        }
        if mesa > 0.0 {
            let p = self.shape.fbm(x / 80.0, z / 80.0, 2);
            h += mesa * (smoothstep(0.03, 0.07, p) * 6.0 + smoothstep(0.15, 0.19, p) * 6.0 + smoothstep(0.27, 0.31, p) * 5.0);
        }
        let h = clamp(h.floor(), 3.0, f64::from(HEIGHT as i32 - DEPTH - 10)) as i32;

        // Граница биомов рваная: климат чуть дрожит от места к месту
        let spots = self.edge.at(x / 8.0, z / 8.0);
        let shake = spots * 0.018 + self.edge.at(x / 3.0 + 40.0, z / 3.0) * 0.012;
        let zone = climate(temp, moist);
        let near = climate(temp + shake, moist - shake);
        let cold = temp < COLD;

        let (mut biome, mut kind, mut top, mut filler) = (zone, near, b::GRASS, b::DIRT);
        let (mut depth, mut layers, mut ice) = (3, false, false);
        let sea = SEA_LEVEL;
        if h < sea {
            biome = if cont < 0.0 {
                OCEAN
            } else if bog > 0.5 {
                SWAMP
            } else {
                LAKE
            };
            kind = biome;
            ice = cold && (h > sea - 5 || spots > -0.15);
            top = if biome == SWAMP {
                b::MUD
            } else if zone == RED_DESERT {
                b::RED_SAND
            } else if h < sea - 5 || cold {
                b::GRAVEL
            } else if biome == LAKE && spots > 0.3 {
                b::CLAY
            } else {
                b::SAND
            };
            filler = top;
        } else if hills > 0.5 && h > sea + 12 {
            let bare = h > sea + 20;
            biome = if cold { SNOW_HILLS } else { HILLS };
            kind = biome;
            if cold {
                top = if bare { b::SNOW } else { b::SNOWY_GRASS };
            } else if h > sea + 27 && temp < HOT {
                top = b::SNOW;
            } else if bare {
                top = b::STONE;
            } else if temp >= HOT {
                top = b::DRY_GRASS;
            }
            if bare {
                filler = b::STONE;
            }
        } else if h <= sea + 1
            && cont < 0.1
            && !cold
            && zone != SWAMP
            && zone != RED_DESERT
            && self.shape.at(x / 95.0, z / 95.0) > -0.1
        {
            biome = BEACH;
            kind = BEACH;
            top = b::SAND;
            filler = b::SAND;
        } else {
            match near {
                SNOW | SNOW_FOREST => top = b::SNOWY_GRASS,
                TAIGA if spots > -0.1 => top = b::PODZOL,
                SWAMP => top = if h <= sea && spots > 0.1 { b::MUD } else { b::BOG_GRASS },
                SAVANNA if h > sea + 1 || spots > 0.0 => top = b::DRY_GRASS, // у воды — зелень
                DESERT if pool < 0.2 || h > sea + 1 => {
                    // у озера — оазис
                    top = b::SAND;
                    filler = b::SAND;
                    depth = 4;
                }
                RED_DESERT => {
                    layers = true;
                    depth = 26;
                    top = if h < sea + 11 || spots > 0.35 { b::RED_SAND } else { self.layer(xi, h + self.offset, zi) };
                }
                _ => {}
            }
        }
        Column { h: h + self.offset, biome, top, filler, depth, cont, kind, layers, ice, temp }
    }

    /// Прослойка красной горы на высоте y: слои чуть волнистые
    pub fn layer(&self, x: i32, y: i32, z: i32) -> Id {
        LAYERS[((y + self.wave(x, z) + 18) % 18) as usize]
    }
    fn wave(&self, x: i32, z: i32) -> i32 {
        round(self.edge.at(f64::from(x) / 50.0, f64::from(z) / 50.0) * 2.0) as i32
    }

    /// Порода дерева в столбце, кактус или ничего
    pub fn plant_at(&self, land: Ground, x: i32, z: i32, col: &Column) -> Option<Plant> {
        if col.h < self.sea {
            return None;
        }
        let (share, wood, other) = woods(col.kind)?;
        let r = hash2(x, z, self.seed);
        if r >= share {
            return None;
        }
        let t = tables();
        if (if wood == Plant::Cactus { &t.sand_kind } else { &t.soil_kind })[col.top as usize] == 0 {
            return None;
        }
        // Стволы не стоят вплотную: из соседних побеждает меньшее число
        if ROUND.iter().any(|&(dx, dz)| hash2(x + dx, z + dz, self.seed) < r) || self.plot_at(land, x, z).is_some() {
            return None;
        }
        Some(match other {
            Some((other, part)) if hash2(x, z, self.seed ^ 0x3d1) < part => other,
            _ => wood,
        })
    }

    /// Главная порода места — для деревьев у родника
    pub fn wood_at(&self, col: &Column) -> Wood {
        match woods(col.kind) {
            Some((_, Plant::Tree(wood), _)) => wood,
            _ => Wood::Oak,
        }
    }

    /// Подходит ли место для родника: горы и лесные склоны, не у самого моря
    pub fn springy(&self, col: &Column) -> bool {
        tables().soil_kind[col.top as usize] == 1
            && match col.kind {
                HILLS | SNOW_HILLS => true,
                FOREST | BIRCH | TAIGA | SNOW_FOREST => col.h >= self.sea + 4,
                _ => false,
            }
    }

    /// Грядка, на которую попадает столбец
    pub fn plot_at(&self, land: Ground, x: i32, z: i32) -> Option<Plot> {
        let p = self.plot(land, x.div_euclid(PLOT_CELL), z.div_euclid(PLOT_CELL))?;
        let (dx, dz) = (f64::from(x - p.x), f64::from(z - p.z));
        let edge = 0.72 + hash2(x, z, self.seed ^ 0x6a3) * 0.5;
        ((dx * dx) / p.a + (dz * dz) / p.b <= edge).then_some(p)
    }

    /// Грядка клетки (i, j): середина на ровном берегу, вода в 2–5 блоках; вся грядка внутри клетки
    pub fn plot(&self, land: Ground, i: i32, j: i32) -> Option<Plot> {
        if let Some(p) = self.plots.borrow().get(&(i, j)) {
            return *p;
        }
        let p = self.make_plot(land, i, j);
        let mut plots = self.plots.borrow_mut();
        if plots.len() >= 4096 {
            plots.clear();
        }
        plots.insert((i, j), p);
        p
    }

    fn make_plot(&self, land: Ground, i: i32, j: i32) -> Option<Plot> {
        let mut rnd = Mulberry32::from_hash(hash2(i, j, self.seed ^ 0x4c0b));
        if rnd.next() >= PLOT_CHANCE {
            return None;
        }
        let soil = &tables().soil_kind;
        for _ in 0..PLOT_TRIES {
            let x = i * PLOT_CELL + 3 + rnd.below(PLOT_CELL - 6);
            let z = j * PLOT_CELL + 3 + rnd.below(PLOT_CELL - 6);
            let c = land(x, z);
            if c.h < self.sea
                || c.h > self.sea + 2
                || c.temp < COLD
                || c.kind == RED_DESERT
                || (c.kind == DESERT && c.top == b::SAND)
            {
                continue;
            }
            if soil[c.top as usize] == 0 && c.top != b::SAND {
                continue;
            }
            let water = (2..=PLOT_WATER).find(|d| {
                ROUND.iter().any(|&(dx, dz)| {
                    let w = land(x + dx * d, z + dz * d);
                    w.h < self.sea && !w.ice
                })
            });
            let Some(water) = water else { continue };
            let list = crops(c.temp);
            let (a, b) = (1.7 + rnd.next() * 1.1, 1.7 + rnd.next() * 1.1);
            return Some(Plot { x, z, h: c.h, water, a: a * a, b: b * b, crop: list[rnd.below(3) as usize] });
        }
        None
    }

    /// Всё, что растёт на готовой земле чанка. at(x, z) — столбцы (и на соседние блоки), (x0, z0) — угол.
    /// Столбцы, где `skip`, не трогает. Возвращает высоту верхнего растения
    pub fn plant<'c>(
        &self,
        land: Ground,
        data: &mut Blocks,
        (x0, z0): (i32, i32),
        at: impl Fn(i32, i32) -> &'c Column,
        skip: impl Fn(i32, i32) -> bool,
    ) -> i32 {
        let (sea, t) = (self.sea, tables());
        let mut highest = 0;
        let mut put = |data: &mut Blocks, i: usize, y: i32, id: Id| {
            data[i] = id;
            highest = highest.max(y);
        };
        for z in 0..16 {
            for x in 0..16 {
                let col = at(x, z);
                let h = col.h;
                if h >= HEIGHT as i32 - 2 || skip(x, z) {
                    continue;
                }
                let (wx, wz) = (x0 + x, z0 + z);
                let r = hash2(wx, wz, self.seed ^ 8301);
                let fresh = col.cont >= 0.0 && !col.ice;
                if h < sea {
                    // Кувшинки: тихая пресная вода, стайками
                    let i = super::block_index(x, sea + 1, z);
                    let share = if col.kind == SWAMP { 0.7 } else { 0.25 };
                    if fresh
                        && hash2(wx >> 3, wz >> 3, self.seed ^ 0x77) < share
                        && h >= sea - 4
                        && col.temp < HOT
                        && r < 0.13
                        && data[i] == b::AIR
                        && data[i - 256] == b::WATER
                    {
                        put(data, i, sea + 1, b::LILY_PAD);
                    }
                    continue;
                }
                let i = super::block_index(x, h, z);
                if data[i] != col.top {
                    continue; // тут пещера, родник или вход в шахту
                }
                let open = data[i + 256] == b::AIR;
                if let Some(plot) = self.plot_at(land, wx, wz).filter(|p| (h - p.h).abs() <= 1) {
                    data[i] = b::ROOTED_DIRT;
                    if open && hash2(wx, wz, self.seed ^ 0x2be) < PLOT_CROPS {
                        put(data, i + 256, h + 1, plot.crop);
                    }
                    continue;
                }
                let top = col.top as usize;
                if !open || data[i + 512] != b::AIR || (t.soil_kind[top] == 0 && t.sand_kind[top] == 0) {
                    continue;
                }
                // Камыш — у самой воды, зарослями
                if h == sea
                    && fresh
                    && col.temp >= COLD
                    && hash2(wx >> 2, wz >> 2, self.seed ^ 0x91) < if col.kind == SWAMP { 0.75 } else { 0.4 }
                    && r < 0.7
                    && (at(x - 1, z).h < sea || at(x + 1, z).h < sea || at(x, z - 1).h < sea || at(x, z + 1).h < sea)
                {
                    put(data, i + 256, h + 1, b::REEDS);
                    continue;
                }
                let Some(&(_, mut name)) = flora(col.kind).iter().find(|f| r < f.0) else { continue };
                if name == BLOOM {
                    // Поляны одного цвета с размытым краем
                    let list = blooms(col.kind);
                    let jump = (hash2(wz, wx, self.seed ^ 0x5f) * 4.0).floor() as i32;
                    let pick = hash2((wx + jump) >> 3, (wz - jump) >> 3, self.seed ^ 0x5f1);
                    name = list[(pick * list.len() as f64).floor() as usize];
                } else if name == b::STEPPE_GRASS && col.top == b::GRASS {
                    name = b::TALL_GRASS;
                }
                put(data, i + 256, h + 1, name);
            }
        }
        highest
    }

    /// Годится ли место для первого появления: рядом деревья и трава, вода не дальше сорока блоков
    pub fn friendly(&self, land: Ground, x: i32, z: i32, col: &Column) -> bool {
        matches!(col.biome, PLAINS | MEADOW | FOREST | BIRCH)
            && (1..=5).any(|k| ROUND.iter().any(|&(dx, dz)| land(x + dx * k * 8, z + dz * k * 8).h < self.sea))
    }
}
