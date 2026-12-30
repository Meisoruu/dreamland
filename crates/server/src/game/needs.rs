//! Жажда и отравление, вода — набрать, выпить, глотнуть, — костры и кипячение.
//!
//! Жажда действует в выживании, пока её не выключил хозяин. Не действует — не убывает и отравления нет, а бутылки
//! набираются, пьются и кипятятся как обычно.

use dreamland_core::blocks::shapes::World;
use dreamland_core::blocks::{CAMPFIRE, CAMPFIRE_LIT, CAMPFIRE_WET, Id, WATER, is_campfire, is_water};
use dreamland_core::config::speed;
use dreamland_core::hash::FastMap;
use dreamland_core::items::inventory::{CRAFT_END, CRAFT_START, From, MAIN_END, RESULT};
use dreamland_core::items::{Item, Stack};
use dreamland_core::math::{Point, floor, round};
use dreamland_core::protocol::Cell;
use dreamland_core::protocol::from_client::{Start, UseAct};
use dreamland_core::protocol::from_server::{Boil, FromServer, MAX_HP};
use dreamland_core::survival::fuel::Fuel;
use dreamland_core::survival::{self, Boil as Heat, Effort, Needs, boil_state, bottle_from, held_long_enough, water_kind};
use dreamland_core::world::biomes::BIOMES;
use indexmap::IndexMap;

use super::session::{Drinking, Kettle, Session, spend};
use super::{Game, down, one, up};
use crate::store::SavedPlayer;

/// По этому окну видно, бежит ли игрок: сообщения о движении приходят неровно, с
const RUN_WINDOW: f64 = 1.0;
/// Быстрее шага — бег, ещё быстрее — уже полёт, блоков/с
const SPRINT_FROM: f64 = (speed::WALK + speed::SPRINT) / 2.0;
const FLY_FROM: f64 = speed::FLY * 0.75;
/// Как часто смотреть, не в пустыне ли, с
const DESERT_EVERY: f64 = 1.0;
/// Начатое питьё без продолжения забывается, мс
const USE_STALE: f64 = 3000.0;

/// Раз в столько миллисекунд игрокам напоминают, сколько горят костры: их часы идут сами и могут отстать
const BURN_EVERY: f64 = 5000.0;

/// Горящие костры и их топливо. Только в памяти: после перезапуска все костры не горят
#[derive(Default)]
pub struct Fires {
    pub list: IndexMap<Cell, Fuel>,
    /// Когда напомнить в следующий раз, мс
    remind: f64,
    /// Залитые водой → когда просохнут
    damp: FastMap<Cell, f64>,
}

fn sides([x, y, z]: Cell) -> [Cell; 4] {
    [[x + 1, y, z], [x - 1, y, z], [x, y, z + 1], [x, y, z - 1]]
}

fn tenth(v: f64) -> f64 {
    round(v * 10.0) / 10.0
}

/// Целых единиц жажды, которые показаны игроку
fn shown(n: &Needs) -> i32 {
    tenth(n.thirst).ceil() as i32
}

impl Session {
    fn cure(&mut self) {
        self.needs.poison = 0.0;
        self.needs.poison_t = 0.0;
    }
}

impl Game {
    /// Жажда действует
    pub(super) fn thirsty(&self) -> bool {
        self.survival() && self.land.world.thirst != Some(false)
    }

    /// Вход: шкала и здоровье — из сохранения
    pub(super) fn load_needs(&mut self, id: i32, saved: Option<&SavedPlayer>) {
        let on = self.thirsty();
        let needs = Needs::unpack(saved.and_then(|p| p.needs.as_ref()).unwrap_or(&serde_json::Value::Null), &self.cfg);
        let s = self.who_mut(id);
        s.needs = needs;
        // Умер и вышел — зайдёт здоровым
        s.hp = saved.and_then(|p| p.hp).filter(|hp| (1..=MAX_HP).contains(hp)).unwrap_or(MAX_HP);
        if !on {
            s.cure();
        }
        s.told_poison = s.needs.poison > 0.0;
    }

    /// Что показать вошедшему: жажда, отравление, действует ли жажда
    pub(super) fn first_needs(&mut self, id: i32) -> (f64, f64, bool) {
        let on = self.thirsty();
        let s = self.who_mut(id);
        s.told_needs = Some((shown(&s.needs), on, s.needs.poison > 0.0));
        (tenth(s.needs.thirst), tenth(s.needs.poison), on)
    }

    /// Возродился: полная шкала, здоров
    pub(super) fn reset_needs(&mut self, id: i32) {
        let needs = Needs::new(&self.cfg);
        let s = self.who_mut(id);
        s.needs = needs;
        s.hp = MAX_HP;
        s.drinking = None;
        if s.kettle.take().is_some() {
            self.send(id, FromServer::Boil(Boil::Cancel(Some("far"))));
        }
        self.tell_needs(id, true);
    }

    /// Режим мира или жажду переключили
    pub(super) fn refresh_needs(&mut self) {
        let on = self.thirsty();
        for id in self.joined() {
            if !on {
                self.who_mut(id).cure();
            }
            self.tell_needs(id, false);
        }
    }

    /// Игроку — когда изменилось показанное; остальным — когда отравление началось или прошло
    fn tell_needs(&mut self, id: i32, force: bool) {
        let on = self.thirsty();
        let s = self.who_mut(id);
        let poison = s.needs.poison > 0.0;
        let now = Some((shown(&s.needs), on, poison));
        if force || s.told_needs != now {
            s.told_needs = now;
            let m = FromServer::Needs { thirst: tenth(s.needs.thirst), poison: tenth(s.needs.poison), on };
            self.send(id, m);
        }
        let s = self.who_mut(id);
        if s.told_poison != poison {
            s.told_poison = poison;
            self.broadcast(Some(id), FromServer::Fx { id: i64::from(id), poison });
        }
    }

    // --- Костры ---

    /// Рядом с костром вода: сверху или сбоку
    fn is_wet(&self, cell: Cell) -> bool {
        is_water(self.block(up(cell))) || sides(cell).iter().any(|&c| is_water(self.block(c)))
    }

    pub(super) fn fire_changed(&mut self, cell: Cell, was: Id, id: Id) {
        if id != CAMPFIRE_WET {
            self.fires.damp.remove(&cell);
        }
        if was == CAMPFIRE_LIT && id != CAMPFIRE_LIT {
            self.fires.list.shift_remove(&cell);
        }
        if id == CAMPFIRE_LIT && self.is_wet(cell) {
            self.put_out(cell);
        }
        if is_water(id) {
            for near in [down(cell)].into_iter().chain(sides(cell)) {
                if self.block(near) == CAMPFIRE_LIT {
                    self.put_out(near);
                }
            }
        }
    }

    /// Вода погасила костёр: кто кипятил на нём — уже не кипятит
    fn put_out(&mut self, cell @ [x, y, z]: Cell) {
        let next = if self.is_wet(cell) { CAMPFIRE_WET } else { CAMPFIRE };
        if self.block(cell) != CAMPFIRE_LIT || !self.simulate(x, y, z, next) {
            return;
        }
        self.fires.list.shift_remove(&cell);
        for id in self.sessions.keys().copied().collect::<Vec<_>>() {
            let s = self.who_mut(id);
            if s.kettle.is_some_and(|k| k.at == cell) {
                s.kettle = None;
                self.send(id, FromServer::Boil(Boil::Cancel(Some("fire"))));
            }
        }
        self.around_cell(cell, FromServer::Block(cell, next));
    }

    /// Костёр залили: сразу его не зажечь
    pub(super) fn soak(&mut self, cell: Cell) {
        let dry = self.now() + self.cfg.fire.wet_placement_dry_seconds * 1000.0;
        self.fires.damp.insert(cell, dry);
    }

    fn tick_fires(&mut self) {
        let now = self.now();
        let remind = now >= self.fires.remind;
        if remind {
            self.fires.remind = now + BURN_EVERY;
        }
        for (cell, fuel) in self.fires.list.clone() {
            if self.block(cell) != CAMPFIRE_LIT {
                self.fires.list.shift_remove(&cell);
            } else if now >= fuel.until && self.put(cell, CAMPFIRE) {
                self.fires.list.shift_remove(&cell);
                self.around_cell(cell, FromServer::Block(cell, CAMPFIRE));
            } else if remind {
                self.around_cell(cell, FromServer::Burn(cell, fuel.burn(now)));
            }
        }
    }

    /// Сколько горят костры чанка — тому, кто его загрузил
    pub(super) fn show_fires(&mut self, id: i32, cx: i32, cz: i32) {
        let now = self.now();
        let here = |c: &Cell| (c[0] >> 4, c[2] >> 4) == (cx, cz);
        let list: Vec<_> = self.fires.list.iter().filter(|(c, _)| here(c)).map(|(&c, f)| (c, f.burn(now))).collect();
        for (cell, burn) in list {
            self.send(id, FromServer::Burn(cell, burn));
        }
    }

    // --- Действия игрока ---

    /// Здоровье от игрока. Старое сообщение не отменяет удар врага, о котором игрок ещё не знал
    pub(super) fn hear_hp(&mut self, id: i32, v: i32, rev: i64) {
        let now = self.now();
        let s = self.who_mut(id);
        if rev != s.hurts {
            return;
        }
        if s.hurts != 0 && v > s.hp {
            if now < s.next_heal || v > s.hp + 1 {
                return;
            }
            s.next_heal = now + dreamland_core::items::using::REGEN_EVERY * 1000.0;
        }
        s.hp = v;
    }

    pub(super) fn start_drinking(&mut self, id: i32, start: Option<Start>) {
        let now = self.now();
        let water = matches!(start, Some(Start::Sip(_, cell)) if is_water(self.block(cell)));
        let s = self.who_mut(id);
        if s.respawn_at.is_some() {
            return;
        }
        s.drinking = match start {
            Some(Start::Drink(slot)) if s.item(Some(slot)).is_some_and(|i| i.info().dirty.is_some()) => {
                Some(Drinking::Bottle { slot, start: now })
            }
            Some(Start::Sip(slot, at)) if water && s.item(Some(slot)).is_none() && s.reaches(at) => {
                // Перевёл взгляд на другой блок воды — ритм глотков прежний
                let last = if let Some(Drinking::Sips { last, .. }) = s.drinking { last } else { now };
                Some(Drinking::Sips { slot, at, last })
            }
            _ => None,
        };
    }

    pub(super) fn use_item(&mut self, id: i32, seq: Option<i64>, act: Option<UseAct>, slot: Option<usize>, cell: Option<Cell>) {
        let answered = act.is_some_and(UseAct::answered);
        if answered {
            self.ack(id, seq);
        }
        let (now, rate) = (self.now(), self.cfg.use_rate);
        let s = self.who_mut(id);
        if s.respawn_at.is_none() && spend(&mut s.use_tokens, &mut s.last_use, rate, now) {
            match (act, slot, cell) {
                (Some(UseAct::Drink), Some(slot), _) => self.drink(id, slot),
                (Some(UseAct::Sip), _, Some(cell)) => self.sip(id, cell),
                (Some(UseAct::Fill), Some(slot), Some(cell)) => self.fill(id, slot, cell),
                (Some(UseAct::Fuel), Some(slot), Some(cell)) => self.add_fuel(id, slot, cell),
                (Some(UseAct::Boil), Some(slot), Some(cell)) => self.start_boiling(id, slot, cell),
                _ => {}
            }
        }
        if answered {
            self.send_inv(id);
        }
    }

    /// Допил бутылку
    fn drink(&mut self, id: i32, slot: usize) {
        let (now, on) = (self.now(), self.thirsty());
        let s = self.sessions.get_mut(&id).expect("игрок есть в списке");
        let Some(Drinking::Bottle { slot: from, start }) = s.drinking else { return };
        if from != slot || !held_long_enough(start, now, self.cfg.drink.hold_time, &self.cfg) {
            return;
        }
        let Some(dirty) = s.item(Some(slot)).and_then(|i| i.info().dirty) else { return };
        s.inv.take(From::Slot(slot), 1);
        s.drinking = None;
        self.give(id, Some(slot), "bottle");
        if on {
            let s = self.sessions.get_mut(&id).expect("игрок есть в списке");
            s.needs.drink(dirty, &mut self.random, &self.cfg);
        }
        self.tell_needs(id, true);
    }

    /// Глоток прямо из воды
    fn sip(&mut self, id: i32, cell: Cell) {
        let (now, on) = (self.now(), self.thirsty());
        let block = self.block(cell);
        let s = self.sessions.get_mut(&id).expect("игрок есть в списке");
        let Some(Drinking::Sips { slot, at, last }) = s.drinking else { return };
        if at != cell || !held_long_enough(last, now, self.cfg.drink.sip_time, &self.cfg) || s.item(Some(slot)).is_some() {
            return;
        }
        if !is_water(block) || !s.reaches(cell) {
            return;
        }
        s.drinking = Some(Drinking::Sips { slot, at, last: now });
        let sea = block == WATER && self.land.world.generator.column(cell[0], cell[2]).cont < 0.0;
        if let Some(kind) = water_kind(block, sea).filter(|_| on) {
            s.needs.sip(kind, &mut self.random, &self.cfg);
        }
        self.tell_needs(id, true);
    }

    /// Набрать воду пустой бутылкой
    fn fill(&mut self, id: i32, slot: usize, cell: Cell) {
        let out = bottle_from(self.block(cell));
        let s = self.who_mut(id);
        let Some(out) = out.filter(|_| s.reaches(cell) && s.item(Some(slot)) == Item::find("bottle")) else { return };
        s.inv.take(From::Slot(slot), 1);
        self.give(id, Some(slot), out);
    }

    /// Подбросить топливо. Почти полный костёр его не берёт, чтобы не сгорело зря
    fn add_fuel(&mut self, id: i32, slot: usize, cell: Cell) {
        let now = self.now();
        let mut block = self.block(cell);
        let s = self.who(id);
        let secs = s.item(Some(slot)).map_or(0.0, |i| i.fuel());
        if !s.reaches(cell) || !is_campfire(block) || secs <= 0.0 {
            return;
        }
        let damp = block == CAMPFIRE_WET && self.fires.damp.get(&cell).is_some_and(|&t| now < t);
        if self.is_wet(cell) || damp {
            if block == CAMPFIRE_LIT {
                self.put_out(cell);
            }
            return self.say(id, "Костёр залит водой.");
        }
        if block == CAMPFIRE_WET {
            if !self.put(cell, CAMPFIRE) {
                return;
            }
            self.fires.damp.remove(&cell);
            self.around_cell(cell, FromServer::Block(cell, CAMPFIRE));
            block = CAMPFIRE;
        }
        if block == CAMPFIRE_LIT {
            let until = self.fires.list.get(&cell).map_or(0.0, |f| f.until);
            if now + self.cfg.fire.max_burn * 1000.0 - now.max(until) < secs * 500.0 {
                return;
            }
        } else {
            if !self.put(cell, CAMPFIRE_LIT) {
                return self.warn_limit(id);
            }
            self.fires.list.shift_remove(&cell);
            self.around_cell(cell, FromServer::Block(cell, CAMPFIRE_LIT));
        }
        let fuel = self.fires.list.entry(cell).or_default();
        fuel.add(now, secs, &self.cfg);
        let burn = fuel.burn(now);
        self.around_cell(cell, FromServer::Burn(cell, burn));
        if self.survival() {
            self.who_mut(id).inv.take(From::Slot(slot), 1);
        }
    }

    fn start_boiling(&mut self, id: i32, slot: usize, cell: Cell) {
        let now = self.now();
        let (range, dur) = (self.cfg.fire.boil_range, self.cfg.fire.boil_time);
        let lit = self.block(cell) == CAMPFIRE_LIT;
        let s = self.who_mut(id);
        // Отсюда кипячение сразу бы сбросилось
        let near = s.reaches(cell) && s.body_to(cell) <= range;
        if !lit || !near || s.item(Some(slot)) != Item::find("bottle_dirty") {
            return;
        }
        s.kettle = Some(Kettle { at: cell, start: now, slot });
        self.send(id, FromServer::Boil(Boil::Start(cell, dur)));
    }

    /// Получить бутылку: в опустевшую ячейку, иначе куда влезет; не влезла — выпадает
    fn give(&mut self, id: i32, slot: Option<usize>, name: &str) {
        let s = self.who_mut(id);
        if let Some(cell @ None) = slot.filter(|&i| i < MAIN_END).map(|i| &mut s.inv.slots[i]) {
            *cell = Some(one(name));
        } else if s.inv.add(one(name)) > 0 {
            self.throw(id, &[one(name)]);
        }
    }

    // --- Ход времени ---

    pub(super) fn tick_needs(&mut self, dt: f64) {
        let now = self.now();
        let step = dt.clamp(0.0, 1.0); // после сна компьютера — не больше секунды разом
        let on = self.thirsty();
        for id in self.joined() {
            self.watch_motion(id, step);
            let s = self.sessions.get_mut(&id).expect("игрок есть в списке");
            if !on {
                s.cure();
            } else if s.respawn_at.is_none() {
                let effort = Effort { sprint: s.sprint, desert: s.desert };
                for survival::Harm { cause, amount, floor } in s.needs.step(step, effort, &self.cfg) {
                    self.send(id, FromServer::Harm { cause, amount, floor });
                }
            }
            self.tell_needs(id, false);
            self.watch_drinking(id, now);
            self.watch_kettle(id, now);
        }
        self.tick_fires();
    }

    /// Бежит ли — по пройденному за окно, в пустыне ли — раз в секунду
    fn watch_motion(&mut self, id: i32, dt: f64) {
        let s = self.sessions.get_mut(&id).expect("игрок есть в списке");
        s.run.1 += dt;
        if s.run.1 >= RUN_WINDOW {
            let v = s.run.0 / s.run.1;
            // Сапоги и панцирь меняют и шаг, и бег
            s.sprint = v > SPRINT_FROM * s.inv.gear().speed && (!s.fly || v < FLY_FROM);
            s.run = (0.0, 0.0);
        }
        s.desert_in -= dt;
        if s.desert_in <= 0.0 {
            s.desert_in = DESERT_EVERY;
            let biome = self.land.world.generator.column(floor(s.at.x), floor(s.at.z)).biome;
            s.desert = BIOMES[biome as usize].dry;
        }
    }

    /// Пьёт — поднятая рука видна тем, кто рядом
    fn watch_drinking(&mut self, id: i32, now: f64) {
        let (sip, hold) = (self.cfg.drink.sip_time, self.cfg.drink.hold_time);
        let s = self.who_mut(id);
        let late = match s.drinking {
            Some(Drinking::Bottle { start, .. }) => now - start > hold * 1000.0 + USE_STALE,
            Some(Drinking::Sips { last, .. }) => now - last > sip * 1000.0 + USE_STALE,
            None => false,
        };
        if late {
            s.drinking = None;
        }
        let drink = s.drinking.is_some();
        if drink != s.told_drinking {
            s.told_drinking = drink;
            let Point { x, z, .. } = s.at;
            self.around(x, z, Some(id), FromServer::Act { id: i64::from(id), drink });
        }
    }

    fn watch_kettle(&mut self, id: i32, now: f64) {
        let Some(k) = self.who(id).kettle else { return };
        let lit = self.block(k.at) == CAMPFIRE_LIT;
        let state = boil_state(k.start, now, lit, self.who(id).body_to(k.at), &self.cfg);
        let from = self.dirty_bottle(id, k.slot);
        let cancel = match (state, from) {
            (Heat::Fire, _) => "fire",
            (Heat::Far, _) => "far",
            (_, None) => "item",
            (Heat::Wait, _) => return,
            (Heat::Done, Some(from)) => {
                let s = self.who_mut(id);
                s.kettle = None;
                s.inv.take(from, 1);
                let slot = if let From::Slot(i) = from { Some(i) } else { None };
                self.give(id, slot, "bottle_clean");
                self.send_inv(id);
                return self.send(id, FromServer::Boil(Boil::Done));
            }
        };
        self.who_mut(id).kettle = None;
        self.send(id, FromServer::Boil(Boil::Cancel(Some(cancel))));
    }

    /// Где грязная бутылка: в своей ячейке, потом в любой, потом в «руке»
    fn dirty_bottle(&self, id: i32, prefer: usize) -> Option<From> {
        let inv = &self.who(id).inv;
        let dirty = |st: Option<Stack>| st.is_some_and(|s| Some(s.item) == Item::find("bottle_dirty"));
        if dirty(inv.slots[prefer]) {
            return Some(From::Slot(prefer));
        }
        let bag = inv.bag();
        let open = |i: usize| (CRAFT_START..CRAFT_END).contains(&i) || bag.contains(&i);
        (0..inv.slots.len())
            .filter(|&i| i != RESULT && open(i))
            .find(|&i| dirty(inv.slots[i]))
            .map(From::Slot)
            .or_else(|| dirty(inv.cursor).then_some(From::Cursor))
    }
}
