//! Обход клеток чанка: какие грани видны и как они выглядят.

use std::f64::consts::{FRAC_1_SQRT_2, PI};
use std::ops::Range;

use crate::blocks::{self, *};
use crate::config::{CHUNK, CHUNK_VOLUME, HEIGHT, water::SURFACE_DROP};
use crate::math::{cos, hash2, round, sin};

use super::edges::{Base, edges};
use super::light::{self, Around, BLOCK_ABOVE, LIGHT_MAX, Light};
use super::looks::{ALWAYS, LIQUID, Looks, OPAQUE, Part, SLAB, SLAB_UP, Wild, looks};
use super::quads::{CubeFace, FACES, Near, P, PP, Quad, Sink};
use super::view::{self, Links};

const PAD: usize = PP * (HEIGHT + 2);
/// Глубже вода уже не темнеет
const WATER_DEPTH_MAX: usize = 8;

/// Подвижная часть: дверь, калитка, крышка, пламя. Двигается без пересборки чанка
#[derive(Clone, Debug, PartialEq)]
pub struct Moving {
    pub cell: [u8; 3],
    pub id: Id,
    pub motion: u8,
    /// Её квадраты среди `detail`
    pub quads: Range<u32>,
}

/// Всё о собранном чанке, кроме самих граней
pub struct Built {
    /// Уровни света неба в клетках чанка
    pub sky: Box<[u8; CHUNK_VOLUME]>,
    /// Уровни света блоков; None — в чанке ничего не светится
    pub block: Option<Box<[u8; CHUNK_VOLUME]>>,
    pub links: Links,
    /// Самая нижняя секция, куда доходит свет неба: глубже солнечной тени не бывает
    pub lit_low: usize,
    pub moving: Vec<Moving>,
}

/// Какие клетки ряда непрозрачны, закрывают воду, заняты и рисуются всегда. Бит `x + 1` — клетка `x`
#[derive(Clone, Copy, Default)]
struct Row {
    opaque: u32,
    closed: u32,
    some: u32,
    always: u32,
}

/// Сборщик со своей рабочей памятью: один на поток
pub struct Mesher {
    light: Light,
    pad: Vec<Id>,
    /// 1 — клетка пропускает свет
    clear: Vec<u8>,
    sky: Vec<u8>,
    block: Vec<u8>,
    rows: Vec<Row>,
}

impl Default for Mesher {
    fn default() -> Self {
        Self {
            light: Light::default(),
            pad: vec![AIR; PAD],
            clear: vec![1; PAD],
            sky: vec![0; PAD],
            block: vec![0; PAD],
            rows: vec![Row::default(); P * (HEIGHT + 2)],
        }
    }
}

impl Mesher {
    /// Собирает средний чанк из девяти. Грани уходят в `sink` в том же порядке, что в прежней игре
    pub fn build<S: Sink>(&mut self, around: &Around, cx: i32, cz: i32, sink: &mut S) -> Built {
        let chunk = around[4].expect("нет самого чанка");
        let top = (chunk.max_y.max(0) as usize).min(HEIGHT - 1);
        let roof = self.light.compute(around);
        self.copy(around, top, roof);
        let mut job = Job {
            cells: Cells {
                pad: (&self.pad[..]).try_into().unwrap(),
                clear: (&self.clear[..]).try_into().unwrap(),
                sky: (&self.sky[..]).try_into().unwrap(),
                block: (&self.block[..]).try_into().unwrap(),
            },
            tables: tables(),
            looks: looks(),
            rows: &self.rows,
            origin: [cx * CHUNK as i32, cz * CHUNK as i32],
            sink,
            details: 0,
            moving: Vec::new(),
        };
        job.run(top);
        let moving = job.moving;
        let (sky, block) = self.own(roof);
        Built {
            lit_low: sky.iter().position(|&v| v > 0).unwrap_or(0) / CHUNK.pow(3),
            links: view::links(top, |y, z| !(self.rows[(y + 1) * P + z + 1].opaque >> 1) as u16),
            sky,
            block,
            moving,
        }
    }

    /// Блоки и свет чанка с каймой в один блок
    fn copy(&mut self, around: &Around, top: usize, roof: usize) {
        let end = (top + 1).min(HEIGHT - 1);
        self.pad[..PP].fill(STONE); // под миром — камень: нижние грани не нужны
        self.pad[PP..].fill(AIR);
        for (n, chunk) in around.iter().enumerate() {
            let Some(chunk) = chunk else { continue };
            // Из соседей — только прилегающий ряд
            let side = |n: usize| match n {
                0 => (CHUNK - 1, 0, 1),
                1 => (0, 1, CHUNK),
                _ => (0, CHUNK + 1, 1),
            };
            let ((from_x, to_x, w), (from_z, to_z, d)) = (side(n % 3), side(n / 3));
            for y in 0..=end.min(chunk.max_y.max(0) as usize) {
                for z in 0..d {
                    let from = (y << 8) | ((from_z + z) << 4) | from_x;
                    let to = (y + 1) * PP + (to_z + z) * P + to_x;
                    if w == CHUNK {
                        self.pad[to..to + CHUNK].copy_from_slice(&chunk.data[from..from + CHUNK]);
                    } else {
                        self.pad[to] = chunk.data[from];
                    }
                }
            }
        }

        self.sky[..PP].fill(0);
        self.sky[(end + 2) * PP..].fill(LIGHT_MAX);
        self.block.fill(0);
        for y in 0..=end {
            for z in 0..P {
                let from = light::at(-1, y, z as i32 - 1);
                let to = (y + 1) * PP + z * P;
                self.sky[to..to + P].copy_from_slice(&self.light.sky[from..from + P]);
                if self.light.burning && y <= roof + BLOCK_ABOVE {
                    self.block[to..to + P].copy_from_slice(&self.light.block[from..from + P]);
                }
            }
        }

        let flags = &looks().flags;
        for (r, row) in self.rows.iter_mut().enumerate() {
            let mut bits = Row::default();
            for x in 0..P {
                let i = r * P + x;
                let id = self.pad[i];
                let f = u32::from(flags[id as usize % TABLE]);
                self.clear[i] = (f as u8 & OPAQUE) ^ 1;
                bits.opaque |= (f & 1) << x;
                bits.closed |= ((f | f >> 1) & 1) << x;
                bits.always |= (f >> 2 & 1) << x;
                bits.some |= u32::from(id != AIR) << x;
            }
            *row = bits;
        }
    }

    /// Уровни самого чанка: для игроков, мобов и F3
    fn own(&self, roof: usize) -> (Box<[u8; CHUNK_VOLUME]>, Option<Box<[u8; CHUNK_VOLUME]>>) {
        let filled = |level: u8| -> Box<[u8; CHUNK_VOLUME]> { vec![level; CHUNK_VOLUME].into_boxed_slice().try_into().unwrap() };
        let row = |y: usize, z: usize| {
            let from = light::at(0, y, z as i32);
            (from..from + CHUNK, y << 8 | z << 4)
        };
        let mut sky = filled(LIGHT_MAX);
        for y in 0..=roof {
            for z in 0..CHUNK {
                let (from, to) = row(y, z);
                sky[to..to + CHUNK].copy_from_slice(&self.light.sky[from]);
            }
        }
        let mut block = None;
        if self.light.burning {
            for y in 0..=(roof + BLOCK_ABOVE).min(HEIGHT - 1) {
                for z in 0..CHUNK {
                    let (from, to) = row(y, z);
                    let levels = &self.light.block[from];
                    if levels.iter().any(|&v| v > 0) {
                        block.get_or_insert_with(|| filled(0))[to..to + CHUNK].copy_from_slice(levels);
                    }
                }
            }
        }
        (sky, block)
    }
}

#[derive(Clone, Copy)]
struct Cells<'a> {
    pad: &'a [Id; PAD],
    clear: &'a [u8; PAD],
    sky: &'a [u8; PAD],
    block: &'a [u8; PAD],
}

/// 255 — уровень 14. Округление — как в прежней игре
const fn level(sum: usize, count: usize) -> u8 {
    let v = sum as f64 / count as f64 / LIGHT_MAX as f64 * 255.0;
    (v + 0.5) as u8 // положительные числа: отбросить дробь — то же, что округлить вниз
}
/// Свет блоков вершины по числу клеток вокруг неё и их сумме
static BLOCK_LEVEL: [[u8; 64]; 5] = {
    let mut table = [[0; 64]; 5];
    let mut count = 1;
    while count <= 4 {
        let mut sum = 0;
        while sum <= count * LIGHT_MAX as usize {
            table[count][sum] = level(sum, count);
            sum += 1;
        }
        count += 1;
    }
    table
};

#[inline]
fn shift(i: usize, step: isize) -> usize {
    i.wrapping_add_signed(step)
}

impl Cells<'_> {
    #[inline]
    fn opaque(&self, i: usize) -> bool {
        self.clear[i] == 0
    }

    /// Свет клетки: неба (в 1/12 уровня) и блоков
    #[inline]
    fn light(&self, i: usize) -> (u8, u8) {
        (self.sky[i] * 12, BLOCK_LEVEL[1][self.block[i] as usize & 63])
    }

    /// Угол грани: затенение и свет — среднее по клетке перед гранью и трём соседям, сплошные не в счёт
    #[inline]
    fn corner(&self, i: usize, front: usize, ring: [isize; 3]) -> (u8, u8, u8) {
        let [a, b, c] = ring.map(|s| shift(i, s));
        let open = [self.clear[a], self.clear[b], self.clear[c]];
        let count = open[0] + open[1] + open[2];
        // Обе стороны закрыты — угол тёмный, даже если диагональ свободна
        let ao = if open[0] | open[1] == 0 { 0 } else { count };
        let mean = |v: &[u8; PAD]| v[front] + v[a] * open[0] + v[b] * open[1] + v[c] * open[2];
        let sky = mean(self.sky) * [12, 6, 4, 3][count as usize & 3];
        let block = BLOCK_LEVEL[count as usize + 1][mean(self.block) as usize & 63];
        (ao, sky, block)
    }

    /// Качается ли угол листвы. Зависит только от самого угла — восьми клеток вокруг, поэтому у всех граней,
    /// сходящихся в нём, ответ одинаков и швы не расходятся. Угол у ствола или земли неподвижен
    #[inline]
    fn sways(&self, x: usize, y: usize, z: usize) -> bool {
        let i = y * PP + z * P + x;
        [i, i + P, i + PP, i + PP + P].iter().all(|&r| self.clear[r] & self.clear[r + 1] == 1)
    }

    /// Высота воды в углу — общая для соседних клеток, без ступеньки
    fn water_surface(&self, x: usize, y: usize, z: usize) -> f64 {
        let (mut sum, mut weight) = (0.0, 0.0);
        for (dz, dx) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
            let i = (y + 1) * PP + (z + dz) * P + x + dx;
            let id = self.pad[i];
            if !is_water(id) {
                continue;
            }
            let h = liquid_height(id, self.pad[i + PP]);
            if h == 1.0 {
                return 1.0;
            }
            let w = if h >= 0.8 { 10.0 } else { 1.0 };
            sum += h * w;
            weight += w;
        }
        if weight > 0.0 { sum / weight } else { 0.0 }
    }

    /// Глубина воды под углом 0…1 и доля столбцов вокруг него, где на этом слое берег
    fn water_corner(&self, x: usize, y: usize, z: usize) -> [f32; 2] {
        let (mut depth, mut shore) = (0, 0);
        for (dz, dx) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
            let i = (y + 1) * PP + (z + dz) * P + x + dx;
            depth += (0..WATER_DEPTH_MAX.min(y + 1)).take_while(|&d| is_water(self.pad[i - d * PP])).count();
            shore += usize::from(self.opaque(i) || self.pad[i] == ICE);
        }
        [(depth as f64 / (4 * WATER_DEPTH_MAX) as f64) as f32, (shore as f64 / 4.0) as f32]
    }

    /// Кромка на верхней грани: на неё заходят трава и песок соседей
    fn ground_edge(&self, i: usize, b: Id, base: Base) -> Option<(u16, u8)> {
        const STEP: [isize; 4] = [P as isize, -1, -(P as isize), 1];
        if self.pad[i + PP] != AIR {
            return None;
        }
        let (mut grass, mut sand) = (0, 0);
        for (side, step) in STEP.into_iter().enumerate() {
            let j = shift(i, step);
            if self.opaque(j + PP) {
                continue;
            }
            grass |= usize::from(self.pad[j] == GRASS) << side;
            sand |= usize::from(b == GRAVEL && self.pad[j] == SAND) << side;
        }
        let e = edges();
        let of = &e.of[base as usize];
        let strip = match sand << 4 | grass {
            0x50 => Some(&e.strip[0]),
            0xa0 => Some(&e.strip[1]),
            _ => None,
        };
        if b != SAND && strip.is_none() {
            return of[sand << 4 | grass];
        }
        let mut corners = 0;
        for side in 0..4 {
            let next = (side + 1) & 3;
            if grass & (1 << side | 1 << next) != 0 {
                continue;
            }
            let j = shift(i, STEP[side] + STEP[next]);
            corners |= usize::from(self.pad[j] == GRASS && !self.opaque(j + PP)) << side;
        }
        match strip {
            Some(strip) => strip[corners].or(of[sand << 4 | grass]),
            None => of[corners << 4 | grass],
        }
    }
}

struct Job<'a, S> {
    cells: Cells<'a>,
    tables: &'static Tables,
    looks: &'static Looks,
    rows: &'a [Row],
    origin: [i32; 2],
    sink: &'a mut S,
    details: u32,
    moving: Vec<Moving>,
}

/// Пучок травы, цветок
struct Sprite {
    tile: u16,
    pot: bool,
    scale: f64,
    sway: f64,
    rotation: f64,
}

impl<S: Sink> Job<'_, S> {
    fn run(&mut self, top: usize) {
        for y in 0..=top {
            if y % CHUNK == 0 {
                self.sink.section(y / CHUNK);
            }
            for z in 0..CHUNK {
                let r = (y + 1) * P + z + 1;
                let (here, up, down, north, south) =
                    (self.rows[r], self.rows[r + P], self.rows[r - P], self.rows[r - 1], self.rows[r + 1]);
                // Клетки, закрытые со всех шести сторон, пропускаем сразу целым рядом
                let shut =
                    |of: fn(&Row) -> u32| (of(&here) << 1) & (of(&here) >> 1) & of(&up) & of(&down) & of(&north) & of(&south);
                let water = here.closed & !here.opaque;
                let hidden = (shut(|r| r.opaque) & !water) | (shut(|r| r.closed) & water);
                let mut work = (here.some & (here.always | !hidden)) >> 1 & 0xffff;
                while work != 0 {
                    self.cell(work.trailing_zeros() as usize, y, z);
                    work &= work - 1;
                }
            }
        }
    }

    fn detail(&mut self, q: &Quad) {
        self.details += 1;
        self.sink.detail(q);
    }

    fn cell(&mut self, x: usize, y: usize, z: usize) {
        let (c, t, l) = (self.cells, self.tables, self.looks);
        let i = (y + 1) * PP + (z + 1) * P + x + 1;
        let mut b = c.pad[i];
        let (wx, wz) = (self.origin[0] + x as i32, self.origin[1] + z as i32);
        let at = [x as f64, y as f64, z as f64];
        let above = c.pad[i + PP];

        // Дополнительный подлесок существует только в меше и не мешает ставить блоки
        let (tuft, wild) = (t.tuft[b as usize], l.wild[b as usize]);
        let mut decorated = false;
        if wild != Wild::No || (tuft != 0 && above == AIR && c.sky[i + PP] >= 10) {
            let decor = tuft != 0;
            let r = hash2(wx, wz, 8359);
            let patch = hash2(wx >> 2, wz >> 2, 227);
            let share = if b == GRASS { 0.12 + 0.36 * patch } else { 0.05 + 0.25 * patch };
            if !decor || r < share * if b == SNOWY_GRASS { 0.3 } else { 1.0 } {
                let tile = match wild {
                    _ if decor => tuft,
                    Wild::Fern => tile::WILD_FERN,
                    Wild::Bush => tile::WILD_BUSH,
                    _ if patch < 0.15 => tile::WILD_HEATHER,
                    _ if patch < 0.3 => tile::WILD_BUTTERCUP,
                    _ if r < 0.32 => tile::WILD_FOXTAIL,
                    _ => tile::WILD_RUSH,
                };
                let aside = |salt| if decor { (hash2(wx, wz, salt) - 0.5) * 0.28 } else { 0.0 };
                let scale = if decor { 0.62 + hash2(wx, wz, 71) * 0.36 } else { 1.0 };
                let place = [at[0] + aside(93), at[1] + f64::from(u8::from(decor)), at[2] + aside(94)];
                let sprite = Sprite { tile, pot: false, scale, sway: 0.11, rotation: hash2(wx, wz, 734) };
                self.sprite(place, &sprite, c.light(if decor { i + PP } else { i }));
                decorated = true;
            }
            if !decor {
                return;
            }
        }
        if b == LILY_PAD {
            self.lily(at, wx, wz, c.light(i));
            return;
        }
        if !decorated && above == AIR && c.sky[i + PP] >= 5 && l.litter[b as usize] {
            self.ground(i + PP, [x, y + 1, z], wx, wz, b);
        }
        // Полублок в воде: Some(в верхней ли он половине)
        let mut soaked = None;
        if !t.models[b as usize].is_empty() {
            if let Some((tile, pot)) = l.bloom[b as usize] {
                let sprite = Sprite { tile, pot, scale: 1.0, sway: if pot { 0.04 } else { 0.11 }, rotation: 0.0 };
                self.sprite(at, &sprite, c.light(i));
            }
            if !l.flower[b as usize] {
                self.model(i, [x, y, z], &l.parts[b as usize]);
            }
            let Some(home) = t.home[b as usize].as_ref().filter(|h| h.wet != 0) else { return };
            soaked = Some(home.up);
            b = if home.wet == 2 { SPRING_WATER } else { WATER };
        }
        self.faces(i, [x, y, z], b, soaked);
    }

    /// Грани куба, воды и лавы
    fn faces(&mut self, i: usize, cell: [usize; 3], b: Id, soaked: Option<bool>) {
        let (c, t, l) = (self.cells, self.tables, self.looks);
        let [x, y, z] = cell;
        let above = c.pad[i + PP];
        let (water, lava) = (is_water(b), is_lava(b));
        let leaves = t.leaf_kind[b as usize] == 1;
        let solid = t.opaque[b as usize] == 1;
        // У одиночных блоков оставляем обычные грани. В кроне расправляем наружные листья
        let spray = l.spray[b as usize];
        let crown = spray != 0 && FACES.iter().any(|f| t.leaf_kind[c.pad[shift(i, f.step)] as usize] == 1);
        // Низкий блок: верх на высоте low, у боковых граней — нижняя доля плитки, как будто срезан сверху
        let low = if lava { lava_height(b, above) } else { f64::from(t.low[b as usize]) };
        let height = match soaked {
            Some(true) => 0.5,
            _ if water => liquid_height(b, above),
            _ if low == 0.0 => 1.0,
            _ => low,
        };
        let base = match b {
            SAND => Some(Base::Sand),
            GRAVEL => Some(Base::Gravel),
            DIRT => Some(Base::Dirt),
            _ => None,
        };

        for (f, face) in FACES.iter().enumerate() {
            let next = shift(i, face.step);
            let nb = c.pad[next];
            let upright = f != 2 && f != 3;
            if lava && blocks::is_lava(nb) && (!upright || lava_height(nb, c.pad[next + PP]) >= low) {
                continue;
            }
            if soaked.is_some_and(|up| f == if up { 3 } else { 2 }) {
                continue;
            }
            let other = l.flags[nb as usize];
            if other & (SLAB | SLAB_UP) != 0 && !upright && (other & SLAB_UP != 0) == (f == 2) {
                continue;
            }
            if water && upright && t.home[nb as usize].as_ref().is_some_and(|h| h.wet != 0) {
                continue;
            }
            // Верх низкого блока виден всегда: между ним и блоком сверху есть зазор
            let low_top = low > 0.0 && low < 1.0 && f == 3;
            let same = !lava && nb == b && t.cull_same[b as usize] == 1;
            if !low_top && (other & OPAQUE != 0 || (water && other & LIQUID != 0) || same) {
                continue;
            }
            // Вода примёрзла ко льду: между ними видна только грань льда
            if water && nb == ICE && (f != 3 || height == 1.0) {
                continue;
            }
            let (ring, front) = if low_top { (&face.low_ring, i) } else { (&face.ring, next) };
            let edge = base.filter(|_| f == 3).and_then(|base| c.ground_edge(i, b, base));
            let (tile, turns) = edge.unwrap_or_else(|| {
                let (part, turns) = face.lie(face.tile, t.lying[b as usize]);
                (t.tile_of[b as usize][part], turns)
            });

            let (mut ao, mut sky, mut block) = ([0; 4], [0; 4], [0; 4]);
            for k in 0..4 {
                (ao[k], sky[k], block[k]) = c.corner(i, front, ring[k]);
            }
            if water {
                ao = [3; 4];
            }
            // Режем по паре углов с большей суммой яркости: тёмный угол — вне диагонали
            let split = ao[0] + ao[3] > ao[1] + ao[2];
            let mut sway = 0;
            if leaves {
                for (k, corner) in face.corners.iter().enumerate() {
                    let [cx, cy, cz] = corner.at.map(usize::from);
                    sway |= u8::from(c.sways(x + cx, y + cy, z + cz)) << k;
                }
            }

            if b == ICE {
                let mut q = Quad { tile, side: f as u8, ao, sky, block, ..Quad::default() };
                for (k, corner) in face.corners.iter().enumerate() {
                    let [cx, cy, cz] = corner.at.map(usize::from);
                    q.pos[k] = [(x + cx) as f32, (y + cy) as f32, (z + cz) as f32];
                    if f != 2 && y > 0 {
                        q.aux[k] = [c.water_corner(x + cx, y - 1, z + cz)[0], 0.0];
                    }
                }
                self.sink.water(&q);
                continue;
            }

            let fan = crown && nb == AIR;
            if !fan && !water && low == 0.0 {
                let wet = if solid && f != 2 && is_water(nb) { self.water_line(next, f == 3) } else { 0 };
                let q = CubeFace { cell: cell.map(|v| v as u8), side: f as u8, tile, turns, split, ao, sky, block, wet, sway };
                match self.near(i, f, b) {
                    Some(near) => self.sink.blend(&q, &near),
                    None if solid => self.sink.solid(&q),
                    None => self.sink.cutout(&q),
                }
                continue;
            }

            let mut q = Quad { tile, side: f as u8, split, ao, sky, block, ..Quad::default() };
            let mut variation = 0.0;
            let mut turns = turns;
            if fan {
                variation = hash2(self.origin[0] + x as i32, self.origin[1] + z as i32, 572 + (y * 6 + f) as i32);
                q.tile = spray;
                turns = (variation * 4.0) as u8;
            }
            let cut = if low != 0.0 && face.tile == 1 { low - 0.01 } else { 0.99 };
            let bottom = if soaked == Some(false) { 0.5 } else { 0.0 };
            for (k, corner) in face.corners.iter().enumerate() {
                let [cx, cy, cz] = corner.at.map(usize::from);
                let surface = if water && soaked.is_none() { c.water_surface(x + cx, y, z + cz) } else { height };
                q.pos[k] = [(x + cx) as f32, (y as f64 + if cy == 1 { surface } else { bottom }) as f32, (z + cz) as f32];
                let (mut u, mut v) = (corner.uv[0], corner.uv[1]);
                for _ in 0..turns {
                    (u, v) = (1 - v, u);
                }
                q.uv[k] = [if u == 1 { 0.99 } else { 0.01 }, if v == 1 { cut as f32 } else { 0.01 }];
                if water {
                    q.aux[k] = c.water_corner(x + cx, y, z + cz);
                } else if sway >> k & 1 == 1 {
                    q.aux[k] = [1.0, 0.0];
                    if fan {
                        // Наклон и вылет меняются по координатам, чтобы соседние веера не лежали в одной плоскости
                        let tilt = 0.09 + 0.16 * variation + (f64::from(u) - 0.5) * 0.43 + (f64::from(v) - 0.5) * 0.29;
                        for a in 0..3 {
                            let push = match face.dir[a] {
                                0 => (f64::from(corner.at[a]) - 0.5) * 0.62,
                                d => f64::from(d) * tilt,
                            };
                            q.pos[k][a] = (f64::from(q.pos[k][a]) + push) as f32;
                        }
                    }
                }
            }
            if water {
                self.sink.water(&q);
            } else {
                self.detail(&q);
            }
        }
    }

    /// Плитки вокруг грани, если к какой-то из них она переходит. Чаще всего вокруг то же самое
    #[inline]
    fn near(&self, i: usize, f: usize, b: Id) -> Option<Near> {
        let (pad, t, l) = (self.cells.pad, self.tables, self.looks);
        let face = &FACES[f];
        if !l.merge[b as usize] || face.beside.iter().all(|&s| pad[shift(i, s)] == b) {
            return None;
        }
        let own = t.tile_of[b as usize][face.tile];
        // Сосед виден, если перед ним не стоит блок и на нём не лежит полублок
        let cover = OPAQUE | [0, 0, SLAB_UP, SLAB, 0, 0][f];
        let mut tiles = [Near::ALONE; 8];
        for (k, (tile, &s)) in tiles.iter_mut().zip(&face.beside).enumerate() {
            let j = shift(i, s);
            let id = pad[j] as usize;
            if l.merge[id] && l.flags[pad[shift(j, face.step)] as usize] & cover == 0 {
                // Трава свисает только у верха своего блока: к тому, что под ним, он подходит землёй
                let hangs = face.tile == 1 && matches!(k, 2 | 4 | 5);
                *tile = t.tile_of[id][if hangs { 2 } else { face.tile }];
            }
        }
        tiles.iter().any(|&t| t != own && t != Near::ALONE).then_some(Near { own, tiles })
    }

    /// Высота воды над основанием грани, в шестнадцатых блока
    fn water_line(&self, next: usize, top: bool) -> u8 {
        let pad = self.cells.pad;
        let (mut j, mut depth) = (next, usize::from(top));
        while depth < 13 && is_water(pad[j + PP]) {
            j += PP;
            depth += 1;
        }
        round((depth as f64 + liquid_height(pad[j], AIR)) * 16.0) as u8
    }

    /// Луговая трава растёт тремя пучками с разными основаниями. Цветы сохраняют две диагонали
    fn sprite(&mut self, at: [f64; 3], s: &Sprite, (sky, block): (u8, u8)) {
        let size = if s.pot { 10.0 / 16.0 } else { 1.0 };
        let radius = s.scale * size * FRAC_1_SQRT_2 / 2.0;
        let grass = s.tile == tile::WILD_TUFT || s.tile == tile::WILD_RUSH;
        let base = at[1] + if s.pot { 0.385 } else { 0.0 };
        for n in 0..if grass { 3 } else { 2 } {
            let angle = (s.rotation + 0.08 + n as f64 / 3.0) * PI * 2.0;
            let (dx, dz) = match n {
                _ if grass => (cos(angle), sin(angle)),
                0 => (1.0, -1.0),
                _ => (1.0, 1.0),
            };
            let height = size * s.scale * if grass { [0.78, 1.0, 0.64][n] } else { 1.0 };
            for side in [-1.0, 1.0] {
                let mut q = Quad { tile: s.tile, side: Quad::PLAIN, sky: [sky; 4], block: [block; 4], ..Quad::default() };
                for k in 0..4 {
                    let (right, up) = (k & 1, k >> 1);
                    let d = if right == 1 { 1.0 } else { -1.0 } * radius * side;
                    let offset = if grass { s.scale * (0.105 + up as f64 * 0.14) } else { 0.0 };
                    q.pos[k] = [
                        (at[0] + 0.5 + d * dx - offset * dz) as f32,
                        (base + up as f64 * height) as f32,
                        (at[2] + 0.5 + d * dz + offset * dx) as f32,
                    ];
                    let far = if side > 0.0 { right == 1 } else { right == 0 };
                    q.uv[k] = [
                        ((1.0 - size) / 2.0 + if far { size - 0.01 } else { 0.01 }) as f32,
                        if up == 1 { size - 0.01 } else { 0.01 } as f32,
                    ];
                    q.aux[k] = [(up as f64 * s.sway) as f32, 0.0];
                }
                self.detail(&q);
            }
        }
    }

    /// Плоская картинка чуть выше грани, повёрнутая на `turns` четвертей оборота. `below` — видна и снизу
    fn flat(&mut self, at: [f64; 3], tile: u16, scale: f64, turns: i32, (sky, block): (u8, u8), below: bool) {
        let mut q = Quad { tile, side: Quad::PLAIN, sky: [sky; 4], block: [block; 4], ..Quad::default() };
        for (k, c) in FACES[3].corners.iter().enumerate() {
            let (mut u, mut v) = (c.uv[0], c.uv[1]);
            for _ in 0..turns {
                (u, v) = (1 - v, u);
            }
            let place = |a: usize| (at[a] + 0.5 + (f64::from(c.at[a]) - 0.5) * scale) as f32;
            q.pos[k] = [place(0), at[1] as f32, place(2)];
            q.uv[k] = [u, v].map(|t| if t == 1 { 0.99 } else { 0.01 });
        }
        self.detail(&q);
        if below {
            q.pos.swap(1, 2);
            q.uv.swap(1, 2);
            self.detail(&q);
        }
    }

    /// Кувшинка: лист на самой воде (клетка под ним), на каждой третьей — цветок
    fn lily(&mut self, at: [f64; 3], wx: i32, wz: i32, light: (u8, u8)) {
        let r = hash2(wx, wz, 3319);
        let at = [at[0], at[1] - SURFACE_DROP + 0.03, at[2]];
        self.flat(at, tile::BLOOM_LILY_PAD, 0.8 + r * 0.2, (r * 40.0) as i32 % 4, light, true);
        if r < 0.34 {
            self.sprite(at, &Sprite { tile: tile::LILY_BLOOM, pot: false, scale: 0.72, sway: 0.02, rotation: 0.0 }, light);
        }
    }

    /// Мелочи на земле: камешки, веточки, мох. `i` — клетка над землёй
    fn ground(&mut self, i: usize, cell: [usize; 3], wx: i32, wz: i32, b: Id) {
        let r = hash2(wx, wz, 4127);
        if r >= 0.46 {
            return;
        }
        let (c, t) = (self.cells, self.tables);
        let soil = t.soil_kind[b as usize] == 1;
        let above = (1..=10).take_while(|j| cell[1] + j < HEIGHT).map(|j| c.pad[i + j * PP] as usize);
        let woodland =
            above.into_iter().find(|&id| t.leaf_kind[id] == 1 || t.opaque[id] == 1).is_some_and(|id| t.leaf_kind[id] == 1);
        let damp = woodland || c.sky[i] <= 11 || b == MOSSY_STONE;
        let variation = hash2(wx, wz, 563);
        if r < if soil { 0.047 } else { 0.12 } {
            self.model(i, cell, &self.looks.pebbles[(variation * 3.0) as usize]);
            return;
        }
        if soil && damp && r < if woodland { 0.15 } else { 0.095 } {
            return;
        }
        let twigs = match (woodland, damp) {
            (true, _) => 0.28,
            (_, true) => 0.16,
            _ => 0.083,
        };
        let twig = soil && r < twigs;
        if !twig && (!damp || r >= if woodland { 0.46 } else { 0.26 }) {
            return;
        }
        // Плоская подстилка с поворотом на четверть оборота, чуть выше грани земли
        let at = [cell[0] as f64, cell[1] as f64 + 0.009, cell[2] as f64];
        let tile = if twig { tile::TWIG } else { tile::MOSS };
        self.flat(at, tile, 0.65 + hash2(wx, wz, 722) * 0.34, (variation * 4.0) as i32, c.light(i), false);
    }

    /// Модель из готовых граней
    fn model(&mut self, i: usize, cell: [usize; 3], parts: &[Part]) {
        let c = self.cells;
        let (sky, block) = c.light(i);
        let around: [u8; 6] = std::array::from_fn(|f| self.looks.flags[c.pad[shift(i, FACES[f].step)] as usize]);
        let at = cell.map(|v| v as f64);
        for part in parts {
            let start = self.details;
            for piece in &part.pieces {
                if piece.hidden & around[piece.quad.side as usize] != 0 {
                    continue;
                }
                let mut q = Quad { sky: [sky; 4], block: [block; 4], ..piece.quad };
                for (to, from) in q.pos.iter_mut().zip(&piece.local) {
                    *to = std::array::from_fn(|a| (at[a] + from[a]) as f32);
                }
                self.detail(&q);
            }
            if part.motion != 0 && start < self.details {
                self.moving.push(Moving {
                    cell: cell.map(|v| v as u8),
                    id: c.pad[i],
                    motion: part.motion,
                    quads: start..self.details,
                });
            }
        }
    }
}

const _: () = assert!(ALWAYS == 4 && LIQUID == 2 && OPAQUE == 1); // на эти биты рассчитан `Mesher::copy`
