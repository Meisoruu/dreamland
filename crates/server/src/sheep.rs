//! Стада: появление, поведение, испуг соседей, удары, съеденная трава, сохранение.
//! Думают только животные рядом с игроками — остальные стоят как были. Игрокам — состояние пачками.

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use dreamland_core::blocks::shapes::Blocks;
use dreamland_core::blocks::{AIR, DIRT, GRASS, tables};
use dreamland_core::config::{CHUNK, HEIGHT};
use dreamland_core::js;
use dreamland_core::math::{Mulberry32, Point, cents, hypot2};
use dreamland_core::mobs::cow::GAIT;
use dreamland_core::mobs::sheep::faces::Face;
use dreamland_core::mobs::sheep::{
    ALERT_R, Ctx, Event, FLEE_TIME, HP, Herd, Pack, SPREAD_R, Segment, Sheep, Spot, State, Watcher,
};
use serde_json::{Value, json};

/// Во всём мире
pub const MAX: usize = 240;
/// Животные дальше от всех игроков не думают
const ACTIVE_R: f64 = 64.0;
/// Доля чанков с травой, где появляется стадо
const SPAWN_CHANCE: f64 = 0.06;
/// Стада не ближе друг к другу при появлении
const HERD_MIN_DIST: f64 = 40.0;
/// Съеденная трава зарастает снова через столько секунд
const REGROW: (f64, f64) = (60.0, 120.0);
/// Столько мест ждут травы (больше — самое старое зарастает сразу)
const REGROW_LIMIT: usize = 4000;

/// Животное и то, что о нём помнит сервер. Времена — по часам фермы, с
#[derive(Clone, Debug)]
pub struct Animal {
    pub body: Sheep,
    /// Стриженая уже раз поела: ещё раз — и шерсть отрастёт
    pub growth: bool,
    pub adult: Option<f64>,
    pub parents: Option<Vec<i32>>,
    /// Снова даст молоко, снова захочет пару, снесёт яйцо, ищет пару до, сыто до
    pub milk: Option<f64>,
    pub cool: Option<f64>,
    pub lay: Option<f64>,
    pub love: Option<f64>,
    pub full: Option<f64>,
    /// Корове или овце пора: в мир не записывается, после входа срок новый
    pub dung: Option<f64>,
    /// Лицо по команде и до какого времени, мс
    forced: Option<(Face, f64)>,
}

impl Animal {
    pub fn new(body: Sheep) -> Self {
        Self {
            body,
            growth: false,
            adult: None,
            parents: None,
            milk: None,
            cool: None,
            lay: None,
            love: None,
            full: None,
            dung: None,
            forced: None,
        }
    }

    pub fn id(&self) -> i32 {
        self.body.id
    }

    /// Для сети: номер, состояние, клип, его начало, место, поворот, цель, начало пути, скорость, лицо, признаки,
    /// на кого смотрит. Клиенты сами ведут животное по отрезку и сами играют анимацию
    pub fn pack(&self, now_ms: f64) -> Pack {
        let s = &self.body;
        let face = self.forced.filter(|f| now_ms < f.1).map_or(s.expr, |f| f.0);
        let g = s.seg.unwrap_or(Segment { x: s.x, y: s.y, z: s.z, yaw: s.yaw, tx: s.x, tz: s.z, t0: s.now, speed: 0.0 });
        let sheared = if !s.sheared {
            0
        } else if self.growth {
            3
        } else {
            1
        };
        // Свой клип коровы — номер с единицы. Прежние игры этих битов не читают и смотрят на `clip`
        let cow = s.cow.as_ref().map_or(0, |c| c.anim as i32 + 1);
        let flags = sheared | (i32::from(s.kind) << 2) | (s.young << 4) | (s.coat << 8) | (cow << 16);
        [
            f64::from(s.id),
            f64::from(s.state as u8),
            f64::from(s.clip as u8),
            cents(s.clip_start),
            cents(g.x),
            cents(g.y),
            cents(g.z),
            cents(g.yaw),
            cents(g.tx),
            cents(g.tz),
            cents(g.t0),
            cents(g.speed),
            f64::from(face as u8),
            f64::from(flags),
            f64::from(s.look_id),
        ]
    }

    fn save(&self) -> Value {
        let s = &self.body;
        let maybe = |v: Option<f64>| v.map_or(Value::Null, js::num);
        json!([
            s.id,
            js::num(cents(s.x)),
            js::num(cents(s.y)),
            js::num(cents(s.z)),
            js::num(cents(s.yaw)),
            js::num(s.hp),
            s.herd,
            u8::from(s.sheared),
            u8::from(s.state == State::Sleep),
            u8::from(self.growth),
            s.kind,
            s.coat,
            maybe(self.adult),
            self.parents,
            maybe(self.milk),
            maybe(self.cool),
            maybe(self.lay),
            maybe(self.love),
            s.young,
            maybe(self.full),
        ])
    }

    fn load(e: &Value) -> Option<Self> {
        let n = |i: usize| e[i].as_f64();
        let id = js::int32(&e[0])?;
        let at = Point::new(n(1)?, n(2)?, n(3)?);
        let mut body = Sheep::new(id, at, js::int32(&e[6])?, n(4)?);
        body.hp = n(5)?.min(HP);
        if body.hp <= 0.0 {
            return None;
        }
        body.sheared = js::truthy(&e[7]);
        if js::truthy(&e[8]) {
            body.put_to_sleep();
        }
        body.kind = js::int32(&e[10]).filter(|k| (0..=2).contains(k)).unwrap_or(0) as u8;
        body.coat = js::int32(&e[11]).unwrap_or(id % 255);
        body.young = js::int32(&e[18]).unwrap_or(0);
        Some(Self {
            growth: e[9] == 1,
            adult: n(12),
            parents: e[13].as_array().map(|p| p.iter().filter_map(js::int32).collect()),
            milk: n(14),
            cool: n(15),
            lay: n(16),
            love: n(17),
            full: n(19),
            ..Self::new(body)
        })
    }
}

/// Что изменилось за шаг: трава стала землёй, земля заросла, кто упал и на сколько половинок сердца
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Changes {
    pub eaten: Vec<[i32; 3]>,
    pub grown: Vec<[i32; 3]>,
    pub fallen: Vec<(i32, i32)>,
}

pub struct Flock {
    /// По порядку появления
    pub list: Vec<Animal>,
    /// Стада появляются сами при загрузке чанков (в проверках можно выключить)
    pub natural: bool,
    /// Коровы думают как в прежней игре: только для сверки с её записями
    pub classic: bool,
    seed: i32,
    pub next_id: i32,
    pub next_herd: i32,
    /// Чанки, где появление уже решено (решается один раз), — и по порядку
    spawned: HashSet<i32>,
    order: Vec<i32>,
    /// Последнее разосланное состояние
    sent: HashMap<i32, Pack>,
    /// Общее игровое время последнего шага: начала клипов — по нему
    pub clock: f64,
    /// Съеденная трава, которая зарастёт, и через сколько секунд
    regrow: Vec<([i32; 3], f64)>,
}

/// Число → 32 бита, как это делает `^` в JavaScript
fn bits(v: f64) -> i32 {
    v as i64 as i32
}

/// Верх столбца: высота, на которой можно стоять, и блок под ногами. Вода и листва сверху не годятся
fn surface(w: &(impl Blocks + ?Sized), x: i32, z: i32) -> Option<(i32, u16)> {
    let t = tables();
    for y in (1..=HEIGHT as i32 - 2).rev() {
        let b = w.get(x, y, z);
        if b == AIR || t.farm[b as usize].as_ref().is_some_and(|f| f.plant) {
            continue;
        }
        return (t.solid[b as usize] != 0).then_some((y + 1, b));
    }
    None
}

impl Flock {
    pub fn new(seed: i32) -> Self {
        LazyLock::force(&GAIT); // модель коровы читается долго — не посреди шага мира
        Self {
            list: Vec::new(),
            natural: true,
            classic: false,
            seed,
            next_id: 1,
            next_herd: 1,
            spawned: HashSet::new(),
            order: Vec::new(),
            sent: HashMap::new(),
            clock: 0.0,
            regrow: Vec::new(),
        }
    }

    /// Стада, где коровы живут по-старому, — для сверки с записями прежней игры
    pub fn classic(seed: i32) -> Self {
        Self { classic: true, ..Self::new(seed) }
    }

    pub fn get(&self, id: i32) -> Option<&Animal> {
        self.list.iter().find(|a| a.id() == id)
    }

    pub fn get_mut(&mut self, id: i32) -> Option<&mut Animal> {
        self.list.iter_mut().find(|a| a.id() == id)
    }

    fn come_alive(&mut self, i: usize) {
        if !self.classic {
            self.list[i].body.come_alive(self.clock);
        }
    }

    /// Из level.json: `{ s: [[…], …], c: [чанки], g: [[x, y, z, секунд], …], n, h }`
    pub fn load(&mut self, raw: &Value) {
        let all = |key: &str| raw[key].as_array().map_or(&[][..], Vec::as_slice);
        for a in all("s").iter().filter_map(Animal::load) {
            if self.list.len() >= MAX {
                break;
            }
            match self.get_mut(a.id()) {
                Some(old) => *old = a,
                None => self.list.push(a),
            }
        }
        for key in all("c").iter().filter_map(js::int32) {
            self.decide(key);
        }
        for g in all("g").iter().take(REGROW_LIMIT) {
            if let ([Some(x), Some(y), Some(z)], Some(t), Some(4)) =
                ([0, 1, 2].map(|i| js::int32(&g[i])), g[3].as_f64(), g.as_array().map(Vec::len))
            {
                self.regrow.push(([x, y, z], t));
            }
        }
        let from = |key: &str| js::int32(&raw[key]).unwrap_or(1).max(1);
        self.next_id = self.list.iter().map(|a| a.id().saturating_add(1)).fold(from("n"), i32::max);
        self.next_herd = self.list.iter().map(|a| a.body.herd.saturating_add(1)).fold(from("h"), i32::max);
    }

    pub fn save(&self) -> Value {
        json!({
            "s": self.list.iter().map(Animal::save).collect::<Vec<_>>(),
            "c": self.order,
            "g": self.regrow.iter().map(|([x, y, z], t)| json!([x, y, z, js::num(cents(*t))])).collect::<Vec<_>>(),
            "n": self.next_id,
            "h": self.next_herd,
        })
    }

    /// Запомнить, что про чанк решено. false — уже было
    fn decide(&mut self, key: i32) -> bool {
        let new = self.spawned.insert(key);
        if new {
            self.order.push(key);
        }
        new
    }

    /// Стадо из n овец у (x, z). Возвращает номера (пусто, если места нет или предел)
    pub fn spawn_herd(&mut self, w: &(impl Blocks + ?Sized), x: f64, z: f64, n: usize) -> Vec<i32> {
        let mut out: Vec<Point> = Vec::new();
        let first = self.list.len();
        let herd = self.next_herd;
        self.next_herd += 1;
        let seed = self.seed ^ bits(x * 73_856_093.0) ^ bits(z * 19_349_663.0);
        let mut random = Mulberry32::new(seed as u32);
        let solid = |x: i32, y: i32, z: i32| tables().solid[w.get(x, y, z) as usize] != 0;
        for _ in 0..n * 4 {
            if out.len() >= n || self.list.len() >= MAX {
                break;
            }
            let sx = (x + (random.next() - 0.5) * 6.0).floor() as i32;
            let sz = (z + (random.next() - 0.5) * 6.0).floor() as i32;
            let Some((y, block)) = surface(w, sx, sz) else { continue };
            if tables().leaf_kind[block as usize] != 0 || solid(sx, y, sz) || solid(sx, y + 1, sz) {
                continue;
            }
            let at = Point::new(f64::from(sx) + 0.5, f64::from(y), f64::from(sz) + 0.5);
            if out.iter().any(|o| hypot2(o.x - at.x, o.z - at.z) < 1.1) {
                continue;
            }
            let yaw = random.next() * std::f64::consts::PI * 2.0;
            self.list.push(Animal::new(Sheep::new(self.next_id, at, herd, yaw)));
            self.next_id += 1;
            out.push(at);
        }
        self.list[first..].iter().map(Animal::id).collect()
    }

    /// Чанк впервые понадобился игроку — решить, появится ли тут стадо: один раз на чанк, по зерну
    pub fn on_chunk(&mut self, w: &(impl Blocks + ?Sized), cx: i32, cz: i32) -> Vec<i32> {
        let key = ((cx + 2048) << 12) | (cz + 2048);
        if !self.natural || !self.decide(key) {
            return Vec::new();
        }
        let seed = i64::from(self.seed) * 31 + i64::from(cx) * 92_821 + i64::from(cz) * 68_917;
        let mut random = Mulberry32::new(seed as u32);
        if random.next() > SPAWN_CHANCE || self.list.len() >= MAX {
            return Vec::new();
        }
        let x = cx * CHUNK as i32 + 4 + random.below(8);
        let z = cz * CHUNK as i32 + 4 + random.below(8);
        // Только там, где растёт трава
        if surface(w, x, z).is_none_or(|(_, b)| tables().tuft[b as usize] == 0) {
            return Vec::new();
        }
        let (x, z) = (f64::from(x), f64::from(z));
        if self.list.iter().any(|o| hypot2(o.body.x - x, o.body.z - z) < HERD_MIN_DIST) {
            return Vec::new();
        }
        let kind = random.below(3) as u8;
        if self.list.len() >= MAX - 40 {
            return Vec::new();
        }
        let n = 2 + random.below(3) as usize;
        let herd = self.spawn_herd(w, x + 0.5, z + 0.5, n);
        for &id in &herd {
            let coat = random.below(255);
            if let Some(a) = self.get_mut(id) {
                (a.body.kind, a.body.coat) = (kind, coat);
            }
        }
        herd
    }

    /// Шаг. phase — доля суток, clock — общее игровое время
    pub fn step(
        &mut self,
        w: &(impl Blocks + ?Sized),
        dt: f64,
        players: &[Watcher],
        phase: f64,
        clock: f64,
        random: &mut Mulberry32,
    ) -> Changes {
        self.clock = clock;
        let mut out = Changes { grown: self.regrow_step(w, dt), ..Changes::default() };
        // Стада по порядку: номер, середина на начало шага и где кто сейчас
        let mut herds: Vec<(i32, Vec<Spot>)> = Vec::new();
        let mut active = Vec::new();
        for (i, a) in self.list.iter().enumerate() {
            let s = &a.body;
            if !players.iter().any(|p| hypot2(p.x - s.x, p.z - s.z) < ACTIVE_R) {
                continue;
            }
            let spot = Spot { id: s.id, x: s.x, y: s.y, z: s.z };
            let group = herds.iter().position(|h| h.0 == s.herd).unwrap_or_else(|| {
                herds.push((s.herd, Vec::new()));
                herds.len() - 1
            });
            active.push((i, group, herds[group].1.len()));
            herds[group].1.push(spot);
        }
        let centers: Vec<(f64, f64)> = herds.iter().filter_map(|(_, m)| Herd::of(m)).map(|h| (h.x, h.z)).collect();
        let mut events = Vec::new();
        for (i, group, place) in active {
            if let Some(lead) = self.list[i].body.lead.and_then(|l| l.sheep).and_then(|id| self.get(id)) {
                let (x, z) = (lead.body.x, lead.body.z);
                if let Some(l) = &mut self.list[i].body.lead {
                    (l.x, l.z) = (x, z); // пара и мать идут сами
                }
            }
            let (x, z) = centers[group];
            self.come_alive(i);
            let s = &mut self.list[i].body;
            s.step(&mut Ctx {
                world: w,
                dt,
                phase,
                clock,
                players,
                herd: Some(Herd { x, z, members: &herds[group].1 }),
                random,
                events: &mut events,
            });
            s.update_segment(clock);
            herds[group].1[place] = Spot { id: s.id, x: s.x, y: s.y, z: s.z };
        }
        for e in events {
            match e {
                Event::Fall { id, damage } => out.fallen.push((id, damage)),
                Event::Scare { x, z, from } => self.spread(x, z, from, players),
                Event::Eat { id, at } => self.graze(w, id, at, random, &mut out),
            }
        }
        out
    }

    fn graze(&mut self, w: &(impl Blocks + ?Sized), id: i32, at: [i32; 3], random: &mut Mulberry32, out: &mut Changes) {
        let turf = w.get(at[0], at[1], at[2]);
        if tables().tuft[turf as usize] == 0 {
            return;
        }
        if let Some(a) = self.get_mut(id).filter(|a| a.body.sheared) {
            a.body.sheared = !a.growth;
            a.growth = !a.growth;
        }
        if turf != GRASS {
            return; // степной и снежный дёрн овца щиплет, но не выедает до земли
        }
        out.eaten.push(at);
        if self.regrow.len() >= REGROW_LIMIT {
            let (at, _) = self.regrow.remove(0);
            out.grown.extend(bare(w, at).then_some(at));
        }
        self.regrow.push((at, REGROW.0 + random.next() * (REGROW.1 - REGROW.0)));
    }

    fn regrow_step(&mut self, w: &(impl Blocks + ?Sized), dt: f64) -> Vec<[i32; 3]> {
        let mut grown = Vec::new();
        self.regrow.retain_mut(|(at, t)| {
            *t -= dt;
            if *t <= 0.0 && bare(w, *at) {
                grown.push(*at);
            }
            *t > 0.0
        });
        grown
    }

    /// Испуг передаётся соседям, кроме тех, к кому крадутся (players пусто — это был удар, пугаются все)
    fn spread(&mut self, x: f64, z: f64, from: (f64, f64), players: &[Watcher]) {
        let clock = self.clock;
        for o in self.list.iter_mut().map(|a| &mut a.body) {
            if o.state == State::Flee || hypot2(o.x - x, o.z - z) > SPREAD_R {
                continue;
            }
            let mut near: Option<(bool, f64)> = None;
            for p in players {
                let d = hypot2(p.x - o.x, p.z - o.z);
                if near.is_none_or(|n| d < n.1) {
                    near = Some((p.sneak, d));
                }
            }
            if near.is_none_or(|(sneak, d)| !sneak || d >= ALERT_R) {
                o.scare(from.0, from.1, FLEE_TIME, clock);
            }
        }
    }

    /// Удар по животному из точки (x, z). Погибшее уходит из списка: вернётся вторым — оно само
    pub fn hit(&mut self, id: i32, damage: f64, x: f64, z: f64, clock: f64) -> Option<(bool, Animal)> {
        let i = self.list.iter().position(|a| a.id() == id)?;
        self.clock = self.clock.max(clock);
        self.come_alive(i);
        let dead = self.list[i].body.hurt(damage, x, z, clock);
        let at = self.list[i].body.pos();
        self.spread(at.x, at.z, (x, z), &[]);
        let a = if dead { self.list.remove(i) } else { self.list[i].clone() };
        Some((dead, a))
    }

    /// Команда хоста или фермы: включить состояние
    pub fn set_state(&mut self, id: i32, name: &str, from: Option<&Watcher>, random: &mut Mulberry32) -> bool {
        let clock = self.clock;
        let Some(i) = self.list.iter().position(|a| a.id() == id) else { return false };
        self.come_alive(i);
        let a = &mut self.list[i];
        if !a.body.force(name, clock, from, random) {
            return false;
        }
        a.body.update_segment(clock);
        true
    }

    /// Лицо по команде: None — снова по состоянию
    pub fn set_face(&mut self, id: i32, face: Option<Face>, seconds: f64, now_ms: f64) -> bool {
        let Some(a) = self.get_mut(id) else { return false };
        a.forced = face.map(|f| (f, now_ms + seconds * 1000.0));
        true
    }

    /// Ближайшее к точке животное не дальше max
    pub fn nearest(&self, p: Point, max: f64) -> Option<&Animal> {
        let mut best = (None, max);
        for a in &self.list {
            let d = a.body.pos().distance(p);
            if d < best.1 {
                best = (Some(a), d);
            }
        }
        best.0
    }

    /// Изменившиеся с прошлой рассылки
    pub fn changed(&mut self, now_ms: f64) -> Vec<Pack> {
        let sent = &mut self.sent;
        self.list
            .iter()
            .map(|a| (a.id(), a.pack(now_ms)))
            .filter(|(id, p)| sent.insert(*id, *p) != Some(*p))
            .map(|(_, p)| p)
            .collect()
    }

    pub fn in_chunk(&self, cx: i32, cz: i32, now_ms: f64) -> Vec<Pack> {
        let of = |v: f64| (v / CHUNK as f64).floor() as i32;
        self.list.iter().filter(|a| of(a.body.x) == cx && of(a.body.z) == cz).map(|a| a.pack(now_ms)).collect()
    }
}

/// Земля под открытым воздухом (если её не убрали) снова становится травой
fn bare(w: &(impl Blocks + ?Sized), [x, y, z]: [i32; 3]) -> bool {
    w.get(x, y, z) == DIRT && tables().solid[w.get(x, y + 1, z) as usize] == 0
}
