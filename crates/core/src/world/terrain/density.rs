//! Плотность: больше нуля — земля, меньше — воздух или вода.
//!
//! `(высота − y) · жёсткость + объёмный шум · сила`. Считается в узлах сетки 4 × 8 × 4, между ними — трилинейно: по
//! сторонам складываются четыре угла, по высоте остаются отрезки прямых, и в них сразу видно, где поверхность.

use std::rc::Rc;

use super::config::{Config, SEA};
use super::router::NoiseRouter;
use super::splines::TerrainSplines;
use crate::config::{DEPTH, HEIGHT, SEA_LEVEL};
use crate::math::{clamp, exp, smoothstep};

/// Клетка сетки по сторонам и по высоте
const STEP: i32 = 4;
const RISE: usize = 8;
const LEVELS: usize = 17;
/// Углов по стороне чанка
const N: usize = 5;

/// Выше земли не бывает: над ней ещё деревья
const HIGHEST: i32 = HEIGHT as i32 - DEPTH - 8;

/// Высота уровня сетки
pub fn level(k: usize) -> f64 {
    (k * RISE) as f64
}

/// Плотность одного столбца по уровням сетки
#[derive(Clone, Copy, Debug)]
pub struct Line(pub [f32; LEVELS]);

impl Line {
    /// Ровная земля высоты `h`
    pub fn flat(h: i32) -> Self {
        Self(std::array::from_fn(|k| (f64::from(h) + 0.5 - level(k)) as f32))
    }

    /// Доля `w` этой плотности, остальное — другой
    pub fn mix(&self, other: &Self, w: f32) -> Self {
        Self(std::array::from_fn(|k| self.0[k] * w + other.0[k] * (1.0 - w)))
    }

    pub fn lower(&self, by: f32) -> Self {
        Self(self.0.map(|d| d - by))
    }

    #[inline]
    pub fn at(&self, y: i32) -> f32 {
        let (k, t) = (y as usize / RISE, (y as usize % RISE) as f32 / RISE as f32);
        self.0[k] + (self.0[k + 1] - self.0[k]) * t
    }

    /// Верхний блок земли
    pub fn top(&self) -> i32 {
        for k in (0..LEVELS - 1).rev() {
            if self.0[k] <= 0.0 && self.0[k + 1] <= 0.0 {
                continue;
            }
            let from = k * RISE;
            if let Some(y) = (from..from + RISE).rev().find(|&y| self.at(y as i32) > 0.0) {
                return (y as i32).min(HIGHEST);
            }
        }
        1
    }
}

/// Всё о месте, кроме плотности: между углами сетки меняется плавно
#[derive(Clone, Copy, Debug, Default)]
pub struct Place {
    pub continent: f64,
    /// Доля гор
    pub mountain: f64,
    pub temp: f64,
    pub moist: f64,
    /// 1 — русло, 0 — вдали от реки
    pub river: f64,
    pub pool: f64,
    pub bog: f64,
    pub mesa: f64,
    /// Высота без объёмных неровностей
    pub base: f64,
    squash: f64,
    rough: f64,
}

impl Place {
    fn mix(four: [&Self; 4], w: [f64; 4]) -> Self {
        let f = |get: fn(&Self) -> f64| (0..4).map(|i| get(four[i]) * w[i]).sum();
        Self {
            continent: f(|p| p.continent),
            mountain: f(|p| p.mountain),
            temp: f(|p| p.temp),
            moist: f(|p| p.moist),
            river: f(|p| p.river),
            pool: f(|p| p.pool),
            bog: f(|p| p.bog),
            mesa: f(|p| p.mesa),
            base: f(|p| p.base),
            squash: 0.0,
            rough: 0.0,
        }
    }
}

#[derive(Clone, Copy)]
struct Corner {
    place: Place,
    density: Line,
}

/// Углы сетки одного чанка
#[derive(Clone)]
pub struct Tile([Corner; N * N]);

/// Углы вокруг столбца чанка и их доли
fn around(x: i32, z: i32) -> ([usize; 4], [f64; 4]) {
    let (i, j) = ((x / STEP) as usize, (z / STEP) as usize);
    let (u, v) = (f64::from(x % STEP) / f64::from(STEP), f64::from(z % STEP) / f64::from(STEP));
    let a = j * N + i;
    ([a, a + 1, a + N, a + N + 1], [(1.0 - u) * (1.0 - v), u * (1.0 - v), (1.0 - u) * v, u * v])
}

fn between<'a>(x: i32, z: i32, get: impl Fn(usize) -> &'a Line) -> Line {
    let (at, w) = around(x, z);
    let four = at.map(|i| &get(i).0);
    let w = w.map(|v| v as f32);
    Line(std::array::from_fn(|k| four[0][k] * w[0] + four[1][k] * w[1] + four[2][k] * w[2] + four[3][k] * w[3]))
}

/// Шумовые пещеры одного чанка. Высоты здесь — от дна мира
pub struct Hollows([Line; N * N]);

impl Hollows {
    pub fn line(&self, x: i32, z: i32) -> Line {
        between(x, z, |i| &self.0[i])
    }
}

/// Глыба шире стольких клеток сетки остаётся: чанк видит не дальше соседнего, а решать все чанки должны одинаково
const LUMP: usize = 3;
/// С этого уровня сетки всё ниже — земля
const GROUND: usize = SEA_LEVEL as usize / RISE;
/// Углов по стороне у чанка вместе с соседними
const WIDE: usize = 3 * (N - 1) + 1;

impl Tile {
    /// Есть ли порода над пустотой
    fn hangs(&self) -> bool {
        self.0.iter().any(|c| c.density.0[GROUND..].windows(2).any(|w| w[0] <= 0.0 && w[1] > 0.0))
    }

    /// Убрать глыбы, которые ни на чём не держатся. Положительное место между углами всегда связано с положительным
    /// углом, поэтому достаточно обойти углы. `near` — соседние чанки: −1…1
    pub fn settled(&self, near: impl Fn(i32, i32) -> Rc<Tile>) -> Self {
        let mut out = self.clone();
        if !self.hangs() {
            return out;
        }
        const TALL: usize = LEVELS - GROUND;
        let around: [_; 9] = std::array::from_fn(|i| near(i as i32 % 3 - 1, i as i32 / 3 - 1));
        let part = |i: usize| ((i / (N - 1)).min(2), i - (i / (N - 1)).min(2) * (N - 1));
        let mut rock = [false; WIDE * WIDE * TALL];
        for (n, rock) in rock.iter_mut().enumerate() {
            let ((a, i), (b, j)) = (part(n % WIDE), part(n / WIDE % WIDE));
            *rock = around[b * 3 + a].0[j * N + i].density.0[GROUND + n / (WIDE * WIDE)] > 0.0;
        }
        let mut lump = Vec::new();
        for from in WIDE * WIDE..rock.len() {
            if !std::mem::take(&mut rock[from]) {
                continue;
            }
            // Обход одной глыбы; rock у пройденных углов гаснет
            lump.clear();
            lump.push(from);
            let (mut low, mut high, mut stands) = ([WIDE; 2], [0; 2], false);
            let mut next = 0;
            while let Some(&n) = lump.get(next) {
                next += 1;
                let at = [n % WIDE, n / WIDE % WIDE];
                for d in 0..2 {
                    (low[d], high[d]) = (low[d].min(at[d]), high[d].max(at[d]));
                }
                stands |= n < WIDE * WIDE;
                let mut go = |ok: bool, to: usize| {
                    if ok && std::mem::take(&mut rock[to]) {
                        lump.push(to);
                    }
                };
                go(at[0] > 0, n.wrapping_sub(1));
                go(at[0] + 1 < WIDE, n + 1);
                go(at[1] > 0, n.wrapping_sub(WIDE));
                go(at[1] + 1 < WIDE, n + WIDE);
                go(n >= WIDE * WIDE, n.wrapping_sub(WIDE * WIDE));
                go(n + WIDE * WIDE < WIDE * WIDE * TALL, n + WIDE * WIDE);
            }
            if stands || (0..2).any(|d| high[d] - low[d] > LUMP) {
                continue;
            }
            for &n in &lump {
                let (x, z) = ((n % WIDE).wrapping_sub(N - 1), (n / WIDE % WIDE).wrapping_sub(N - 1));
                if x < N && z < N {
                    out.0[z * N + x].density.0[GROUND + n / (WIDE * WIDE)] = -1.0;
                }
            }
        }
        out
    }

    /// Столбец внутри чанка: 0…15
    pub fn line(&self, x: i32, z: i32) -> Line {
        between(x, z, |i| &self.0[i].density)
    }
    pub fn place(&self, x: i32, z: i32) -> Place {
        let (at, w) = around(x, z);
        Place::mix(at.map(|i| &self.0[i].place), w)
    }
}

fn corner(cx: i32, cz: i32, i: usize) -> (f64, f64) {
    (f64::from(cx * 16 + (i % N) as i32 * STEP), f64::from(cz * 16 + (i / N) as i32 * STEP))
}

pub struct DensityField {
    cfg: &'static Config,
    splines: TerrainSplines,
}

impl DensityField {
    pub fn new(cfg: &'static Config) -> Self {
        Self { cfg, splines: TerrainSplines::new(&cfg.shape) }
    }

    pub fn tile(&self, n: &NoiseRouter, (cx, cz): (i32, i32)) -> Tile {
        Tile(std::array::from_fn(|i| {
            let (x, z) = corner(cx, cz, i);
            let place = self.place(n, x, z);
            Corner { density: self.density(n, &place, x, z), place }
        }))
    }

    pub fn hollows(&self, n: &NoiseRouter, (cx, cz): (i32, i32)) -> Hollows {
        Hollows(std::array::from_fn(|i| {
            let (x, z) = corner(cx, cz, i);
            self.hollow(n, x, z)
        }))
    }

    /// Форма места: шумы через сплайны
    pub fn place(&self, n: &NoiseRouter, x: f64, z: f64) -> Place {
        let (s, c, sp) = (&self.cfg.shape, &self.cfg.climate, &self.splines);
        let g = n.at(x, z);
        let land = smoothstep(0.0, 0.16, g.continent);

        // Климат: у воды влажнее, за хребтом суше
        let valley = 1.0 - smoothstep(s.river_bed, s.river_valley, g.river);
        let (far, wall) = n.upwind(x, z);
        let shadow = sp.mountains.at(wall) * smoothstep(0.02, 0.2, far);
        let mut mountain = sp.mountains.at(g.erosion) * land;
        let temp = g.temp;
        let moist = g.moist + c.coast * (1.0 - smoothstep(0.0, 0.22, g.continent)) + c.river * valley
            - c.shadow.1 * shadow * (1.0 - mountain)
            + 0.04 * mountain;

        // Болото — ровное, у самой воды; красная пустыня — уступами. Доли плавные: на границе нет обрыва
        let calm = 1.0 - smoothstep(0.05, 0.4, mountain);
        let bog =
            smoothstep(0.15, 0.22, moist) * smoothstep(-0.13, -0.06, temp) * (1.0 - smoothstep(0.17, 0.25, temp)) * land * calm;
        let mesa = smoothstep(0.15, 0.22, temp) * (1.0 - smoothstep(-0.11, -0.04, moist)) * land * calm;
        mountain *= (1.0 - bog) * (1.0 - mesa);

        let mut h = sp.height.at(g.continent);
        h += g.hills * s.hills.0 * 2.0 * land * (1.0 - 0.5 * mountain);
        h += sp.plateau.at(g.erosion) * smoothstep(0.08, 0.2, g.continent) * (1.0 - bog) * (1.0 - mesa);
        h += sp.peaks.at(g.ridge) * mountain;
        if mesa > 0.0 {
            let step = |a: f64, b: f64, up: f64| smoothstep(a, b, g.detail) * up;
            h += mesa * (step(0.0, 0.035, 6.0) + step(0.12, 0.155, 6.0) + step(0.24, 0.275, 5.0));
        }
        // Мир невысок: вершины сжимаются плавно, а не срезаются
        let (from, to) = s.summit;
        if h > from {
            h = to - (to - from) * exp(-(h - from) / (to - from));
        }
        // Озёра — в низинах, с пологими берегами
        let low = 1.0 - smoothstep(5.0, 10.0, h - SEA);
        let pool = smoothstep(0.24, 0.38, g.detail) * land * (1.0 - mesa) * low;
        h += (SEA - 3.5 - h) * pool;
        if bog > 0.0 {
            h += (SEA + 0.6 + (g.detail + g.hills) * 2.6 - h) * bog;
        }
        // Река всегда на уровне моря: сквозь горы — ущельем, по равнине — широкой долиной
        let wide = s.river_valley * (1.0 - 0.45 * mountain);
        let bank = 1.0 - smoothstep(s.river_bed, wide, g.river);
        let bed = 1.0 - smoothstep(s.river_bed * 0.35, s.river_bed * 1.25, g.river);
        if g.continent > -0.02 {
            let floor = SEA + 1.6;
            h += (h.min(floor) - h) * bank;
            h += ((SEA - s.river_depth).min(h) - h) * bed;
        }
        // У воды и в долинах земля ровная, скалы — выше
        let firm = bank.max(pool).max(bog);
        let tame = 1.0 - 0.85 * firm;
        Place {
            continent: g.continent,
            mountain,
            temp,
            moist,
            river: if g.continent > 0.0 { bed } else { 0.0 },
            pool,
            bog,
            mesa,
            base: h,
            squash: sp.squash.at(mountain * tame),
            rough: sp.rough.at(mountain * tame) * (1.0 - firm * 0.8),
        }
    }

    fn density(&self, n: &NoiseRouter, p: &Place, x: f64, z: f64) -> Line {
        let s = &self.cfg.shape;
        let mut out = [0.0; LEVELS];
        for (k, d) in out.iter_mut().enumerate() {
            let y = level(k);
            // Над средней высотой шум слабее: скалы нависают, но не парят отдельными глыбами
            let mut v = (p.base - y) * p.squash * if y > p.base { s.anchor } else { 1.0 };
            // Дальше шум уже ничего не решает
            if v.abs() < p.rough * 1.6 {
                let [a, b] = s.cliffs;
                let noise = n.cliffs[0].at(x / a.0, y / a.1, z / a.0) + 0.45 * n.cliffs[1].at(x / b.0, y / b.1, z / b.0);
                v += noise * p.rough * smoothstep(SEA - 6.0, SEA + 10.0, y).max(0.25);
            }
            if y > s.ceiling {
                v -= (y - s.ceiling) * 1.1;
            }
            *d = if k == 0 { 8.0 } else { v as f32 };
        }
        Line(out)
    }

    /// Шумовые пещеры: полости и длинные ходы. Больше нуля — пусто
    fn hollow(&self, n: &NoiseRouter, x: f64, z: f64) -> Line {
        let c = &self.cfg.hollows;
        let mut out = [-1.0; LEVELS];
        for (k, d) in out.iter_mut().enumerate().skip(1).take(12) {
            let y = level(k);
            let (w, t, limit) = c.rooms;
            let room = n.rooms.at(x / w, y / t, z / w) - limit;
            let (w, t, thick) = c.tunnels;
            let [a, b] = [0, 1].map(|i| n.tunnels[i].at(x / w, y / t, z / w));
            let way = thick - (a * a + b * b).sqrt();
            *d = clamp(room.max(way), -1.0, 1.0) as f32;
        }
        Line(out)
    }
}
