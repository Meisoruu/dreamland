//! Движение игроков, гибель и возвращение, пауза, запросы чанков.

use dreamland_core::blocks::{AIR, CACTUS, tables};
use dreamland_core::config::{CACTUS_KNOCKBACK, CHUNK, HEIGHT, PLAYER_HEIGHT, WORLD_LIMIT, body_height, speed};
use dreamland_core::items::using::REGEN_AFTER;
use dreamland_core::math::{Point, hypot2};
use dreamland_core::mobs::enemies::rules;
use dreamland_core::protocol::Cell;
use dreamland_core::protocol::from_client::Move;
use dreamland_core::protocol::from_server::FromServer;

use super::session::{MOVE_SLACK, chunk_of};
use super::{Game, down, up};

/// Блоков в секунду вбок: бег с толчком кактуса и 15 % запаса на неровную сеть; вверх — прыжок
pub const MAX_H: f64 = (speed::SPRINT + CACTUS_KNOCKBACK) * 1.15;
pub const MAX_UP: f64 = 10.0;
/// В полёте, который разрешил хозяин
const FLY_H: f64 = speed::FLY_SPRINT + 2.0;
const FLY_UP: f64 = speed::FLY_UP_SPRINT + 2.0;
const MAX_FALL: f64 = 80.0;
/// Возрождаться не чаще, мс: слишком ранняя просьба ждёт, а не теряется
const RESPAWN_EVERY: f64 = 2000.0;
/// Просить можно чанки не дальше стольких от игрока
const CHUNK_VIEW: i32 = 20;
const QUEUE_MAX: usize = 2048;
/// Ответов на запросы чанков за шаг
const PER_TICK: usize = 32;

impl Game {
    /// Вернуть игрока туда, где его видит сервер
    fn correct(&mut self, id: i32) {
        let s = self.who_mut(id);
        (s.allow_h, s.allow_up) = (MOVE_SLACK, MOVE_SLACK);
        let at = s.at;
        self.send(id, FromServer::Correct(at));
    }

    /// Проверяем скорость с запасом и что игрок не в стене
    pub(super) fn move_player(&mut self, id: i32, m: Move) {
        let real = self.real;
        let Some(to) = m.at else { return self.correct(id) };
        let s = self.who_mut(id);
        let dt = ((real - s.last_move) / 1000.0).clamp(0.0, 1.0);
        s.last_move = real;
        let gear = s.inv.gear();
        let (h, v) = if s.fly { (FLY_H, FLY_UP) } else { (MAX_H * gear.speed.max(1.0), MAX_UP) };
        s.allow_h = (s.allow_h + h * dt).min(h * 0.5 + MOVE_SLACK);
        s.allow_up = (s.allow_up + v * dt).min(v * 0.5 + MOVE_SLACK);
        let (dh, dy) = (hypot2(to.x - s.at.x, to.z - s.at.z), to.y - s.at.y);
        if dh > s.allow_h || dy > s.allow_up || -dy > MAX_FALL * dt + MOVE_SLACK {
            return self.correct(id);
        }
        let s = self.who(id);
        // Встать негде — присел, что бы ни прислал игрок
        let crouch = m.crouch && !s.fly || !self.free(to, PLAYER_HEIGHT);
        // Сквозь стены нельзя, но если уже застрял — выбраться можно
        if !self.free(to, body_height(crouch)) && self.free(s.at, body_height(s.crouch)) {
            return self.correct(id);
        }
        let now = self.now();
        let s = self.who_mut(id);
        s.allow_h -= dh;
        s.allow_up -= dy.max(0.0);
        if let Some(slot) = m.slot {
            s.held = slot;
            s.meal = s.meal.filter(|meal| meal.slot == slot);
        }
        let jump = dy > 0.14;
        if !s.fly && now >= s.next_noise && (jump || s.sprint && dh > 0.01) {
            s.next_noise = now + rules::NOISE_EVERY;
            let at = s.at;
            let sound = if jump { rules::JUMP_SOUND } else { rules::RUN_SOUND };
            self.enemies.noise(!self.survival(), at, sound * gear.noise);
        }
        self.farm_moved(id, to, dh, dy);
        let s = self.who_mut(id);
        s.run.0 += dh; // бежит ли — по пройденному за окно
        s.crouch = crouch;
        s.climb = if !crouch && !s.fly { m.climb } else { 0.0 };
        // Крадётся: присел и идёт не быстрее шага крадущегося — овцы не пугаются
        s.sneak = crouch && !s.fly && (dh < 0.05 || dh / dt.max(0.05) <= speed::SNEAK * 1.6 + 0.3);
        s.at = to;
        s.yaw = m.yaw % (std::f64::consts::PI * 2.0);
        s.pitch = m.pitch.clamp(-1.6, 1.6);
        s.moved = true;
    }

    /// Команда хозяина: войти в пещеру рядом
    pub(super) fn visit_cave(&mut self, id: i32, cell @ [x, y, z]: Cell) {
        let s = self.who(id);
        if !s.host || s.asleep || s.respawn_at.is_some() || self.land.world.generator.features.version < 2 {
            return;
        }
        let inside = x.abs() < WORLD_LIMIT && z.abs() < WORLD_LIMIT && (2..HEIGHT as i32 - 2).contains(&y);
        if !inside || self.block(cell) != AIR || self.block(up(cell)) != AIR {
            return;
        }
        let floor = self.block(down(cell));
        let hot = Some(floor) == tables().id("magma") || floor == CACTUS;
        if self.survival() && (tables().solid[floor as usize] == 0 || hot) {
            return;
        }
        self.who_mut(id).at = Point::new(f64::from(x) + 0.5, f64::from(y), f64::from(z) + 0.5);
        self.correct(id);
    }

    // --- Гибель ---

    /// Игрок погиб. by — кто нанёс последний удар, если погиб в бою
    pub(super) fn die(&mut self, id: i32, by: Option<i64>) {
        let now = self.now();
        let s = self.who_mut(id);
        if s.respawn_at.is_some() {
            return;
        }
        let killer = s.hit_by.take().filter(|&(who, at)| by == Some(i64::from(who)) && now - at < 10_000.0);
        let wait = s.last_respawn + RESPAWN_EVERY - now;
        if let Some(k) = killer.and_then(|(who, _)| self.sessions.get(&who)).filter(|k| k.joined) {
            let text = format!("Победа в бою: {} (против {})", k.nick, self.who(id).nick);
            self.announce(text);
        }
        self.wake(id);
        self.close_box(id);
        self.leave_things(id);
        if wait <= 0.0 {
            self.respawn(id);
        } else {
            self.who_mut(id).respawn_at = Some(now + wait);
        }
    }

    pub(super) fn respawn(&mut self, id: i32) {
        let (now, real) = (self.now(), self.real);
        let at = self.respawn_point(self.who(id).bed);
        let s = self.who_mut(id);
        s.respawn_at = None;
        s.last_respawn = now;
        (s.at, s.moved, s.last_move) = (at, true, real);
        (s.allow_h, s.allow_up) = (MOVE_SLACK, MOVE_SLACK);
        self.send(id, FromServer::Respawned(at));
        let s = self.who_mut(id);
        (s.food, s.meal) = ([20.0, 5.0], None);
        self.tell_season(id, true);
        self.reset_needs(id);
    }

    /// Удар врага: здоровье считает сервер
    pub(super) fn enemy_hurt(
        &mut self,
        id: i32,
        kind: dreamland_core::mobs::enemies::Kind,
        damage: f64,
        (kx, kz): (f64, f64),
        power: f64,
    ) {
        let now = self.now();
        let survival = self.survival();
        let Some(s) = self.sessions.get_mut(&id).filter(|s| s.joined) else { return };
        if !survival || s.respawn_at.is_some() || s.safe(now) {
            return;
        }
        let gear = s.inv.gear();
        let power = power * gear.push;
        s.last_hurt = now;
        s.next_heal = now + REGEN_AFTER * 1000.0;
        s.hp = (s.hp - dreamland_core::items::gear::softened(damage as i32, &gear)).max(0);
        s.hurts += 1;
        s.allow_h += super::fights::KNOCKBACK * power;
        let (hp, rev) = (s.hp, s.hurts);
        self.send(id, FromServer::EnemyHurt { kind, hp, rev, kx: kx * power, kz: kz * power });
        self.broadcast(Some(id), FromServer::Hit(i64::from(id)));
        if hp == 0 {
            self.die(id, None);
        }
    }

    // --- Пауза ---

    pub(super) fn pause(&mut self, id: i32, on: bool) {
        if !self.who(id).local || !self.local {
            log::warn!("Отклонена команда паузы от нелокального подключения.");
            return;
        }
        if on && self.players() != 1 {
            log::warn!("Пауза отклонена: в мире есть другие игроки.");
            return;
        }
        self.clock.pause(on, self.real);
        if on {
            self.dirty();
            self.save();
        }
        let w = &self.land.world;
        let m = FromServer::Paused { on, time: w.time, day: w.day };
        self.send(id, m);
    }

    // --- Чанки ---

    pub(super) fn ask_chunks(&mut self, id: i32, list: &[[i32; 2]]) {
        let far = WORLD_LIMIT / CHUNK as i32 + i32::from(WORLD_LIMIT % CHUNK as i32 != 0);
        let s = self.who_mut(id);
        let (px, pz) = chunk_of(s.at.x, s.at.z);
        for &[cx, cz] in list {
            let near = (cx - px).abs().max((cz - pz).abs()) <= CHUNK_VIEW;
            if !near || cx.abs() > far || cz.abs() > far {
                continue;
            }
            if s.queue.len() >= QUEUE_MAX {
                return;
            }
            s.queue.insert((cx, cz));
        }
    }

    /// Ответить на запросы: изменения чанка, потом всё, что в нём происходит. С этой минуты игрок узнаёт о каждом
    /// изменении в чанке отдельно, поэтому ничего не пропустит
    pub(super) fn serve_chunks(&mut self, id: i32) {
        for _ in 0..PER_TICK {
            let s = self.who_mut(id);
            let Some((cx, cz)) = s.queue.shift_remove_index(0) else { return };
            s.loaded.insert((cx, cz));
            self.land.load(cx, cz);
            let obst = self.land.obstacles.chunk(&self.land.world, cx, cz);
            let mods = self.land.world.chunk_mods(cx, cz);
            self.send(id, FromServer::Chunk { cx, cz, mods, obst });
            let open: Vec<Cell> = self.sessions.values().filter_map(|s| Some(s.chest?.at)).collect();
            for p in open.into_iter().filter(|p| p[0] >> 4 == cx && p[2] >> 4 == cz) {
                self.send(id, FromServer::HomeFx(p, "open"));
            }
            self.show_fires(id, cx, cz);
            for p in self.roasting_in(cx, cz) {
                self.show_roast(p, Some(id));
            }
            self.flock.on_chunk(&self.land.world, cx, cz);
            let flock = self.flock.in_chunk(cx, cz, self.now());
            if !flock.is_empty() {
                self.send(id, FromServer::Sheep(flock));
            }
        }
    }
}
