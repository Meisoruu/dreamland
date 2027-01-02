//! Генерация мира по seed: рельеф, биомы, пещеры, вода, руды, сооружения, деревья и растения.
//! Чанк зависит только от seed и координат. Кэши внутри на ответ не влияют; у каждого рабочего потока — свой генератор.

use std::cell::{OnceCell, RefCell};
use std::collections::HashMap;
use std::f64::consts::PI;
use std::rc::Rc;
use std::sync::Arc;

use super::biomes::{BEACH, DESERT, FOREST, HILLS, OCEAN, PLAINS, SNOW_HILLS};
use super::caves::Caves;
use super::land::{LandGen, Plant};
use super::places::{Place, Plan, crown_gap};
use super::terrain::Terrain;
use super::terrain::blend::Past;
use super::terrain::density::Line as Density;
use super::trees::{self, MARGIN, Wood};
use super::{Blocks, Column, block_index, empty_blocks};
use crate::blocks::{self as b, Id, tables};
use crate::config::{CHUNK, DEPTH, HEIGHT, SEA_LEVEL, features};
use crate::math::{Line, Mulberry32, Perlin2, Perlin3, clamp, cos, hash2, round, sin, smoothstep};

/// Столбцы чанка вместе с соседними, откуда залезают кроны
const W: usize = CHUNK + 2 * MARGIN as usize;
/// Планов сооружений в памяти
const PLAN_CACHE: usize = 512;

/// Каким правилам следует мир. Старые миры дорисовываются по-старому — иначе на границе будет шов
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Features {
    /// Растения и дикие грядки
    pub flora: bool,
    /// 1 — без настоящих пещер, 2 — с ними, 3 и дальше — глубокие, всё поднято на 60,
    /// 4 — с алмазами, а магматическая порода только у лавы
    pub version: u8,
    /// Деревья с ветвями
    pub trees: bool,
    /// 1 — самая первая земля, 2 — с поясами климата (до 2.2.0), 3 — из плотности, 4 — с отдельным снежным покровом
    pub land: u8,
}

impl Features {
    pub const NEW: Self = Self { flora: true, version: 4, trees: true, land: 4 };
}

/// Всё, что нужно, кроме зерна, чтобы построить мир
#[derive(Clone, PartialEq, Debug)]
pub struct Rules {
    pub features: Features,
    /// Мир начат до новой земли: клетки, где осталась прежняя. Вокруг них — новая
    pub old: Option<Arc<[(i32, i32)]>>,
}

impl Rules {
    pub const NEW: Self = Self { features: Features::NEW, old: None };
}

impl From<Features> for Rules {
    fn from(features: Features) -> Self {
        Self { features, old: None }
    }
}

/// Что нового в толще столбца: шумовые пещеры и пласты
pub struct Dense {
    hollow: Option<Density>,
    roof: i32,
    pub bedded: bool,
}

impl Dense {
    /// Пусто ли на высоте y под поверхностью h
    #[inline]
    pub fn hollow(&self, y: i32, h: i32) -> bool {
        y > 4 && h - y >= self.roof && self.hollow.as_ref().is_some_and(|l| l.at(y) > 0.0)
    }
}

/// Шумы мира. Порядок создания менять нельзя: на нём держатся все миры
pub struct Noises {
    /// Суша и океаны
    pub cont: Perlin2,
    pub hill: Perlin2,
    /// Где холмы высокие
    pub mount: Perlin2,
    /// Форма гребней
    pub ridge: Perlin2,
    pub temp: Perlin2,
    pub moist: Perlin2,
    pub cave_a: Perlin3,
    pub cave_b: Perlin3,
    pub gravel: Perlin3,
    /// Угольные жилы в горах
    pub coal: Perlin3,
}

impl Noises {
    fn new(rand: &mut Mulberry32) -> Self {
        Self {
            cont: Perlin2::new(rand),
            hill: Perlin2::new(rand),
            mount: Perlin2::new(rand),
            ridge: Perlin2::new(rand),
            temp: Perlin2::new(rand),
            moist: Perlin2::new(rand),
            cave_a: Perlin3::new(rand),
            cave_b: Perlin3::new(rand),
            gravel: Perlin3::new(rand),
            coal: Perlin3::new(rand),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Spawn {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

/// Готовый чанк: блоки, наибольшая занятая высота и огни слабее обычного
#[derive(Clone)]
pub struct Chunk {
    pub data: Box<Blocks>,
    pub max_y: i32,
    /// Номер клетки и уровень её света: догорающие костры. Обычно пусто
    pub dim: Vec<(u16, u8)>,
}

impl Chunk {
    /// Уровень света этой клетки, если он слабее обычного
    pub fn dimmed(&self, i: usize) -> Option<u8> {
        self.dim.iter().find(|d| usize::from(d.0) == i).map(|d| d.1)
    }
}

type PlanKey = (Place, i32, i32);

pub struct Generator {
    pub seed: i32,
    pub features: Features,
    /// На сколько поднято всё в мирах с глубокими пещерами
    pub offset: i32,
    pub sea: i32,
    pub noises: Noises,
    /// Климат, растения и прослойки со второй земли
    pub(super) ground: Option<LandGen>,
    /// Третья земля
    terrain: Option<Terrain>,
    /// Прежняя земля обжитых мест и как её строить
    past: Option<Past>,
    /// Есть в мирах со второй версии пещер
    pub caves: Option<Caves>,
    plans: RefCell<HashMap<PlanKey, Option<Rc<Plan>>>>,
    /// Рядом с точкой появления сооружений нет
    spawn: OnceCell<Spawn>,
}

impl Generator {
    /// Климат под землёй; `None` — в этом мире нет настоящих пещер
    pub fn cave_climate(&self, x: i32, y: i32, z: i32) -> Option<u8> {
        self.caves.as_ref().map(|c| c.climate(self, x, y, z).id)
    }
}

pub fn crown_style(x: i32, z: i32, seed: i32) -> i32 {
    (hash2(x, z, seed ^ 0x71a4d) * 3.0).floor() as i32
}
pub fn crown_radius(style: i32, layer: i32) -> i32 {
    match (style, layer) {
        (1, -1) => 1, // более стройная верхушка
        (2, 0) => 2,  // широкая округлая крона
        _ => {
            if layer >= 0 {
                1
            } else {
                2
            }
        }
    }
}
pub fn crown_corner_chance(style: i32) -> f64 {
    match style {
        1 => 0.7,
        2 => 0.35,
        _ => 0.5,
    }
}

/// Поставить блок дерева: в воздух, а ствол — ещё и поверх листвы
fn put(data: &mut Blocks, x: i32, y: i32, z: i32, id: Id, over_leaves: bool) {
    if !(0..16).contains(&x) || !(0..16).contains(&z) || y < 1 || y >= HEIGHT as i32 {
        return;
    }
    let was = &mut data[block_index(x, y, z)];
    if *was == b::AIR || (over_leaves && tables().leaf_kind[*was as usize] != 0) {
        *was = id;
    }
}

impl Generator {
    pub fn new(seed: i32, rules: impl Into<Rules>) -> Self {
        let Rules { mut features, old } = rules.into();
        let past = old.map(|cells| Past::new(Generator::new(seed, features), &cells));
        if past.is_some() {
            features.land = 3; // переходная полоса прежних миров сохраняет исходный рельеф
        }
        let offset = if features.version >= 3 { DEPTH } else { 0 };
        let sea = SEA_LEVEL + offset;
        let mut rand = Mulberry32::new(seed as u32);
        let noises = Noises::new(&mut rand);
        let ground = (features.land >= 2).then(|| LandGen::new(seed, sea, offset, &mut rand));
        let terrain = (features.land >= 3).then(|| Terrain::new(seed, offset));
        let caves = (features.version >= 2).then(Caves::default);
        Self {
            seed,
            features,
            offset,
            sea,
            noises,
            ground,
            terrain,
            past,
            caves,
            plans: RefCell::default(),
            spawn: OnceCell::new(),
        }
    }

    /// Правила, по которым создан
    pub fn rules(&self) -> Rules {
        match &self.past {
            Some(p) => Rules { features: p.generator.features, old: Some(p.land.cells().into()) },
            None => self.features.into(),
        }
    }

    /// Прежний генератор, если по его правилам здесь растут деревья и выглядит земля
    fn elder(&self, x: i32, z: i32) -> Option<&Generator> {
        let (past, terrain) = (self.past.as_ref()?, self.terrain.as_ref()?);
        terrain.elder(past.land.weight(x, z), x, z).then_some(&*past.generator)
    }

    /// Прежний генератор, если столбец целиком прежний
    fn untouched(&self, x: i32, z: i32) -> Option<&Generator> {
        self.past.as_ref().filter(|p| p.land.weight(x, z) <= 0.0).map(|p| &*p.generator)
    }

    /// Высота, к которой выходят пещеры. Они общие у прежней и новой земли, поэтому в переходе считаются по прежней:
    /// иначе ход оборвался бы на её краю
    pub(super) fn cave_height(&self, x: i32, z: i32) -> i32 {
        match &self.past {
            Some(p) if p.land.weight(x, z) < 1.0 => p.generator.column(x, z).h,
            _ => self.column(x, z).h,
        }
    }

    pub(super) fn dense(&self, x: i32, z: i32) -> Dense {
        let Some(terrain) = &self.terrain else { return Dense { hollow: None, roof: 0, bedded: false } };
        Dense { hollow: Some(terrain.hollow(x, z, self.past.as_ref())), roof: terrain.roof(), bedded: self.elder(x, z).is_none() }
    }

    /// До какой высоты порода сплошная, без пустот под нависшей скалой
    pub(super) fn firm_height(&self, x: i32, z: i32, h: i32) -> i32 {
        let Some(terrain) = self.terrain.as_ref().filter(|_| self.untouched(x, z).is_none()) else { return h };
        let line = terrain.line(x, z, self.past.as_ref());
        (self.sea + 2..h).find(|y| line.at(y - self.offset) <= 0.0).map_or(h, |y| y - 1)
    }

    /// Столбец почти как [`Self::column`], но намного быстрее: для поиска вдали
    pub fn rough(&self, x: i32, z: i32) -> Column {
        match &self.terrain {
            Some(t) if self.past.as_ref().is_none_or(|p| p.land.weight(x, z) >= 1.0) => t.guess(x, z),
            _ => self.column(x, z),
        }
    }

    /// Столбец (x, z): высота поверхности, биом и из чего сложен верх
    pub fn column(&self, xi: i32, zi: i32) -> Column {
        let n = &self.noises;
        if let Some(terrain) = &self.terrain {
            let mut col = terrain.column(xi, zi, self.past.as_ref());
            if self.features.land >= 4 && super::biomes::BIOMES[col.biome as usize].cold {
                col.top = match col.top {
                    b::SNOWY_GRASS => b::GRASS,
                    b::SNOW => b::STONE,
                    other => other,
                };
            }
            return col;
        }
        if let Some(ground) = &self.ground {
            return ground.column(n, xi, zi);
        }
        let (x, z, sea) = (f64::from(xi), f64::from(zi), SEA_LEVEL);
        let cont = n.cont.fbm(x / 260.0 + 0.5, z / 260.0 + 0.5, 4) + 0.15;
        let land = clamp(cont * 5.0, 0.0, 1.0); // 0 — океан, 1 — глубь суши

        let mut h = f64::from(sea) + cont * 24.0;
        h += n.hill.fbm(x / 70.0, z / 70.0, 3) * 8.0 * land;
        let hills = smoothstep(0.08, 0.3, n.mount.fbm(x / 200.0, z / 200.0, 2)) * land;
        if hills > 0.0 {
            let ridge = 1.0 - (n.ridge.fbm(x / 90.0, z / 90.0, 3).abs() * 2.5).min(1.0);
            h += hills * (5.0 + ridge * ridge * 20.0);
        }
        let h = clamp(h.floor(), 3.0, f64::from(HEIGHT as i32 - DEPTH - 10)) as i32;

        let temp = n.temp.fbm(x / 300.0, z / 300.0, 2);
        let moist = n.moist.fbm(x / 280.0, z / 280.0, 2);

        let (biome, top, filler, depth) = if h < sea {
            let bed = if h < sea - 5 { b::GRAVEL } else { b::SAND };
            (OCEAN, bed, bed, 3)
        } else if h <= sea + 1 && cont < 0.1 {
            (BEACH, b::SAND, b::SAND, 3)
        } else if hills > 0.5 && h > sea + 12 {
            if h > sea + 20 { (HILLS, b::STONE, b::STONE, 3) } else { (HILLS, b::GRASS, b::DIRT, 3) }
        } else if temp > 0.12 && moist < 0.05 {
            (DESERT, b::SAND, b::SAND, 4)
        } else if moist > 0.06 {
            (FOREST, b::GRASS, b::DIRT, 3)
        } else {
            (PLAINS, b::GRASS, b::DIRT, 3)
        };
        Column { h: h + self.offset, biome, top, filler, depth, cont, kind: biome, layers: false, ice: false, temp }
    }

    /// Что растёт в столбце: дерево (в новых мирах — порода), кактус или ничего
    pub fn plant_at(&self, x: i32, z: i32, col: &Column) -> Option<Plant> {
        if let Some(elder) = self.elder(x, z) {
            return elder.plant_at(x, z, col);
        }
        if let Some(ground) = &self.ground {
            return ground.plant_at(&|x, z| self.column(x, z), x, z, col);
        }
        if col.h < self.sea {
            return None;
        }
        let r = hash2(x, z, self.seed);
        let (share, plant) = match col.biome {
            FOREST => (0.045, Plant::Tree(Wood::Oak)),
            PLAINS => (0.005, Plant::Tree(Wood::Oak)),
            HILLS if col.top == b::GRASS => (0.012, Plant::Tree(Wood::Oak)),
            DESERT => (0.01, Plant::Cactus),
            _ => return None,
        };
        (r < share).then_some(plant)
    }

    pub fn generate_chunk(&self, cx: i32, cz: i32) -> Chunk {
        if let Some(past) = self.past.as_ref().filter(|p| p.land.holds(cx, cz)) {
            return past.generator.generate_chunk(cx, cz);
        }
        let mut data = empty_blocks();
        let (x0, z0) = (cx * CHUNK as i32, cz * CHUNK as i32);
        let cols: Vec<Column> =
            (0..(W * W) as i32).map(|i| self.column(x0 + i % W as i32 - MARGIN, z0 + i / W as i32 - MARGIN)).collect();
        let at = |x: i32, z: i32| &cols[((z + MARGIN) * W as i32 + x + MARGIN) as usize];

        let mut max_y = self.sea;
        for z in 0..16 {
            for x in 0..16 {
                let col = at(x, z);
                self.fill_column(&mut data, x0 + x, z0 + z, col);
                max_y = max_y.max(col.h);
            }
        }

        // Сооружения своих клеток: каждое целиком в своей клетке, чанк накладывает только свою часть плана
        if let Some(caves) = &self.caves {
            caves.ores(self, &mut data, x0, z0);
        }
        let mine = self.plan_at(Place::Mine, x0, z0);
        let spring = self.plan_at(Place::Spring, x0, z0);
        for plan in [&mine, &spring].into_iter().flatten() {
            max_y = apply(&mut data, plan, (cx, cz), max_y);
        }
        if self.caves.is_some() {
            self.seal_cave_water(&mut data, x0, z0, &at, max_y);
        }

        // Деревья и кактусы: свои и соседние (кроны обрезаются по краю чанка). На площадке родника и у входа
        // в шахту обычные деревья не растут: их кроны — внутри коробки сооружения, а она — внутри клетки
        for z in -MARGIN..16 + MARGIN {
            for x in -MARGIN..16 + MARGIN {
                let (col, wx, wz) = (at(x, z), x0 + x, z0 + z);
                let Some(plant) = self.plant_at(wx, wz, col) else { continue };
                if self.caves.as_ref().is_some_and(|c| c.opening(self, wx, wz))
                    || [&spring, &mine].into_iter().flatten().any(|p| p.keeps_clear(wx, wz))
                {
                    continue;
                }
                let foot = (x, col.h + 1, z);
                let top = match plant {
                    Plant::Cactus => self.cactus(&mut data, foot, wx, wz),
                    Plant::Tree(wood) => {
                        self.elder(wx, wz).unwrap_or(self).tree(&mut data, foot, wx, wz, wood, col.biome, mine.as_deref())
                    }
                };
                max_y = max_y.max(top);
            }
        }
        let elder = |x: i32, z: i32| self.elder(x0 + x, z0 + z).is_some();
        max_y = max_y.max(self.grow(&mut data, (x0, z0), &at, &elder));
        if let Some(past) = &self.past {
            max_y = max_y.max(past.generator.grow(&mut data, (x0, z0), &at, &|x, z| !elder(x, z)));
        }
        // Только после деревьев, растений и построек. Снег лежит на первом препятствии со стороны неба.
        if self.features.land >= 4 {
            let top = max_y.min(HEIGHT as i32 - 1);
            for z in 0..16 {
                for x in 0..16 {
                    if !super::biomes::BIOMES[at(x, z).biome as usize].cold {
                        continue;
                    }
                    for y in (1..=top).rev() {
                        let i = block_index(x, y, z);
                        if data[i] == b::AIR {
                            continue;
                        }
                        if y + 1 < HEIGHT as i32 && b::land::supports_snow(data[i]) {
                            data[i + CHUNK * CHUNK] = b::land::FIRST_LAYER;
                            data[i] = b::land::turf_under(data[i], b::land::FIRST_LAYER);
                            max_y = max_y.max(y + 1);
                        }
                        break;
                    }
                }
            }
        }
        Chunk { data, max_y: max_y.min(HEIGHT as i32 - 1), dim: Vec::new() }
    }

    /// Трава, цветы и грядки там, где не `skip`. Возвращает высоту верхнего растения
    fn grow<'c>(
        &self,
        data: &mut Blocks,
        (x0, z0): (i32, i32),
        at: &dyn Fn(i32, i32) -> &'c Column,
        skip: &dyn Fn(i32, i32) -> bool,
    ) -> i32 {
        let mut max_y = 0;
        if let Some(ground) = &self.ground {
            return ground.plant(&|x, z| self.column(x, z), data, (x0, z0), at, skip);
        } else if self.features.flora {
            for z in 0..16 {
                for x in 0..16 {
                    if skip(x, z) {
                        continue;
                    }
                    let col = at(x, z);
                    if let Some(id) = self.old_flora(data, x, z, x0 + x, z0 + z, col) {
                        data[block_index(x, col.h + 1, z)] = id;
                        max_y = max_y.max(col.h + 1);
                    }
                }
            }
        }
        max_y
    }

    /// То же для новой земли: породу держит плотность, под нависшей скалой — воздух
    fn fill_dense(&self, terrain: &Terrain, data: &mut Blocks, wx: i32, wz: i32, col: &Column) {
        use features::coal::{FLAT, SCALE, THRESHOLD};
        let (n, h, k) = (&self.noises, col.h, block_index(wx & 15, 0, wz & 15));
        let (x, z) = (f64::from(wx), f64::from(wz));
        let line = terrain.line(wx, wz, self.past.as_ref());
        let lift = terrain.surface.lift(wx, wz);
        let bedded = self.elder(wx, wz).is_none();
        let ore = matches!(col.biome, HILLS | SNOW_HILLS) || (h > self.sea + 12 && !col.layers);
        let mut gravel = Line::new(&n.gravel, x / 10.0, z / 10.0);
        let mut coal = ore.then(|| Line::new(&n.coal, x / SCALE, z / SCALE));
        data[k] = b::BEDROCK;
        // Сверху вниз: roof — сколько блоков породы над этим, gap — сколько воздуха было над ней
        let (mut cover, mut gap) = (0, i32::MAX);
        for yi in (1..=h).rev() {
            let solid = yi == h || yi <= self.sea + 1 || line.at(yi - self.offset) > 0.0;
            if !solid {
                gap = if cover > 0 { 1 } else { gap + 1 };
                cover = 0;
                continue;
            }
            let y = f64::from(yi);
            // В щели под скалой почвы нет, на широком уступе — есть
            let open = gap > 2;
            let mut id = if cover == 0 && open {
                col.top
            } else if cover < col.depth && open {
                match &self.ground {
                    Some(ground) if col.layers => ground.layer(wx, yi, wz),
                    _ => col.filler,
                }
            } else {
                b::STONE
            };
            cover += 1;
            if id == b::STONE {
                if gravel.over(y / 6.0, 0.5) && h - yi > 3 {
                    id = b::GRAVEL;
                } else if yi > self.sea - 12 && coal.as_mut().is_some_and(|c| c.over(y / (SCALE * FLAT), THRESHOLD)) {
                    id = b::COAL_ORE;
                } else if bedded {
                    id = terrain.surface.rock(yi, lift);
                }
            }
            data[k + yi as usize * 256] = id;
        }
        if let Some(caves) = &self.caves {
            caves.carve(self, data, k, wx, wz, h);
        } else {
            let dense = self.dense(wx, wz);
            for yi in 2..=h - 6 {
                let (u, v, w) = (x / 24.0, f64::from(yi) / 14.0, z / 24.0);
                let worm = || {
                    let (p, q) = (n.cave_a.at(u, v, w), n.cave_b.at(u, v, w));
                    p * p + q * q < 0.008
                };
                if dense.hollow(yi, h) || worm() {
                    data[k + yi as usize * 256] = b::AIR;
                }
            }
        }
    }

    /// Земля одного столбца от коренной породы до воды, с пещерами
    fn fill_column(&self, data: &mut Blocks, wx: i32, wz: i32, col: &Column) {
        if let Some(terrain) = &self.terrain {
            if let Some(old) = self.untouched(wx, wz) {
                return old.fill_column(data, wx, wz, col);
            }
            self.fill_dense(terrain, data, wx, wz, col);
            return self.flood(data, wx, wz, col);
        }
        use features::coal::{FLAT, SCALE, THRESHOLD};
        let n = &self.noises;
        let (h, k) = (col.h, block_index(wx & 15, 0, wz & 15));
        let (x, z) = (f64::from(wx), f64::from(wz));
        // Горный столбец: в его камне бывает уголь
        let ore = col.biome == HILLS || (h > self.sea + 12 && !col.layers);
        let (coal_xz, coal_y) = (1.0 / SCALE, 1.0 / (SCALE * FLAT));
        let mut gravel = Line::new(&n.gravel, x / 10.0, z / 10.0);
        let mut coal = ore.then(|| Line::new(&n.coal, x * coal_xz, z * coal_xz));
        data[k] = b::BEDROCK; // самый нижний слой не ломается
        for yi in 1..=h {
            let y = f64::from(yi);
            let mut id = if yi == h {
                col.top
            } else if yi > h - col.depth {
                match &self.ground {
                    Some(ground) if col.layers => ground.layer(wx, yi, wz),
                    _ => col.filler,
                }
            } else {
                b::STONE
            };
            if id == b::STONE {
                // Залежи гравия в камне, в горах — ещё и угольные жилы (плоские линзы: по высоте шум сжат)
                if gravel.over(y / 6.0, 0.5) {
                    id = b::GRAVEL;
                } else if coal.as_mut().is_some_and(|c| c.over(y * coal_y, THRESHOLD)) {
                    id = b::COAL_ORE;
                }
            }
            data[k + yi as usize * 256] = id;
        }
        if let Some(caves) = &self.caves {
            caves.carve(self, data, k, wx, wz, h);
        } else {
            // Пещеры первых миров: «червоточины» там, где два шума близки к нулю (до поверхности не доходят)
            let top = if h < SEA_LEVEL + 2 { h - 6 } else { h - 4 };
            for yi in 2..=top {
                let (u, v, w) = (x / 24.0, f64::from(yi) / 14.0, z / 24.0);
                let (p, q) = (n.cave_a.at(u, v, w), n.cave_b.at(u, v, w));
                if p * p + q * q < 0.008 {
                    data[k + yi as usize * 256] = b::AIR;
                }
            }
        }
        self.flood(data, wx, wz, col);
    }

    /// Вода и лёд над дном
    fn flood(&self, data: &mut Blocks, wx: i32, wz: i32, col: &Column) {
        let k = block_index(wx & 15, 0, wz & 15);
        for y in col.h + 1..=self.sea {
            data[k + y as usize * 256] = b::WATER;
        }
        if col.ice {
            data[k + self.sea as usize * 256] = b::ICE;
        }
    }

    /// Растения и огородные кусты миров до новой земли
    fn old_flora(&self, data: &Blocks, x: i32, z: i32, wx: i32, wz: i32, col: &Column) -> Option<Id> {
        let i = block_index(x, col.h, z);
        if col.h >= HEIGHT as i32 - 2 || data[i] != b::GRASS || data[i + 256] != b::AIR || data[i + 512] != b::AIR {
            return None;
        }
        let r = hash2(wx, wz, self.seed ^ 8301);
        let group = hash2(wx >> 2, wz >> 2, self.seed ^ 552);
        if group < 0.027 && r < 0.3 {
            return [b::CROP_TOMATO_5, b::CROP_CARROT_4, b::CROP_POTATO_4].get((group / 0.009).floor() as usize).copied();
        }
        if r < 0.085 {
            Some(b::TALL_GRASS)
        } else if r >= 0.11 {
            None
        } else if col.biome == FOREST {
            Some(if r < 0.103 { b::FERN } else { b::BUSH })
        } else {
            [b::DAISY, b::POPPY, b::CORNFLOWER, b::SUNFLOWER].get(((r - 0.085) * 160.0).floor() as usize).copied()
        }
    }

    /// Столбец соседнего чанка без самого чанка. Руды меняют лишь породу, поэтому для поиска пустот хватает камня
    fn border_column(&self, caves: &Caves, scratch: &mut Blocks, x: i32, z: i32, h: i32) -> usize {
        let k = block_index(x & 15, 0, z & 15);
        for y in 0..HEIGHT as i32 {
            scratch[k + y as usize * 256] = if y <= h {
                b::STONE
            } else if y <= self.sea {
                b::WATER
            } else {
                b::AIR
            };
        }
        match self.untouched(x, z) {
            Some(old) => old.caves.as_ref().unwrap().carve(old, scratch, k, x, z, h),
            None => caves.carve(self, scratch, k, x, z, h),
        }
        for kind in [Place::Mine, Place::Spring] {
            if let Some(plan) = self.plan_at(kind, x, z) {
                apply(scratch, &plan, (x >> 4, z >> 4), 0);
            }
        }
        k
    }

    /// Источник, рядом с которым пустота, становится камнем: вода пещер не висит стеной и не течёт с потолка
    fn seal_cave_water<'c>(&self, data: &mut Blocks, x0: i32, z0: i32, at: &impl Fn(i32, i32) -> &'c Column, top: i32) {
        let caves = self.caves.as_ref().unwrap();
        // Обе соседние колонки угла лежат в одном черновике: часть плана, наложенная второй, видна и в первой.
        // Так сделаны все существующие миры
        let mut scratch: Option<Box<Blocks>> = None;
        let side = |v: i32| i32::from(v == 15) - i32::from(v == 0);
        for z in 0..16 {
            for x in 0..16 {
                let k = block_index(x, 0, z);
                let (dx, dz) = (side(x), side(z));
                let limit = top.min(self.sea.max(at(x, z).h));
                let (mut edge_x, mut edge_z) = (None, None);
                for y in 1..=limit {
                    let up = y as usize * 256;
                    let i = k + up;
                    if !b::is_water_source(data[i]) {
                        continue;
                    }
                    // Сверху остаётся свободная поверхность. Заменяем только источник, поэтому результат
                    // не зависит от порядка обхода и не сужает сухие ходы
                    let mut leak = data[i - 256] == b::AIR
                        || (x > 0 && data[i - 1] == b::AIR)
                        || (x < 15 && data[i + 1] == b::AIR)
                        || (z > 0 && data[i - 16] == b::AIR)
                        || (z < 15 && data[i + 16] == b::AIR);
                    for (dx, dz, edge) in [(dx, 0, &mut edge_x), (0, dz, &mut edge_z)] {
                        if leak || (dx == 0 && dz == 0) {
                            continue;
                        }
                        let h = at(x + dx, z + dz).h;
                        if y <= h || y > self.sea {
                            let scratch = scratch.get_or_insert_with(empty_blocks);
                            let k = match *edge {
                                Some(k) => k,
                                None => *edge.insert(self.border_column(caves, scratch, x0 + x + dx, z0 + z + dz, h)),
                            };
                            leak = scratch[k + up] == b::AIR;
                        }
                    }
                    if leak {
                        data[i] = if y < self.offset { b::SLATE } else { b::STONE };
                    }
                }
            }
        }
    }

    /// Кактус в 1–3 блока
    fn cactus(&self, data: &mut Blocks, (x, base, z): (i32, i32, i32), wx: i32, wz: i32) -> i32 {
        let h = 1 + (hash2(wx, wz, self.seed ^ 0x51) * 3.0).floor() as i32;
        for y in base..base + h {
            put(data, x, y, z, b::CACTUS, false);
        }
        base + h
    }

    /// Дерево: ветви не залезают в проход шахты
    fn tree(
        &self,
        data: &mut Blocks,
        (x, base, z): (i32, i32, i32),
        wx: i32,
        wz: i32,
        wood: Wood,
        biome: u8,
        mine: Option<&Plan>,
    ) -> i32 {
        if self.features.trees || self.ground.is_some() {
            let mut grow = |dx: i32, dy: i32, dz: i32, id: Id| {
                if !mine.is_some_and(|m| m.blocks_branch(wx + dx, base + dy, wz + dz)) {
                    put(data, x + dx, base + dy, z + dz, id, tables().log_kind[id as usize] == 1);
                }
            };
            let height = if self.ground.is_some() {
                trees::grow_wood(wood, wx, wz, self.seed, &mut grow)
            } else {
                trees::grow_tree(wx, wz, self.seed, biome, None, &mut grow)
            };
            return (HEIGHT as i32 - 1).min(base + height);
        }
        let top = base + 3 + (hash2(wx, wz, self.seed ^ 0x2c1b) * 3.0).floor() as i32; // верх ствола
        let style = crown_style(wx, wz, self.seed);
        for y in base..=top {
            put(data, x, y, z, b::LOG, true);
        }
        for y in top - 2..=top + 1 {
            let rad = crown_radius(style, y - top);
            for dz in -rad..=rad {
                for dx in -rad..=rad {
                    if !crown_gap(wx, y, wz, dx, dz, rad, top, style, self.seed) {
                        put(data, x + dx, y, z + dz, b::LEAVES, false);
                    }
                }
            }
        }
        top + 1
    }

    /// Точка появления: ближайшая к (0, 0) суша без деревьев рядом
    pub fn find_spawn(&self) -> Spawn {
        if let Some(past) = &self.past {
            return past.generator.spawn_point();
        }
        let dry = |c: &Column| c.h > self.sea && c.biome != OCEAN && c.biome != HILLS;
        for r in (0..2000).step_by(6) {
            let steps = (r / 2).max(1);
            for k in 0..steps {
                let a = (f64::from(k) / f64::from(steps)) * PI * 2.0;
                let (x, z) = (round(cos(a) * f64::from(r)) as i32, round(sin(a) * f64::from(r)) as i32);
                let col = self.rough(x, z);
                if !dry(&col) {
                    continue;
                }
                if r < 1500 && self.ground.as_ref().is_some_and(|g| !g.friendly(&|x, z| self.rough(x, z), x, z, &col)) {
                    continue;
                }
                let col = self.column(x, z);
                if !dry(&col) {
                    continue;
                }
                let clear = (0..25).all(|i| {
                    let (x, z) = (x + i % 5 - 2, z + i / 5 - 2);
                    self.plant_at(x, z, &self.column(x, z)).is_none()
                });
                if clear && !self.caves.as_ref().is_some_and(|c| c.opening(self, x, z)) {
                    let mut y = f64::from(col.h + 1);
                    if self.features.land >= 4 && super::biomes::BIOMES[col.biome as usize].cold {
                        y += 1.0 / 8.0;
                    }
                    return Spawn { x: f64::from(x) + 0.5, y, z: f64::from(z) + 0.5 };
                }
            }
        }
        Spawn { x: 0.5, y: f64::from(HEIGHT as i32 - 8), z: 0.5 }
    }

    /// То же, но посчитано один раз
    pub fn spawn_point(&self) -> Spawn {
        *self.spawn.get_or_init(|| self.find_spawn())
    }

    /// План сооружения в клетке, где лежит (x, z)
    pub fn plan_at(&self, kind: Place, x: i32, z: i32) -> Option<Rc<Plan>> {
        self.plan(kind, x.div_euclid(kind.cell()), z.div_euclid(kind.cell()))
    }

    /// План клетки (ci, cj): из памяти или посчитать
    pub(super) fn plan(&self, kind: Place, ci: i32, cj: i32) -> Option<Rc<Plan>> {
        let key = (kind, ci, cj);
        if let Some(plan) = self.plans.borrow().get(&key) {
            return plan.clone();
        }
        let plan = match &self.past {
            // Сооружение, которое видно в прежней земле, остаётся целиком; новое в неё не заходит
            Some(past) => past
                .generator
                .plan(kind, ci, cj)
                .filter(|p| past.land.sees(&p.bounds))
                .or_else(|| self.make_plan(kind, ci, cj).filter(|p| !past.land.sees(&p.bounds)).map(Rc::new)),
            None => self.make_plan(kind, ci, cj).map(Rc::new),
        };
        let mut plans = self.plans.borrow_mut();
        if plans.len() >= PLAN_CACHE {
            plans.clear();
        }
        plans.insert(key, plan.clone());
        plan
    }
}

/// Наложить на чанк его часть плана
fn apply(data: &mut Blocks, plan: &Plan, chunk: (i32, i32), max_y: i32) -> i32 {
    let Some(part) = plan.chunks.get(&chunk) else { return max_y };
    for &(i, id, mode) in &part.list {
        let was = &mut data[i as usize];
        if mode.replaces(*was) {
            *was = id;
        }
    }
    max_y.max(part.top)
}
