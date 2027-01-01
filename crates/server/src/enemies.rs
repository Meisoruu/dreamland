//! Враги: появление, что видят и помнят, погоня стаей, удары, страх света и огня, скелеты.
//!
//! Порядок обращений к случайным числам — часть правил: по нему сверяется эталон прежней игры.

use std::f64::consts::PI;
use std::time::Instant;

use dreamland_core::blocks::shapes::Blocks;
use dreamland_core::blocks::{is_lava, tables};
use dreamland_core::config::{DAY_LENGTH, HEIGHT, eye_height};
use dreamland_core::hash::FastMap;
use dreamland_core::items::Stack;
use dreamland_core::math::{Mulberry32, Point, atan2, cos, exp, floor, hash2, hypot2, round, sign, sin};
use dreamland_core::mobs::enemies::{Blow, BlowRules, Difficulty, Kind, Level, Species, State, body, rules as R, skeletons as S};
use dreamland_core::physics::fall::landing;
use dreamland_core::protocol::from_server;
use dreamland_core::sky::sky_level;
use dreamland_core::world::biomes::BIOMES;
use dreamland_core::world::places::Place;

use crate::poop::{AGAIN, FIRST};
use crate::sheep::{Animal, Flock};
use crate::skeletons::{Key, Skeletons};
use crate::store::WorldStore;
use crate::terrain::{Body, advance, clear, free, lit, path, settle, sky_column, stand, visible};

/// Игрок глазами врагов
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Player {
    pub id: i32,
    pub at: Point,
    pub yaw: f64,
    pub sneak: bool,
    pub crouch: bool,
    /// Во сколько раз ближе его замечают из-за надетых вещей
    pub sight: f64,
}

impl Player {
    fn eye(&self) -> f64 {
        eye_height(self.crouch)
    }
    /// Во сколько раз ближе его замечают: крадётся, в плаще из шкур
    fn hidden(&self) -> f64 {
        (if self.sneak { R::SNEAK } else { 1.0 }) * self.sight
    }
    /// Перед глазами ли точка
    fn faces(&self, q: Point) -> bool {
        let (dx, dz) = (q.x - self.at.x, q.z - self.at.z);
        -sin(self.yaw) * dx - cos(self.yaw) * dz > hypot2(dx, dz) * 0.2
    }
}

/// Что сделать серверу
#[derive(Clone, Debug)]
pub enum Event {
    Drop {
        at: Point,
        items: Vec<Stack>,
    },
    /// Удар по игроку: урон, куда и как сильно толкает
    Hurt {
        kind: Kind,
        player: i32,
        damage: f64,
        dir: (f64, f64),
        power: f64,
    },
    /// Удар по овце; погибла — вот она
    Sheep {
        id: i32,
        at: Point,
        dead: Option<Box<Animal>>,
    },
    /// Из медведя вышла какашка: откуда и с какой скоростью
    Dung {
        at: Point,
        speed: Point,
    },
    /// Мир пора записать
    Dirty,
}

/// Всё, что нужно врагам снаружи
pub struct Scene<'a> {
    pub world: &'a WorldStore,
    pub flock: &'a mut Flock,
    /// Горящие костры
    pub fires: &'a [Point],
    /// Точки появления игроков: общая и у кроватей
    pub spawns: &'a [Point],
    pub random: &'a mut Mulberry32,
    pub events: &'a mut Vec<Event>,
    /// Общее игровое время
    pub clock: f64,
}

/// Где в последний раз видел цель и куда она бежала
#[derive(Clone, Copy, PartialEq, Debug)]
struct Seen {
    at: Point,
    vx: f64,
    vz: f64,
}

/// Кого сейчас видит: номер (овца — меньше нуля), место, расстояние
#[derive(Clone, Copy, Debug)]
struct Sight {
    id: i32,
    at: Point,
    d: f64,
}

#[derive(Clone, Debug)]
pub struct Enemy {
    pub id: i32,
    pub kind: Kind,
    pub armed: bool,
    pub species: &'static Species,
    pub body: Body,
    pub yaw: f64,
    pub hp: f64,
    pub state: State,
    /// Сколько секунд в этом состоянии
    pub age: f64,
    /// Кого преследует: игрок, меньше нуля — овца, 0 — никого
    pub target: i32,
    pub fire: bool,
    pub serial: i32,
    route: Vec<Point>,
    /// Цель, к которой проложен путь; через сколько смотреть дорогу; когда можно искать снова
    planned: Option<Point>,
    plan: f64,
    replan: f64,
    v: (f64, f64),
    knock: (f64, f64),
    top: Option<f64>,
    side: f64,
    turn_at: f64,
    /// До какого времени: цель недосягаема; боится; не сбить ударом; не ранить; помнит цель
    sealed: f64,
    scare: f64,
    poise: f64,
    immune: f64,
    memory: f64,
    until: f64,
    burn: f64,
    check_light: f64,
    new_shade: f64,
    cooldown: f64,
    delay: f64,
    stuck: f64,
    /// Далеко от игроков: сколько секунд и сколько накопилось не обдумано
    far: f64,
    skip: f64,
    goal: Option<Point>,
    away: Point,
    pace: Option<Point>,
    face: Option<Point>,
    seen: Option<Seen>,
    /// Сколько мест уже обыскал; None — цель ещё не видел сам
    lost: Option<u32>,
    foe: i32,
    scared: bool,
    struck: bool,
    /// Приём Камнеспина или медведя: нынешний, прошлый, и когда можно снова на таран
    pub blow: Option<Blow>,
    last: Option<Blow>,
    rush_at: f64,
    /// Когда медведю пора; None — с игроком ещё не встречался. Присел, но ещё не сходил
    dung: Option<f64>,
    strain: bool,
    /// Откуда скелет: груда в шахте, место, обычная пещера
    pile: Option<Key>,
    home: Option<Point>,
    cave: bool,
}

impl Enemy {
    fn new(id: i32, kind: Kind, armed: bool, at: Point, side: f64) -> Self {
        let species = kind.species(armed);
        Self {
            id,
            kind,
            armed,
            species,
            body: Body { at, vy: 0.0, ground: true },
            yaw: 0.0,
            hp: species.hp,
            state: if species.pile.is_some() { State::Bones } else { State::Idle },
            age: 0.0,
            target: 0,
            fire: false,
            serial: 0,
            route: Vec::new(),
            planned: None,
            plan: 0.0,
            replan: 0.0,
            v: (0.0, 0.0),
            knock: (0.0, 0.0),
            top: None,
            side,
            turn_at: 0.0,
            sealed: 0.0,
            scare: 0.0,
            poise: 0.0,
            immune: 0.0,
            memory: 0.0,
            until: 0.0,
            burn: 0.0,
            check_light: 0.0,
            new_shade: 0.0,
            cooldown: 0.0,
            delay: 0.0,
            stuck: 0.0,
            far: 0.0,
            skip: 0.0,
            goal: None,
            away: at,
            pace: None,
            face: None,
            seen: None,
            lost: None,
            foe: 0,
            scared: false,
            struck: false,
            blow: None,
            last: None,
            rush_at: 0.0,
            dung: None,
            strain: false,
            pile: None,
            home: None,
            cave: false,
        }
    }

    pub fn at(&self) -> Point {
        self.body.at
    }

    pub fn alive(&self) -> bool {
        self.hp > 0.0
    }

    /// Рост и половина ширины сейчас
    pub fn size(&self) -> (f64, f64) {
        body(self.species, self.state)
    }

    /// Все числа существа подряд — для сверки с прежней игрой
    #[doc(hidden)]
    pub fn numbers(&self) -> [f64; 17] {
        let (p, route) = (self.at(), self.route.len() as f64);
        let (target, serial) = (f64::from(self.target), f64::from(self.serial));
        let (knock, v) = (self.knock, self.v);
        [
            p.x,
            p.y,
            p.z,
            self.yaw,
            self.body.vy,
            knock.0,
            knock.1,
            v.0,
            v.1,
            self.hp,
            self.age,
            target,
            serial,
            self.far,
            self.skip,
            self.stuck,
            route,
        ]
    }

    fn enter(&mut self, state: State) {
        if self.state != state {
            self.state = state;
            self.age = 0.0;
            self.route.clear();
            self.plan = 0.0;
            if !matches!(state, State::Attack | State::Recovery) {
                self.blow = None;
            }
        }
    }

    fn goal(&self) -> Point {
        self.goal.unwrap_or(self.at())
    }

    /// Времена и сила удара: у приёма свои, без него — общие у вида
    fn beat(&self) -> BlowRules {
        let c = self.species;
        let plain = BlowRules {
            wind: c.wind,
            contact: c.contact,
            attack: c.attack,
            recover: c.recover,
            range: c.range,
            damage: c.damage,
            push: 1.0,
            arc: R::ARC,
        };
        self.blow.map_or(plain, |b| *b.rules())
    }

    fn bony(&self) -> bool {
        self.kind == Kind::Skeleton
    }
}

/// Скорость игрока по его шагам: для упреждения и поиска
#[derive(Clone, Copy, Debug)]
struct Pace {
    x: f64,
    z: f64,
    v: (f64, f64),
}

pub struct Enemies {
    /// По порядку появления
    pub list: Vec<Enemy>,
    pub bones: Skeletons,
    /// Нападают ли (хост может выключить для проверки)
    pub aggressive: bool,
    pub time: f64,
    /// Сколько занял последний шаг, мс
    pub ms: f64,
    next: i32,
    spawn: f64,
    /// Через сколько искать место дневному медведю, с
    stroll: f64,
    laid: f64,
    cave_at: f64,
    paths: u32,
    sun: f64,
    sky: f64,
    level: Level,
    /// Кого сейчас можно преследовать
    players: Vec<Player>,
    tracks: FastMap<i32, Pace>,
    followed: f64,
}

/// Полный круг: в прежней игре — округлённый
#[allow(clippy::approx_constant)]
const TURN: f64 = 6.28;

fn around(p: Point, angle: f64, r: f64) -> Point {
    Point::new(p.x + sin(angle) * r, p.y, p.z + cos(angle) * r)
}
fn wrap(a: f64) -> f64 {
    atan2(sin(a), cos(a))
}
fn heading(a: Point, b: Point) -> f64 {
    atan2(b.x - a.x, b.z - a.z)
}
/// Как `x || y` для чисел
fn or(v: f64, other: f64) -> f64 {
    if v == 0.0 { other } else { v }
}

impl Enemies {
    pub fn new(difficulty: Difficulty) -> Self {
        Self {
            list: Vec::new(),
            bones: Skeletons::default(),
            aggressive: true,
            time: 0.0,
            ms: 0.0,
            next: 1,
            spawn: 0.0,
            stroll: 0.0,
            laid: 0.0,
            cave_at: 0.0,
            paths: 0,
            sun: 0.0,
            sky: 0.0,
            level: difficulty.level(),
            players: Vec::new(),
            tracks: FastMap::default(),
            followed: 0.0,
        }
    }

    pub fn get(&self, id: i32) -> Option<&Enemy> {
        self.list.iter().find(|m| m.id == id)
    }

    /// Сложность мира меняет и сам мир: см. [`WorldStore::difficulty`]
    pub fn set_level(&mut self, world: &mut WorldStore, difficulty: Difficulty) {
        world.difficulty = difficulty;
        world.level_dirty = true;
        if difficulty == Difficulty::Peaceful {
            self.list.clear();
        }
    }

    /// Скелеты считаются отдельно и места у остальных врагов не занимают
    fn full(&self, bones: bool) -> bool {
        self.list.iter().filter(|m| m.bony() == bones).count() >= if bones { S::LIMIT } else { R::LIMIT }
    }

    /// Появиться в точке; unarmed — всегда без меча. Возвращает место в списке
    pub fn add(&mut self, s: &mut Scene<'_>, kind: Kind, p: Point, unarmed: bool) -> Option<usize> {
        if self.full(kind == Kind::Skeleton) || s.world.difficulty == Difficulty::Peaceful {
            return None;
        }
        // Меч — от места груды: он тот же после выгрузки шахты и перезапуска
        let armed = kind == Kind::Skeleton
            && !unarmed
            && hash2(floor(p.x), floor(p.z), s.world.seed().wrapping_add(773)) < S::SWORD_CHANCE;
        let c = kind.species(armed);
        if !stand(s.world, c, p.x, p.y, p.z) || self.list.iter().any(|m| p.distance(m.at()) < c.r + m.species.r) {
            return None;
        }
        let side = if s.random.next() < 0.5 { 1.0 } else { -1.0 };
        self.list.push(Enemy::new(self.next, kind, armed, p, side));
        self.next += 1;
        Some(self.list.len() - 1)
    }

    /// Команда хоста: существо перед игроком
    pub fn summon(&mut self, s: &mut Scene<'_>, p: &Player, kind: Kind) -> bool {
        for r in [4.0, 5.0, 3.0] {
            for a in [0.0, 0.5, -0.5] {
                for dy in [0.0, 1.0, -1.0, 2.0, -2.0] {
                    let q = around(p.at, p.yaw + a, -r);
                    let at = Point::new(q.x.floor() + 0.5, p.at.y.floor() + dy, q.z.floor() + 0.5);
                    if let Some(i) = self.add(s, kind, at, false) {
                        self.list[i].yaw = p.yaw;
                        self.list[i].until = self.time + 3.0;
                        return true;
                    }
                }
            }
        }
        false
    }

    /// Груды костей в шахтах поблизости. Рядом с точкой появления и вплотную к игроку не возникают
    fn lay(&mut self, s: &mut Scene<'_>, players: &[Player]) {
        let mut lying: Vec<Key> = self.list.iter().filter_map(|m| m.pile).collect();
        for p in players {
            for q in self.bones.near(&s.world.generator, p.at, R::FADE_AT - 4.0) {
                let chunk = (floor(q.at.x) >> 4, floor(q.at.z) >> 4);
                if lying.contains(&q.key) || !s.world.is_chunk_loaded(chunk.0, chunk.1) {
                    continue;
                }
                if s.spawns.iter().any(|p| p.distance(q.at) < S::SPAWN) || players.iter().any(|p| p.at.distance(q.at) < S::NEAR) {
                    continue;
                }
                let Some(at) = settle(s.world, Kind::Skeleton.species(false), q.at) else { continue };
                let Some(i) = self.add(s, Kind::Skeleton, at, false) else { continue };
                lying.push(q.key);
                let m = &mut self.list[i];
                (m.pile, m.home, m.yaw) = (Some(q.key), Some(at), q.yaw);
            }
        }
    }

    /// Пора ли скелету появиться в пещере рядом с игроком
    fn cave_turn(&self, s: &mut Scene<'_>, p: &Player) -> bool {
        if self.time < self.cave_at || self.full(true) || s.random.next() >= S::CAVE_CHANCE {
            return false;
        }
        self.list.iter().filter(|m| m.cave && p.at.distance(m.at()) <= R::FADE_AT).count() < S::CAVE_COUNT
    }

    /// Груда костей в обычной пещере; череп смотрит туда, где просторнее
    fn bury(&mut self, s: &mut Scene<'_>, at: Point) -> bool {
        if s.spawns.iter().any(|p| p.distance(at) < S::SPAWN) {
            return false;
        }
        let Some(i) = self.add(s, Kind::Skeleton, at, true) else { return false };
        self.cave_at = self.time + S::CAVE_EVERY;
        let (mut best, mut yaw) = (0.0, 0.0);
        for k in 0..4 {
            let a = f64::from(k) * PI / 2.0;
            let mut n = 1.0;
            while n < 7.0 && tables().solid[s.world.at(at.x + sin(a) * n, at.y, at.z + cos(a) * n) as usize] == 0 {
                n += 1.0;
            }
            if n + s.random.next() > best {
                best = n + s.random.next();
                yaw = a;
            }
        }
        let m = &mut self.list[i];
        (m.cave, m.home, m.yaw) = (true, Some(at), yaw);
        true
    }

    /// Попытки появления в темноте вокруг игроков
    fn populate(&mut self, s: &mut Scene<'_>, players: &[Player]) {
        let w = s.world;
        let t = tables();
        let cap = (R::PER_PLAYER * if w.day != 0 { 1.0 } else { R::FIRST }).ceil() as usize;
        let near = |p: &Player| self.list.iter().filter(|m| !m.bony() && p.at.distance(m.at()) <= R::MAX).count();
        let counts: Vec<usize> = players.iter().map(near).collect();
        for _ in 0..R::ATTEMPTS {
            let i = s.random.below(players.len() as i32) as usize;
            if counts[i] >= cap {
                continue;
            }
            let p = &players[i];
            let angle = s.random.next() * PI * 2.0;
            let mut q = around(p.at, angle, R::MIN + s.random.next() * (R::MAX - R::MIN));
            // Середины туннелей шахт — наравне с любыми тёмными местами. Подходит ли место, решают сами блоки
            // (и то, что изменили игроки), свет и видимость
            let rare = s.random.next() < R::RARE;
            let mine = rare.then(|| w.generator.plan_at(Place::Mine, floor(p.at.x), floor(p.at.z))).flatten();
            if let Some(mine) = &mine {
                let tunnel = &mine.tunnel;
                let k = tunnel.frame + s.random.below(tunnel.end - tunnel.frame + 1);
                q.x = f64::from(mine.x + tunnel.dir.0 * k);
                q.z = f64::from(mine.z + tunnel.dir.1 * k);
            }
            let (x, z) = (floor(q.x), floor(q.z));
            let (cx, cz) = (f64::from(x) + 0.5, f64::from(z) + 0.5);
            if hypot2(cx - p.at.x, cz - p.at.z) > R::MAX || !w.is_chunk_loaded(x >> 4, z >> 4) {
                continue;
            }
            let column = w.generator.column(x, z);
            let h = column.h;
            let dark = self.sky > R::DARKNESS;
            let underground = mine.is_some() || dark || s.random.next() < R::RARE;
            if mine.is_none() && underground && dark && s.random.next() > R::RARE && p.at.y >= f64::from(h) {
                continue;
            }
            let bones = underground && mine.is_none() && self.cave_turn(s, p);
            let mut forest = BIOMES[column.biome as usize].woods;
            let (top, bottom) = if underground { (h - 3, 2) } else { ((HEIGHT as i32 - 3).min(h + 5), h - 3) };
            for y in (bottom..=top).rev() {
                let b = w.get(x, y - 1, z) as usize;
                if t.leaf_kind[b] != 0 || t.log_kind[b] != 0 {
                    forest = true;
                    continue;
                }
                if b == 0 {
                    continue;
                }
                let kind = if bones {
                    Kind::Skeleton
                } else if underground {
                    Kind::Crag
                } else {
                    match s.random.next() {
                        roll if forest && roll < R::BEARS => Kind::Bear,
                        roll if roll < if forest { R::FOREST } else { R::PLAIN } => Kind::Rustle,
                        _ => Kind::Dusk,
                    }
                };
                let at = Point::new(cx, f64::from(y), cz);
                let c = kind.species(false);
                if !stand(w, c, at.x, at.y, at.z) {
                    continue;
                }
                let bad = players.iter().zip(&counts).any(|(s, &n)| {
                    let d = s.at.distance(at);
                    d < R::MIN
                        || (d <= R::MAX && n >= cap)
                        || (s.faces(at) && d < R::FADE_AT && visible(w, s.at, at, s.eye(), c.h * 0.8))
                });
                if bad || p.at.distance(at) > R::MAX {
                    continue;
                }
                if (underground && sky_column(w, cx, at.y, cz) > 0) || lit(w, at, self.sky, s.fires) {
                    continue;
                }
                if if bones { self.bury(s, at) } else { self.add(s, kind, at, false).is_some() } {
                    return;
                }
            }
        }
    }

    /// Днём по лесу бродят одни медведи. Появляются, как и все, вдали и не на глазах, у построек с огнями — никогда
    fn day_bears(&mut self, s: &mut Scene<'_>, players: &[Player]) {
        let (w, t, c) = (s.world, tables(), Kind::Bear.species(false));
        let cap = if w.day != 0 { R::DAY_BEARS } else { 1 };
        let bears = |p: Point| self.list.iter().filter(|m| m.kind == Kind::Bear && p.distance(m.at()) <= R::FADE_AT).count();
        let counts: Vec<usize> = players.iter().map(|p| bears(p.at)).collect();
        for _ in 0..R::ATTEMPTS {
            let i = s.random.below(players.len() as i32) as usize;
            let angle = s.random.next() * TURN;
            let q = around(players[i].at, angle, R::MIN + s.random.next() * (R::MAX - R::MIN));
            let (x, z) = (floor(q.x), floor(q.z));
            if counts[i] >= cap || !w.is_chunk_loaded(x >> 4, z >> 4) {
                continue;
            }
            let column = w.generator.column(x, z);
            if !BIOMES[column.biome as usize].woods {
                continue;
            }
            // Земля, а не крона и не ствол
            let mut ys = (column.h - 3..=(HEIGHT as i32 - 3).min(column.h + 5)).rev();
            let ground = ys.find_map(|y| {
                let (b, at) = (w.get(x, y - 1, z) as usize, Point::new(f64::from(x) + 0.5, f64::from(y), f64::from(z) + 0.5));
                (t.leaf_kind[b] == 0 && t.log_kind[b] == 0 && stand(w, c, at.x, at.y, at.z)).then_some(at)
            });
            let Some(at) = ground else { continue };
            let bad = players.iter().zip(&counts).any(|(p, &n)| {
                let d = p.at.distance(at);
                d < R::MIN || (d <= R::FADE_AT && (n >= cap || visible(w, p.at, at, p.eye(), c.h * 0.8)))
            });
            if bad || s.spawns.iter().any(|p| p.distance(at) < R::MIN) || lit(w, at, 0.0, s.fires) {
                continue;
            }
            if self.add(s, Kind::Bear, at, false).is_some() {
                return;
            }
        }
    }

    /// Медведь по своим делам: приседает, только пока спокоен, и, присев, уже не отвлекается — разве что ударят
    fn relief(&mut self, s: &mut Scene<'_>, m: &mut Enemy) -> bool {
        if m.kind != Kind::Bear || s.flock.classic {
            return false; // в прежней игре медведи этого не умели
        }
        let after = |r: f64, (a, b): (f64, f64)| self.time + a + r * (b - a);
        if m.state == State::Squat {
            if m.strain && m.age + 1e-6 >= R::SQUAT.0 {
                m.strain = false;
                // Сзади; зад упёрся в стену — падает под ним самим
                let (here, x, z) = (m.at(), -sin(m.yaw), -cos(m.yaw));
                let back = |far: f64| Point::new(here.x + x * far, here.y + 0.5, here.z + z * far);
                let at = back(1.0);
                let free = tables().solid[s.world.at(at.x, at.y, at.z) as usize] == 0;
                s.events.push(Event::Dung { at: if free { at } else { back(0.0) }, speed: Point::new(x * 0.5, 0.0, z * 0.5) });
            }
            if m.age + 1e-6 < R::SQUAT.1 {
                return true;
            }
            m.enter(State::Idle);
            m.until = self.time + 1.0;
            return false;
        }
        let due = *m.dung.get_or_insert_with(|| after(s.random.next(), FIRST));
        if self.time < due || !m.state.calm() || !m.body.ground {
            return false;
        }
        m.dung = Some(after(s.random.next(), AGAIN));
        m.enter(State::Squat);
        m.strain = true;
        true
    }

    /// Шум слышен на r блоков: спокойные враги идут проверить
    pub fn noise(&mut self, creative: bool, p: Point, r: f64) {
        if !self.aggressive || creative {
            return;
        }
        for m in self.list.iter_mut().filter(|m| m.state.calm() && p.distance(m.at()) < r) {
            m.enter(State::Investigate);
            m.goal = Some(p);
            m.until = self.time + R::INVESTIGATE;
        }
    }

    /// Удар игрока. false — не засчитан
    pub fn hit(&mut self, s: &mut Scene<'_>, id: i32, damage: f64, from: &Player) -> bool {
        self.with(id, |all, m| all.wound(s, m, damage, Some(from))).unwrap_or(false)
    }

    /// Взять существо из списка на время работы с ним: на его месте остаётся пустое, неживое
    fn with<T>(&mut self, id: i32, act: impl FnOnce(&mut Self, &mut Enemy) -> T) -> Option<T> {
        let i = self.list.iter().position(|m| m.id == id)?;
        let mut m = self.take(i);
        let out = act(self, &mut m);
        self.list[i] = m;
        Some(out)
    }

    fn take(&mut self, i: usize) -> Enemy {
        let m = &self.list[i];
        let empty = Enemy { hp: 0.0, ..Enemy::new(m.id, m.kind, m.armed, m.at(), 1.0) };
        std::mem::replace(&mut self.list[i], empty)
    }

    fn wound(&mut self, s: &mut Scene<'_>, m: &mut Enemy, damage: f64, from: Option<&Player>) -> bool {
        if !m.alive() || m.immune > self.time {
            return false;
        }
        m.hp = (m.hp - damage).max(0.0);
        m.immune = self.time + R::IMMUNE;
        m.serial += 1;
        // Первый удар ошеломляет, следующие подряд — уже нет: бесконечными щелчками существо не удержать.
        // Замах Камнеспина не сбить вовсе
        let firm = self.time < m.poise;
        let power = m.species.kick * if firm { R::FIRM } else { 1.0 };
        if let Some(from) = from.filter(|_| m.alive() && !m.state.inert()) {
            let (dx, dz) = (m.at().x - from.at.x, m.at().z - from.at.z);
            let d = or(hypot2(dx, dz), 1.0);
            m.knock = (dx / d * power, dz / d * power);
            m.body.vy = m.body.vy.max(power * 0.55);
        }
        let busy = matches!(m.state, State::PrepareAttack | State::Attack);
        if !m.alive() {
            m.enter(State::Death);
            // Падает там, где убили: ни бег, ни удар тело дальше не двигают
            (m.v, m.knock, m.body.vy) = ((0.0, 0.0), (0.0, 0.0), m.body.vy.min(0.0));
            m.fire = false;
            m.target = 0;
            if let Some(key) = m.pile {
                self.bones.kill(key);
                s.events.push(Event::Dirty);
            }
            let mut items = Vec::new();
            let lucky: Vec<_> = m.species.loot.iter().filter(|l| s.random.next() < l.1).collect();
            for &(name, _, max) in lucky {
                items.push(Stack::of(name, 1 + s.random.below(max) as u32));
            }
            if !items.is_empty() {
                s.events.push(Event::Drop { at: m.at(), items });
            }
            return true;
        }
        if m.state.inert() {
            self.wake(m, from);
        } else if !(firm || busy && m.kind == Kind::Crag) {
            m.poise = self.time + R::POISE;
            m.enter(State::Hurt);
        }
        if let Some(from) = from {
            m.foe = from.id;
            // Бьют оттуда, куда не достать, или Шорох ранен: отбежать и зайти снова
            let weak = m.kind == Kind::Rustle && m.hp <= m.species.hp / 3.0 && !m.scared;
            if weak || m.sealed > self.time {
                m.scared |= weak;
                m.scare = self.time + R::SCARE;
                m.away = self.spot(s, m, m.at(), heading(from.at, m.at()), 8.0);
            }
        }
        true
    }

    /// Шаг. natural — появляются сами
    pub fn step(&mut self, s: &mut Scene<'_>, dt: f64, players: &[Player], natural: bool) {
        let start = Instant::now();
        let w = s.world;
        self.level = w.difficulty.level();
        self.time += dt;
        self.paths = R::PATHS;
        self.sun = sin(w.time / DAY_LENGTH * PI * 2.0);
        self.sky = sky_level(self.sun);
        let rate = self.level.rate;
        if natural && !players.is_empty() && rate != 0.0 && !self.full(false) {
            self.spawn -= dt * rate * if w.day != 0 { 1.0 } else { R::FIRST };
            if self.spawn <= 0.0 {
                self.spawn = R::INTERVAL / players.len().min(4) as f64;
                self.populate(s, players);
            }
        }
        // В прежней игре днём медведей не было
        if natural && !players.is_empty() && rate != 0.0 && self.sky > R::DARKNESS && !s.flock.classic {
            self.stroll -= dt * rate;
            if self.stroll <= 0.0 {
                self.stroll = R::DAY_EVERY / players.len().min(4) as f64;
                self.day_bears(s, players);
            }
        }
        if natural && rate != 0.0 {
            self.laid -= dt;
            if self.laid <= 0.0 {
                self.laid = 1.0;
                self.lay(s, players);
            }
        }
        let hunt = w.creative != Some(true) && self.aggressive;
        self.players = if hunt { players.to_vec() } else { Vec::new() };
        self.follow(players, dt);
        let mut i = 0;
        while i < self.list.len() {
            let m = &mut self.list[i];
            let d = players.iter().map(|p| p.at.distance(m.at())).fold(f64::INFINITY, f64::min);
            m.far = if d > R::FADE_AT { m.far + dt } else { 0.0 };
            if m.far > R::EXPIRE + R::FADE || (!m.alive() && m.age > m.species.death) {
                self.list.remove(i);
                continue;
            }
            i += 1;
            m.skip += dt;
            let busy = matches!(m.state, State::PrepareAttack | State::Attack | State::Recovery | State::Hurt);
            if d > R::CLOSE && m.skip < R::SLOW_TICK && m.alive() && !busy {
                continue;
            }
            let elapsed = std::mem::take(&mut m.skip);
            m.age += elapsed;
            m.plan -= elapsed;
            if d > R::FADE_AT {
                continue;
            }
            let mut m = self.take(i - 1);
            if m.alive() {
                self.think(s, &mut m, elapsed);
            } else {
                lie(w, &mut m, elapsed);
            }
            self.list[i - 1] = m;
        }
        self.ms = round(start.elapsed().as_secs_f64() * 1e5) / 100.0;
    }

    fn follow(&mut self, players: &[Player], step: f64) {
        // Игрок присылает место 20 раз в секунду: на более коротком отрезке скорость прыгала бы от нуля до двойной
        self.followed += step;
        if self.followed < 0.099 {
            return;
        }
        let dt = std::mem::take(&mut self.followed);
        self.tracks.retain(|id, _| players.iter().any(|p| p.id == *id));
        for p in players {
            let Some(t) = self.tracks.get_mut(&p.id) else {
                self.tracks.insert(p.id, Pace { x: p.at.x, z: p.at.z, v: (0.0, 0.0) });
                continue;
            };
            let v = ((p.at.x - t.x) / dt, (p.at.z - t.z) / dt);
            let v = if hypot2(v.0, v.1) > 12.0 { (0.0, 0.0) } else { v }; // перенесли
            t.v.0 += (v.0 - t.v.0) * 0.5;
            t.v.1 += (v.1 - t.v.1) * 0.5;
            (t.x, t.z) = (p.at.x, p.at.z);
        }
    }

    fn velocity(&self, id: i32) -> (f64, f64) {
        self.tracks.get(&id).map_or((0.0, 0.0), |t| t.v)
    }

    /// Место, где можно стоять, примерно в стороне angle от p
    fn spot(&self, s: &Scene<'_>, m: &Enemy, p: Point, angle: f64, r: f64) -> Point {
        let y = m.at().y;
        for i in 0..7 {
            let turn = f64::from(if i % 2 != 0 { i } else { -i }) * 0.35;
            let at = around(p, angle + turn, r * (1.0 - f64::from(i) * 0.09));
            let found = settle(s.world, m.species, at).or_else(|| settle(s.world, m.species, Point::new(at.x, y, at.z)));
            if let Some(q) = found {
                return q;
            }
        }
        let at = around(p, angle, r);
        Point::new(at.x, y, at.z)
    }

    /// В какую сторону раздвинуться, чтобы свои не стояли кучей с одного бока цели
    fn crowd(&self, m: &Enemy, p: Point) -> f64 {
        let a = heading(p, m.at());
        let mut turn = 0.0;
        for o in &self.list {
            if !o.alive() || o.target != m.target || o.at().distance(p) > R::FLANK {
                continue;
            }
            let gap = wrap(a - heading(p, o.at()));
            if gap.abs() < R::SPREAD {
                let left = or(gap, f64::from(m.id - o.id)) < 0.0;
                turn += if left { -(R::SPREAD + gap) } else { R::SPREAD - gap };
            }
        }
        turn
    }

    /// Куда идти: наперерез бегущему, а стаей — с разных сторон
    fn approach(&self, s: &Scene<'_>, m: &Enemy, t: Sight) -> Point {
        let (w, c) = (s.world, m.species);
        let v = self.velocity(t.id);
        if t.d < R::FLANK {
            let a = heading(t.at, m.at());
            let turn = self.crowd(m, t.at);
            if turn != 0.0 {
                let r = (c.r + 0.6).max((t.d * 0.8).min(c.range * 0.75));
                if let Some(q) = settle(w, c, around(t.at, a + (turn * 0.7).clamp(-1.0, 1.0), r)) {
                    return q;
                }
            }
        }
        if t.d > 1.2 && hypot2(v.0, v.1) > 1.0 {
            let k = (t.d / c.run).min(1.2) * R::LEAD;
            let ahead = Point::new(t.at.x + v.0 * k, t.at.y, t.at.z + v.1 * k);
            if let Some(q) = settle(w, c, ahead).filter(|&q| visible(w, t.at, q, 1.0, 1.0)) {
                return q;
            }
        }
        settle(w, c, t.at).unwrap_or(t.at)
    }

    /// Долетит ли прыжок до бегущей цели
    fn reaches(&self, m: &Enemy, t: Sight) -> bool {
        let Some(leap) = m.species.leap else { return true };
        let v = self.velocity(t.id);
        let k = m.species.wind + m.species.contact;
        hypot2(t.at.x + v.0 * k - m.at().x, t.at.z + v.1 * k - m.at().z) < leap.pounce
    }

    /// Кружить вокруг цели между ударами
    fn orbit(&self, s: &mut Scene<'_>, m: &mut Enemy, p: Point, r: f64) -> Point {
        if self.time >= m.turn_at || m.stuck > 0.2 {
            if m.turn_at != 0.0 {
                m.side = -m.side;
            }
            m.turn_at = self.time + 0.9 + s.random.next() * 1.6;
        }
        let turn = self.crowd(m, p);
        if turn.abs() > 0.2 && m.stuck <= 0.2 {
            m.side = sign(turn);
        }
        let q = settle(s.world, m.species, around(p, heading(p, m.at()) + m.side * 0.55, r));
        if q.is_none() {
            m.side = -m.side;
        }
        q.unwrap_or(m.at())
    }

    /// Позвать своих, кто рядом и ещё не заметил
    fn call(&mut self, m: &Enemy) {
        let until = self.time + R::INVESTIGATE;
        for o in &mut self.list {
            if o.alive() && o.kind == m.kind && o.state.calm() && o.at().distance(m.at()) < R::CALL {
                o.enter(State::Investigate);
                o.goal = Some(m.goal());
                o.until = until;
            }
        }
    }

    /// Видит ли груда костей игрока: недалеко, внутри угла обзора и без стен между ними
    fn notices(w: &WorldStore, m: &Enemy, p: &Player) -> bool {
        m.at().distance(p.at) <= S::DETECT * p.hidden()
            && wrap(heading(m.at(), p.at) - m.yaw).abs() <= S::FOV * PI / 360.0
            && visible(w, m.at(), p.at, 0.35, p.eye())
    }

    /// Груда костей собирается в скелет. from — кого она увидела или кто её ударил
    fn wake(&self, m: &mut Enemy, from: Option<&Player>) {
        if let Some(p) = from.filter(|f| self.players.iter().any(|p| p.id == f.id)) {
            m.target = p.id;
            m.seen = Some(Seen { at: p.at, vx: 0.0, vz: 0.0 });
            m.memory = self.time + m.species.rise + self.level.memory;
        }
        m.enter(State::Rise);
    }

    /// Пока не встал, лежит на месте и не нападает; вставая, поворачивается к игроку
    fn rise(&mut self, s: &mut Scene<'_>, m: &mut Enemy, dt: f64) {
        if m.state == State::Bones {
            let mut seen: Vec<Player> = self.players.iter().filter(|p| Self::notices(s.world, m, p)).copied().collect();
            seen.sort_by(|a, b| m.at().distance(a.at).total_cmp(&m.at().distance(b.at)));
            if let Some(p) = seen.first() {
                self.wake(m, Some(p));
            }
        } else if m.age + 1e-6 >= m.species.rise {
            m.enter(State::Alert);
            m.delay = R::REACTION;
        } else if m.age > m.species.rise * 0.5 {
            m.face = self.prey(s, m);
        }
        self.travel(s, m, dt, 0.0);
    }

    /// Чего боится прямо сейчас: куда отойти от света, огня или обидчика
    fn threat(&mut self, s: &mut Scene<'_>, m: &mut Enemy) -> Option<Point> {
        let (w, c) = (s.world, m.species);
        let here = m.at();
        let inside = w.at(here.x, here.y + 0.1, here.z);
        let wet = tables().liquid[inside as usize] != 0;
        let burns = m.kind == Kind::Dusk && !wet && self.sun > R::SUN;
        m.fire = is_lava(inside) || (burns && sky_column(w, here.x, here.y, here.z) == 14);
        if m.fire && self.time >= m.burn {
            m.burn = self.time + R::BURN_EVERY;
            self.wound(s, m, R::BURN, None);
        }
        if self.time < m.scare {
            return Some(m.away);
        }
        if m.kind == Kind::Rustle
            && let Some(f) = s.fires.iter().find(|f| f.distance(here) < R::FIRE_AVOID)
        {
            return Some(around(here, atan2(here.x - f.x - 0.5, here.z - f.z - 0.5), 5.0));
        }
        let check = m.kind == Kind::Crag && self.time >= m.check_light;
        if check {
            m.check_light = self.time + R::SHADE_COOLDOWN;
        }
        if !(m.fire || (check && lit(w, here, self.sky, s.fires))) {
            return None;
        }
        if m.state == State::Flee && self.time < m.new_shade {
            return m.goal;
        }
        m.new_shade = self.time + R::SHADE_PLAN;
        for i in 0..R::SHADE_SAMPLES {
            let i = i as f64;
            let mut q = around(here, i * 2.4, 2.0 + i * 0.5);
            for dy in [0.0, 1.0, -1.0] {
                q.y = round(here.y) + dy;
                if stand(w, c, q.x, q.y, q.z) && sky_column(w, q.x, q.y, q.z) < 14 && (m.fire || !lit(w, q, self.sky, s.fires)) {
                    return Some(q);
                }
            }
        }
        Some(around(here, s.random.next() * TURN, 6.0))
    }

    /// Кого видит и выбирает; овцы Шороха пугаются
    fn target(&self, s: &mut Scene<'_>, m: &Enemy) -> Option<Sight> {
        let (w, c, here) = (s.world, m.species, m.at());
        let (mut best, mut score) = (None, f64::INFINITY);
        let mut consider = |at: Point, id: i32, h: f64, bias: f64, hidden: f64| {
            let d = here.distance(at);
            let rank = d * bias * if id == m.target { R::TARGET_BIAS } else { 1.0 } * if id == m.foe { R::FOE_BIAS } else { 1.0 };
            if rank < score && d <= c.sight * hidden && visible(w, here, at, c.h * 0.76, h) {
                score = rank;
                best = Some(Sight { id, at, d });
            }
        };
        for p in &self.players {
            consider(p.at, p.id, p.eye(), 1.0, p.hidden());
        }
        if m.kind == Kind::Rustle && self.aggressive {
            let clock = s.flock.clock;
            for sh in s.flock.list.iter_mut().map(|a| &mut a.body).filter(|b| b.kind == 0) {
                let at = sh.pos();
                consider(at, -sh.id, 0.54, R::SHEEP_BIAS, 1.0);
                let calm = sh.state != dreamland_core::mobs::sheep::State::Flee;
                if calm && at.distance(here) < R::SHEEP_FEAR && visible(w, here, at, 0.55, 0.54) {
                    sh.scare(here.x, here.z, 3.0, clock);
                }
            }
        }
        best
    }

    /// Удар дошёл: кому досталось
    fn strike(&self, s: &mut Scene<'_>, m: &Enemy) {
        let (c, a, here) = (m.species, m.beat(), m.at());
        let damage = round(a.damage * self.level.damage).max(1.0);
        let reaches = |w: &WorldStore, at: Point, id: i32, h: f64| {
            let (dx, dz) = (at.x - here.x, at.z - here.z);
            let d = or(hypot2(dx, dz), 0.001);
            if m.target != id
                || d > a.range
                || at.y - here.y > c.h
                || here.y - at.y > h + 0.45
                || !visible(w, here, at, c.h * 0.6, h)
            {
                return None;
            }
            let ahead = (dx * sin(m.yaw) + dz * cos(m.yaw)) / d;
            (d <= 0.55 || ahead >= a.arc).then_some((dx / d, dz / d))
        };
        for p in &self.players {
            if let Some(dir) = reaches(s.world, p.at, p.id, p.eye() * 0.75) {
                s.events.push(Event::Hurt { kind: m.kind, player: p.id, damage, dir, power: a.push });
            }
        }
        if m.target < 0 && self.aggressive {
            let id = -m.target;
            let at = s.flock.get(id).map(|a| a.body.pos());
            if let Some(at) = at.filter(|&at| reaches(s.world, at, -id, 0.5).is_some())
                && let Some((dead, a)) = s.flock.hit(id, damage, here.x, here.z, s.clock)
            {
                s.events.push(Event::Sheep { id, at, dead: dead.then(|| Box::new(a)) });
            }
        }
    }

    /// Чем бить Камнеспину: рядом — рукой или по земле, на открытом месте — тараном. На уступах — обычный поиск пути
    fn pick_blow(&self, w: &WorldStore, m: &Enemy, t: Sight) -> Option<Blow> {
        let here = m.at();
        let up = (t.at.y - here.y).abs();
        if t.d <= m.species.range * R::WIND_RANGE && up <= 1.4 {
            let near = |p: &Player| {
                p.id != t.id
                    && p.at.distance(here) < Blow::Slam.rules().range
                    && (p.at.y - here.y).abs() < 0.55
                    && visible(w, here, p.at, 0.25, 0.25)
            };
            let slam = up < 0.55 && (m.last == Some(Blow::Sweep) || self.players.iter().any(near));
            return Some(if slam { Blow::Slam } else { Blow::Sweep });
        }
        let far = (Blow::RUSH_FROM..=Blow::RUSH_TO).contains(&t.d);
        let ready = m.state == State::Chase && far && self.time >= m.rush_at;
        (ready && clear(w, m.species, here, t.at)).then_some(Blow::Rush)
    }

    /// Приём дошёл: кому досталось. Волна идёт по полу: от неё можно отпрыгнуть, и через разрыв она не проходит
    fn impact(&self, s: &mut Scene<'_>, m: &Enemy, blow: Blow) -> bool {
        let (w, a, here, wave) = (s.world, blow.rules(), m.at(), blow == Blow::Slam);
        let mut hit = false;
        for p in &self.players {
            let (dx, dz) = (p.at.x - here.x, p.at.z - here.z);
            let d = or(hypot2(dx, dz), 0.001);
            if d > a.range || (p.at.y - here.y).abs() > if wave { 0.55 } else { 1.4 } {
                continue;
            }
            if !wave && (dx * sin(m.yaw) + dz * cos(m.yaw)) / d < a.arc {
                continue;
            }
            let (from, to) = if wave { (0.25, 0.25) } else { (1.35, p.eye() * 0.75) };
            if !visible(w, here, p.at, from, to) {
                continue;
            }
            let steps = (d * 5.0).ceil();
            let floor = |k: u32| {
                let u = f64::from(k) / steps;
                tables().solid[w.at(here.x + u * dx, round(here.y) - 1.0, here.z + u * dz) as usize] != 0
            };
            if wave && !(0..=steps as u32).all(floor) {
                continue;
            }
            let damage = round(a.damage * self.level.damage).max(1.0);
            s.events.push(Event::Hurt { kind: m.kind, player: p.id, damage, dir: (dx / d, dz / d), power: a.push });
            hit = true;
        }
        hit
    }

    /// Приём Камнеспина от замаха до отдыха
    fn pound(&mut self, s: &mut Scene<'_>, m: &mut Enemy, blow: Blow, dt: f64) {
        let a = blow.rules();
        if m.state == State::PrepareAttack {
            // После середины замаха направление уже не меняется, даже если игрок ушёл в сторону
            let prey = self.players.iter().find(|p| p.id == m.target);
            let prey = prey.filter(|p| m.age < a.wind * 0.55 && visible(s.world, m.at(), p.at, 1.7, p.eye()));
            if let Some(p) = prey {
                let v = self.velocity(p.id);
                let lead = if blow == Blow::Rush { 0.26 } else { 0.1 };
                m.face = Some(Point::new(p.at.x + v.0 * lead, p.at.y, p.at.z + v.1 * lead));
            }
            self.travel(s, m, dt, 0.0);
            if !m.alive() || m.age + 1e-6 < a.wind {
                return;
            }
            m.enter(State::Attack);
            m.struck = false;
            m.last = Some(blow);
            if blow == Blow::Rush {
                m.rush_at = self.time + Blow::RUSH_EVERY;
            }
            return;
        }
        if blow == Blow::Rush {
            // Короткие отрезки: при редких шагах не проскочить игрока или край обрыва
            let mut left = dt.min(a.attack - m.age + dt);
            m.struck = m.body.ground && self.impact(s, m, blow);
            while left > 1e-6 && m.body.ground && !m.struck {
                let step = left.min(0.05);
                if !clear(s.world, m.species, m.at(), around(m.at(), m.yaw, Blow::RUSH_SPEED * step)) {
                    break;
                }
                self.travel(s, m, step, Blow::RUSH_SPEED);
                if !m.alive() {
                    return;
                }
                left -= step;
                m.struck = self.impact(s, m, blow);
            }
            if left <= 1e-6 && !m.struck && m.body.ground && m.age + 1e-6 < a.attack {
                return;
            }
            m.v = (0.0, 0.0);
        } else {
            self.travel(s, m, dt, 0.0);
            if !m.alive() {
                return;
            }
            if !m.struck && m.age + 1e-6 >= a.contact {
                if m.body.ground {
                    self.impact(s, m, blow);
                }
                m.struck = true;
            }
            if m.age + 1e-6 < a.attack {
                return;
            }
        }
        m.enter(State::Recovery);
        m.cooldown = self.time + a.recover;
    }

    /// Где сейчас цель
    fn prey(&self, s: &Scene<'_>, m: &Enemy) -> Option<Point> {
        if m.target < 0 {
            s.flock.get(-m.target).map(|a| a.body.pos())
        } else {
            self.players.iter().find(|p| p.id == m.target).map(|p| p.at)
        }
    }

    fn think(&mut self, s: &mut Scene<'_>, m: &mut Enemy, dt: f64) {
        let c = m.species;
        let flee = self.threat(s, m);
        if m.target != 0 && self.prey(s, m).is_none() {
            m.target = 0;
            if !matches!(m.state, State::Death | State::Hurt | State::Recovery | State::Rise) {
                m.enter(State::Idle);
            }
        }
        if !m.alive() {
            return;
        }
        m.face = None;
        if m.state.inert() {
            return self.rise(s, m, dt);
        }
        let hunting = matches!(
            m.state,
            State::Chase | State::PrepareAttack | State::Attack | State::Alert | State::Search | State::Investigate
        );
        if !self.aggressive && hunting {
            m.enter(State::Idle);
            m.target = 0;
        }
        if m.state == State::Hurt && m.age < c.hurt {
            return self.travel(s, m, dt, 0.0);
        }
        if let Some(flee) = flee {
            m.enter(State::Flee);
            m.target = 0;
            m.goal = Some(flee);
            m.until = self.time + R::FLEE_TIME;
        } else if self.relief(s, m) {
            m.target = 0;
            return self.travel(s, m, dt, 0.0);
        }
        let speed = match m.state {
            State::Flee if self.time < m.until => c.run,
            State::PrepareAttack | State::Attack => match m.blow {
                Some(blow) if m.kind == Kind::Crag => return self.pound(s, m, blow, dt),
                _ => self.fight(s, m, dt),
            },
            State::Recovery if m.age + 1e-6 < m.beat().recover => {
                // Отдышаться, не стоя столбом: сместиться вбок, лицом к цели
                let prey = c.orbit.and_then(|r| Some((r, self.prey(s, m)?)));
                m.face = prey.map(|p| p.1);
                match prey.filter(|_| m.body.ground) {
                    Some((r, p)) => {
                        m.goal = Some(self.orbit(s, m, p, r));
                        c.run * 0.55
                    }
                    None => 0.0,
                }
            }
            _ => match self.target(s, m) {
                Some(t) => self.chase(s, m, t),
                None if m.target != 0 && self.time < m.memory => self.search(s, m),
                None => self.roam(s, m),
            },
        };
        self.travel(s, m, dt, speed);
    }

    /// Замах, удар, отскок. Возвращает скорость
    fn fight(&mut self, s: &mut Scene<'_>, m: &mut Enemy, dt: f64) -> f64 {
        let (c, a) = (m.species, m.beat());
        let mut speed = 0.0;
        let prey = self.prey(s, m);
        if let Some(prey) = prey.filter(|_| m.state == State::PrepareAttack) {
            // Во время замаха поворачивается за целью и поджимает её
            m.face = Some(prey);
            m.goal = Some(prey);
            let d = prey.flat(m.at());
            if c.leap.is_some() {
                let v = self.velocity(m.target);
                if d > 2.0 && hypot2(v.0, v.1) > 2.5 {
                    speed = c.run * R::PRESS;
                }
            } else if m.kind != Kind::Bear && d > c.r + 0.75 {
                speed = c.run * if d > c.range * 0.75 { R::PRESS } else { R::ADVANCE };
            }
        }
        if m.state == State::PrepareAttack && m.age + 1e-6 >= a.wind {
            m.enter(State::Attack);
            m.struck = false;
            m.last = m.blow.or(m.last);
            m.cooldown = self.time + a.attack + a.recover;
            speed = 0.0;
            if c.leap.is_some() {
                // Прыжок туда, где цель окажется к приземлению
                let k = c.contact + 0.1;
                let (v, goal) = (self.velocity(m.target), m.goal());
                let goal = Point::new(goal.x + v.0 * k, goal.y, goal.z + v.1 * k);
                m.goal = Some(goal);
                m.yaw = heading(m.at(), goal);
                m.face = None;
                m.body.vy = R::LEAP_UP;
                m.body.ground = false;
            }
        }
        if m.state != State::Attack {
            return speed;
        }
        if !m.struck && m.age + 1e-6 >= a.contact {
            m.struck = true;
            self.strike(s, m);
        }
        if m.age + 1e-6 >= a.attack {
            m.enter(State::Recovery);
            if c.leap.is_some() {
                m.knock = (-sin(m.yaw) * R::RETREAT, -cos(m.yaw) * R::RETREAT);
                m.body.vy = R::BACK_JUMP;
            }
        } else if let Some(leap) = c.leap.filter(|_| m.age + 1e-6 < c.contact) {
            let left = (m.at().distance(m.goal()) - 0.45) / dt.max(c.contact - m.age);
            speed = left.max(0.0).min(leap.speed);
        }
        speed
    }

    /// Видит цель: насторожиться, подойти, замахнуться
    fn chase(&mut self, s: &mut Scene<'_>, m: &mut Enemy, t: Sight) -> f64 {
        let c = m.species;
        let near = c.leap.map_or(c.range * R::WIND_RANGE, |l| l.pounce);
        let v = self.velocity(t.id);
        m.seen = Some(Seen { at: t.at, vx: v.0, vz: v.1 });
        m.memory = self.time + self.level.memory;
        m.lost = Some(0);
        if t.id != m.target {
            m.target = t.id;
            m.enter(State::Alert);
            m.delay = c.alert.unwrap_or_else(|| R::REACTION + s.random.next() * R::JITTER);
            m.goal = Some(t.at);
            if t.id > 0 {
                self.call(m);
            }
        }
        let crag = m.kind == Kind::Crag;
        let blow = match m.kind {
            Kind::Crag if m.body.ground => self.pick_blow(s.world, m, t),
            // Медведь бьёт то лапой, то пастью
            Kind::Bear => Some(if m.last == Some(Blow::Swipe) { Blow::Bite } else { Blow::Swipe }),
            _ => None,
        };
        if m.state == State::Alert && m.age + 1e-6 < m.delay {
            m.face = Some(t.at);
            return 0.0;
        }
        let up = c.h + if c.leap.is_some() { 0.3 } else { 0.0 };
        if (if crag { blow.is_some() } else { t.d <= near }) && m.body.ground && t.at.y - m.at().y <= up && self.reaches(m, t) {
            m.face = Some(t.at);
            if self.time + 1e-6 >= m.cooldown {
                m.enter(State::PrepareAttack);
                if blow.is_some() {
                    (m.blow, m.v) = (blow, (0.0, 0.0));
                }
                m.goal = Some(t.at);
                return 0.0;
            }
            m.enter(State::Chase);
            m.goal = Some(match c.orbit {
                Some(r) => self.orbit(s, m, t.at, r),
                None => m.at(),
            });
            return c.run * 0.55;
        }
        m.enter(State::Chase);
        if self.time < m.sealed {
            // Не достать: не топтаться под столбом, а ходить поодаль и ждать
            let pace = match m.pace.filter(|&p| m.at().distance(p) >= 0.8 && m.stuck <= 0.4) {
                Some(p) => p,
                None => {
                    let angle = heading(t.at, m.at()) + m.side * (0.6 + s.random.next());
                    let r = 5.0 + s.random.next() * 2.0;
                    self.spot(s, m, t.at, angle, r)
                }
            };
            m.pace = Some(pace);
            m.goal = Some(pace);
            return c.walk * 1.5;
        }
        m.pace = None;
        m.goal = Some(self.approach(s, m, t));
        // Шорох крадётся, пока на него смотрят, но за бегущим или отвернувшимся мчится во весь дух
        let watched = || t.id < 0 || self.players.iter().any(|p| p.id == t.id && p.faces(m.at()));
        let stalks = c.leap.is_some() && t.d < R::STALK && hypot2(v.0, v.1) < 2.5 && watched();
        c.run * if stalks { R::STALK_SPEED } else { 1.0 }
    }

    /// Потерял из виду: сначала туда, куда цель бежала, потом осмотреть всё вокруг
    fn search(&mut self, s: &mut Scene<'_>, m: &mut Enemy) -> f64 {
        let c = m.species;
        let Some(seen) = m.seen else { return 0.0 };
        if m.state != State::Search {
            m.enter(State::Search);
            m.goal = Some(settle(s.world, c, seen.at).unwrap_or(seen.at));
        }
        let fresh = m.lost.unwrap_or(0) == 0;
        let out = self.time < m.sealed && m.at().flat(seen.at) < 3.0 && fresh;
        if out || m.at().distance(m.goal()) < 0.8 || m.stuck > 0.6 {
            let ran = fresh && hypot2(seen.vx, seen.vz) > 0.5;
            m.lost = m.lost.map(|n| n + 1);
            let angle = if ran && !out { atan2(seen.vx, seen.vz) } else { s.random.next() * TURN };
            let r = if ran || out { 6.0 } else { R::SEARCH_RADIUS * (0.5 + s.random.next()) };
            m.goal = Some(self.spot(s, m, seen.at, angle, r));
            m.stuck = 0.0;
        }
        c.run * R::SEARCH_SPEED
    }

    /// Никого: стоять и бродить
    fn roam(&mut self, s: &mut Scene<'_>, m: &mut Enemy) -> f64 {
        m.target = 0;
        m.foe = 0;
        let arrived = m.state != State::Idle && m.goal.is_some_and(|g| m.at().distance(g) < 0.6);
        if !m.state.calm() || m.until <= self.time || arrived {
            if m.state == State::Idle {
                m.enter(State::Wander);
                // Скелет, потеряв игрока, бродит там, где лежал
                let from = m.home.unwrap_or(m.at());
                let angle = s.random.next() * TURN;
                let r = R::ROAM.0 + s.random.next() * (R::ROAM.1 - R::ROAM.0);
                m.goal = Some(self.spot(s, m, from, angle, r));
            } else {
                m.enter(State::Idle);
            }
            m.until = self.time + 1.0 + s.random.next() * R::ROAM_TIME;
        }
        match m.state {
            State::Idle => 0.0,
            State::Investigate => m.species.walk * R::INVESTIGATE_SPEED,
            _ => m.species.walk,
        }
    }

    /// Прямая дорога, если она свободна; иначе обход
    fn steer(&mut self, s: &Scene<'_>, m: &mut Enemy) -> Point {
        let (w, c, goal) = (s.world, m.species, m.goal());
        if m.body.ground && m.plan <= 0.0 {
            m.plan = R::LOOK;
            if goal.flat(m.at()) < R::DIRECT && clear(w, c, m.at(), goal) {
                m.route = vec![goal];
                m.planned = Some(goal);
            } else if self.paths > 0
                && self.time >= m.replan
                && (m.route.is_empty() || m.planned.is_none_or(|p| p.distance(goal) > 1.0) || m.stuck > 0.4)
            {
                self.paths -= 1;
                let found = path(w, c, m.at(), goal);
                let sealed = !found.reached && found.points.is_empty();
                m.route = found.points;
                m.planned = Some(goal);
                m.replan = self.time + R::REPATH;
                if sealed && m.pace.is_none() && matches!(m.state, State::Chase | State::Search) {
                    m.sealed = self.time + R::SEALED;
                }
            }
        }
        while let Some(&next) = m.route.first() {
            // Срезать к следующей точке, как только к ней открылась прямая
            let after = m.route.get(1).copied();
            let cut = after.is_some_and(|q| m.body.ground && clear(w, c, m.at(), q));
            let close = if after.is_some_and(|q| q.y == next.y) { 0.35 } else { 0.19 };
            if cut || (next.flat(m.at()) < close && (next.y - m.at().y).abs() < 0.6) {
                m.route.remove(0);
            } else {
                return next;
            }
        }
        goal
    }

    fn travel(&mut self, s: &mut Scene<'_>, m: &mut Enemy, dt: f64, speed: f64) {
        let (w, c) = (s.world, m.species);
        let (mut vx, mut vz) = (0.0, 0.0);
        if speed != 0.0 && m.state == State::Attack {
            m.v = (sin(m.yaw) * speed, cos(m.yaw) * speed);
            (vx, vz) = m.v;
        } else {
            if speed != 0.0 {
                let q = self.steer(s, m);
                let at = m.at();
                let (dx, dz) = (q.x - at.x, q.z - at.z);
                let d = hypot2(dx, dz);
                if d > 0.05 {
                    let k = if m.route.len() > 1 { speed / d } else { (speed / d).min(1.0 / dt) };
                    (vx, vz) = (dx * k, dz * k);
                    let up = q.y > at.y + 0.45 && d < if c.r > 0.5 { 1.45 } else { 1.2 } && !m.route.is_empty();
                    // Упёрся в невысокое препятствие, которого не было в пути
                    let y = at.y + 1.05;
                    let hop = m.stuck > 0.25
                        && free(w, c, at.x, y, at.z, false)
                        && free(w, c, at.x + dx / d * 0.5, y, at.z + dz / d * 0.5, false);
                    if m.body.ground && (up || hop) {
                        m.body.vy = R::JUMP;
                        m.body.ground = false;
                    }
                }
            }
            // Разгон и торможение вместо мгновенной смены скорости
            let (ax, az) = (vx - m.v.0, vz - m.v.1);
            let k = (c.accel * dt / or(hypot2(ax, az), 1.0)).min(1.0);
            m.v = (m.v.0 + ax * k, m.v.1 + az * k);
            (vx, vz) = m.v;
            let look = match m.face {
                Some(p) => heading(m.at(), p),
                None if hypot2(vx, vz) > 0.25 => atan2(vx, vz),
                None => m.yaw,
            };
            let most = c.turn * dt;
            m.yaw = wrap(m.yaw + wrap(look - m.yaw).min(most).max(-most));
        }
        let at = m.at();
        if !m.state.inert() {
            for o in self.list.iter().filter(|o| o.alive() && o.state != State::Bones) {
                let p = o.at();
                let (dx, dz) = (at.x - p.x, at.z - p.z);
                let d = hypot2(dx, dz);
                let gap = c.r + o.species.r + R::SEPARATION - d;
                if (p.y - at.y).abs() <= 1.5 && gap > 0.0 {
                    let (x, z) = if d == 0.0 { (sign(f64::from(m.id - o.id)), 0.0) } else { (dx / d, dz / d) };
                    vx += gap * R::REPEL * x;
                    vz += gap * R::REPEL * z;
                }
            }
            // Не влезать в самого игрока: оттуда не видно ни врага, ни замаха
            if !(c.leap.is_some() && m.state == State::Attack) {
                for p in self.players.iter().map(|p| p.at) {
                    let (dx, dz) = (at.x - p.x, at.z - p.z);
                    let d = hypot2(dx, dz);
                    let gap = c.r + R::PERSONAL - d;
                    if gap <= 0.0 || p.y > at.y + c.h || at.y > p.y + 1.8 {
                        continue;
                    }
                    let (x, z) = if d == 0.0 { (1.0, 0.0) } else { (dx / d, dz / d) };
                    vx += gap * R::REPEL * 2.0 * x;
                    vz += gap * R::REPEL * 2.0 * z;
                }
            }
        }
        m.top.get_or_insert(at.y);
        let steps = (dt / R::MAX_STEP - 1e-6).ceil();
        for _ in 0..steps as u32 {
            advance(w, c, &mut m.body, dt / steps, vx + m.knock.0, vz + m.knock.1);
            self.fall(s, m);
        }
        if !m.alive() {
            return;
        }
        m.stuck = if speed != 0.0 && at.distance(m.at()) < 0.03 { m.stuck + dt } else { 0.0 };
        slow(m, dt);
    }

    /// Падение — как у игрока: с 4 блоков больно, вода и сено спасают
    fn fall(&mut self, s: &mut Scene<'_>, m: &mut Enemy) {
        let n = landing(s.world, m.at(), &mut m.top, m.body.ground);
        if n == 0 || !m.alive() || m.state.inert() {
            return;
        }
        m.immune = 0.0; // столкнули ударом — падение считается отдельно
        self.wound(s, m, f64::from(n), None);
    }

    /// Что видит игрок: существа рядом с ним. debug — ещё и их пути
    pub fn view(&self, world: &WorldStore, p: Point, debug: bool) -> from_server::Enemies {
        let round2 = |p: Point| Point::new(cents(p.x), cents(p.y), cents(p.z));
        let list = self.list.iter().filter(|m| m.at().distance(p) < R::FADE_AT + 4.0);
        from_server::Enemies {
            list: list
                .map(|m| from_server::Enemy {
                    id: i64::from(m.id),
                    kind: m.kind,
                    armed: m.armed,
                    blow: m.blow,
                    at: round2(m.at()),
                    yaw: cents(m.yaw),
                    state: m.state,
                    age: cents(m.age),
                    hp: m.hp as i64,
                    target: i64::from(m.target),
                    fire: m.fire,
                    serial: i64::from(m.serial),
                    fade: cents((m.far - R::EXPIRE).max(0.0) / R::FADE),
                    route: debug.then(|| m.route.iter().take(24).copied().collect()),
                })
                .collect(),
            t: Some(round(self.time * 1000.0) / 1000.0),
            ms: self.ms,
            count: self.list.len() as i64,
            aggressive: self.aggressive,
            difficulty: world.difficulty,
        }
    }
}

/// Погибший лежит там, где убили; убитый в воздухе падает прямо вниз
fn lie(w: &WorldStore, m: &mut Enemy, dt: f64) {
    let steps = (dt / R::MAX_STEP - 1e-6).ceil();
    for _ in 0..steps as u32 {
        advance(w, m.species, &mut m.body, dt / steps, 0.0, 0.0);
    }
}

/// Отбрасывание гаснет
fn slow(m: &mut Enemy, dt: f64) {
    let k = exp(-R::STAGGER * dt);
    m.knock = (m.knock.0 * k, m.knock.1 * k);
}

fn cents(v: f64) -> f64 {
    dreamland_core::math::cents(v)
}
