//! Слова сервера: что случилось в мире, у других игроков и у нас.

use dreamland_core::blocks::shapes::Blocks;
use dreamland_core::blocks::{AIR, CAMPFIRE, CAMPFIRE_LIT, Id, LEAVES, is_campfire, is_lava, is_water, tables};
use dreamland_core::config::CHUNK;
use dreamland_core::items::using::HpSync;
use dreamland_core::math::{Point, floor};
use dreamland_core::protocol::Cell;
use dreamland_core::protocol::from_server::{FromServer, Welcome};

use super::{Chest, Ctx, Cue, End, Session, Turning, Window, middle};
use crate::chat::Voice;
use crate::effects::SMOULDER;
use crate::gauge::Gauge;
use crate::link::Status;
use crate::particles::Kind;
use crate::poop::Lump;
use crate::sounds::{broken, fade, place, step};

/// Дальше листья падают молча
const LEAF_RANGE: f64 = 40.0;
const LEAF_SOUND: f64 = 0.12;
/// Работу на грядке видно и слышно отсюда
const FARM_RANGE: f64 = 22.0;

impl Session {
    pub(super) fn on_message(&mut self, m: FromServer, ctx: &Ctx) {
        match m {
            FromServer::Welcome(w) => self.resync(*w),
            FromServer::Needs { thirst, poison, on } => self.on_needs(thirst, poison, on),
            FromServer::Harm { cause, amount, floor } => self.harm(cause, amount, floor),
            FromServer::Boil(b) => self.on_boil(b),
            FromServer::Fx { id, poison } => self.other(id, |p| p.poison = poison),
            FromServer::Equip { id, item } => self.other(id, |p| p.figure.item = item),
            FromServer::Worn { id, list } => self.other(id, |p| p.figure.worn = list),
            FromServer::Gesture { id, place, item } => self.other(id, |p| p.figure.gesture.start(item, place)),
            FromServer::Act { id, drink } => self.other(id, |p| p.figure.drinks = drink),
            FromServer::Skin { id, data } if id != self.id => self.other(id, |p| p.skin = Some(data)),
            FromServer::Skin { .. } => {}
            FromServer::Fly(allowed) => {
                self.player.fly_allowed = allowed;
                self.player.fly &= allowed;
                self.say(if allowed {
                    ctx.binds.text("Хост разрешил вам полёт: {fly} — взлёт и посадка, {sneak} — вниз.")
                } else {
                    "Хост запретил полёт.".into()
                });
            }
            FromServer::Chest { token, heat, progress, slots } => {
                self.on_chest(Chest { token, heat, progress, slots });
            }
            FromServer::ChestClose => {
                if matches!(self.window, Some(Window::Chest(_))) {
                    self.close_window();
                }
            }
            FromServer::Sleep { total, list } => self.on_sleep(total, &list),
            FromServer::Egg { at, speed } => self.fx.egg(at, speed),
            FromServer::Poop { at, speed } => {
                self.fx.poops.push(Lump { at, speed, t: 0.0 });
                self.hear(Some("toss"), 0.6, at);
            }
            FromServer::Splat { at, face } => {
                self.fx.mess(at, &mut self.random);
                self.fx.splat(at, face);
                self.hear(Some("splash"), 0.5, at);
                self.hear(Some("step:snow"), 1.0, at);
            }
            FromServer::PoopHit { id, head, at } => {
                self.fx.mess(at, &mut self.random);
                self.hear(Some("splash"), 0.7, at);
                self.hear(Some("step:snow"), 1.0, at);
                if id == self.id && head && !self.dead() {
                    self.smear = Some(0.0);
                }
            }
            FromServer::Snowball { at, speed } => {
                self.fx.snowball(at, speed);
                self.hear(Some("toss"), 0.6, at);
            }
            FromServer::SnowHit(at) => {
                self.fx.powder(at, &mut self.random);
                self.hear(Some("step:snow"), 1.0, at);
            }
            FromServer::Season { n, on, weather } => {
                (self.season.food, self.season.on, self.season.weather) = (n, on, weather);
            }
            FromServer::FarmFx(cell, name) => self.on_farm(cell, name),
            FromServer::Roast(cell, food, t) => {
                match food {
                    Some(food) => self.roasts.insert(cell, (food, t)),
                    None => self.roasts.remove(&cell),
                };
            }
            FromServer::Burn(cell, burn) if self.fires.contains(&cell) => {
                self.gauges.entry(cell).and_modify(|g| g.hear(burn)).or_insert_with(|| Gauge::new(burn));
            }
            FromServer::Burn(..) => {} // уже погас
            FromServer::HomeFx(cell, name) => {
                match name {
                    "open" => drop(self.lids.insert(cell)),
                    "close" => drop(self.lids.remove(&cell)),
                    _ => {}
                }
                self.hear_open(name, 1.0, middle(cell));
            }
            FromServer::Inv { ack, inv } => self.on_inventory(ack, *inv),
            FromServer::Mode { creative } => {
                self.creative = creative;
                self.dig = None;
            }
            FromServer::Items(list) => self.drops.upsert(&list),
            FromServer::Graves { list, fresh } => {
                let fewer = list.len() < self.graves.len();
                let new = list.iter().find(|g| Some(g.id) == fresh).map(|g| g.at);
                self.graves = list;
                if let Some(p) = new {
                    let [x, y, z] = [p.x, p.y, p.z].map(floor);
                    self.say(format!(
                        "Вещи остались на месте смерти: {x} {y} {z}. Они не пропадут; место отмечено на карте и столбом света."
                    ));
                } else if fewer {
                    self.note("Вещи собраны");
                }
            }
            FromServer::Hurt { amount, by, nick, kx, kz } => self.struck(amount, by, &nick, kx, kz),
            FromServer::EnemyHurt { kind, hp, rev, kx, kz } => {
                self.bitten(kind.species(false).name, hp, rev, kx, kz);
            }
            FromServer::Hit(id) => {
                if let Some(p) = self.remotes.list.get_mut(&id) {
                    p.figure.flash = crate::figure::FLASH;
                    let gain = fade(self.camera.at.distance(p.pos));
                    if gain > 0.0 {
                        self.play("hurt", gain); // без стороны — как в прежней игре
                    }
                }
            }
            FromServer::Difficulty(d) => self.difficulty = d,
            FromServer::Enemies(list) => {
                self.difficulty = list.difficulty;
                let news = self.foes.receive(&list, &mut self.random);
                self.tell_foes(news);
            }
            FromServer::Sheep(list) => self.herd.upsert(&list, &mut self.random),
            FromServer::SheepGone { id, dead, t } => {
                self.herd.remove(id as i32, dead.then(|| t.unwrap_or(self.herd.clock)));
            }
            FromServer::SheepHit(id) => {
                if let Some(b) = self.herd.list.get_mut(&(id as i32)) {
                    b.flash = crate::figure::FLASH;
                    self.bleat(id as i32, "sheepHurt", 1.0, 16.0);
                }
            }
            FromServer::Music(name) => self.cues.push(Cue::Music(name)),
            FromServer::ItemGone { id, to } => {
                let up = |p: Point| Point::new(p.x, p.y + 0.9, p.z);
                let to = if to == Some(self.id) {
                    self.play("pickup", 1.0);
                    Some(up(self.player.pos))
                } else {
                    to.and_then(|id| self.remotes.list.get(&id)).map(|p| up(p.pos))
                };
                self.drops.remove(id, to);
            }
            FromServer::Chunk { cx, cz, mods, obst } => {
                self.cloud_grid.set_chunk(cx, cz, &obst);
                if self.world.apply((cx, cz), &mods) {
                    self.moved_blocks = true;
                    self.chunk_fires(cx, cz, &mods);
                }
            }
            FromServer::Obst(list) => self.cloud_grid.update(&list),
            FromServer::Join(p) => {
                if p.id != self.id {
                    self.remotes.add(&p);
                }
            }
            FromServer::Leave(id) => drop(self.remotes.list.remove(&id)),
            FromServer::Pos(list) => {
                list.iter().filter(|m| m.id != self.id).for_each(|m| self.remotes.moved(m));
            }
            FromServer::Block(cell, id) => {
                let [x, y, z] = cell;
                let was = self.world.loaded(x, y, z);
                if let Some(was) = was {
                    self.changed(cell, was, id);
                }
                // Своё неподтверждённое уже прозвучало при нажатии, чужое звучит сейчас
                if self.unsure.remove(&cell).is_none()
                    && let Some(was) = was
                {
                    self.block_sound(cell, was, id);
                }
                self.falls.settle(cell);
                self.moved_blocks |= self.world.set(x, y, z, id, false);
                self.fire(cell, id == CAMPFIRE_LIT);
            }
            FromServer::Blocks(list) => {
                for (cell, id) in list {
                    let [x, y, z] = cell;
                    self.unsure.remove(&cell);
                    self.falls.settle(cell);
                    if id == AIR && tables().leaf_kind[self.world.get(x, y, z) as usize] != 0 {
                        self.leaf_fell(cell);
                    }
                    self.moved_blocks |= self.world.set(x, y, z, id, false);
                    self.fire(cell, id == CAMPFIRE_LIT);
                }
            }
            FromServer::Fall { at, to, id, origin } => {
                self.unsure.remove(&at);
                self.unsure.remove(&[at[0], to, at[2]]);
                self.falls.add(&mut self.world, at, to, id, origin);
                self.moved_blocks = true;
            }
            FromServer::Chat { nick: None, text, .. } => self.say(text),
            FromServer::Chat { nick: Some(nick), text, .. } => {
                let voice = if nick == self.nick { Voice::Mine } else { Voice::Other };
                self.chat.add(Some(nick), text, voice);
            }
            FromServer::Players(list) => self.players = list,
            FromServer::Time { t, day } => {
                // Небольшое расхождение убираем постепенно: по этим часам ходят овцы
                let fix = (day.unwrap_or(self.day) - self.day) as f64 * self.day_length + t - self.time;
                self.clock_fix = fix;
                if fix.abs() > 2.0 {
                    (self.clock_fix, self.time) = (0.0, t);
                    self.day = day.unwrap_or(self.day);
                }
            }
            FromServer::Paused { time, day, .. } => (self.time, self.day) = (time, day),
            FromServer::Sky(sky) => self.weather = sky,
            // Сервер не принял движение: слишком быстро или сквозь стену
            FromServer::Correct(at) => (self.player.pos, self.player.vel) = (at, Point::default()),
            FromServer::Respawned(at) => self.respawned(at),
            FromServer::Error { message, .. } => {
                self.ended = Some(End { message: Some(message), ..End::default() });
            }
            FromServer::Pong(_) => {}
        }
    }

    fn other(&mut self, id: i64, change: impl FnOnce(&mut crate::figure::Remote)) {
        if let Some(p) = self.remotes.list.get_mut(&id) {
            change(p);
        }
    }

    pub(super) fn on_sleep(&mut self, total: i64, list: &[(i64, Cell, u8)]) {
        self.sleepers = (list.len(), total);
        for (id, p) in &mut self.remotes.list {
            p.bed = list.iter().find(|s| s.0 == *id).map(|s| (s.1, s.2));
        }
        self.bed = list.iter().find(|s| s.0 == self.id).map(|s| (s.1, s.2));
        if let Some(bed) = self.bed
            && self.last_bed != Some(bed)
        {
            self.last_bed = Some(bed);
            self.rest = 0.0;
        }
    }

    /// Кто спит — строкой
    pub fn sleep_text(&self) -> Option<String> {
        let (n, total) = self.sleepers;
        match n {
            0 => None,
            _ if total == 1 && self.bed.is_some() => Some("Скоро рассвет…".into()),
            _ => Some(format!("{} {n} из {total} игроков", if n == 1 { "Спит" } else { "Спят" })),
        }
    }

    fn on_farm(&mut self, cell: Cell, name: &'static str) {
        let at = middle(cell);
        if self.player.pos.distance(Point::new(at.x - 0.5, at.y - 0.5, at.z - 0.5)) > FARM_RANGE {
            return;
        }
        match name {
            "plop" => self.hear(Some("step:snow"), 0.8, at),
            "shell" => {
                self.puff(Kind::Dust, Point::new(at.x, at.y + 0.5, at.z), 5);
                self.fx.over(cell, false, &mut self.random);
            }
            _ => {
                let kind = if name == "water" { Kind::Drop } else { Kind::Dust };
                self.puff(kind, Point::new(at.x, at.y + 0.32, at.z), 5);
            }
        }
        if matches!(name, "grow" | "hoe" | "water") {
            self.play(name, 0.6);
        }
        if name == "love" {
            self.fx.over(cell, true, &mut self.random);
        }
    }

    /// Блок сменился по слову сервера: створки поворачиваются, мебель пылит, лава шипит
    fn changed(&mut self, cell: Cell, was: Id, now: Id) {
        let t = tables();
        let (a, b) = (t.home[was as usize].as_ref(), t.home[now as usize].as_ref());
        match (a, b) {
            (Some(a), None) => {
                if a.item == "chest" {
                    self.lids.remove(&cell);
                }
                self.dust(cell);
            }
            (Some(a), Some(b)) if a.item == b.item && a.open != b.open => {
                self.doors.insert(cell, Turning { from: was, to: now, age: 0.0 });
            }
            _ => {}
        }
        let cooled = ["basalt", "obsidian", "cobblestone", "stone"].contains(&t.blocks[now as usize].name.as_str());
        if is_lava(was) && cooled && self.camera.at.distance(Point::new(cell[0].into(), cell[1].into(), cell[2].into())) <= 16.0 {
            self.cave.steam(cell, &mut self.random);
            self.play("fizzle", 0.32);
        }
    }

    /// Чужая постройка или поломка
    fn block_sound(&mut self, cell: Cell, was: Id, now: Id) {
        let t = tables();
        let item = |id: Id| t.home[id as usize].as_ref().map(|h| h.item);
        if was == now || (item(was).is_some() && item(was) == item(now)) || (is_campfire(was) && is_campfire(now)) {
            return;
        }
        let solid = |id: Id| id != AIR && !is_water(id);
        let name = match (solid(was), solid(now)) {
            (true, false) => broken(was),
            (_, true) => place(now),
            _ => None,
        };
        self.hear(name, 1.0, middle(cell));
    }

    /// Осыпался лист срубленного дерева: кружатся листочки, тихо шуршит
    fn leaf_fell(&mut self, cell: Cell) {
        let at = middle(cell);
        if self.camera.at.distance(at) > LEAF_RANGE {
            return;
        }
        let mut near = || (self.random.next() - 0.5) * 0.6;
        let p = Point::new(at.x + near(), at.y, at.z + near());
        self.fx.air.emit(Kind::Leaf, p, 1, &mut self.random);
        if self.now - self.leaf >= LEAF_SOUND {
            self.leaf = self.now;
            if let Some(name) = step(LEAVES) {
                self.hear_open(name, 0.5, at);
            }
        }
    }

    // --- Костры ---

    pub(super) fn fire(&mut self, cell: Cell, lit: bool) {
        if lit {
            self.fires.insert(cell);
        } else if self.fires.remove(&cell) {
            if let Some(g) = self.gauges.get_mut(&cell) {
                g.put_out();
            }
            if let Some(gain) = self.fx.fire_out(cell, self.camera.at, &mut self.random) {
                self.play("fizzle", gain);
            }
            if self.world.get(cell[0], cell[1], cell[2]) == CAMPFIRE {
                self.fx.smoulders.push((cell, SMOULDER)); // сломанный и залитый не дымят
            }
        }
    }

    /// Чанк пришёл целиком: горят только те костры, что в нём
    fn chunk_fires(&mut self, cx: i32, cz: i32, mods: &[(u16, Id)]) {
        let size = CHUNK as i32;
        let lit: Vec<Cell> = (mods.iter().filter(|m| m.1 == CAMPFIRE_LIT).map(|&(i, _)| i32::from(i)))
            .map(|i| [cx * size + (i & 15), i >> 8, cz * size + ((i >> 4) & 15)])
            .collect();
        let gone = |c: &Cell| (c[0].div_euclid(size), c[2].div_euclid(size)) == (cx, cz) && !lit.contains(c);
        for cell in self.fires.iter().copied().filter(gone).collect::<Vec<_>>() {
            self.fire(cell, false);
        }
        self.fires.extend(lit);
    }

    // --- Связь ---

    /// После обрыва: мир и игроки — как на сервере. Свои неподтверждённые изменения убираем, все чанки спрашиваем заново
    pub(super) fn resync(&mut self, w: Welcome) {
        if matches!(self.window, Some(Window::Chest(_))) {
            self.window = None;
        }
        (self.id, self.host, self.time, self.day) = (w.id, w.host, w.time, w.day);
        (self.weather, self.gestures, self.difficulty) = (w.sky, w.gestures, w.difficulty);
        self.lost = None;
        self.falls.finish(&mut self.world);
        for ([x, y, z], was) in std::mem::take(&mut self.unsure) {
            self.world.set(x, y, z, was, false);
        }
        self.world.refetch();
        self.moved_blocks = true;
        self.remotes.list.clear();
        w.players.iter().for_each(|p| self.remotes.add(p));
        self.send_skin(w.skins);
        self.player.pos = w.at;
        self.player.vel = Point::default();
        self.player.fly_allowed = w.fly;
        self.respawning = None;
        self.smear = None;
        self.graves.clear();
        self.creative = w.creative;
        self.seq = 0;
        self.pending.clear();
        self.inv = w.inv;
        self.herd.list.clear();
        self.foes.list.clear();
        self.drops.list.clear();
        self.roasts.clear();
        self.gauges.clear();
        self.fx.clear();
        self.lids.clear();
        self.closed = 0;
        self.on_sleep(0, &[]);
        (self.thirst, self.poison, self.thirsty) = (w.thirst, w.poison, w.thirsty);
        self.poisoned = w.poison > 0.0;
        self.fresh_air();
        self.enemy_rev = 0;
        self.hp = w.hp;
        self.hp_sync = HpSync::new(w.hp);
        self.forget_using();
        self.boil = None;
        self.sent = None;
        self.say("Связь восстановлена.");
    }

    pub(super) fn on_status(&mut self, s: Status) {
        match s {
            Status::Retry { attempt, of, silent } => self.lost = Some((attempt, of, silent)),
            Status::Lost { message, fatal } => {
                self.ended = Some(End { message: Some(message), retry: !self.local && !fatal, restart: self.local });
            }
        }
    }

    /// Строка, пока связи нет
    pub fn lost_text(&self) -> Option<String> {
        self.lost.map(|(attempt, of, silent)| {
            let why = if silent {
                "Нет ответа от сервера"
            } else {
                "Связь с сервером потеряна"
            };
            format!("{why}. Переподключение… (попытка {attempt} из {of})")
        })
    }
}
