//! Вещи на земле и падающие блоки. Физику считает сервер, здесь — плавное движение: вещи покачиваются и летят к тому,
//! кто их подобрал, блоки падают и встают на место.

use std::collections::BTreeMap;

use dreamland_core::blocks::shapes::Blocks;
use dreamland_core::blocks::{Id, is_water};
use dreamland_core::items::Item;
use dreamland_core::math::Point;
use dreamland_core::protocol::Cell;
use dreamland_core::protocol::from_server::Drop;

use crate::hand::has_model;
use crate::world::World;

/// Подобранное летит к игроку
const FLY_TIME: f64 = 0.15;
const GRAVITY: f64 = 28.0;
const MAX_SPEED: f64 = 40.0;
const WATER_SPEED: f64 = 3.0;
/// Больше сразу — без анимации
const MAX_FALLING: usize = 128;

#[derive(Clone, Copy, Debug)]
pub struct Lying {
    pub item: Item,
    pub n: i64,
    pub at: Point,
    target: Point,
    phase: f64,
    /// Откуда, куда и сколько уже летит
    fly: Option<(Point, Point, f64)>,
}

#[derive(Clone, Debug, Default)]
pub struct Drops {
    pub list: BTreeMap<i64, Lying>,
    /// Высокая модель (костёр, фонарь) лежит на земле, а не по пояс в ней: на сколько поднять
    pub lift: BTreeMap<Item, f64>,
    pub t: f64,
}

impl Lying {
    /// Летит к тому, кто подобрал
    pub fn flying(&self) -> bool {
        self.fly.is_some()
    }

    /// Поворот вокруг оси; у плоских предметов и инструментов — к камере
    pub fn spin(&self, t: f64) -> f64 {
        t * 1.1 + self.phase
    }
}

impl Drops {
    pub fn upsert(&mut self, list: &[Drop]) {
        for d in list {
            let e = self.list.entry(d.id).or_insert(Lying {
                item: d.item,
                n: d.n,
                at: d.at,
                target: d.at,
                #[allow(clippy::approx_constant)] // так в прежней игре
                phase: (d.id as f64 * 1.7) % 6.28,
                fly: None,
            });
            if e.item != d.item {
                (e.item, e.at, e.fly) = (d.item, d.at, None);
            }
            (e.target, e.n) = (d.at, d.n);
        }
    }

    /// Вещь исчезла; `to` — где тот, кому она досталась
    pub fn remove(&mut self, id: i64, to: Option<Point>) {
        match (self.list.get_mut(&id), to) {
            (Some(e), Some(to)) => e.fly = Some((e.at, to, 0.0)),
            _ => drop(self.list.remove(&id)),
        }
    }

    pub fn update(&mut self, dt: f64) {
        self.t += dt;
        let (t, k, lift) = (self.t, 1.0 - (-dt * 15.0).exp(), &self.lift);
        self.list.retain(|_, e| {
            if let Some((from, to, time)) = &mut e.fly {
                *time += dt;
                let a = (*time / FLY_TIME).min(1.0);
                let mix = |a0: f64, b: f64| a0 + (b - a0) * a;
                e.at = Point::new(mix(from.x, to.x), mix(from.y, to.y), mix(from.z, to.z));
                return a < 1.0;
            }
            // Инструмент и какашка лежат, остальное парит
            let up = if has_model(e.item.name()) || e.item.name() == "poop" {
                0.015
            } else {
                lift.get(&e.item).unwrap_or(&0.0) + 0.08 + (t * 2.2 + e.phase).sin() * 0.05
            };
            e.at.x += (e.target.x - e.at.x) * k;
            e.at.y += (e.target.y + up - e.at.y) * k;
            e.at.z += (e.target.z - e.at.z) * k;
            true
        });
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Falling {
    pub x: i32,
    pub z: i32,
    pub y: f64,
    pub to: i32,
    pub id: Id,
    speed: f64,
    /// Пока летел, сервер решил про эту клетку иначе
    overridden: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Falls {
    pub list: Vec<Falling>,
}

impl Falls {
    /// Сервер сказал, что в клетке: летящие сюда блоки ничего не ставят
    pub fn settle(&mut self, [x, y, z]: Cell) {
        for e in &mut self.list {
            e.overridden |= (e.x, e.to, e.z) == (x, y, z);
        }
    }

    /// Блок упал из `at` на высоту `to`; на старом месте теперь `origin`
    pub fn add(&mut self, w: &mut World, at: Cell, to: i32, id: Id, origin: Id) {
        let [x, y, z] = at;
        self.settle(at);
        self.settle([x, to, z]); // сюда же летел более ранний блок — ставит только последний
        w.set(x, y, z, origin, false);
        if self.list.len() >= MAX_FALLING || to >= y {
            w.set(x, to, z, id, false);
            return;
        }
        self.list.push(Falling { x, z, y: f64::from(y), to, id, speed: 0.0, overridden: false });
    }

    pub fn update(&mut self, w: &mut World, dt: f64) {
        self.list.retain_mut(|e| {
            let wet = is_water(w.get(e.x, (e.y + 0.5).floor() as i32, e.z));
            e.speed = (e.speed - GRAVITY * dt).max(if wet { -WATER_SPEED } else { -MAX_SPEED });
            e.y += e.speed * dt;
            let down = e.y <= f64::from(e.to);
            if down && !e.overridden {
                w.set(e.x, e.to, e.z, e.id, false);
            }
            !down
        });
    }

    /// Все сразу на местах: после обрыва связи мир приходит целиком
    pub fn finish(&mut self, w: &mut World) {
        for e in std::mem::take(&mut self.list) {
            if !e.overridden {
                w.set(e.x, e.to, e.z, e.id, false);
            }
        }
    }
}
