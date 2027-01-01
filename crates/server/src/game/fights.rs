//! Удары: игроков, врагов, животных — и шаг тех и других.

use dreamland_core::blocks::{DIRT, GRASS};
use dreamland_core::config::{DAY_LENGTH, PLAYER_HALF_W as W, body_height};
use dreamland_core::items::gear::softened;
use dreamland_core::items::{Item, Stack, attack_damage};
use dreamland_core::math::{Mulberry32, Point, cents, clamp, cos, hypot, hypot2, sin};
use dreamland_core::mobs::enemies::{Difficulty, Kind};
use dreamland_core::mobs::sheep::Watcher;
use dreamland_core::mobs::sheep::faces::Face;
use dreamland_core::mobs::sheep::rig::to_local;
use dreamland_core::protocol::Cell;
use dreamland_core::protocol::from_server::FromServer;

use super::session::Session;
use super::{Game, cell_of, one};
use crate::enemies::{Event, Player, Scene};
use crate::sheep::Animal;
use crate::terrain::visible;

/// Бить можно не чаще, мс, и не дальше, блоков (от глаз до тела)
const ATTACK_EVERY: f64 = 400.0;
const REACH: f64 = 4.5;
/// После удара игрока нельзя бить столько, мс
const HURT_PAUSE: f64 = 450.0;
/// После возрождения — столько, мс
const SPAWN_SAFE: f64 = 3000.0;
/// Отбрасывание: столько блоков сверх обычной скорости
pub const KNOCKBACK: f64 = 4.0;
/// Запас вокруг животного на задержку сети
const SLACK: f64 = 0.15;

impl Session {
    /// Только что ударили или только что возродился: не бить
    pub(super) fn safe(&self, now: f64) -> bool {
        now - self.last_hurt < HURT_PAUSE || now - self.last_respawn < SPAWN_SAFE
    }

    fn eyes(&self) -> Point {
        Point::new(self.at.x, self.at.y + self.eye(), self.at.z)
    }

    /// Глазами врагов
    fn prey(&self) -> Player {
        Player { id: self.id, at: self.at, yaw: self.yaw, sneak: self.sneak, crouch: self.crouch, sight: self.inv.gear().sight }
    }
}

/// Ближайшая к p точка коробки
fn nearest(p: Point, lo: Point, hi: Point) -> Point {
    Point::new(clamp(p.x, lo.x, hi.x), clamp(p.y, lo.y, hi.y), clamp(p.z, lo.z, hi.z))
}

fn is_tool(item: Option<Item>) -> bool {
    item.is_some_and(|i| i.tool().is_some())
}

/// Сколько шерсти даёт стрижка: две или три, поровну
fn fleece(random: &mut Mulberry32) -> u32 {
    2 + random.below(2) as u32
}

impl Game {
    /// Взмах рукой видят остальные
    pub(super) fn swing(&mut self, id: i32, slot: usize) {
        let real = self.real;
        let s = self.who_mut(id);
        if real - s.last_swing < 140.0 || s.respawn_at.is_some() {
            return;
        }
        s.last_swing = real;
        let item = s.item(Some(slot));
        self.broadcast(Some(id), FromServer::Gesture { id: i64::from(id), place: false, item });
    }

    /// Инструмент в руке изнашивается
    fn wear(&mut self, id: i32, slot: Option<usize>) {
        if let Some(slot) = slot.filter(|_| self.survival() && is_tool(self.who(id).item(slot))) {
            self.who_mut(id).inv.wear(slot);
            self.send_inv(id);
        }
    }

    /// Удар по игроку. Здоровье он считает сам, как от кактуса
    pub(super) fn attack(&mut self, id: i32, other: i64, slot: Option<usize>) {
        let now = self.now();
        let other = i32::try_from(other).ok().filter(|o| *o != id && self.sessions.get(o).is_some_and(|t| t.joined));
        let Some(other) = other.filter(|_| self.who(id).respawn_at.is_none()) else { return };
        if self.land.world.pvp == Some(false) {
            let s = self.who_mut(id);
            if now - s.pvp_notice > 5000.0 {
                s.pvp_notice = now;
                self.say(id, "Бои между игроками на этом сервере выключены.");
            }
            return;
        }
        let (s, t) = (self.who(id), self.who(other));
        if now - s.last_attack < ATTACK_EVERY {
            return;
        }
        let lo = Point::new(t.at.x - W, t.at.y, t.at.z - W);
        let hi = Point::new(t.at.x + W, t.at.y + body_height(t.crouch), t.at.z + W);
        let eyes = s.eyes();
        if eyes.distance(nearest(eyes, lo, hi)) > REACH || t.respawn_at.is_some() || t.safe(now) {
            return;
        }
        let (dx, dz) = (t.at.x - s.at.x, t.at.z - s.at.z);
        let len = Some(hypot2(dx, dz)).filter(|&l| l != 0.0).unwrap_or(1.0);
        let (held, nick, gear) = (s.item(slot), s.nick.clone(), t.inv.gear());
        self.who_mut(id).last_attack = now;
        let t = self.who_mut(other);
        t.last_hurt = now;
        t.hit_by = Some((id, now));
        t.allow_h += KNOCKBACK; // отбрасывание — не «слишком быстро»
        self.wear(id, slot);
        // Панцирь: удар слабее и отбрасывает меньше
        let (kx, kz) = (dx / len * gear.push, dz / len * gear.push);
        let hurt = FromServer::Hurt { amount: softened(attack_damage(held), &gear), by: i64::from(id), nick, kx, kz };
        self.send(other, hurt);
        self.broadcast(Some(other), FromServer::Hit(i64::from(other)));
    }

    // --- Враги ---

    pub(super) fn set_difficulty(&mut self, id: i32, difficulty: Option<Difficulty>) {
        let Some(d) = difficulty.filter(|_| self.who(id).host) else {
            return self.say(id, "Только хост: /difficulty peaceful | easy | normal | hard");
        };
        self.enemies.set_level(&mut self.land.world, d);
        self.broadcast(None, FromServer::Difficulty(d));
        self.announce(format!("Сложность мира — {}", d.name()));
    }

    /// Дать врагам мир и сделать то, о чём они попросили
    fn with_enemies<T>(&mut self, act: impl FnOnce(&mut crate::enemies::Enemies, &mut Scene<'_>) -> T) -> T {
        let fires: Vec<Point> = self.fires.list.keys().map(|c| c.map(f64::from)).map(|[x, y, z]| Point::new(x, y, z)).collect();
        let start = &self.land.world.spawn;
        let mut spawns = vec![Point::new(start.x, start.y, start.z)];
        spawns.extend(self.sessions.values().filter(|s| s.joined).map(|s| self.respawn_point(s.bed)));
        let mut events = Vec::new();
        let clock = self.world_time();
        let out = act(
            &mut self.enemies,
            &mut Scene {
                world: &self.land.world,
                flock: &mut self.flock,
                fires: &fires,
                spawns: &spawns,
                random: &mut self.random,
                events: &mut events,
                clock,
            },
        );
        for e in events {
            match e {
                Event::Drop { at, items } => self.drop_at(cell_of(at), &items),
                Event::Hurt { kind, player, damage, dir, power } => self.enemy_hurt(player, kind, damage, dir, power),
                Event::Sheep { id, at, dead } => self.sheep_hurt(id, at, dead.map(|a| *a)),
                Event::Dung { at, speed } => self.dung(at, speed),
                Event::Dirty => self.dirty(),
            }
        }
        out
    }

    pub(super) fn hit_enemy(&mut self, id: i32, enemy: i64, slot: Option<usize>) {
        let now = self.now();
        let s = self.who(id);
        let Some(m) = i32::try_from(enemy).ok().and_then(|e| self.enemies.get(e)) else { return };
        if s.respawn_at.is_some() || now - s.last_attack < ATTACK_EVERY {
            return;
        }
        let (p, (h, r), eyes) = (m.at(), m.size(), s.eyes());
        let q = nearest(eyes, Point::new(p.x - r, p.y, p.z - r), Point::new(p.x + r, p.y + h - 0.001, p.z + r));
        if eyes.distance(q) > REACH || !visible(&self.land.world, s.at, q, s.eye(), 0.0) {
            return;
        }
        let (damage, from, enemy) = (f64::from(attack_damage(s.item(slot))), s.prey(), m.id);
        if !self.with_enemies(|all, scene| all.hit(scene, enemy, damage, &from)) {
            return;
        }
        self.who_mut(id).last_attack = now;
        self.wear(id, slot);
    }

    pub(super) fn enemy_debug(&mut self, id: i32, open: bool, aggressive: Option<bool>, spawn: Option<Kind>) {
        let s = self.who_mut(id);
        s.enemy_debug = open;
        if !s.host {
            return;
        }
        let from = s.prey();
        if let Some(on) = aggressive {
            self.enemies.aggressive = on;
        }
        if let Some(kind) = spawn
            && !self.with_enemies(|all, scene| all.summon(scene, &from, kind))
        {
            self.say(id, "Нет места, достигнут лимит или включена мирная сложность.");
        }
    }

    pub(super) fn tick_enemies(&mut self, dt: f64) {
        let all = self.joined();
        if !all.iter().any(|&id| self.who(id).host) {
            self.enemies.aggressive = true;
        }
        let active: Vec<Player> =
            all.iter().map(|&id| self.who(id)).filter(|s| s.respawn_at.is_none()).map(Session::prey).collect();
        let natural = self.flock.natural;
        self.with_enemies(|enemies, scene| enemies.step(scene, dt.min(0.25), &active, natural));
        for id in all {
            let s = self.who(id);
            let watching = s.had_enemies || s.enemy_debug;
            if self.enemies.list.is_empty() && !watching {
                continue;
            }
            let m = self.enemies.view(&self.land.world, s.at, s.enemy_debug);
            let any = !m.list.is_empty();
            if any || watching {
                self.send(id, FromServer::Enemies(m));
            }
            self.who_mut(id).had_enemies = any;
        }
    }

    // --- Животные ---

    pub(super) fn tick_flock(&mut self, dt: f64) {
        let watcher = |s: &Session| Watcher {
            id: s.id,
            x: s.at.x,
            y: s.at.y,
            z: s.at.z,
            yaw: Some(s.yaw),
            pitch: s.pitch,
            sneak: s.sneak,
            feed: s.in_hand(),
        };
        let players: Vec<Watcher> = self.sessions.values().filter(|s| s.joined && s.respawn_at.is_none()).map(watcher).collect();
        self.tick_stock(dt, &players);
        let (phase, clock) = (self.land.world.time / DAY_LENGTH, self.world_time());
        let done = self.flock.step(&self.land.world, dt, &players, phase, clock, &mut self.random);
        for (id, n) in done.fallen {
            let Some(b) = self.flock.get(id).map(|a| &a.body) else { continue };
            // Удар «из-под ног» спереди: овца отскочит назад, а не вбок
            let from = (b.x - sin(b.yaw) * 0.1, b.z - cos(b.yaw) * 0.1);
            self.damage_sheep(id, f64::from(n), from);
        }
        for (list, block) in [(done.eaten, DIRT), (done.grown, GRASS)] {
            for cell in list {
                if self.put(cell, block) {
                    self.publish(cell, block);
                }
            }
        }
        let now = self.now();
        let list = self.flock.changed(now);
        if list.is_empty() {
            return;
        }
        for id in self.joined() {
            let s = self.who(id);
            let mine: Vec<_> = list.iter().filter(|p| s.has_chunk(p[4], p[6])).copied().collect();
            if !mine.is_empty() {
                self.send(id, FromServer::Sheep(mine));
            }
        }
    }

    /// Удар или стрижка
    pub(super) fn hit_sheep(&mut self, id: i32, sheep: i64, slot: Option<usize>, shear: bool) {
        let now = self.now();
        let s = self.who(id);
        let Some(a) = i32::try_from(sheep).ok().and_then(|n| self.flock.get(n)) else { return };
        if s.respawn_at.is_some() || now - s.last_attack < ATTACK_EVERY {
            return;
        }
        // Хитбокс повёрнут вместе с животным
        let (b, sheep) = (a.body.hitbox(), a.id());
        let p = to_local(s.eyes(), a.body.pos(), a.body.yaw);
        let lo = Point::new(b.x[0] - SLACK, b.y[0], b.z[0] - SLACK);
        let q = nearest(p, lo, Point::new(b.x[1] + SLACK, b.y[1] + SLACK, b.z[1] + SLACK));
        if hypot(&[p.x - q.x, p.y - q.y, p.z - q.z]) > REACH {
            return;
        }
        let (held, from) = (s.item(slot), (s.at.x, s.at.z));
        self.who_mut(id).last_attack = now;
        if shear {
            if held == Item::find("shears") {
                self.shear(id, sheep, slot);
            }
            return;
        }
        self.wear(id, slot);
        self.damage_sheep(sheep, f64::from(attack_damage(held)), from);
    }

    fn shear(&mut self, id: i32, sheep: i32, slot: Option<usize>) {
        let now = self.now();
        let Some(a) = self.flock.get(sheep) else { return };
        if a.body.kind != 0 || a.body.young != 0 || a.body.sheared || a.body.hp <= 0.0 {
            return;
        }
        if let Some(slot) = slot.filter(|_| self.survival()) {
            self.who_mut(id).inv.wear(slot);
            self.send_inv(id);
        }
        let Some(a) = self.flock.get_mut(sheep) else { return };
        a.body.sheared = true;
        a.growth = false;
        let cell = cell_of(a.body.pos());
        self.flock.set_state(sheep, "stretch", None, &mut self.random);
        self.flock.set_face(sheep, Some(Face::Surprised), 1.5, now);
        let n = if self.land.old_rules { 1 + self.random.below(3) as u32 } else { fleece(&mut self.random) };
        self.drop_at(cell, &[Stack::of("wool", n)]);
        self.around_cell(cell, FromServer::HomeFx(cell, "shear"));
        self.dirty();
    }

    fn damage_sheep(&mut self, sheep: i32, damage: f64, (x, z): (f64, f64)) {
        let clock = self.world_time();
        if let Some((dead, a)) = self.flock.hit(sheep, damage, x, z, clock) {
            let at = a.body.pos();
            self.sheep_hurt(sheep, at, dead.then_some(a));
        }
    }

    /// Показать удар; погибло — с этого момента у всех идёт одна и та же смерть, а на земле лежит добыча
    fn sheep_hurt(&mut self, id: i32, at: Point, dead: Option<Animal>) {
        self.around(at.x, at.z, None, FromServer::SheepHit(i64::from(id)));
        let Some(a) = dead else { return };
        let t = Some(cents(self.world_time()));
        self.broadcast(None, FromServer::SheepGone { id: i64::from(id), dead: true, t });
        let b = &a.body;
        if b.young != 0 {
            return;
        }
        let cell: Cell = cell_of(at);
        let (meat, more) = [("mutton", None), ("beef", Some("leather")), ("chicken", Some("feather"))][b.kind as usize];
        let loot: Vec<Stack> = [Some(meat), more].into_iter().flatten().map(one).collect();
        self.drop_at(cell, &loot);
        if !b.sheared && b.kind == 0 {
            let n = 1 + u32::from(self.random.next() < 0.5);
            self.drop_at(cell, &[Stack::of("wool", n)]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shearing_gives_two_or_three() {
        let mut r = Mulberry32::new(7);
        let mut got = [0; 5];
        (0..10_000).for_each(|_| got[fleece(&mut r) as usize] += 1);
        assert!(got[0] + got[1] + got[4] == 0 && (4700..5300).contains(&got[2]), "{got:?}");
    }
}
