//! Здоровье, вода, огонь, голод и жажда, смерть и возрождение, звуки своих шагов.

use dreamland_core::blocks::shapes::{Blocks, wet_at};
use dreamland_core::blocks::{CACTUS, CAMPFIRE_LIT, Id, tables};
use dreamland_core::config::{CACTUS_KNOCKBACK, eye_height};
use dreamland_core::items::gear::fire_rules;
use dreamland_core::items::using::{HpSync, boil_cancel, regen};
use dreamland_core::math::{Point, floor, hypot2};
use dreamland_core::protocol::Cell;
use dreamland_core::protocol::from_client::FromClient;
use dreamland_core::protocol::from_server;
use dreamland_core::survival::air::Breath;
use dreamland_core::survival::burning::Burning;
use dreamland_core::survival::{Cause, SURVIVAL, apply_harm, fall_damage};

use super::{Boil, Flash, MAX_HP, Session, middle};
use crate::particles::Kind;
use crate::sounds::step;

const CACTUS_EVERY: f64 = 0.5;
/// Отбрасывание от удара, блоков/с
const KNOCKBACK: f64 = 4.0;
/// Соседние записи кипения перекрываются на 0,34 с
const BOIL_SOUND: f64 = 0.8;
const STEAM_EVERY: f64 = 0.18;

impl Session {
    fn hp_changed(&mut self, now: bool) {
        self.hp_sync.set(self.hp, now);
    }

    fn under(&self, depth: f64) -> Id {
        let p = self.player.pos;
        self.world.get(floor(p.x), floor(p.y - depth), floor(p.z))
    }

    fn on_hay(&self) -> bool {
        tables().farm[self.under(0.1) as usize].as_ref().is_some_and(|f| f.item == "hay")
    }

    /// Вода, огонь, кактус и лечение
    pub(super) fn health(&mut self, dt: f64) {
        let p = self.player.pos;
        let eyes = eye_height(self.player.crouch);
        self.since_hurt += dt;
        let submerged = wet_at(&self.world, p.x, p.y + eyes, p.z);
        let wet = wet_at(&self.world, p.x, p.y + 0.1, p.z) || wet_at(&self.world, p.x, p.y + self.player.height() * 0.55, p.z);
        let gear = self.inv.gear();
        let lava = self.player.touching_lava(&self.world);
        let fire = lava || (!gear.fireproof && self.player.touching_model(&self.world, CAMPFIRE_LIT).is_some());
        let rules = fire_rules(&gear, &SURVIVAL.fire);
        if lava && !self.scorched {
            self.burning.ignite(&rules);
            self.play("sizzle", 1.0);
        }
        self.scorched = lava;
        let burn = self.burning.step(dt, fire, wet, &rules);
        self.on_fire = burn.burning;
        if burn.extinguished {
            self.play("fizzle", 1.0);
            self.puff(Kind::Steam, Point::new(p.x, p.y + 0.6, p.z), 3);
        }
        for amount in burn.hits {
            if !self.dead() {
                self.damage(amount, "Вы сгорели", None);
            }
        }
        let cfg = &SURVIVAL.air;
        let before = self.breath.bubbles(cfg);
        let drown = self.breath.step(dt, submerged, cfg);
        for _ in self.breath.bubbles(cfg)..before {
            self.play("airPop", 0.45);
        }
        if submerged {
            self.bubble += dt;
            if self.bubble >= cfg.bubble_every {
                self.bubble %= cfg.bubble_every;
                let mut near = || (self.random.next() - 0.5) * 0.2;
                let at = Point::new(p.x + near(), p.y + eyes, p.z + near());
                self.puff(Kind::Bubble, at, 1);
            }
        } else {
            self.bubble = 0.0;
        }
        for amount in drown {
            if !self.dead() {
                self.damage(amount, "Вы утонули", None);
            }
        }
        match self.player.touching(&self.world, CACTUS) {
            None => self.cactus = 0.0,
            Some(cactus) => {
                self.cactus += dt;
                if self.cactus >= CACTUS_EVERY || self.since_hurt > 1.0 {
                    self.cactus = 0.0;
                    self.damage(1, "Вас заколол кактус", None);
                    let c = middle(cactus);
                    let (dx, dz) = (p.x - c.x, p.z - c.z);
                    let len = Some(hypot2(dx, dz)).filter(|&l| l > 0.0).unwrap_or(1.0);
                    self.shove(dx / len * CACTUS_KNOCKBACK, dz / len * CACTUS_KNOCKBACK);
                }
            }
        }
        if !self.season.hungry() {
            let hp = regen(&mut self.regen, dt, self.hp, MAX_HP, self.since_hurt, self.thirst, self.thirsty, &SURVIVAL);
            if hp != self.hp {
                self.hp = hp;
                self.hp_changed(false);
            }
        }
    }

    /// Приземление с высоты; в творческом режиме и на сене — не больно
    pub(super) fn landing(&mut self) {
        let n = fall_damage(std::mem::take(&mut self.player.fell));
        if n > 0 && !self.dead() && !self.creative && !self.on_hay() {
            self.damage(n, "Вы разбились", None);
        }
    }

    /// Толчок: сбивает с уступа
    fn shove(&mut self, x: f64, z: f64) {
        let p = &mut self.player;
        p.climb = None;
        p.vel.x += x;
        p.vel.z += z;
        if p.on_ground {
            p.vel.y = 3.5;
        }
    }

    fn hurt_flash(&mut self, kind: Flash) {
        self.flash = Some((kind, 0.0));
        self.me.flash = crate::figure::FLASH;
    }

    /// `by` — кто ударил
    pub(super) fn damage(&mut self, n: i32, reason: &str, by: Option<i64>) {
        self.play("hurt", 1.0);
        self.hp = (self.hp - n).max(0);
        self.since_hurt = 0.0;
        self.hp_changed(false);
        self.hurt_flash(if reason == "Вы сгорели" { Flash::Fire } else { Flash::Blood });
        if self.hp == 0 {
            self.die(reason, by, false);
        }
    }

    /// Смерть: сервер перенесёт на точку появления, до этого стоим на месте. `told` — сервер уже знает
    pub(super) fn die(&mut self, reason: &str, by: Option<i64>, told: bool) {
        if self.dead() {
            return;
        }
        self.respawning = Some(0.0);
        self.close_window(); // вещи остаются на месте смерти
        self.fresh_air();
        (self.burning, self.scorched) = (Burning::default(), false);
        self.on_fire = false;
        self.chat.say(format!("{reason}. Возрождение…"));
        self.hp = MAX_HP;
        self.hp_changed(true);
        self.stop_using();
        self.player.vel = Point::default();
        if !told {
            self.link.send(FromClient::Respawn { by });
        }
    }

    pub(super) fn fresh_air(&mut self) {
        self.breath = Breath::new(&SURVIVAL.air);
        self.bubble = 0.0;
    }

    /// Урон от жажды, яда или голода решает сервер. Не убивает — не ниже floor, кроме голода
    pub(super) fn harm(&mut self, cause: Cause, amount: i32, floor: i32) {
        if self.dead() || self.hp <= floor {
            return;
        }
        if cause == Cause::Hunger {
            return self.damage(amount, "Вы умерли от голода", None);
        }
        self.hp = apply_harm(self.hp, amount, floor);
        self.since_hurt = 0.0;
        self.play("hurt", 1.0);
        self.hurt_flash(if cause == Cause::Poison { Flash::Poison } else { Flash::Blood });
        self.hp_changed(false);
    }

    /// Ударил игрок
    pub(super) fn struck(&mut self, amount: i32, by: i64, nick: &str, kx: f64, kz: f64) {
        if !self.dead() {
            self.shove(kx * KNOCKBACK, kz * KNOCKBACK);
            self.damage(amount, &format!("Вас победил {nick}"), Some(by));
        }
    }

    /// Ударил враг: сколько осталось здоровья, решает сервер
    pub(super) fn bitten(&mut self, name: &str, hp: i32, rev: i64, kx: f64, kz: f64) {
        self.enemy_rev = rev;
        if self.dead() {
            return;
        }
        self.shove(kx * KNOCKBACK, kz * KNOCKBACK);
        self.play("hurt", 1.0);
        self.since_hurt = 0.0;
        self.hurt_flash(Flash::Blood);
        self.hp = hp;
        self.hp_sync = HpSync::new(hp);
        if hp == 0 {
            self.die(&format!("Вас победил {name}"), None, true);
        }
    }

    pub(super) fn respawned(&mut self, at: Point) {
        self.respawning = None;
        self.fresh_air();
        self.player.pos = at;
        self.player.vel = Point::default();
        self.player.fly = false;
        self.moved_blocks = true; // точку появления застроили — вытолкнуть наверх
    }

    // --- Жажда, яд, кипячение ---

    pub(super) fn on_needs(&mut self, thirst: f64, poison: f64, on: bool) {
        (self.thirst, self.poison, self.thirsty) = (thirst, poison, on);
        if poison > 0.0 && !self.poisoned {
            self.play("poison", 1.0);
            self.note("Вы отравились: вода была грязной");
        }
        self.poisoned = poison > 0.0;
    }

    pub(super) fn on_boil(&mut self, m: from_server::Boil) {
        match m {
            from_server::Boil::Start(at, time) => {
                self.boil = Some(Boil { at, time, t: 0.0, sound: 0.0, steam: 0.0 });
            }
            from_server::Boil::Done => {
                self.boil = None;
                self.play("boilDone", 1.0);
                self.note("Вскипело: бутылка с чистой водой");
            }
            from_server::Boil::Cancel(reason) => {
                self.boil = None;
                self.note(boil_cancel(reason.unwrap_or("")));
            }
        }
    }

    /// Отравление тает (сервер скажет точно, когда пройдёт), кипячение булькает и парит
    pub(super) fn survive(&mut self, dt: f64) {
        self.poison = (self.poison - dt).max(0.0);
        let Some(mut b) = self.boil else { return };
        b.t += dt;
        b.sound -= dt;
        b.steam -= dt;
        if b.sound <= 0.0 && b.t < b.time - 0.3 {
            b.sound += BOIL_SOUND;
            self.play("boil", 0.52 + 0.48 * b.t / b.time);
        }
        if b.steam <= 0.0 {
            b.steam = STEAM_EVERY;
            let [x, y, z] = b.at.map(f64::from);
            self.puff(Kind::Steam, Point::new(x + 0.5, y + 0.6, z + 0.5), 1);
        }
        self.boil = Some(b);
    }

    // --- Звуки игрока ---

    /// Шаги по материалу, прыжок, приземление, вода. `fall` — скорость по высоте до движения
    pub(super) fn player_sounds(&mut self, dt: f64, moved: f64, was_ground: bool, was_water: bool, fall: f64) {
        let noise = self.inv.gear().noise;
        if std::mem::take(&mut self.player.jumped) {
            self.play("jump", 1.0);
        }
        if std::mem::take(&mut self.player.grabbed) {
            // Схватился за край — хлопок ладоней по материалу
            let block = self.player.climb.map_or(0, |c| c.block);
            self.play("catch", 0.5);
            self.play_some(step(block), 0.8);
        }
        let mounted = std::mem::take(&mut self.player.mounted);
        if mounted != 0 {
            self.play_some(step(mounted), 0.7 * noise);
        }
        let (ground, water, fly, crouch) = (self.player.on_ground, self.player.in_water, self.player.fly, self.player.crouch);
        let quiet = if crouch { 0.46 } else { 1.0 };
        let landed = ground && !was_ground;
        if landed && fall < -10.0 && self.on_hay() {
            self.player.vel.y = (-fall * 0.15).min(3.0);
            return self.play("step:grass", 1.0);
        }
        let floor = self.under(0.05);
        if landed && !water && !fly && fall < -3.0 {
            self.play_some(step(floor), (-fall / 9.0).min(1.0) * quiet);
            if fall < -9.0 {
                self.play("land", (-fall / 20.0).min(1.0));
            }
        }
        if water && !was_water {
            self.play("splash", 1.0);
        }
        if (water || self.player.in_lava) && moved > 0.01 {
            self.swim += dt;
            if self.swim > 0.6 {
                self.swim = 0.0;
                self.play("swim", if water { 1.0 } else { 0.4 });
            }
        }
        if self.steps.walk(moved, ground && !fly && !water && !self.player.in_lava && !self.player.sliding) {
            let volume = if crouch { 0.35 } else { 1.0 };
            self.play_some(step(floor), volume * noise);
        }
    }

    pub(super) fn dust(&mut self, at: Cell) {
        self.puff(Kind::Dust, middle(at), 9);
    }
}
