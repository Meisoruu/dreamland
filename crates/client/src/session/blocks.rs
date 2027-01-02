//! Прицел, удары, добыча, постановка блоков и кнопка взаимодействия.

use dreamland_core::blocks::home::DIR;
use dreamland_core::blocks::land::replaces_snow;
use dreamland_core::blocks::saplings::is_sapling;
use dreamland_core::blocks::shapes::{Blocks, ray_box};
use dreamland_core::blocks::{
    AIR, BEDROCK, CACTUS, CAMPFIRE, CAMPFIRE_LIT, CAMPFIRE_WET, FURNACE, Id, PLANKS, SPRING_WATER, farm, is_lava, is_water,
    left_after, logs, plant_holds, roots, tables,
};
use dreamland_core::config::{HEIGHT, REACH};
use dreamland_core::config::{body_height, eye_height};
use dreamland_core::items::inventory::Action;
use dreamland_core::items::stations::Station;
use dreamland_core::items::using::{Act, Aim, Effect, Target};
use dreamland_core::items::{Item, break_time};
use dreamland_core::math::{Point, round};
use dreamland_core::protocol::Cell;
use dreamland_core::protocol::from_client::{FarmOp, FromClient, Set};
use dreamland_core::survival::SURVIVAL;
use dreamland_core::throwing;
use dreamland_server::poop::{Body, Hit, Lump, fly};

use super::{BAR, Dig, Hold, Life, Session, Window, middle};
use crate::camera::View;
use crate::flask::is_food;
use crate::hand::like_stone;
use crate::particles::Kind;
use crate::season::{Bite, chew_sound};
use crate::sounds::{broken, hit as knock, place as put};

/// До скольких блоков достаёт удар
const ATTACK_REACH: f64 = 3.5;
/// С между ударами (сервер — не чаще 0,4)
const ATTACK_EVERY: f64 = 0.45;
/// Доля взмаха, после которой можно начать следующий
const SWING_NEXT: f64 = 0.68;

/// С между взмахами инструментов, у которых есть движение добычи
fn beat(item: Option<Item>) -> Option<f64> {
    match like_stone(item?.name()) {
        "stone_pickaxe" => Some(0.24),
        "stone_axe" => Some(0.34),
        "stone_shovel" => Some(0.3),
        _ => None,
    }
}

/// Что на луче: блок, живой ближе него и расстояние до первого
struct Seen {
    block: Option<crate::world::Hit>,
    life: Option<Life>,
    d: f64,
}

fn cube([x, y, z]: Cell) -> [f64; 6] {
    let [x, y, z] = [x, y, z].map(f64::from);
    [x, y, z, x + 1.0, y + 1.0, z + 1.0]
}

impl Session {
    fn cast(&self, from: Point, dir: Point, reach: f64, attack: f64) -> Seen {
        let block = self.world.raycast(from, dir, reach);
        let mut seen = Seen { d: block.map_or(f64::INFINITY, |b| b.distance), block, life: None };
        let mut best = block.map_or(f64::INFINITY, |b| ray_box(from, dir, &cube(b.cell()))).min(attack);
        for (&id, p) in &self.remotes.list {
            let d = ray_box(from, dir, &p.aabb());
            if d < best {
                (best, seen.d, seen.life) = (d, d, Some(Life::Player(id)));
            }
        }
        if let Some((id, d)) = self.herd.pick(from, dir, best) {
            (best, seen.d, seen.life) = (d, d, Some(Life::Beast(id)));
        }
        if let Some((id, d)) = self.foes.pick(from, dir, best) {
            (seen.d, seen.life) = (d, Some(Life::Foe(id)));
        }
        seen
    }

    /// Цель под прицелом. Достаёт и видит игрок, а не камера: луч всегда идёт из его глаз. Со спины прицел смотрит не
    /// из глаз, поэтому сначала ищем, что под ним видно, и направляем луч из глаз в эту точку
    pub(super) fn aim(&mut self) {
        let (eye, held) = (self.eyes(), self.held());
        let v = &self.camera;
        let mut dir = v.look;
        // Ближе точка у самой головы, и направление случайно
        let through = |d: f64, dir: &mut Point| {
            if d > 0.3 && d.is_finite() {
                *dir = v.aim_through(d);
            }
        };
        let back = v.shown == View::Back;
        let far = REACH + 1.0;
        if back {
            through(self.cast(v.from, v.look, far, ATTACK_REACH + 1.0).d.min(far), &mut dir);
        }
        let seen = self.cast(eye, dir, REACH, ATTACK_REACH);
        // Вода нужна, только когда ею можно заняться
        let name = held.map(Item::name);
        let mut water = None;
        if matches!(name, None | Some("bottle" | "bucket" | "lily_pad")) {
            let source = name == Some("bucket");
            if back && let Some(w) = self.world.raycast_water(v.from, v.look, far, source) {
                through(ray_box(v.from, v.look, &cube([w.x, w.y, w.z])), &mut dir);
            }
            water = self.world.raycast_water(eye, dir, REACH, source);
        }
        // Спереди прицел лежит на лице игрока — показываем его, только если цель между игроком и камерой
        self.crosshair = v.shown != View::Front || seen.d < v.at.distance(v.from);
        (self.target, self.life, self.water) = (seen.block, seen.life, water);
    }

    /// Животное под прицелом
    pub fn aimed_beast(&self) -> Option<i32> {
        if let Some(Life::Beast(id)) = self.life { Some(id) } else { None }
    }

    /// Обводка блока под прицелом
    pub fn outline(&self) -> Option<crate::world::Hit> {
        self.target.filter(|_| self.life.is_none() && self.window.is_none() && !self.resting())
    }

    // --- Удары и добыча ---

    fn swing(&mut self, place: bool) {
        let g = &self.hand.gesture;
        if !place && g.t < SWING_NEXT && !g.place {
            return;
        }
        let held = self.held();
        self.hand.gesture.start(held, place);
        self.me.gesture.start(held, place);
        if !place && self.gestures {
            self.link.send(FromClient::Swing(self.selected));
        }
    }

    fn busy(&self) -> bool {
        self.paused || self.dead() || self.window.is_some() || self.player.climb.is_some()
    }

    pub(super) fn hit(&mut self) {
        if self.busy() || self.bed.is_some() || self.attack_wait > 0.0 {
            return;
        }
        let (held, miss) = (self.held(), self.life.is_none());
        if miss && self.hand.strike < 1.0 {
            return;
        }
        // Топором по блоку рубим, отдельный взмах — только по врагу и по воздуху
        let chop = miss
            && held.is_some_and(|i| like_stone(i.name()) == "stone_axe")
            && self.target.is_some_and(|t| break_time(t.block, held).is_finite());
        self.swing(false);
        if !chop {
            self.hand.attack(held, self.selected);
            if !miss || self.target.is_none() {
                self.play("swing", if miss { 0.58 } else { 0.85 });
            }
        }
        let slot = Some(self.selected);
        self.link.send(match self.life {
            None => return,
            Some(Life::Foe(id)) => FromClient::HitEnemy { id, slot },
            Some(Life::Beast(id)) => FromClient::HitSheep { id: id.into(), slot },
            Some(Life::Player(id)) => FromClient::Attack { id, slot },
        });
        self.attack_wait = ATTACK_EVERY;
    }

    /// Пока зажата атака на одном блоке, копится добыча. Сервер получает начало и проверяет, что прошло достаточно.
    /// В творческом режиме — сразу, с повтором раз в четверть секунды
    pub(super) fn mine(&mut self, dt: f64) {
        self.dig_wait = (self.dig_wait - dt).max(0.0);
        let Some(t) = self.target.filter(|_| self.input.attack && !self.busy() && self.life.is_none()) else {
            self.dig = None;
            return;
        };
        let cell = t.cell();
        let mut d = match self.dig {
            Some(d) if d.cell == cell => d,
            _ => {
                if !self.creative {
                    self.link.send(FromClient::Dig(cell));
                }
                Dig { cell, progress: 0.0, beat: 0.0 }
            }
        };
        self.dig = Some(d);
        if self.creative {
            if self.dig_wait <= 0.0 {
                self.swing(false);
                self.hand.mine(1.0, true);
                self.break_block(cell);
                self.dig_wait = 0.25;
            }
            return;
        }
        let held = self.held();
        let need = break_time(t.block, held);
        if !need.is_finite() || self.dig_wait > 0.0 {
            return;
        }
        // У кирки, топора и лопаты последний удар совпадает с разрушением блока
        let beat = beat(held);
        let every = beat.map_or(0.24, |b| need / round(need / b).max(1.0));
        if d.progress == 0.0 || d.beat + dt >= every {
            self.swing(false);
        }
        let first = d.progress * need < every;
        d.progress += dt / need;
        d.beat += dt;
        if beat.is_some() {
            self.hand.mine(if d.progress >= 1.0 { 1.0 } else { d.beat / every }, first);
        }
        if d.beat >= every {
            d.beat = if beat.is_some() { d.beat - every } else { 0.0 };
            self.play_some(knock(t.block), 0.7);
        }
        self.dig = Some(d);
        if d.progress >= 1.0 {
            self.break_block(cell);
            self.dig_wait = 0.15;
        }
    }

    fn break_block(&mut self, cell: Cell) {
        let [x, y, z] = cell;
        let block = self.world.get(x, y, z);
        self.dig = None;
        if block == AIR || block == BEDROCK || is_lava(block) || is_water(block) {
            return;
        }
        if tables().home[block as usize].is_some() {
            self.dust(cell);
        }
        self.play_some(broken(block), 1.0);
        // Износ инструмента — сразу у себя, сервер сделает то же
        let had = self.held();
        let seq = self.predict(Action::Wear(self.selected));
        if let Some(item) = had.filter(|i| i.tool().is_some() && self.held().is_none()) {
            self.play("toolBreak", 1.0);
            let ended = if item.name().ends_with("_axe") { "сломался" } else { "сломалась" };
            self.note(format!("{} {ended}", item.info().title));
        }
        let left = left_after(block, self.world.get(x, y + 1, z), self.world.get(x, y - 1, z));
        self.change(cell, left, AIR, seq);
    }

    /// Показываем сразу; сервер подтвердит или вернёт как было
    fn change(&mut self, cell: Cell, shown: Id, asked: Id, seq: Option<u32>) {
        let [x, y, z] = cell;
        if let Some(was) = self.world.loaded(x, y, z) {
            self.unsure.entry(cell).or_insert(was);
        }
        if shown != CAMPFIRE_LIT {
            self.fire(cell, false); // сломал горящий костёр — огонь гаснет сразу
        }
        self.world.set(x, y, z, shown, true);
        self.link.send(FromClient::Set(Set {
            seq: seq.map(i64::from),
            cell: Some(cell),
            block: Some(asked),
            slot: Some(self.selected),
            wall: None,
            up: false,
        }));
    }

    // --- Взаимодействие ---

    fn farm(&mut self, op: FarmOp, repeat: bool) {
        self.farming = true;
        if repeat {
            return;
        }
        let held = self.held();
        if matches!(op, FarmOp::Throw(_)) {
            self.hand.toss_away(held);
            self.me.gesture.start(held, false);
            self.aiming = 0.0;
        } else if let Some(item) = held.filter(|i| ["bucket", "water_bucket", "wheat", "seeds"].contains(&i.name())) {
            self.me.gesture.start(held, true);
            self.holding = Some(Hold::Swing(item, 0.0));
        }
        if matches!(op, FarmOp::Throw(_)) {
            self.send_move(false); // лететь — куда смотрит сейчас, а взгляд сервер узнаёт не каждый кадр
        }
        self.link.send(FromClient::Farm { slot: self.selected, op });
    }

    fn home(&mut self, cell: Cell, repeat: bool) {
        if !repeat {
            self.link.send(FromClient::Home(cell));
        }
    }

    /// Кнопка взаимодействия: по предмету в руке и цели. `repeat` — повтор при удержании
    pub(super) fn right_click(&mut self, repeat: bool) {
        if !repeat {
            self.farming = false;
        }
        if self.busy() || self.bed.is_some() || matches!(self.life, Some(Life::Foe(_))) {
            return;
        }
        let held = self.held();
        let name = held.map_or("", Item::name);
        let sneak = self.input.sneak;
        let beast = match self.life {
            Some(Life::Beast(id)) => Some(i64::from(id)),
            _ => None,
        };
        if beast.is_some() && ["bucket", "wheat", "seeds"].contains(&name) {
            return self.farm(FarmOp::Animal(beast), repeat);
        }
        if name == "bucket"
            && let Some(w) = self.water
        {
            return self.farm(FarmOp::Fill([w.x, w.y, w.z]), repeat);
        }
        // Какашкой удобряют то, что растёт; во всё остальное её бросают, а сидя — и в растения
        let grows = self
            .target
            .filter(|_| self.life.is_none())
            .is_some_and(|t| is_sapling(t.block) || tables().farm[t.block as usize].as_ref().is_some_and(|f| f.crop.is_some()));
        if throwing::speed(name).is_some() && (sneak || name != "poop" || !grows) {
            return self.farm(FarmOp::Throw(throwing::power(self.aiming)), repeat);
        }
        if let Some(t) = self.target.filter(|_| self.life.is_none()) {
            let (tb, cell, b) = (tables(), t.cell(), t.block);
            let (farm, home) = (tb.farm[b as usize].as_ref(), tb.home[b as usize].as_ref());
            let next: Cell = std::array::from_fn(|i| cell[i] + t.normal[i]);
            if name.ends_with("_hoe") {
                if !repeat {
                    self.hand.till(held, self.selected);
                    self.me.gesture.start(held, false);
                }
                return self.farm(FarmOp::Till(cell), repeat);
            }
            match name {
                "iron_bucket" if is_lava(b) => return self.farm(FarmOp::Fill(cell), repeat),
                "lava_bucket" => return self.farm(FarmOp::Pour(next), repeat),
                "water_bucket" => {
                    let here =
                        b == CAMPFIRE_LIT || farm.is_some_and(|f| f.soil || f.plant) || home.is_some_and(|h| h.slab || h.torch);
                    return self.farm(FarmOp::Pour(if here { cell } else { next }), repeat);
                }
                _ => {}
            }
            if !sneak && (b == FURNACE || farm.is_some_and(|f| f.item == "barrel")) {
                return self.home(cell, repeat);
            }
            let seed = farm::CROPS.iter().any(|c| c.2 == name);
            let raw = held.filter(|i| {
                dreamland_core::items::COOK.iter().any(|c| c.0 == i.name())
                    && !i.name().ends_with("_ore")
                    && i.block().is_none_or(|b| tb.sand_kind[b as usize] == 0)
            });
            if !sneak
                && (farm
                    .is_some_and(|f| f.crop.is_some() || ["pot", "composter", "trough"].contains(&f.item) || (f.soil && seed))
                    || (b == CAMPFIRE_LIT && raw.is_some())
                    || (["fertilizer", "poop"].contains(&name) && is_sapling(b)))
            {
                return self.farm(FarmOp::Touch(cell), repeat);
            }
            if home.is_some_and(|h| ["chest", "door", "gate", "bed"].contains(&h.item))
                && !(sneak && held.is_some_and(|i| i.block().is_some()))
            {
                return self.home(cell, repeat);
            }
        }
        if let Some(id) = beast.filter(|_| name == "shears") {
            if !repeat {
                self.link.send(FromClient::Shear { id, slot: Some(self.selected) });
            }
            return;
        }
        let (aim, mut effects) = (self.what(), Vec::new());
        self.using.press(&aim, repeat, &mut self.seq, &mut effects);
        self.carry_out(effects);
    }

    /// Сидит с вещью, которую бросают: копит силу и показывает, куда она полетит
    pub(super) fn take_aim(&mut self, dt: f64) {
        let item = self.held().filter(|i| throwing::speed(i.name()).is_some());
        let ready = self.player.crouch && !self.player.fly && !self.busy() && !self.resting() && !self.chat.is_open();
        let key = item.filter(|_| ready).map(|i| (i, self.selected));
        if key != self.aim_key {
            (self.aim_key, self.aiming) = (key, 0.0);
        }
        let Some((item, _)) = key else {
            self.hand.aim = 0.0;
            return;
        };
        self.aiming = (self.aiming + dt).min(throwing::CHARGE);
        let power = throwing::power(self.aiming);
        self.hand.aim = 0.45 + 0.55 * (power - 1.0) / (throwing::MAX_POWER - 1.0);

        let (p, name) = (&self.player, item.name());
        let from = Point::new(p.pos.x, p.pos.y + eye_height(true), p.pos.z);
        let speed = throwing::velocity(p.yaw, p.pitch, throwing::speed(name).unwrap_or_default() * power);
        let others = self.remotes.list.iter().filter(|(_, r)| name != "egg" && r.bed.is_none());
        let bodies: Vec<Body> = others
            .filter_map(|(&id, r)| Some(Body { id: i32::try_from(id).ok()?, at: r.pos, high: body_height(r.figure.to_crouch) }))
            .collect();
        let mut lump = Lump { by: -1, at: from, speed, t: 0.0, snow: false };
        let (mut path, mut end) = (vec![from], None);
        while end.is_none() && path.len() < 128 {
            end = fly(&self.world, &mut lump, &bodies, 0.05);
            path.push(match end {
                Some(Hit::Wall { at, .. } | Hit::Player { at, .. }) => at,
                _ => lump.at,
            });
        }
        // Сам полёт начинается у глаз — рисуем от руки, иначе линия слилась бы в точку
        let hand = Point::new(0.3 * p.yaw.cos(), -0.22, -0.3 * p.yaw.sin());
        self.fx.trace(&path, hand, end, (power - 1.0) / (throwing::MAX_POWER - 1.0));
    }

    fn what(&self) -> Aim {
        Aim { held: self.held(), slot: self.selected, target: self.target.map(|t| t.target()), water: self.water }
    }

    /// Каждый кадр: удержание — пить из бутылки, глотками из воды или есть
    pub(super) fn hold_use(&mut self, dt: f64) {
        let on = self.input.using && !self.busy_hold();
        if !on {
            self.farming = false;
        }
        let food = self.held().filter(|&i| is_food(i));
        let eats = food.filter(|_| on && !self.farming && self.bed.is_none());
        for b in self.season.eat(dt, eats, self.selected) {
            match b {
                Bite::Send(slot, op) => self.link.send(FromClient::Farm { slot, op }),
                Bite::Chew(item) => {
                    self.play(chew_sound(item), 0.65);
                    // Крошки — у рта в любом виде
                    let (e, l) = (self.camera.eye, self.camera.look);
                    let at = Point::new(e.x + l.x * 0.54, e.y + l.y * 0.54 - 0.09, e.z + l.z * 0.54);
                    self.fx.crumbs(item, at, &mut self.random);
                }
            }
        }
        match (self.season.eating(), self.holding) {
            (Some(item), _) => self.holding = Some(Hold::Snack(item)),
            (None, Some(Hold::Snack(_))) => self.holding = None,
            _ => {}
        }
        let aim = (on && food.is_none()).then(|| self.what());
        let mut effects = Vec::new();
        self.using.hold(dt, aim.as_ref(), &SURVIVAL, &mut self.seq, &mut effects);
        self.carry_out(effects);
    }

    fn busy_hold(&self) -> bool {
        self.paused || self.dead() || self.window.is_some() || self.chat.is_open()
    }

    pub(super) fn stop_using(&mut self) {
        let mut effects = Vec::new();
        self.using.stop(&mut effects);
        self.carry_out(effects);
    }

    pub(super) fn forget_using(&mut self) {
        let mut effects = Vec::new();
        self.using.reset(&mut effects);
        self.carry_out(effects);
    }

    fn carry_out(&mut self, effects: Vec<Effect>) {
        for e in effects {
            match e {
                Effect::Send(m) => {
                    if let Some(m) = FromClient::parse(&m) {
                        self.link.send(m);
                    }
                }
                Effect::Place => self.place(),
                Effect::Hint(text) => self.note(text),
                Effect::Used(act) => self.used(act),
                Effect::Station(station, t) => self.at_station(station, t),
                Effect::Equip => {
                    self.bag_act(Action::Equip(self.selected));
                }
                Effect::Start(bottle) => self.holding = self.held().filter(|_| bottle).map(Hold::Drink),
                Effect::Stop | Effect::Drank => {
                    if matches!(self.holding, Some(Hold::Drink(_))) {
                        self.holding = None;
                    }
                }
                Effect::Gulp => self.play("drink", 1.0),
                Effect::Sipped(w) => {
                    self.play("sip", 1.0);
                    self.splash(w, 3);
                }
            }
        }
    }

    fn at_station(&mut self, station: Station, t: Target) {
        self.open(Window::Station(station, [t.x, t.y, t.z]));
    }

    /// Бутылка дошла до воды: звук и брызги
    pub(super) fn dip(&mut self) {
        if let Some(w) = self.dip.take_if(|_| self.hand.table.dipped()) {
            self.play("fill", 1.0);
            self.splash(w, 6);
        }
    }

    fn splash(&mut self, w: Target, n: u32) {
        let c = middle([w.x, w.y, w.z]);
        self.puff(Kind::Drop, Point::new(c.x, c.y + 0.4, c.z), n);
    }

    /// Просьба ушла: звук и частицы сразу, что вышло — скажет сервер
    fn used(&mut self, act: Act) {
        match act {
            Act::Fill => {
                if let Some(w) = self.water {
                    self.hand.table.fill(w.block != SPRING_WATER);
                    self.dip = Some(w);
                }
            }
            Act::Fuel => {
                let Some(t) = self.target else { return };
                if t.block == CAMPFIRE {
                    self.play("ignite", 1.0);
                } else {
                    self.play_some(put(PLANKS), 1.0);
                    self.puff(Kind::Flame, middle(t.cell()), 3);
                }
            }
            Act::Boil => {}
        }
    }

    /// Поставить блок из руки
    fn place(&mut self) {
        let (tb, held) = (tables(), self.held());
        let Some(mut id) = held.and_then(Item::block) else { return };
        let lily = held.is_some_and(|i| i.name() == "lily_pad");
        let (t, normal, hit_y) = match (self.water.filter(|_| lily), self.target) {
            (Some(w), _) => ([w.x, w.y, w.z], [0, 1, 0], 1.0), // сверху на воду
            (None, Some(t)) => (t.cell(), t.normal, t.hit_y),
            _ => return,
        };
        let on = self.world.get(t[0], t[1], t[2]);
        if roots::is_roots(id) {
            id = roots::on_face(normal).unwrap_or(id);
        }
        id = logs::on_face(id, normal).unwrap_or(id);
        let (home, old) = (tb.home[id as usize].as_ref(), tb.home[on as usize].as_ref());
        // Вторая плита в ту же клетку — целый блок
        let merge = home.zip(old).is_some_and(|(h, o)| h.slab && o.item == h.item && normal[1] == if o.up { -1 } else { 1 });
        let cell =
            if merge || (normal == [0, 1, 0] && replaces_snow(id, on)) { t } else { std::array::from_fn(|i| t[i] + normal[i]) };
        let [x, y, z] = cell;
        if !(1..HEIGHT as i32).contains(&y) {
            return;
        }
        let now = self.world.get(x, y, z);
        let free = now == AIR || is_water(now) || replaces_snow(id, now);
        if let Some(h) = home {
            let same = h.slab && tb.home[now as usize].as_ref().is_some_and(|n| n.item == h.item);
            if !(merge || free || same) || ((h.torch || h.rug) && normal[1] == -1) {
                return;
            }
            let wall = DIR.iter().position(|d| [d[0], d[1]] == [-normal[0], -normal[2]]);
            let up = normal[1] < 0 || (normal[1] == 0 && hit_y > 0.5);
            self.swing(true);
            let seq = self.predict(Action::Use(self.selected));
            // Как он повернётся, решает сервер
            return self.link.send(FromClient::Set(Set {
                seq: seq.map(i64::from),
                cell: Some(cell),
                block: tb.id(h.item).or(Some(id)),
                slot: Some(self.selected),
                wall: wall.map(|d| d as u8),
                up,
            }));
        }
        if !free || (tb.solid[id as usize] != 0 && self.player.overlaps(x, y, z)) {
            return;
        }
        let below = self.world.get(x, y - 1, z);
        if id == CACTUS && tb.sand_kind[below as usize] == 0 && below != CACTUS {
            return self.note("Кактус растёт только на песке");
        }
        if tb.farm[id as usize].as_ref().is_some_and(|f| f.plant) && !plant_holds(id, below) {
            return self.note(if lily {
                "Кувшинку кладут на воду"
            } else {
                "Растению нужна земля"
            });
        }
        if roots::is_roots(id) && !roots::held(id, |x, y, z| self.world.get(x, y, z), x, y, z) {
            return self.note("Корешкам нужен целый блок");
        }
        self.swing(true);
        self.play_some(put(id), 1.0);
        let seq = self.predict(Action::Use(self.selected));
        let shown = if id == CAMPFIRE && is_water(now) { CAMPFIRE_WET } else { id };
        self.change(cell, shown, id, seq);
    }

    /// «Взять блок»: есть на панели — выбрать его; в творческом режиме — взять в руку
    pub(super) fn pick_block(&mut self) {
        let Some(item) = self.target.and_then(|t| Item::of_block(t.block)) else { return };
        let have = self.inv.slots[..BAR].iter().position(|s| s.is_some_and(|s| s.item == item));
        if let Some(i) = have {
            self.select(i);
        } else if self.creative {
            self.bag_act(Action::CreativeSet(self.selected, item));
            self.select(self.selected);
        }
    }
}
