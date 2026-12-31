//! Сооружения: родники и заброшенные шахты.
//! Мир поделён на клетки (у каждого вида своя сетка, размер кратен 16 — чанк целиком в одной клетке). По хэшу seed
//! и координат клетки решается, есть ли в ней сооружение и где. План — список блоков с режимом записи — считается
//! только из column() и хэшей и целиком лежит внутри своей клетки вместе с кронами деревьев. Поэтому чанк
//! накладывает свою часть плана без соседей.

use std::collections::{HashMap, HashSet};

use super::Column;
use super::biomes::{FOREST, HILLS, SNOW_HILLS};
use super::block_index;
use super::generator::{Generator, crown_corner_chance, crown_radius, crown_style};
use super::trees::Wood;
use crate::blocks::{self as b, Id, tables};
use crate::config::{HEIGHT, features};
use crate::math::{Mulberry32, hash2, hypot};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Place {
    Spring,
    Mine,
}

impl Place {
    pub fn cell(self) -> i32 {
        match self {
            Place::Spring => features::spring::CELL,
            Place::Mine => features::mine::CELL,
        }
    }
}

/// Режимы записи блока плана: что он может заменить в чанке
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Mode {
    /// Что угодно
    Always,
    /// Только воздух (листва)
    IntoAir,
    /// Воздух или листву (ствол дерева)
    Trunk,
    /// Воздух, воду, песок и гравий — заделать дыру: пол, дно и края водоёма
    Fill,
    /// Только песок и гравий (потолок шахты: сыпучее не должно падать на голову)
    Firm,
    /// Только камень (уголь и мох в стенах)
    InStone,
}

impl Mode {
    pub fn replaces(self, was: Id) -> bool {
        // Породы пещер с номерами от 256 всегда считались здесь камнем: иначе изменились бы старые миры
        let was = if was > 255 && was < b::ROOTED_DIRT { b::STONE } else { was };
        let leaf = || tables().leaf_kind[was as usize] != 0;
        match self {
            Mode::Always => true,
            Mode::IntoAir => was == b::AIR,
            Mode::Trunk => was == b::AIR || leaf(),
            Mode::Fill => was == b::AIR || b::is_water(was) || b::falls(was),
            Mode::Firm => b::falls(was),
            Mode::InStone => was == b::STONE,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bounds {
    pub x0: i32,
    pub y0: i32,
    pub z0: i32,
    pub x1: i32,
    pub y1: i32,
    pub z1: i32,
}

impl Bounds {
    /// Расстояние от точки до коробки по горизонтали
    pub fn distance(&self, x: f64, z: f64) -> f64 {
        let gap = |a: i32, v: f64, b: i32| (f64::from(a) - v).max(0.0).max(v - f64::from(b));
        hypot(&[gap(self.x0, x, self.x1), gap(self.z0, z, self.z1)])
    }
    fn touches(&self, o: &Bounds, pad: i32) -> bool {
        self.x0 - pad <= o.x1
            && self.x1 + pad >= o.x0
            && self.y0 - pad <= o.y1
            && self.y1 + pad >= o.y0
            && self.z0 - pad <= o.z1
            && self.z1 + pad >= o.z0
    }
    fn union(list: &[Bounds]) -> Bounds {
        list.iter().skip(1).fold(list[0], |u, b| Bounds {
            x0: u.x0.min(b.x0),
            y0: u.y0.min(b.y0),
            z0: u.z0.min(b.z0),
            x1: u.x1.max(b.x1),
            y1: u.y1.max(b.y1),
            z1: u.z1.max(b.z1),
        })
    }
}

/// Блок плана внутри чанка: индекс, номер, режим
pub type Patch = (u16, Id, Mode);

/// Часть плана в одном чанке и высота её верхнего блока
#[derive(Default)]
pub struct Part {
    pub list: Vec<Patch>,
    pub top: i32,
}

pub struct Plan {
    pub kind: Place,
    /// Родник — середина водоёма на уровне воды, шахта — клетка пола у входа
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub bounds: Bounds,
    /// Прямоугольники (x0, z0, x1, z1), где обычные деревья не растут
    zones: Vec<[i32; 4]>,
    parts: Vec<Bounds>,
    pub chunks: HashMap<(i32, i32), Part>,
    /// Проходы шахты: ветви деревьев сюда не лезут
    clearance: HashSet<(i32, i32)>,
    /// Клетки прохода шахты: над полом три блока свободно
    pub walk: Vec<(i32, i32)>,
    /// Середина подземного родника шахты
    pub pool: Option<(i32, i32, i32)>,
    pub tunnel: Tunnel,
}

/// Главный туннель шахты: куда идёт и от какого до какого шага под землёй
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Tunnel {
    pub dir: (i32, i32),
    pub frame: i32,
    pub end: i32,
}

impl Plan {
    pub fn keeps_clear(&self, x: i32, z: i32) -> bool {
        self.zones.iter().any(|r| x >= r[0] && x <= r[2] && z >= r[1] && z <= r[3])
    }
    /// Не залезет ли ветка в проход шахты
    pub fn blocks_branch(&self, x: i32, y: i32, z: i32) -> bool {
        y <= self.y + 3 && y > self.y && self.clearance.contains(&(x, z))
    }
}

/// Блоки сооружения по порядку: позже записанный побеждает
#[derive(Default)]
struct PlanBlocks(Vec<(i32, i32, i32, Id, Mode)>);

impl PlanBlocks {
    fn put(&mut self, x: i32, y: i32, z: i32, id: Id, mode: Mode) {
        // Коренную породу (y = 0) не трогаем
        if y >= 1 && y < HEIGHT as i32 {
            self.0.push((x, y, z, id, mode));
        }
    }
    fn by_chunk(self) -> HashMap<(i32, i32), Part> {
        let mut groups: HashMap<(i32, i32), Part> = HashMap::new();
        for (x, y, z, id, mode) in self.0 {
            let g = groups.entry((x >> 4, z >> 4)).or_default();
            g.list.push((block_index(x & 15, y, z & 15) as u16, id, mode));
            if id != b::AIR {
                g.top = g.top.max(y);
            }
        }
        groups
    }
}

/// Соли хэшей: у каждого решения своя последовательность
const SALT_SPRING: i32 = 0x5b1a3;
const SALT_MINE: i32 = 0x3e77d;
const SALT_COAL: i32 = 0x1c0a1;
const SALT_MOSS: i32 = 0x6d055;

/// Столбцы для расчёта одного плана: column() не меняется, поэтому кэш только на время расчёта
struct Columns<'g> {
    g: &'g Generator,
    cache: HashMap<(i32, i32), Column>,
}

impl Columns<'_> {
    fn at(&mut self, x: i32, z: i32) -> Column {
        *self.cache.entry((x, z)).or_insert_with(|| self.g.column(x, z))
    }
}

/// Компактное дерево для площадки родника с ограниченным размером
fn plan_tree(out: &mut PlanBlocks, x: i32, base: i32, z: i32, seed: i32, (log, leaf): (Id, Id)) {
    let top = base + 3 + (hash2(x, z, seed ^ 0x2c1b) * 3.0).floor() as i32;
    let style = crown_style(x, z, seed);
    for y in base..=top {
        out.put(x, y, z, log, Mode::Trunk);
    }
    for y in top - 2..=top + 1 {
        let rad = crown_radius(style, y - top);
        for dz in -rad..=rad {
            for dx in -rad..=rad {
                if crown_gap(x, y, z, dx, dz, rad, top, style, seed) {
                    continue;
                }
                out.put(x + dx, y, z + dz, leaf, Mode::IntoAir);
            }
        }
    }
}

/// Пустой ли угол слоя кроны
pub fn crown_gap(x: i32, y: i32, z: i32, dx: i32, dz: i32, rad: i32, top: i32, style: i32, seed: i32) -> bool {
    dx.abs() == rad
        && dz.abs() == rad
        && if rad == 1 { y == top + 1 } else { hash2(x + dx * 7 + y, z + dz * 13, seed) < crown_corner_chance(style) }
}

impl Generator {
    pub(super) fn make_plan(&self, kind: Place, ci: i32, cj: i32) -> Option<Plan> {
        match kind {
            Place::Spring => self.spring_plan(ci, cj),
            Place::Mine => self.mine_plan(ci, cj),
        }
    }

    /// Случайные числа клетки: одни и те же при каждом расчёте плана
    fn cell_random(&self, ci: i32, cj: i32, salt: i32) -> Mulberry32 {
        Mulberry32::from_hash(hash2(ci, cj, self.seed ^ salt))
    }

    fn columns(&self) -> Columns<'_> {
        Columns { g: self, cache: HashMap::new() }
    }

    /// Задевает ли коробка какую-нибудь шахту (родники обходят шахты; шахты от родников не зависят)
    fn hits_mine(&self, o: &Bounds) -> bool {
        let s = features::mine::CELL;
        ((o.z0 - 2).div_euclid(s)..=(o.z1 + 2).div_euclid(s))
            .any(|cj| ((o.x0 - 2).div_euclid(s)..=(o.x1 + 2).div_euclid(s)).any(|ci| self.mine_near(ci, cj, o)))
    }
    fn mine_near(&self, ci: i32, cj: i32, o: &Bounds) -> bool {
        self.plan(Place::Mine, ci, cj).is_some_and(|m| m.parts.iter().any(|p| p.touches(o, 2)))
    }

    /// Родник: ровная площадка на холме или лесном склоне, водоём родниковой воды в каменном с мхом крае, кольцо
    /// травы и несколько деревьев. Вода — на уровне самого низкого столбца площадки, всё выше срезано.
    fn spring_plan(&self, ci: i32, cj: i32) -> Option<Plan> {
        use features::spring as f;
        let (s, ox, oz) = (f::CELL, ci * f::CELL, cj * f::CELL);
        let mut rnd = self.cell_random(ci, cj, SALT_SPRING);
        if rnd.next() >= f::CHANCE {
            return None;
        }
        let mut col = self.columns();
        let sp = self.spawn_point();
        let soil = &tables().soil_kind;
        const E: i32 = 5; // от водоёма до края коробки: край 1 + трава 2 + кроны деревьев 2
        'tries: for _ in 0..f::TRIES {
            let (a, bb) = (rnd.range(f::SIZE), rnd.range(f::SIZE));
            let depth = rnd.range(f::DEPTH);
            let n_trees = rnd.range(f::TREES) as usize;
            let px = ox + E + rnd.below(s - 2 * E - a + 1);
            let pz = oz + E + rnd.below(s - 2 * E - bb + 1);
            let (mx, mz) = (px + (a >> 1), pz + (bb >> 1));
            let c = col.at(mx, mz);
            let fits = match &self.ground {
                Some(ground) => ground.springy(&c),
                None => c.top == b::GRASS && (c.biome == HILLS || (c.biome == FOREST && c.h >= self.sea + 4)),
            };
            if !fits || hypot(&[f64::from(mx) - sp.x, f64::from(mz) - sp.z]) < features::SPAWN_CLEAR {
                continue;
            }

            // Площадка ровная и вся под травой (не песок, не камень вершин, не у самой воды)
            let (qx, qz, qw, qd) = (px - 3, pz - 3, a + 6, bb + 6);
            let cell = |i: i32| (qx + i % qw, qz + i / qw);
            let mut hs = vec![0; (qw * qd) as usize];
            let (mut lo, mut hi) = (255, 0);
            for i in 0..qw * qd {
                let (x, z) = cell(i);
                let cc = col.at(x, z);
                let turf = if self.ground.is_some() { soil[cc.top as usize] != 0 } else { cc.top == b::GRASS };
                hs[i as usize] = cc.h;
                lo = lo.min(cc.h);
                hi = hi.max(cc.h);
                if !turf || cc.h < self.sea + 2 || hi - lo > f::MAX_SLOPE {
                    continue 'tries;
                }
            }
            if let Some(caves) = &self.caves
                && (0..qw * qd).any(|i| caves.opening(self, cell(i).0, cell(i).1))
            {
                continue;
            }
            let w = lo; // уровень воды (верхний блок воды)
            // Коробка: площадка и кроны (±2); снизу — дно, сверху — кроны деревьев (и подавленных обычных)
            let bounds = Bounds { x0: qx - 2, y0: w - depth, z0: qz - 2, x1: qx + qw + 1, y1: hi + 7, z1: qz + qd + 1 };
            if bounds.distance(sp.x, sp.z) < features::SPAWN_CLEAR || self.hits_mine(&bounds) {
                continue;
            }

            let mut out = PlanBlocks::default();
            let corners = a >= 4 && bb >= 4; // у большого водоёма углы — край: он круглее
            let ring = |x: i32, z: i32| (px - x).max(x - (px + a - 1)).max(pz - z).max(z - (pz + bb - 1)).max(0);
            let is_corner = |x: i32, z: i32| corners && (x == px || x == px + a - 1) && (z == pz || z == pz + bb - 1);
            // 1) срезать землю над уровнем воды
            for i in 0..qw * qd {
                let (x, z) = cell(i);
                for y in w + 1..=hs[i as usize] {
                    out.put(x, y, z, b::AIR, Mode::Always);
                }
            }
            // 2) вода, край из камня и мшистого камня, трава; дно и края — водонепроницаемые
            for i in 0..qw * qd {
                let (x, z) = cell(i);
                let d = ring(x, z);
                if d == 0 && !is_corner(x, z) {
                    // Полная глубина — только внутри, у края водоёма 1 блок (выбраться без прыжка)
                    let inner = x > px && x < px + a - 1 && z > pz && z < pz + bb - 1;
                    let dd = if inner { depth } else { 1 };
                    for y in w - dd + 1..=w {
                        out.put(x, y, z, b::SPRING_WATER, Mode::Always);
                    }
                    out.put(x, w - dd, z, b::STONE, Mode::Fill);
                } else if d <= 1 {
                    let moss = hash2(x, z, self.seed ^ SALT_MOSS) < 0.55;
                    out.put(x, w, z, if moss { b::MOSSY_STONE } else { b::STONE }, Mode::Always);
                    for y in w - depth..w {
                        out.put(x, y, z, b::STONE, Mode::Fill);
                    }
                } else {
                    out.put(x, w, z, if self.ground.is_some() { col.at(x, z).top } else { b::GRASS }, Mode::Always);
                    out.put(x, w - 1, z, b::DIRT, Mode::Fill);
                }
            }
            // 3) деревья на внешнем кольце травы (не теснее 3 блоков друг к другу)
            let mut spots = Vec::new();
            for i in 0..qw * qd {
                let (x, z) = cell(i);
                match ring(x, z) {
                    3 => spots.push((x, z, rnd.next())),
                    d if d >= 2 => spots.push((x, z, 1.0 + rnd.next())),
                    _ => {}
                }
            }
            spots.sort_by(|p, q| p.2.total_cmp(&q.2)); // сначала внешнее кольцо, в случайном порядке
            let mut trees: Vec<(i32, i32)> = Vec::new();
            for (x, z, _) in spots {
                if trees.len() >= n_trees {
                    break;
                }
                if !trees.iter().any(|t| (t.0 - x).abs().max((t.1 - z).abs()) < 3) {
                    trees.push((x, z));
                }
            }
            // Деревья — той же породы, что вокруг
            let wood = self.ground.as_ref().map_or(Wood::Oak, |g| g.wood_at(&c)).blocks();
            for (x, z) in trees {
                plan_tree(&mut out, x, w + 1, z, self.seed, wood);
            }
            return Some(Plan {
                kind: Place::Spring,
                x: mx,
                y: w,
                z: mz,
                bounds,
                zones: vec![[qx, qz, qx + qw - 1, qz + qd - 1]],
                parts: vec![bounds],
                chunks: out.by_chunk(),
                clearance: HashSet::new(),
                walk: Vec::new(),
                pool: None,
                tunnel: Tunnel::default(),
            });
        }
        None
    }

    /// Заброшенная шахта: вход в склон холма (рама из брёвен и досок), прямой туннель 3×3 в гору с креплениями,
    /// 1–2 ответвления, иногда камера с подземным родником в конце. Пол — на уровне земли у входа.
    fn mine_plan(&self, ci: i32, cj: i32) -> Option<Plan> {
        use features::mine as f;
        let (s, ox, oz) = (f::CELL, ci * f::CELL, cj * f::CELL);
        let mut rnd = self.cell_random(ci, cj, SALT_MINE);
        if rnd.next() >= f::CHANCE {
            return None;
        }
        let mut col = self.columns();
        let sp = self.spawn_point();
        for _ in 0..f::TRIES {
            let (px, pz) = (ox + 8 + rnd.below(s - 16), oz + 8 + rnd.below(s - 16));
            let dir = rnd.below(4);
            let c = col.at(px, pz);
            if (c.biome != HILLS && c.biome != SNOW_HILLS)
                || c.h <= self.sea + 12
                || hypot(&[f64::from(px) - sp.x, f64::from(pz) - sp.z]) < features::SPAWN_CLEAR
            {
                continue;
            }
            for q in 0..4 {
                let site = Site { px, pz, floor: c.h, dir: ((dir + q) & 3) as usize, ox, oz };
                let plan = self.try_mine(&mut rnd, &mut col, &site);
                if plan.is_some() {
                    return plan;
                }
            }
        }
        None
    }
}

/// Место шахты: вход, высота пола, направление в гору, угол клетки
struct Site {
    px: i32,
    pz: i32,
    floor: i32,
    dir: usize,
    ox: i32,
    oz: i32,
}

impl Site {
    /// Вперёд (в гору) и вбок
    fn axes(&self) -> (i32, i32, i32, i32) {
        // Направления туннеля: +X, +Z, −X, −Z
        let (fx, fz) = [(1, 0), (0, 1), (-1, 0), (0, -1)][self.dir];
        (fx, fz, -fz, fx)
    }
    /// Срез k — поперёк туннеля на расстоянии k от входа, j — поперёк
    fn at(&self, k: i32, j: i32) -> (i32, i32) {
        let (fx, fz, rx, rz) = self.axes();
        (self.px + k * fx + j * rx, self.pz + k * fz + j * rz)
    }
    fn in_cell(&self, k: i32, j: i32, pad: i32) -> bool {
        let ((x, z), s) = (self.at(k, j), features::mine::CELL);
        x >= self.ox + pad && x < self.ox + s - pad && z >= self.oz + pad && z < self.oz + s - pad
    }
    fn rect_in(&self, k0: i32, k1: i32, j0: i32, j1: i32, pad: i32) -> bool {
        self.in_cell(k0, j0, pad) && self.in_cell(k0, j1, pad) && self.in_cell(k1, j0, pad) && self.in_cell(k1, j1, pad)
    }
    /// Прямоугольник срезов в мире
    fn bounds(&self, k0: i32, k1: i32, j0: i32, j1: i32, y0: i32, y1: i32) -> Bounds {
        let ((xa, za), (xb, zb)) = (self.at(k0, j0), self.at(k1, j1));
        Bounds { x0: xa.min(xb), y0, z0: za.min(zb), x1: xa.max(xb), y1, z1: za.max(zb) }
    }
}

struct Branch {
    kb: i32,
    s: i32,
    end: i32,
}

impl Generator {
    /// Шахта от входа в сторону dir — или ничего, если склон не подходит.
    /// j: −1…1 — проход, ±2 — стены. Ответвление — вбок от главного туннеля на срезе kb, его срезы m = 2…
    fn try_mine(&self, rnd: &mut Mulberry32, col: &mut Columns, site: &Site) -> Option<Plan> {
        use features::mine as f;
        let sp = self.spawn_point();
        let yf = site.floor;
        // В новой земле под нависшей скалой пусто: считаем только сплошную породу
        let mut firm = HashMap::new();
        let mut height = |k: i32, j: i32| {
            let (x, z) = site.at(k, j);
            let h = col.at(x, z).h;
            *firm.entry((x, z)).or_insert_with(|| self.firm_height(x, z, h))
        };
        // Самый низкий столбец среза шириной 2w + 1
        let low =
            |height: &mut dyn FnMut(i32, i32) -> i32, k: i32, w: i32| (-w..=w).map(|j| height(k, j)).min().unwrap().min(255);
        let roof = yf + 3 + f::MIN_COVER; // поверхность над туннелем — не ниже

        // Подход и площадка у входа почти ровные: дойти пешком, не прыгая выше блока
        let outside = height(-1, 0);
        if outside < yf - 1 || outside > yf + 1 {
            return None;
        }
        for j in -1..=1 {
            let h = height(0, j);
            if h < yf - 1 || h > yf + 2 {
                return None;
            }
        }
        // Рама — на первом срезе, где склон уже закрывает проход сверху; дальше гора быстро набирает толщу
        let kf = (1..=f::ENTRANCE).find(|&k| {
            low(&mut height, k, 2) >= yf + 4 && low(&mut height, k + 1, 2) >= yf + 4 && low(&mut height, k + 2, 2) >= roof
        })?;
        // У входа без деревьев: срезы −3…kf+2, поперёк ±4; их кроны (ещё ±2) тоже в клетке
        if !site.rect_in(-5, kf + 4, -6, 6, 0) {
            return None;
        }

        // Главный туннель — пока над ним хватает горы и клетка не кончилась; за последним срезом — глухая стена
        let want = kf + rnd.range(f::LENGTH) - 1;
        let mut good = kf + 1;
        for k in kf + 2..=want + 1 {
            if !site.rect_in(k, k, -3, 3, 1) || low(&mut height, k, 2) < roof {
                break;
            }
            good = k;
        }
        let mut len = want.min(good - 1);
        if len - kf + 1 < f::MIN_LENGTH {
            return None;
        }

        // Камера с подземным родником в конце: 7×7, бассейн 3×3 в полу посередине
        let mut chamber = None;
        if rnd.next() < f::SPRING_CHANCE {
            chamber = (kf + f::MIN_LENGTH - 1..=len)
                .rev()
                .find(|&e| site.rect_in(e + 1, e + 8, -4, 4, 1) && (e + 1..=e + 8).all(|k| low(&mut height, k, 4) >= roof));
            if let Some(e) = chamber {
                len = e;
            }
        }

        // Ответвления: вбок, на том же уровне; на одной стороне — не ближе 7 срезов друг к другу
        let mut branches: Vec<Branch> = Vec::new();
        let count = rnd.range(f::BRANCHES);
        for _ in 0..count * 4 {
            if branches.len() as i32 >= count {
                break;
            }
            let (lo, hi) = (kf + 4, len - 3);
            if hi < lo {
                break;
            }
            let kb = lo + rnd.below(hi - lo + 1);
            let s = if rnd.next() < 0.5 { -1 } else { 1 };
            let long = rnd.range(f::BRANCH_LENGTH);
            if branches.iter().any(|b| b.s == s && (b.kb - kb).abs() < 7) {
                continue;
            }
            let mut good = 1;
            for m in 2..=long + 2 {
                if !site.rect_in(kb - 3, kb + 3, s * (m + 1), s * (m + 1), 1)
                    || (-2..=2).map(|i| height(kb + i, s * m)).min().unwrap() < roof
                {
                    break;
                }
                good = m;
            }
            let end = (long + 1).min(good - 1);
            if end >= 5 {
                branches.push(Branch { kb, s, end });
            }
        }
        if branches.is_empty() {
            return None;
        }

        // Крепления каждые 4–5 срезов (первое — рама входа), не в проёме ответвления
        let mut supports = vec![kf];
        let mut k = kf + rnd.range(f::SUPPORT_EVERY);
        while k < len {
            while branches.iter().any(|b| (b.kb - k).abs() <= 1) {
                k += 1;
            }
            if k < len {
                supports.push(k);
            }
            k += rnd.range(f::SUPPORT_EVERY);
        }
        let branch_supports: Vec<Vec<i32>> = branches
            .iter()
            .map(|br| {
                let mut list = Vec::new();
                let mut m = 2 + rnd.range(f::SUPPORT_EVERY);
                while m < br.end {
                    list.push(m);
                    m += rnd.range(f::SUPPORT_EVERY);
                }
                list
            })
            .collect();

        // Коробки частей (по ним же родники обходят шахту) и общая коробка
        let mut zone_top = yf;
        for k in -3..=kf + 2 {
            for j in -4..=4 {
                zone_top = zone_top.max(height(k, j));
            }
        }
        let mut parts = vec![
            site.bounds(-5, kf + 4, -6, 6, yf, zone_top + 7), // вход, вырез и кроны подавленных деревьев
            site.bounds(kf, len + 1, -3, 3, yf, yf + 5),      // главный туннель с углём в стенах
        ];
        for br in &branches {
            parts.push(site.bounds(br.kb - 3, br.kb + 3, br.s * 2, br.s * (br.end + 1), yf, yf + 5));
        }
        if let Some(lc) = chamber {
            parts.push(site.bounds(lc + 1, lc + 8, -4, 4, yf - 1, yf + 5));
        }
        let bounds = Bounds::union(&parts);
        let (ox, oz) = (site.ox, site.oz);
        if bounds.x0 < ox || bounds.z0 < oz || bounds.x1 >= ox + f::CELL || bounds.z1 >= oz + f::CELL {
            return None;
        }
        if bounds.distance(sp.x, sp.z) < features::SPAWN_CLEAR {
            return None;
        }

        let mut d = Digger { out: PlanBlocks::default(), site, seed: self.seed, walk: Vec::new() };
        let (y1, y3, yc) = (yf + 1, yf + 3, yf + 4);
        const SIDES: [i32; 2] = [-1, 1];

        // 1) уголь в стенах и потолке (мох — в стенах камеры)
        for k in kf + 1..=len {
            for s in SIDES {
                for y in y1..=y3 {
                    d.vein(k, 2 * s, y, (0, s), (1, 0), y3);
                }
            }
            for j in -1..=1 {
                if d.chance(k, j, yc, SALT_COAL ^ 0x77) < f::COAL_WALL * 0.3 {
                    d.put(k, j, yc, b::COAL_ORE, Mode::InStone);
                    d.put(k, j, yc + 1, b::COAL_ORE, Mode::InStone);
                }
            }
        }
        for br in &branches {
            for m in 3..=br.end {
                for s in SIDES {
                    for y in y1..=y3 {
                        d.vein(br.kb + 2 * s, br.s * m, y, (s, 0), (0, br.s), y3);
                    }
                }
            }
        }
        if let Some(lc) = chamber {
            for y in y1..=y3 {
                for k in lc + 1..=lc + 7 {
                    for s in SIDES {
                        d.moss(k, 4 * s, y);
                    }
                }
                for j in -3..=3 {
                    d.moss(lc + 8, j, y);
                }
            }
        }

        // 2) проходы: площадка и вырез у входа (5 в ширину — рама видна спереди), туннель, ответвления, камера
        for k in 0..kf {
            for j in -2..=2 {
                for y in y1..=y3.max(height(k, j)) {
                    d.put(k, j, y, b::AIR, Mode::Always);
                }
                d.walk.push(site.at(k, j));
            }
        }
        for k in kf..=len {
            for j in -1..=1 {
                d.tunnel(k, j, y1, y3);
            }
        }
        for br in &branches {
            for m in 2..=br.end {
                for i in -1..=1 {
                    d.tunnel(br.kb + i, br.s * m, y1, y3);
                }
            }
        }
        if let Some(lc) = chamber {
            for k in lc + 1..=lc + 7 {
                for j in -3..=3 {
                    d.tunnel(k, j, y1, y3);
                }
            }
        }

        // 3) пол (дыры от пещер — досками) и потолок (без сыпучего); у входа — дощатый настил
        for k in 0..kf {
            for j in -2..=2i32 {
                d.put(k, j, yf, b::PLANKS, if j.abs() <= 1 { Mode::Always } else { Mode::Fill });
            }
        }
        for k in kf..=len {
            for j in -1..=1 {
                d.floor_and_roof(k, j, yf, yc);
            }
        }
        for br in &branches {
            for m in 2..=br.end {
                for i in -1..=1 {
                    d.floor_and_roof(br.kb + i, br.s * m, yf, yc);
                }
            }
        }
        if let Some(lc) = chamber {
            for k in lc + 1..=lc + 7 {
                for j in -3..=3i32 {
                    let (dk, dj) = ((k - (lc + 4)).abs(), j.abs());
                    if dk <= 1 && dj <= 1 {
                        // 4) бассейн, утопленный в пол: вода на уровне пола, под ней — камень
                        d.put(k, j, yf, b::SPRING_WATER, Mode::Always);
                        d.put(k, j, yf - 1, b::STONE, Mode::Fill);
                    } else if dk <= 2 && dj <= 2 {
                        let moss = d.chance(k, j, yf, SALT_MOSS) < 0.6; // край бассейна
                        d.put(k, j, yf, if moss { b::MOSSY_STONE } else { b::STONE }, Mode::Always);
                    } else {
                        d.put(k, j, yf, b::PLANKS, Mode::Fill);
                    }
                    d.put(k, j, yc, b::STONE, Mode::Firm);
                }
            }
        }

        // 5) крепления: брёвна-столбы в стенах, доски-балка в потолке (проход остаётся 3×3); первое — рама входа
        for &k in &supports {
            for s in SIDES {
                for y in y1..=y3 {
                    d.put(k, 2 * s, y, b::LOG, Mode::Always);
                }
            }
            for j in -2..=2 {
                d.put(k, j, yc, b::PLANKS, Mode::Always);
            }
        }
        for (br, list) in branches.iter().zip(&branch_supports) {
            for &m in list {
                for s in SIDES {
                    for y in y1..=y3 {
                        d.put(br.kb + 2 * s, br.s * m, y, b::LOG, Mode::Always);
                    }
                }
                for i in -2..=2 {
                    d.put(br.kb + i, br.s * m, yc, b::PLANKS, Mode::Always);
                }
            }
        }
        if self.caves.is_some() {
            d.furnish(rnd, kf, len, yf, &supports, &branches);
        }

        let zone = site.bounds(-3, kf + 2, -4, 4, 0, 0);
        let clearance =
            if self.features.trees || self.ground.is_some() { d.walk.iter().copied().collect() } else { HashSet::new() };
        Some(Plan {
            kind: Place::Mine,
            x: site.px,
            y: yf,
            z: site.pz,
            bounds,
            zones: vec![[zone.x0, zone.z0, zone.x1, zone.z1]], // у входа обычные деревья не растут
            parts,
            chunks: d.out.by_chunk(),
            clearance,
            walk: d.walk,
            pool: chamber.map(|lc| {
                let (x, z) = site.at(lc + 4, 0);
                (x, yf, z)
            }),
            tunnel: Tunnel { dir: (site.axes().0, site.axes().1), frame: kf, end: len },
        })
    }
}

/// Кладёт блоки шахты в её собственных осях
struct Digger<'s> {
    out: PlanBlocks,
    site: &'s Site,
    seed: i32,
    walk: Vec<(i32, i32)>,
}

impl Digger<'_> {
    fn put(&mut self, k: i32, j: i32, y: i32, id: Id, mode: Mode) {
        let (x, z) = self.site.at(k, j);
        self.out.put(x, y, z, id, mode);
    }
    fn chance(&self, k: i32, j: i32, y: i32, salt: i32) -> f64 {
        let (x, z) = self.site.at(k, j);
        hash2(x * 31 + y, z * 17 - y, self.seed ^ salt)
    }
    fn moss(&mut self, k: i32, j: i32, y: i32) {
        if self.chance(k, j, y, SALT_MOSS) < 0.3 {
            self.put(k, j, y, b::MOSSY_STONE, Mode::InStone);
        }
    }
    /// Угольная жила в стене: блок стены, за ним вглубь и ещё один рядом (только в камне)
    fn vein(&mut self, k: i32, j: i32, y: i32, (dk, dj): (i32, i32), (sk, sj): (i32, i32), y3: i32) {
        let r = self.chance(k, j, y, SALT_COAL);
        let wall = features::mine::COAL_WALL;
        if r >= wall {
            return;
        }
        self.put(k, j, y, b::COAL_ORE, Mode::InStone);
        self.put(k + dk, j + dj, y, b::COAL_ORE, Mode::InStone);
        if r < wall / 2.0 {
            self.put(k + sk, j + sj, y, b::COAL_ORE, Mode::InStone);
        } else {
            self.put(k, j, if y == y3 { y - 1 } else { y + 1 }, b::COAL_ORE, Mode::InStone);
        }
    }
    fn tunnel(&mut self, k: i32, j: i32, y1: i32, y3: i32) {
        for y in y1..=y3 {
            self.put(k, j, y, b::AIR, Mode::Always);
        }
        self.walk.push(self.site.at(k, j));
    }
    fn floor_and_roof(&mut self, k: i32, j: i32, yf: i32, yc: i32) {
        self.put(k, j, yf, b::PLANKS, Mode::Fill);
        self.put(k, j, yc, b::STONE, Mode::Firm);
    }

    /// Рельсы, фонари, паутина, бочки, забытые вещи и нижние штреки — в мирах с пещерами
    fn furnish(&mut self, rnd: &mut Mulberry32, kf: i32, len: i32, yf: i32, supports: &[i32], branches: &[Branch]) {
        use Mode::{Always, Fill};
        let (y1, y3) = (yf + 1, yf + 3);
        let along_x = self.site.axes().0 != 0;
        for k in kf..len {
            if rnd.next() < 0.66 {
                self.put(k, 0, y1, if along_x { b::RAIL_X } else { b::RAIL }, Always);
            }
        }
        for &k in supports {
            if rnd.next() < 0.35 {
                self.put(k, 1, y3, b::LANTERN, Always);
            }
            for s in [-2, 2] {
                for y in (3..=yf).rev() {
                    self.put(k, s, y, b::LOG, Fill);
                }
            }
        }
        for br in branches {
            let j = br.s * br.end;
            self.put(br.kb - 1, j, y3, b::WEB, Always);
            if yf > 15 && br.end >= 9 && rnd.next() < 0.32 {
                // Штрек, который спускается под главную галерею
                for m in 2..=br.end {
                    let (floor, side) = (yf - (m - 1).min(6), br.s * m);
                    for u in -1..=1 {
                        self.put(br.kb + u, side, floor, b::PLANKS, Fill);
                        for y in floor + 1..=floor + 4 {
                            self.put(br.kb + u, side, y, b::AIR, Always);
                        }
                        if m >= 6 {
                            self.put(br.kb + u, side, yf, b::PLANKS, Fill);
                        }
                    }
                    if m % 4 == 0 {
                        for u in [-2, 2] {
                            for y in floor + 1..=floor + 3 {
                                self.put(br.kb + u, side, y, b::LOG, Always);
                            }
                        }
                    }
                }
                self.put(br.kb - 1, j, yf - 5, b::PICK, Always);
                self.put(br.kb + 1, j, yf - 5, b::BARREL, Always);
                continue;
            }
            if rnd.next() < 0.45 {
                for u in -2..=2i32 {
                    for v in 0..4 {
                        let m = j - v * br.s;
                        self.put(br.kb + u, m, yf, b::PLANKS, Always);
                        for y in y1..=y3 {
                            self.put(br.kb + u, m, y, b::AIR, Always);
                        }
                        if u.abs() == 2 && v == 3 {
                            for y in (3..yf).rev() {
                                self.put(br.kb + u, m, y, b::LOG, Fill);
                            }
                        }
                    }
                }
                self.put(br.kb - 2, j, y1, b::PICK, Always);
                self.put(br.kb + 2, j, y1, b::BARREL, Always);
                self.put(br.kb + 2, j, y3, b::WEB, Always);
            }
            if rnd.next() < 0.35 {
                self.put(br.kb - 1, j, y1, b::GRAVEL, Always);
            } else {
                self.put(br.kb + 1, j, y1, b::WORKBENCH, Always);
            }
        }
        if rnd.next() < 0.55 {
            self.put(len, 1, y1, b::CHEST, Always);
        }
    }
}
