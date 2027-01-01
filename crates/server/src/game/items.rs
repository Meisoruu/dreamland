//! Вещи на земле, инвентарь, вещи погибших.

use std::collections::BTreeSet;

use dreamland_core::config::REACH;
use dreamland_core::items::Stack;
use dreamland_core::items::stations::{Station, craft};
use dreamland_core::math::{Point, cos, hypot, hypot2, sin};
use dreamland_core::protocol::Cell;
use dreamland_core::protocol::from_client::InvOp;
use dreamland_core::protocol::from_server::{Drop, FromServer};
use indexmap::IndexSet;

use super::{Game, TICKS, rounded};
use crate::drops::Dropped;

/// Подбирает с такого расстояния от середины тела
const PICKUP: f64 = 1.6;

pub(super) fn pack(e: &Dropped) -> Drop {
    Drop { id: i64::from(e.id), item: e.st.item, n: i64::from(e.st.n), at: rounded(e.at) }
}

impl Game {
    pub(super) fn spawn_thing(&mut self, st: Stack, at: Point, v: Point, delay: f64) {
        let e = pack(self.drops.spawn(self.clock.now() / 1000.0, st, at, v, delay));
        self.around(at.x, at.z, None, FromServer::Items(vec![e]));
    }

    /// Выпало из блока: из середины, с небольшим разлётом
    pub(super) fn drop_at(&mut self, [x, y, z]: Cell, stacks: &[Stack]) {
        let at = Point::new(f64::from(x) + 0.5, f64::from(y) + 0.4, f64::from(z) + 0.5);
        for &st in stacks {
            let mut spread = || (self.random.next() - 0.5) * 2.0;
            let (vx, vz) = (spread(), spread());
            self.spawn_thing(st, at, Point::new(vx, 3.0, vz), 0.5);
        }
    }

    /// Выбросил игрок: из глаз вперёд. Подобрать можно не сразу, чтобы не вернулось тут же в руки
    pub(super) fn throw(&mut self, id: i32, stacks: &[Stack]) {
        let s = self.who(id);
        let cp = cos(s.pitch);
        let d = Point::new(-sin(s.yaw) * cp, sin(s.pitch), -cos(s.yaw) * cp);
        let at = Point::new(s.at.x + d.x * 0.4, s.at.y + s.eye() - 0.3, s.at.z + d.z * 0.4);
        for &st in stacks {
            self.spawn_thing(st, at, Point::new(d.x * 4.5, d.y * 4.5 + 1.5, d.z * 4.5), 1.5);
        }
    }

    /// Действие в окне инвентаря
    pub(super) fn inventory(&mut self, id: i32, seq: Option<i64>, op: Option<InvOp>) {
        self.ack(id, seq);
        let creative = !self.survival();
        match op {
            Some(InvOp::Craft { at, recipe }) => {
                let station = at.and_then(|cell| Station::of_block(self.block(cell)));
                let s = self.who_mut(id);
                let near = at.is_some_and(|cell| s.eye_to(cell) <= REACH + 1.5);
                if !station.is_some_and(|station| near && craft(&mut s.inv, station, &recipe, creative)) {
                    self.say(id, "Не хватает материалов, места или рядом нет нужной станции.");
                }
            }
            Some(InvOp::Bag(action)) => {
                let out = self.who_mut(id).inv.apply(action, creative).out;
                self.throw(id, &out);
            }
            None => {}
        }
        self.send_inv(id);
    }

    /// Смерть в выживании: всё, что было, остаётся на месте гибели, в творчестве — при себе
    pub(super) fn leave_things(&mut self, id: i32) {
        if !self.survival() {
            return;
        }
        let s = self.sessions.get_mut(&id).expect("игрок есть в списке");
        let stacks = s.inv.take_all();
        if stacks.is_empty() {
            return;
        }
        let now = self.clock.now() / 1000.0;
        let made = self.graves.add(&self.land.world, &mut self.drops, now, &s.nick, s.at, &stacks, &mut self.random);
        self.tell_graves();
        let list = made.iter().filter_map(|e| self.drops.list.get(e)).map(pack).collect();
        self.broadcast(None, FromServer::Items(list));
        self.send_inv(id);
        self.remember(id); // в сохранении вещи не должны оказаться и у игрока, и на земле
    }

    /// Полёт вещей, подбор, рассылка
    pub(super) fn tick_drops(&mut self, dt: f64) {
        if self.drops.list.is_empty() {
            return;
        }
        let now = self.clock.now() / 1000.0;
        let players: Vec<Point> = self.sessions.values().filter(|s| s.joined).map(|s| s.at).collect();
        let near = |e: &Dropped| players.iter().any(|p| hypot2(e.at.x - p.x, e.at.z - p.z) < 64.0);
        let moves = self.drops.step(&self.land.world, now, dt, near);
        // Места гибели, где вещей стало меньше или они сдвинулись
        let mut touched: IndexSet<i32> = IndexSet::new();
        self.grave_tick = (self.grave_tick + 1) % TICKS;
        for e in moves.moved.iter().filter_map(|id| self.drops.list.get(id)) {
            touched.extend(e.grave.filter(|_| e.rest || self.grave_tick == 0));
        }
        if !moves.gone.is_empty() {
            touched.extend(self.graves.list.keys());
        }
        let changed = self.pick_up(now, &mut touched);
        let list: Vec<Drop> = moves.moved.iter().chain(&changed).filter_map(|id| self.drops.list.get(id)).map(pack).collect();
        if !list.is_empty() {
            self.broadcast(None, FromServer::Items(list));
        }
        for id in moves.gone {
            self.broadcast(None, FromServer::ItemGone { id: i64::from(id), to: None });
        }
        self.graves.refresh(&self.drops, touched);
        self.tell_graves();
    }

    /// Кто дотянулся, тот подобрал. Ответ — стопки, от которых что-то осталось
    fn pick_up(&mut self, now: f64, touched: &mut IndexSet<i32>) -> Vec<i32> {
        let mut changed = BTreeSet::new();
        let ripe: Vec<i32> = self.drops.list.values().filter(|e| now >= e.pick_at).map(|e| e.id).collect();
        for thing in ripe {
            let Some(e) = self.drops.list.get(&thing).copied() else { continue };
            let taker = self.sessions.values_mut().find(|s| {
                let d = hypot(&[e.at.x - s.at.x, e.at.y - (s.at.y + 0.9), e.at.z - s.at.z]);
                s.joined && s.respawn_at.is_none() && d <= PICKUP && s.inv.room(e.st.item) > 0
            });
            let Some(s) = taker else { continue };
            let left = s.inv.add(e.st);
            let id = s.id;
            self.send_inv(id);
            if let Some(grave) = e.grave {
                touched.insert(grave);
                self.remember(id);
            }
            if left > 0 {
                if let Some(e) = self.drops.list.get_mut(&thing) {
                    e.st.n = left;
                }
                changed.insert(thing);
            } else {
                self.drops.list.remove(&thing);
                self.broadcast(None, FromServer::ItemGone { id: i64::from(thing), to: Some(i64::from(id)) });
            }
        }
        changed.into_iter().collect()
    }
}
