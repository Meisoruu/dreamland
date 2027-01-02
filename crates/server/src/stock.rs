//! Хозяйство: кормление, пары и детёныши, молоко, яйца, кормушки.

use dreamland_core::blocks::shapes::World;
use dreamland_core::blocks::tables;
use dreamland_core::config::eye_height;
use dreamland_core::items::{Item, Stack};
use dreamland_core::math::{Mulberry32, Point, cos, floor, hypot, sin};
use dreamland_core::mobs::sheep::faces::Face;
use dreamland_core::mobs::sheep::{Lead, Sheep, State, Watcher, stand_at};

use crate::poop::{AGAIN, FIRST};
use crate::sheep::{Animal, Flock, MAX};
use dreamland_core::throwing::{self, velocity};

/// Поднимает хвост — и через столько секунд падает
const STRAIN: f64 = 0.5;

/// Брошенное яйцо
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Egg {
    pub id: i32,
    pub at: Point,
    pub speed: Point,
    pub t: f64,
}

/// Что сделать серверу
#[derive(Clone, PartialEq, Debug)]
pub enum Effect {
    /// Сердечки, вода, скорлупа — всем рядом
    Fx([i32; 3], &'static str),
    /// Яйцо полетело
    Egg(Egg),
    /// Потратить предмет из ячейки; give — что получить взамен
    Spend {
        slot: usize,
        give: Option<&'static str>,
    },
    Drop([i32; 3], Stack),
    /// Из коровы или овцы вышла какашка: откуда и с какой скоростью
    Dung {
        at: Point,
        speed: Point,
    },
    /// Мир пора записать
    Dirty,
}

/// Игрок, который кормит, доит или бросает яйцо
#[derive(Clone, Copy, Debug)]
pub struct Hand {
    pub at: Point,
    pub yaw: f64,
    pub pitch: f64,
    pub crouch: bool,
    pub slot: usize,
    pub item: Option<Item>,
}

/// Время фермы и мир
pub struct Barn<'a, W: ?Sized> {
    pub world: &'a mut W,
    pub flock: &'a mut Flock,
    pub random: &'a mut Mulberry32,
    pub out: &'a mut Vec<Effect>,
    /// Часы фермы, с; общее время игры, мс
    pub clock: f64,
    pub now_ms: f64,
    pub storm: bool,
    pub troughs: &'a [[i32; 3]],
}

#[derive(Default)]
pub struct Stock {
    pub eggs: Vec<Egg>,
    serial: i32,
    queue: f64,
    /// Коровы и овцы, которые уже тужатся, и сколько им осталось, с
    strain: Vec<(i32, f64)>,
}

/// Чем кормить: куриц — семенами, остальных — пшеницей
fn food(kind: u8) -> &'static str {
    if kind == 2 { "seeds" } else { "wheat" }
}

fn cell(p: Point) -> [i32; 3] {
    [floor(p.x), floor(p.y), floor(p.z)]
}

fn distance(a: Point, b: Point) -> f64 {
    hypot(&[a.x - b.x, a.z - b.z, a.y - b.y])
}

/// Время ещё не вышло
fn before(t: Option<f64>, now: f64) -> bool {
    t.unwrap_or(0.0) > now
}

impl<W: World + ?Sized> Barn<'_, W> {
    fn fx(&mut self, p: Point, name: &'static str) {
        self.out.push(Effect::Fx(cell(p), name));
    }

    /// Детёныш пары — или цыплёнок из яйца; number — номер родителя или яйца, от него окрас, если своего нет
    fn spawn(&mut self, number: i32, at: Point, pair: Option<(&Animal, &Animal)>, kind: u8) -> bool {
        let (a, mate) = pair.unzip();
        if self.flock.list.len() >= MAX {
            return false;
        }
        let id = self.flock.next_id;
        self.flock.next_id += 1;
        let herd = a.map(|a| a.body.herd).filter(|&h| h != 0).unwrap_or_else(|| {
            self.flock.next_herd += 1;
            self.flock.next_herd - 1
        });
        let mut baby = Animal::new(Sheep::new(id, at, herd, a.map_or(0.0, |a| a.body.yaw)));
        let from = if self.random.next() < 0.5 { a } else { mate };
        let coat = from.map(|p| p.body.coat).filter(|&c| c != 0).unwrap_or(number);
        baby.body.coat = (coat + i32::from(self.random.next() < 0.1)) % 255;
        baby.body.kind = kind;
        baby.body.young = 15;
        baby.adult = Some(self.clock + 900.0);
        baby.parents = Some(pair.map_or(Vec::new(), |(a, b)| vec![a.id(), b.id()]));
        self.flock.list.push(baby);
        self.fx(at, "love");
        self.out.push(Effect::Dirty);
        true
    }
}

impl Stock {
    /// Бросить яйцо
    pub fn throw(&mut self, barn: &mut Barn<'_, impl World + ?Sized>, hand: &Hand, power: f64) {
        if hand.item != Item::find("egg") || self.eggs.len() > 80 {
            return;
        }
        self.serial += 1;
        let egg = Egg {
            id: self.serial,
            at: Point::new(hand.at.x, hand.at.y + eye_height(hand.crouch), hand.at.z),
            speed: velocity(hand.yaw, hand.pitch, throwing::speed("egg").unwrap_or_default() * power),
            t: 0.0,
        };
        self.eggs.push(egg);
        barn.out.push(Effect::Egg(egg));
        barn.out.push(Effect::Spend { slot: hand.slot, give: None });
    }

    /// Покормить или подоить
    pub fn feed(&mut self, barn: &mut Barn<'_, impl World + ?Sized>, hand: &Hand, id: i32) {
        let now = barn.clock;
        let Some(a) = barn.flock.get_mut(id).filter(|a| distance(a.body.pos(), hand.at) <= 3.9) else { return };
        let item = hand.item.map(Item::name);
        let (kind, at, slot) = (a.body.kind, a.body.pos(), hand.slot);
        if item == Some("bucket") && kind == 1 && a.body.young == 0 && !before(a.milk, now) {
            a.milk = Some(now + 180.0);
            barn.out.push(Effect::Spend { slot, give: Some("milk") });
            return barn.fx(at, "water");
        }
        if item != Some(food(kind)) {
            return;
        }
        if a.body.young != 0 {
            a.adult = Some(now.max(a.adult.unwrap_or(0.0) - 150.0));
        } else if before(a.love, now) || before(a.cool, now) {
            return;
        } else {
            a.love = Some(now + 45.0);
        }
        barn.out.push(Effect::Spend { slot, give: None });
        barn.fx(at, "love");
        barn.flock.set_face(id, Some(Face::Happy), 3.0, barn.now_ms);
        barn.flock.set_state(id, "joy_hop", None, barn.random);
    }

    pub fn step(&mut self, barn: &mut Barn<'_, impl World + ?Sized>, dt: f64, players: &[Watcher]) {
        for i in (0..self.eggs.len()).rev() {
            if fly(&mut self.eggs[i], barn, dt) {
                self.eggs.remove(i);
            }
        }
        self.strain.retain_mut(|(id, left)| {
            *left -= dt;
            if *left <= 0.0
                && let Some(a) = barn.flock.get(*id)
            {
                barn.out.push(relieve(&a.body, barn.world));
            }
            *left > 0.0
        });
        self.queue -= dt;
        if self.queue > 0.0 {
            return;
        }
        self.queue = 0.4;
        let active = ready(barn, players, &mut self.strain);
        let feeders: Vec<[i32; 3]> = barn
            .troughs
            .iter()
            .filter(|t| {
                let near = |a: f64, b: i32| (a - f64::from(b)).abs() < 48.0;
                players.iter().any(|p| near(p.x, t[0]) && near(p.z, t[2]))
            })
            .copied()
            .collect();
        for &id in &active {
            choose(barn, id, &active, &feeders, players);
        }
    }
}

/// Полёт яйца: true — разбилось
fn fly(egg: &mut Egg, barn: &mut Barn<'_, impl World + ?Sized>, dt: f64) -> bool {
    egg.t += dt;
    let t = dt / 4.0;
    for _ in 0..4 {
        egg.at.x += egg.speed.x * t;
        egg.at.z += egg.speed.z * t;
        egg.speed.y -= 16.0 * t;
        egg.at.y += egg.speed.y * t;
        let [x, y, z] = cell(egg.at);
        let id = barn.world.get(x, y, z);
        let solid = tables().solid[id as usize] != 0;
        if egg.t < 4.0 && egg.at.y > 0.0 && !solid && tables().liquid[id as usize] == 0 {
            continue;
        }
        barn.fx(egg.at, "shell");
        if solid && barn.random.next() < 0.125 {
            let (x, z) = (egg.at.x - egg.speed.x * t, egg.at.z - egg.speed.z * t);
            if let Some(y) = stand_at(barn.world, x, z, egg.at.y + 0.6) {
                barn.spawn(egg.id, Point::new(x, y, z), None, 2);
            }
        }
        return true;
    }
    false
}

/// Какашка выходит сзади, под хвостом, и падает за животное. Зад упёрся в стену — падает под ним самим
fn relieve(b: &Sheep, w: &(impl World + ?Sized)) -> Effect {
    let (h, s, c) = (b.hitbox(), sin(b.yaw), cos(b.yaw));
    let back = |far: f64| Point::new(b.x + s * far, b.y + h.y[1] * 0.62, b.z + c * far);
    let at = back(h.z[1] + 0.05);
    let free = tables().solid[w.at(at.x, at.y, at.z) as usize] == 0;
    Effect::Dung { at: if free { at } else { back(0.0) }, speed: Point::new(s * 0.5, 0.0, c * 0.5) }
}

/// Кто рядом с игроками: подрастает, несёт яйца, испражняется. Возвращает номера
fn ready(barn: &mut Barn<'_, impl World + ?Sized>, players: &[Watcher], strain: &mut Vec<(i32, f64)>) -> Vec<i32> {
    let (now, classic) = (barn.clock, barn.flock.classic);
    let after = |r: f64, (a, b): (f64, f64)| now + a + r * (b - a);
    let mut active = Vec::new();
    for i in 0..barn.flock.list.len() {
        let a = &mut barn.flock.list[i];
        let at = a.body.pos();
        if !players.iter().any(|p| distance(at, Point::new(p.x, p.y, p.z)) < 46.0) {
            continue;
        }
        a.body.young = ((a.adult.unwrap_or(0.0) - now) / 60.0).ceil().clamp(0.0, 15.0) as i32;
        a.body.lead = None;
        a.body.storm = barn.storm;
        let id = a.id();
        if a.body.kind == 2 && a.body.young == 0 {
            let lay = *a.lay.get_or_insert_with(|| now + 90.0 + barn.random.next() * 180.0);
            if lay <= now {
                a.lay = Some(now + 180.0 + barn.random.next() * 180.0);
                barn.flock.set_state(id, "crouch", None, barn.random);
                barn.out.push(Effect::Drop(cell(at), Stack::of("egg", 1)));
            }
        } else if !classic && a.body.kind != 2 && a.body.young == 0 {
            // Корова и овца; в прежней игре они этого не умели
            let due = *a.dung.get_or_insert_with(|| after(barn.random.next(), FIRST));
            let stands = !matches!(a.body.state, State::Sleep | State::Flee) && a.body.hurt_t <= 0.0;
            if due <= now && stands {
                a.dung = Some(after(barn.random.next(), AGAIN));
                barn.flock.set_state(id, "crouch", None, barn.random);
                strain.push((id, STRAIN));
            }
        }
        active.push(id);
    }
    active
}

/// За кем пойдёт животное: пара, игрок с едой, мать, полная кормушка
fn choose(barn: &mut Barn<'_, impl World + ?Sized>, id: i32, active: &[i32], feeders: &[[i32; 3]], players: &[Watcher]) {
    let now = barn.clock;
    let Some(a) = barn.flock.get(id).filter(|a| a.body.hurt_t <= 0.0).cloned() else { return };
    let at = a.body.pos();
    let follow = |b: &Animal| Lead { x: b.body.x, z: b.body.z, player: 0, sheep: Some(b.id()) };
    let mut lead = None;
    let mate = active
        .iter()
        .filter(|_| before(a.love, now))
        .filter_map(|&b| barn.flock.get(b))
        .find(|b| b.id() != id && before(b.love, now) && a.body.kind == b.body.kind && distance(at, b.body.pos()) < 10.0);
    if let Some(mate) = mate.cloned() {
        if distance(at, mate.body.pos()) < 1.6 && barn.spawn(id, at, Some((&a, &mate)), a.body.kind) {
            for parent in [id, mate.id()] {
                if let Some(p) = barn.flock.get_mut(parent) {
                    (p.cool, p.love) = (Some(now + 300.0), Some(0.0));
                }
            }
            return;
        }
        lead = Some(follow(&mate));
    } else if let Some(p) = players
        .iter()
        .find(|p| p.feed.is_some_and(|i| i.name() == food(a.body.kind)) && distance(Point::new(p.x, p.y, p.z), at) < 9.0)
    {
        lead = Some(Lead { x: p.x, z: p.z, player: p.id, sheep: None });
    } else {
        let parents = a.parents.as_deref().filter(|_| a.body.young != 0).unwrap_or_default();
        let mother = parents.iter().take(2).find_map(|&p| barn.flock.get(p));
        if let Some(m) = mother.filter(|m| distance(at, m.body.pos()) > 2.0) {
            lead = Some(follow(m));
        }
    }
    if lead.is_none() && !before(a.full, now) {
        let spot = |t: &[i32; 3]| Point::new(f64::from(t[0]) + 0.5, f64::from(t[1]), f64::from(t[2]) + 0.5);
        let state = |t: &[i32; 3]| tables().farm[barn.world.get(t[0], t[1], t[2]) as usize].as_ref().map_or(0, |f| f.state);
        if let Some(t) = feeders.iter().find(|t| distance(at, spot(t)) < 7.0 && state(t) != 0) {
            let p = spot(t);
            if distance(p, at) >= 1.9 {
                lead = Some(Lead { x: p.x, z: p.z, player: 0, sheep: None });
            } else if barn.world.set(t[0], t[1], t[2], tables().ids["trough"][state(t) as usize - 1]) {
                barn.flock.set_face(id, Some(Face::Happy), 2.0, barn.now_ms);
                if let Some(a) = barn.flock.get_mut(id) {
                    a.full = Some(now + 120.0);
                    if a.body.young != 0 {
                        a.adult = a.adult.map(|t| t - 60.0);
                    }
                }
            }
        }
    }
    if let Some(a) = barn.flock.get_mut(id).filter(|_| lead.is_some()) {
        a.body.lead = lead;
    }
}
