//! Мир у игрока: чанки вокруг него, догрузка и выгрузка, свои и чужие изменения.
//!
//! Чанк создаётся по зерну, его изменения запрашиваются у сервера; модель строится только после ответа — иначе на миг
//! мелькнул бы «неизменённый» мир. У чанка есть счётчик версий: изменился, пока его собирали, — результат
//! выбрасывается. Свои блоки игрока пересобираются сразу, в этом же кадре. Модели, отданные на сборку в одном кадре,
//! показываются тоже вместе: на стыке чанков ничего не мигает.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;

use dreamland_core::blocks::shapes::{Blocks, model_hit};
use dreamland_core::blocks::{AIR, BEDROCK, Id, is_water, is_water_source, tables};
use dreamland_core::config::{CHUNK, CHUNK_VOLUME, HEIGHT, WORLD_LIMIT};
use dreamland_core::items::using::Target;
use dreamland_core::math::{Point, floor, sign};
use dreamland_core::mesh::Mesher;
use dreamland_core::mesh::pack::QuadBits;
use dreamland_core::world::{Chunk, Generator, Rules, block_index};

use crate::crew::{At, Crew, Done, Job, Nine, Ready, build};
use crate::doors::Moving;

/// Задач сборки за кадр: одна пачка
const MESH_PER_FRAME: usize = 8;
/// Новых чанков за кадр: видеокарта получает их модели без рывка
const NEW_PER_FRAME: usize = 2;
/// Запросы чанков копятся столько секунд и уходят одним сообщением
const NEED_EVERY: f64 = 0.05;
/// Чанков в одном запросе
const NEED_MAX: usize = 64;
/// Задач каждого вида на поток: больше — и ближние чанки ждут, пока соберутся дальние
const JOBS_PER_WORKER: usize = 3;
/// Чанк выгружается, когда отстал от дальности больше чем на столько
pub const KEEP: i32 = 3;
const LIMIT: i32 = (WORLD_LIMIT + CHUNK as i32 - 1) / CHUNK as i32;
const SIZE: i32 = CHUNK as i32;
/// Уровень неба там, где чанка ещё нет: как под открытым небом
const OPEN: u8 = 14;

fn inside((cx, cz): At) -> bool {
    cx.abs().max(cz.abs()) <= LIMIT
}

pub fn chunk_of(v: f64) -> i32 {
    (v / f64::from(SIZE)).floor() as i32
}

/// Что сделать с моделями чанков на видеокарте. Изменения одного кадра показываются вместе
pub enum Model {
    Ready(At, Box<Ready>),
    Gone(At),
    /// Часть повернулась: чанк, с какой свободной грани и сами грани
    Turned(At, u32, Vec<QuadBits>),
}

struct Entry {
    chunk: Arc<Chunk>,
    /// Изменения поверх генерации
    mods: HashMap<u16, Id>,
    /// Модель уже есть
    meshed: bool,
    /// Изменения от сервера получены
    ready: bool,
    version: u32,
    /// Версия, которую сейчас собирает рабочий поток
    meshing: Option<u32>,
    sky: Option<Box<[u8; CHUNK_VOLUME]>>,
    block: Option<Box<[u8; CHUNK_VOLUME]>>,
    /// Двери, крышки, факелы
    moving: Vec<Moving>,
}

/// Пачка чанков, которые собираются вместе
struct Batch {
    left: usize,
    /// Чанк, его версия и модель
    list: Vec<(At, u32, Option<Box<Ready>>)>,
}

/// Среднее и худшее время, мс
#[derive(Clone, Copy, Debug, Default)]
pub struct Cost {
    pub count: u32,
    pub sum: f32,
    pub worst: f32,
}

impl Cost {
    fn add(&mut self, ms: f32) {
        self.count += 1;
        self.sum += ms;
        self.worst = self.worst.max(ms);
    }

    pub fn mean(&self) -> f32 {
        self.sum / self.count.max(1) as f32
    }
}

/// Первый непустой блок на луче и грань, в которую он попал
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Hit {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub block: Id,
    pub normal: [i32; 3],
    pub distance: f64,
    /// Высота точки попадания внутри клетки
    pub hit_y: f64,
}

impl Hit {
    pub fn cell(&self) -> [i32; 3] {
        [self.x, self.y, self.z]
    }
    pub fn target(&self) -> Target {
        Target { x: self.x, y: self.y, z: self.z, block: self.block }
    }
}

/// Для отладочного экрана
#[derive(Clone, Copy, Debug, Default)]
pub struct Queues {
    pub loaded: usize,
    pub gen_jobs: usize,
    pub mesh_jobs: usize,
    pub workers: usize,
}

pub struct World {
    /// Для главного потока: высота земли, биом, точка появления
    pub generator: Generator,
    pub radius: i32,
    /// Есть сервер: чанк готов, только когда пришли его изменения
    online: bool,
    chunks: HashMap<At, Entry>,
    /// Чанки вокруг, от ближних к дальним
    near: Vec<(At, f64)>,
    crew: Crew,
    generating: HashSet<At>,
    building: usize,
    batches: HashMap<u32, Batch>,
    last_batch: u32,
    /// Готовые пачки ждут своего кадра
    fresh: VecDeque<Batch>,
    /// Собранные чанки, которые изменились
    dirty: HashSet<At>,
    /// То же, но это блоки самого игрока: в этом же кадре
    urgent: HashSet<At>,
    /// Сборщики главного потока: свой блок на углу затрагивает до четырёх чанков
    own: Vec<Mesher>,
    /// Изменения каких чанков спросить у сервера
    need: VecDeque<[i32; 2]>,
    asked: f64,
    center: Option<At>,
    changed: bool,
    pub models: Vec<Model>,
    pub born: Cost,
    pub built: Cost,
}

/// Сколько чанков бывает загружено при такой дальности
pub fn most_chunks(radius: i32) -> u32 {
    ((radius + KEEP) * 2 + 1).pow(2) as u32
}

fn around_of(radius: i32) -> Vec<(At, f64)> {
    let r = radius + 1;
    let mut near: Vec<(At, f64)> = (-r..=r)
        .flat_map(|dz| (-r..=r).map(move |dx| ((dx, dz), f64::from(dx).hypot(f64::from(dz)))))
        .filter(|&(_, d)| d <= f64::from(r) + 0.5)
        .collect();
    near.sort_by(|a, b| a.1.total_cmp(&b.1));
    near
}

impl World {
    /// `online` — изменения чанков пришлёт сервер; `begin` — см. [`Crew::new`]
    pub fn new(seed: i32, rules: impl Into<Rules>, radius: i32, online: bool, begin: fn()) -> Self {
        let rules = rules.into();
        Self {
            generator: Generator::new(seed, rules.clone()),
            radius,
            online,
            chunks: HashMap::new(),
            near: around_of(radius),
            crew: Crew::new(seed, rules, begin),
            generating: HashSet::new(),
            building: 0,
            batches: HashMap::new(),
            last_batch: 0,
            fresh: VecDeque::new(),
            dirty: HashSet::new(),
            urgent: HashSet::new(),
            own: Vec::new(),
            need: VecDeque::new(),
            asked: f64::NEG_INFINITY,
            center: None,
            changed: true,
            models: Vec::new(),
            born: Cost::default(),
            built: Cost::default(),
        }
    }

    pub fn set_radius(&mut self, radius: i32) {
        if radius != self.radius {
            self.radius = radius;
            self.near = around_of(radius);
            self.changed = true;
            self.unload();
        }
    }

    pub fn workers(&self) -> usize {
        self.crew.size()
    }

    fn entry(&self, x: i32, z: i32) -> Option<&Entry> {
        self.chunks.get(&(x.div_euclid(SIZE), z.div_euclid(SIZE)))
    }

    /// Готовые чанки от ближних к дальним: место, чанк и его версия — чья память и сколько раз менялся
    pub fn seen_from(&self, cx: i32, cz: i32) -> impl Iterator<Item = (At, &Chunk, (usize, u32))> {
        self.near.iter().filter_map(move |&((dx, dz), _)| {
            let at = (cx + dx, cz + dz);
            let e = self.chunks.get(&at).filter(|e| e.ready)?;
            Some((at, &*e.chunk, (Arc::as_ptr(&e.chunk) as usize, e.version)))
        })
    }

    /// Небесный свет 0…14 в клетке (днём); чанк ещё без модели — как под открытым небом
    pub fn light(&self, x: i32, y: i32, z: i32) -> u8 {
        if y < 0 {
            return 0;
        }
        if y >= HEIGHT as i32 {
            return OPEN;
        }
        self.entry(x, z)
            .and_then(|e| e.sky.as_ref())
            .map_or(OPEN, |sky| sky[block_index(x.rem_euclid(SIZE), y, z.rem_euclid(SIZE))])
    }

    /// Свет блоков 0…14
    pub fn block_light(&self, x: i32, y: i32, z: i32) -> u8 {
        if !(0..HEIGHT as i32).contains(&y) {
            return 0;
        }
        self.entry(x, z)
            .and_then(|e| e.block.as_ref())
            .map_or(0, |light| light[block_index(x.rem_euclid(SIZE), y, z.rem_euclid(SIZE))])
    }

    /// Меняет блок и запоминает изменение; true — что-то изменилось. Чанка нет — ничего не храним: его изменения
    /// придут вместе с ним. `urgent` — блок поставил или сломал сам игрок
    pub fn set(&mut self, x: i32, y: i32, z: i32, id: Id, urgent: bool) -> bool {
        if !(0..HEIGHT as i32).contains(&y) || x.abs() > WORLD_LIMIT || z.abs() > WORLD_LIMIT {
            return false;
        }
        let at = (x.div_euclid(SIZE), z.div_euclid(SIZE));
        let (lx, lz) = (x.rem_euclid(SIZE), z.rem_euclid(SIZE));
        let Some(e) = self.chunks.get_mut(&at) else { return false };
        let i = block_index(lx, y, lz);
        e.mods.insert(i as u16, id);
        let old = e.chunk.data[i];
        if old == id {
            return false;
        }
        let chunk = Arc::make_mut(&mut e.chunk);
        chunk.data[i] = id;
        // Смена покрова и фактуры земли — один меш, в том числе при откате предсказания.
        let snow = |b| b == dreamland_core::blocks::SNOW || dreamland_core::blocks::land::snow_depth(b).is_some();
        if y > 0 && snow(old) != snow(id) {
            let below = i - SIZE as usize * SIZE as usize;
            chunk.data[below] = dreamland_core::blocks::land::turf_under(chunk.data[below], id);
        }
        chunk.dim.retain(|d| usize::from(d.0) != i);
        self.changed = true;
        // Поворот створки, соединения ограды, рост посева не меняют свет у соседей
        let t = tables();
        let (new, was) = (id as usize, old as usize);
        let farm = t.farm[new].as_ref().zip(t.farm[was].as_ref()).is_some_and(|(a, b)| a.item == b.item);
        let home = t.home[new].as_ref().zip(t.home[was].as_ref()).is_some_and(|(a, b)| a.item == b.item && !a.slab);
        if farm || home {
            e.version += 1;
            if e.meshed {
                self.dirty.insert(at);
            }
            return true;
        }
        if id != AIR && y > chunk.max_y {
            chunk.max_y = y;
        }
        // Свой чанк и соседи по краю (общие грани и затенение) — сразу, если это блок игрока; остальные соседи — следом:
        // свет от изменения расходится до 14 блоков
        let side = |v: i32| i32::from(v == SIZE - 1) - i32::from(v == 0);
        self.relight(at, urgent.then(|| (side(lx), side(lz))));
        true
    }

    /// Чанк и восемь соседей — пересобрать. `own` — блок поставил сам игрок и у какого он края: эти чанки — сразу
    fn relight(&mut self, at: At, own: Option<(i32, i32)>) {
        for dz in -1..=1 {
            for dx in -1..=1 {
                let at = (at.0 + dx, at.1 + dz);
                let Some(n) = self.chunks.get_mut(&at) else { continue };
                n.version += 1;
                if n.meshed {
                    let edge = own.is_some_and(|(xs, zs)| (dx == 0 || dx == xs) && (dz == 0 || dz == zs));
                    if edge { &mut self.urgent } else { &mut self.dirty }.insert(at);
                }
            }
        }
    }

    /// Огонь в этой клетке светит слабее: `level` вместо обычного. Модели меняются, только когда сменился уровень
    pub fn dim(&mut self, [x, y, z]: [i32; 3], level: u8) {
        let at = (x.div_euclid(SIZE), z.div_euclid(SIZE));
        let Some(e) = self.chunks.get_mut(&at).filter(|_| (0..HEIGHT as i32).contains(&y)) else { return };
        let i = block_index(x.rem_euclid(SIZE), y, z.rem_euclid(SIZE));
        let full = tables().emit[e.chunk.data[i] as usize];
        if e.chunk.dimmed(i).unwrap_or(full) == level.min(full) {
            return;
        }
        let chunk = Arc::make_mut(&mut e.chunk);
        chunk.dim.retain(|d| usize::from(d.0) != i);
        if level < full {
            chunk.dim.push((i as u16, level));
        }
        self.changed = true;
        self.relight(at, None);
    }

    /// Ответ сервера: все изменения чанка. Полностью заменяет то, что было: правки, которых в ответе нет,
    /// возвращаются к созданному блоку. false — чанк уже выгружен
    pub fn apply(&mut self, (cx, cz): At, mods: &[(u16, Id)]) -> bool {
        let Some(e) = self.chunks.get(&(cx, cz)) else { return false };
        let want: HashMap<u16, Id> = mods.iter().copied().collect();
        let mut gone: Vec<u16> = e.mods.keys().copied().filter(|i| !want.contains_key(i)).collect();
        let cell = |i: u16| (cx * SIZE + i32::from(i & 15), i32::from(i >> 8), cz * SIZE + i32::from(i >> 4 & 15));
        if !gone.is_empty() {
            gone.sort_unstable();
            let born = self.generator.generate_chunk(cx, cz);
            for i in gone {
                let (x, y, z) = cell(i);
                self.set(x, y, z, born.data[i as usize], false);
            }
        }
        if let Some(e) = self.chunks.get_mut(&(cx, cz)) {
            e.mods.clear();
            e.ready = true;
        }
        self.changed = true;
        for &(i, id) in mods {
            let (x, y, z) = cell(i);
            self.set(x, y, z, id, false);
        }
        true
    }

    /// После переподключения: спросить изменения всех чанков заново (видимые модели остаются на месте)
    pub fn refetch(&mut self) {
        self.need.clear();
        self.need.extend(self.chunks.keys().map(|&(cx, cz)| [cx, cz]));
    }

    /// Изменения каких чанков пора спросить у сервера. Не каждый кадр: сервер отключил бы за частые сообщения
    pub fn ask(&mut self, now: f64) -> Option<Vec<[i32; 2]>> {
        if self.need.is_empty() || (self.need.len() < NEED_MAX && now - self.asked < NEED_EVERY) {
            return None;
        }
        self.asked = now;
        let n = self.need.len().min(NEED_MAX);
        Some(self.need.drain(..n).collect())
    }

    /// Луч из точки по направлению `dir`: клетки по порядку, от грани к грани
    fn march<R>(origin: Point, dir: Point, max: f64, mut visit: impl FnMut([i32; 3], [i32; 3]) -> Option<R>) -> Option<R> {
        let mut cell = [floor(origin.x), floor(origin.y), floor(origin.z)];
        let step: [i32; 3] = std::array::from_fn(|a| sign(dir.axis(a)) as i32);
        let each: [f64; 3] = std::array::from_fn(|a| if step[a] == 0 { f64::INFINITY } else { (1.0 / dir.axis(a)).abs() });
        let mut next: [f64; 3] = std::array::from_fn(|a| match step[a] {
            1 => (f64::from(cell[a]) + 1.0 - origin.axis(a)) * each[a],
            -1 => (origin.axis(a) - f64::from(cell[a])) * each[a],
            _ => f64::INFINITY,
        });
        let (mut normal, mut t) = ([0; 3], 0.0);
        while t <= max {
            if let Some(r) = visit(cell, normal) {
                return Some(r);
            }
            let a = if next[0] < next[1] && next[0] < next[2] {
                0
            } else if next[1] < next[2] {
                1
            } else {
                2
            };
            cell[a] += step[a];
            t = next[a];
            next[a] += each[a];
            normal = [0; 3];
            normal[a] = -step[a];
        }
        None
    }

    /// Готовые чанки
    pub fn chunks_ready(&self) -> Vec<At> {
        self.chunks.iter().filter(|(_, e)| e.ready).map(|(&at, _)| at).collect()
    }

    /// Чанков и байт в их массивах
    pub fn weight(&self) -> (usize, usize) {
        let light = |e: &Entry| usize::from(e.sky.is_some()) + usize::from(e.block.is_some());
        (self.chunks.len(), self.chunks.values().map(|e| CHUNK_VOLUME * (size_of::<Id>() + light(e))).sum())
    }

    /// Сколько таких блоков в чанке, где эта клетка
    pub fn count(&self, x: i32, z: i32, of: impl Fn(Id) -> bool) -> usize {
        let at = (x.div_euclid(CHUNK as i32), z.div_euclid(CHUNK as i32));
        self.chunks.get(&at).map_or(0, |e| e.chunk.data.iter().filter(|&&b| of(b)).count())
    }

    /// Первый непустой блок (вода и лава для луча прозрачны) и грань, в которую луч попал
    pub fn raycast(&self, origin: Point, dir: Point, max: f64) -> Option<Hit> {
        Self::march(origin, dir, max, |[x, y, z], normal| {
            let block = self.loaded(x, y, z).filter(|&b| b != AIR && !liquid(b))?;
            let (normal, distance) = if tables().models[block as usize].is_empty() {
                // Грань, через которую луч вошёл; начало внутри блока — грани нет
                let distance = match (0..3).find(|&a| normal[a] != 0) {
                    Some(a) => (f64::from([x, y, z][a] + i32::from(normal[a] > 0)) - origin.axis(a)) / dir.axis(a),
                    None => (f64::from(z) - origin.z) / dir.z,
                };
                (normal, distance)
            } else {
                let hit = model_hit(block, x, y, z, origin, dir, max)?;
                (hit.normal, hit.distance)
            };
            Some(Hit { x, y, z, block, normal, distance, hit_y: origin.y + distance * dir.y - f64::from(y) })
        })
    }

    /// Не заслоняют ли сплошные блоки одну точку от другой
    pub fn sees(&self, from: Point, to: Point) -> bool {
        let far = from.distance(to);
        let dir = Point::new((to.x - from.x) / far, (to.y - from.y) / far, (to.z - from.z) / far);
        let wall = |b: &Id| tables().opaque[*b as usize] != 0;
        far < 1e-6 || Self::march(from, dir, far, |[x, y, z], _| self.loaded(x, y, z).filter(wall)).is_none()
    }

    /// Первый блок воды по лучу, если до него нет твёрдого. Глаза под водой — это блок, где глаза.
    /// `source` — только источник
    pub fn raycast_water(&self, origin: Point, dir: Point, max: f64, source: bool) -> Option<Target> {
        Self::march(origin, dir, max, |[x, y, z], _| {
            let block = self.loaded(x, y, z).unwrap_or(AIR);
            let t = tables();
            let home = t.home[block as usize].as_ref();
            let found = Some(Some(Target { x, y, z, block }));
            if source && home.is_some_and(|h| h.wet != 0) {
                return found;
            }
            if liquid(block) {
                return if !source || is_water_source(block) { found } else { None };
            }
            let thin = block == AIR || t.farm[block as usize].as_ref().is_some_and(|f| f.plant) || home.is_some_and(|h| h.torch);
            if thin { None } else { Some(None) }
        })
        .flatten()
    }

    /// Каждый кадр: забрать готовое, пересобрать изменённое, догрузить ближнее, выгрузить дальнее.
    /// `loading` — игры ещё нет, модели можно показывать все сразу
    pub fn update(&mut self, x: f64, z: f64, loading: bool) {
        let center = (chunk_of(x), chunk_of(z));
        if self.center != Some(center) {
            self.center = Some(center);
            self.changed = true;
            self.unload();
        }
        self.rebuild_own();
        while let Ok(done) = self.crew.done.try_recv() {
            self.changed = true;
            match done {
                Done::Born(at, chunk, ms) => {
                    self.born.add(ms);
                    if self.generating.remove(&at) && self.close(at) {
                        self.add(at, chunk);
                    }
                }
                Done::Built { at, batch, ready, ms } => {
                    self.built.add(ms);
                    self.building -= 1;
                    let Some(b) = self.batches.get_mut(&batch) else { continue };
                    if let Some(place) = b.list.iter_mut().find(|m| m.0 == at) {
                        place.2 = Some(ready);
                    }
                    b.left -= 1;
                    if b.left == 0 {
                        self.fresh.extend(self.batches.remove(&batch));
                    }
                }
            }
        }
        let mut new = if loading { usize::MAX } else { NEW_PER_FRAME };
        for batch in std::mem::take(&mut self.fresh) {
            let changed = batch.list.iter().any(|(at, ..)| self.chunks.get(at).is_some_and(|e| e.meshed));
            if !changed && new == 0 {
                self.fresh.push_back(batch);
                continue;
            }
            if !changed {
                new -= 1;
            }
            for (at, version, ready) in batch.list {
                self.show(at, version, ready);
            }
        }
        if std::mem::take(&mut self.changed) {
            self.hand_out(center, loading);
        }
    }

    /// Больше не ждать от сервера изменений: мир — какой вышел у генератора
    pub fn go_offline(&mut self) {
        self.online = false;
        self.changed = true;
        for e in self.chunks.values_mut() {
            e.ready = true;
        }
    }

    /// Подвижные части вокруг этого чанка: `to` говорит, насколько каждая повёрнута
    pub fn turn(&mut self, (cx, cz): At, mut to: impl FnMut(&Moving) -> f64) {
        for at in (-2..=2).flat_map(|x| (-2..=2).map(move |z| (cx + x, cz + z))) {
            let Some(e) = self.chunks.get_mut(&at) else { continue };
            for m in &mut e.moving {
                let t = to(m);
                if t != m.t {
                    m.t = t;
                    self.models.push(Model::Turned(at, m.first, m.turned(t)));
                }
            }
        }
    }

    fn close(&self, at: At) -> bool {
        self.center.is_none_or(|c| (at.0 - c.0).abs().max((at.1 - c.1).abs()) <= self.radius + KEEP)
    }

    fn add(&mut self, at: At, chunk: Chunk) {
        self.chunks.insert(
            at,
            Entry {
                chunk: Arc::new(chunk),
                mods: HashMap::new(),
                meshed: false,
                ready: !self.online,
                version: 0,
                meshing: None,
                sky: None,
                block: None,
                moving: Vec::new(),
            },
        );
        if self.online {
            self.need.push_back([at.0, at.1]);
        }
    }

    fn show(&mut self, at: At, version: u32, ready: Option<Box<Ready>>) {
        let Some(e) = self.chunks.get_mut(&at) else { return };
        if e.meshing == Some(version) {
            e.meshing = None;
        }
        self.changed = true;
        let Some(mut ready) = ready.filter(|_| e.version == version) else {
            // Изменился после того, как ушёл на сборку
            if e.meshed {
                self.dirty.insert(at);
            }
            return;
        };
        e.sky = Some(std::mem::replace(&mut ready.about.sky, nothing()));
        e.block = ready.about.block.take();
        e.moving = ready.about.moving.iter().map(|m| Moving::new(at, m, &ready.packed.detail.quads)).collect();
        e.meshed = true;
        self.models.push(Model::Ready(at, ready));
    }

    /// Блоки самого игрока: модель меняется в этом же кадре
    fn rebuild_own(&mut self) {
        if self.urgent.is_empty() {
            return;
        }
        let jobs: Vec<(At, u32, Nine)> = std::mem::take(&mut self.urgent)
            .into_iter()
            .filter_map(|at| {
                self.dirty.remove(&at);
                Some((at, self.chunks.get(&at)?.version, self.nine(at)?))
            })
            .collect();
        while self.own.len() < jobs.len() {
            self.own.push(Mesher::default());
        }
        let done: Vec<Box<Ready>> = std::thread::scope(|s| {
            let mut work = jobs.iter().zip(&mut self.own);
            let first = work.next();
            let others: Vec<_> = work.map(|((at, _, nine), m)| s.spawn(move || build(m, *at, nine))).collect();
            let first = first.map(|((at, _, nine), m)| build(m, *at, nine));
            first
                .into_iter()
                .chain(others.into_iter().map(|t| t.join().unwrap_or_else(|e| std::panic::resume_unwind(e))))
                .collect()
        });
        for ((at, version, _), ready) in jobs.into_iter().zip(done) {
            self.show(at, version, Some(ready));
        }
    }

    fn hand_out(&mut self, center: At, loading: bool) {
        let limit = self.crew.size() * JOBS_PER_WORKER;
        let mut jobs = Vec::new();
        for &((dx, dz), _) in &self.near {
            if self.generating.len() >= limit {
                break;
            }
            let at = (center.0 + dx, center.1 + dz);
            if inside(at) && !self.chunks.contains_key(&at) && self.generating.insert(at) {
                jobs.push(Job::Generate(at));
            }
        }
        let free = limit.saturating_sub(self.building).min(if loading { usize::MAX } else { MESH_PER_FRAME });
        let far = |at: &At| (at.0 - center.0).pow(2) + (at.1 - center.1).pow(2);
        let mut list: Vec<At> =
            self.dirty.iter().copied().filter(|at| self.chunks.get(at).is_some_and(|e| e.meshing.is_none())).collect();
        for &((dx, dz), d) in &self.near {
            if d > f64::from(self.radius) || list.len() >= self.dirty.len() + free {
                break;
            }
            let at = (center.0 + dx, center.1 + dz);
            if self.chunks.get(&at).is_some_and(|e| !e.meshed && e.meshing.is_none() && e.ready) && self.nine(at).is_some() {
                list.push(at);
            }
        }
        list.sort_by_key(|at| (far(at), *at));
        list.truncate(free);
        // Изменённые чанки — одной пачкой: стыки не мигают. Новые — каждый сам по себе
        let (old, new): (Vec<At>, Vec<At>) = list.into_iter().partition(|at| self.chunks[at].meshed);
        let groups = (!old.is_empty()).then_some(old).into_iter().chain(new.into_iter().map(|at| vec![at]));
        for group in groups {
            self.last_batch += 1;
            let batch = self.last_batch;
            let mut list = Vec::new();
            for at in group {
                self.dirty.remove(&at);
                let Some(nine) = self.nine(at) else { continue };
                let Some(e) = self.chunks.get_mut(&at) else { continue };
                e.meshing = Some(e.version);
                list.push((at, e.version, None));
                jobs.push(Job::Mesh { at, around: Box::new(nine), batch });
            }
            if !list.is_empty() {
                self.building += list.len();
                self.batches.insert(batch, Batch { left: list.len(), list });
            }
        }
        if !jobs.is_empty() {
            self.crew.send(jobs);
        }
    }

    /// Чанк и восемь соседей; `None` — кого-то ещё нет. За краем мира соседей не бывает
    fn nine(&self, (cx, cz): At) -> Option<Nine> {
        let mut nine = [const { None }; 9];
        for (n, slot) in nine.iter_mut().enumerate() {
            let at = (cx + n as i32 % 3 - 1, cz + n as i32 / 3 - 1);
            *slot = self.chunks.get(&at).map(|e| e.chunk.clone());
            if slot.is_none() && inside(at) {
                return None;
            }
        }
        Some(nine)
    }

    fn unload(&mut self) {
        let gone: Vec<At> = self.chunks.keys().copied().filter(|&at| !self.close(at)).collect();
        for at in gone {
            if self.chunks.remove(&at).is_some_and(|e| e.meshed) {
                self.models.push(Model::Gone(at));
            }
            self.dirty.remove(&at);
            self.urgent.remove(&at);
        }
    }

    /// Доля собранных чанков в этом радиусе — для экрана загрузки
    pub fn progress(&self, x: f64, z: f64, r: i32) -> f64 {
        let center = (chunk_of(x), chunk_of(z));
        let (mut need, mut done) = (0, 0);
        for &((dx, dz), _) in self.near.iter().filter(|((dx, dz), _)| dx * dx + dz * dz <= r * r) {
            let at = (center.0 + dx, center.1 + dz);
            if inside(at) {
                need += 1;
                done += i32::from(self.chunks.get(&at).is_some_and(|e| e.meshed));
            }
        }
        if need == 0 { 1.0 } else { f64::from(done) / f64::from(need) }
    }

    /// Всё, что должно быть видно, собрано, и ничего не ждёт пересборки
    pub fn settled(&self) -> bool {
        self.center.is_some_and(|c| {
            self.dirty.is_empty()
                && self.building == 0
                && self.fresh.is_empty()
                && self.near.iter().take_while(|(_, d)| *d <= f64::from(self.radius)).all(|((dx, dz), _)| {
                    let at = (c.0 + dx, c.1 + dz);
                    !inside(at) || self.chunks.get(&at).is_some_and(|e| e.meshed)
                })
        })
    }

    pub fn queues(&self) -> Queues {
        let c = self.center.unwrap_or_default();
        let (mut born, mut mesh) = (self.generating.len(), self.dirty.len() + self.building);
        for &((dx, dz), d) in &self.near {
            let at = (c.0 + dx, c.1 + dz);
            match self.chunks.get(&at) {
                None => born += usize::from(!self.generating.contains(&at)),
                Some(e) => {
                    let waits = d <= f64::from(self.radius) && !e.meshed && e.meshing.is_none() && e.ready;
                    mesh += usize::from(waits);
                }
            }
        }
        Queues { loaded: self.chunks.len(), gen_jobs: born, mesh_jobs: mesh, workers: self.crew.size() }
    }

    /// Видеокарта потеряла всё, что ей передали: модели соберём заново
    pub fn forget_models(&mut self) {
        self.models.clear();
        for e in self.chunks.values_mut() {
            // Пачки, которые сейчас собираются, устарели: придут они уже для прежнего показа
            e.version += u32::from(e.meshing.is_some());
            e.meshed = false;
        }
        self.dirty.clear();
        self.urgent.clear();
        self.changed = true;
    }
}

/// Свет чанка живёт у чанка, а не у модели: на его месте остаётся пустышка
fn nothing() -> Box<[u8; CHUNK_VOLUME]> {
    vec![0; CHUNK_VOLUME].into_boxed_slice().try_into().unwrap()
}

/// Вода любая: лава для луча и рук твёрдая
fn liquid(b: Id) -> bool {
    is_water(b)
}

impl Blocks for World {
    /// Незагруженный чанк — воздух
    fn get(&self, x: i32, y: i32, z: i32) -> Id {
        self.loaded(x, y, z).unwrap_or(AIR)
    }
    fn loaded(&self, x: i32, y: i32, z: i32) -> Option<Id> {
        if y < 0 {
            return Some(BEDROCK);
        }
        if y >= HEIGHT as i32 {
            return Some(AIR);
        }
        self.entry(x, z).map(|e| e.chunk.data[block_index(x.rem_euclid(SIZE), y, z.rem_euclid(SIZE))])
    }
    fn is_chunk_loaded(&self, cx: i32, cz: i32) -> bool {
        self.chunks.contains_key(&(cx, cz))
    }
}
