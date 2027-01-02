//! Ферма: грядки, посевы, полив и свет, еда и голод, печи, жарка на костре, погода.

use dreamland_core::blocks::farm::CROPS;
use dreamland_core::blocks::home::variant;
use dreamland_core::blocks::land::PLANTS;
use dreamland_core::blocks::saplings::is_sapling;
use dreamland_core::blocks::shapes::{Blocks, contains_point};
use dreamland_core::blocks::{
    AIR, CAMPFIRE, CAMPFIRE_LIT, CAMPFIRE_WET, DIRT, FURNACE, GLASS, GRASS, Id, LAVA, WATER, is_water, is_water_source,
    plant_holds, tables,
};
use dreamland_core::config::{DAY_LENGTH, HEIGHT, REACH};
use dreamland_core::hash::{FastMap, FastSet};
use dreamland_core::items::inventory::From;
use dreamland_core::items::{COOK, FUELS, Item, Stack};
use dreamland_core::js;
use dreamland_core::math::{Point, floor, hash2, hypot};
use dreamland_core::protocol::Cell;
use dreamland_core::protocol::from_client::FarmOp;
use dreamland_core::protocol::from_server::FromServer;
use dreamland_core::survival::Cause;
use indexmap::{IndexMap, IndexSet};
use serde_json::{Value, json};
use std::collections::BTreeMap;

use super::session::{Meal, Session};
use super::{Game, Shown, cell_key, down, one, parse_cell, soft, up};
use crate::land::is_washable;
use crate::stock::{Barn, Effect, Hand};

pub const WEATHER: [&str; 6] = ["ясно", "облачно", "пасмурно", "морось", "дождь", "гроза"];
const FLOWERS: [&str; 4] = ["daisy", "poppy", "cornflower", "sunflower"];
const COMPOST: [&str; 11] =
    ["wheat", "seeds", "tomato_seed", "tall_grass", "fern", "bush", "apple", "berries", "carrot", "potato", "tomato"];
/// Чем удобряют посевы и саженцы
const MANURE: [&str; 2] = ["fertilizer", "poop"];
/// Столько столбцов и клеток помним, дальше — заново
const REMEMBER: usize = 8192;
/// Сколько держать еду, мс: от и до
const MEAL: (f64, f64) = (1150.0, 4500.0);

/// Грядка: когда смотрели, сколько выросло, сколько влаги
#[derive(Clone, Copy, Debug)]
struct Plot {
    seen: f64,
    grown: f64,
    water: f64,
}

/// Грядки по порядку появления: за шаг проверяется часть, следующая — с того же места
#[derive(Default)]
struct Plots {
    list: BTreeMap<u64, (Cell, Plot)>,
    index: FastMap<Cell, u64>,
    last: u64,
    cursor: u64,
}

impl Plots {
    fn set(&mut self, p: Cell, plot: Plot) {
        let at = *self.index.entry(p).or_insert_with(|| {
            self.last += 1;
            self.last
        });
        self.list.insert(at, (p, plot));
    }
    fn get(&self, p: Cell) -> Option<Plot> {
        self.index.get(&p).map(|at| self.list[at].1)
    }
    fn get_mut(&mut self, p: Cell) -> Option<&mut Plot> {
        self.list.get_mut(self.index.get(&p)?).map(|e| &mut e.1)
    }
    fn remove(&mut self, p: Cell) {
        if let Some(at) = self.index.remove(&p) {
            self.list.remove(&at);
        }
    }
    fn next(&mut self) -> Option<Cell> {
        let (&at, &(p, _)) = self.list.range(self.cursor + 1..).next().or_else(|| self.list.iter().next())?;
        self.cursor = at;
        Some(p)
    }
}

/// Печь: сколько ещё горит, сколько готовится, что получится
#[derive(Clone, Debug, Default)]
pub struct Kitchen {
    pub heat: f64,
    pub t: f64,
    out: Option<&'static str>,
    /// Что уже показано тем, кто смотрит
    shown: Option<(Option<&'static str>, i64, i64, Option<u32>)>,
}

pub struct Farm {
    /// Часы фермы: во сне идут быстрее
    pub clock: f64,
    pub weather: usize,
    auto: bool,
    pub hunger: bool,
    /// До смены погоды, с
    next: f64,
    pulse: f64,
    /// Столбец → самый верхний непрозрачный или лиственный блок и самый верхний твёрдый
    cover: FastMap<(i32, i32), [i32; 2]>,
    lights: FastMap<Cell, bool>,
    plots: Plots,
    pub kitchens: IndexMap<Cell, Kitchen>,
    /// Кормушки с едой
    troughs: IndexSet<Cell>,
    /// Что жарится на костре и сколько уже
    roasts: IndexMap<Cell, (Item, f64)>,
}

fn field(id: Id) -> Option<&'static dreamland_core::blocks::farm::Farm> {
    tables().farm[id as usize].as_ref()
}

fn ids(name: &str) -> &'static [Id] {
    &tables().ids[name]
}

fn solid(id: Id) -> bool {
    tables().solid[id as usize] != 0
}

fn opaque(id: Id) -> bool {
    tables().opaque[id as usize] != 0
}

fn is_torch(id: Id) -> bool {
    tables().home[id as usize].as_ref().is_some_and(|h| h.torch)
}

/// Что получится из предмета на огне
fn cooked(item: Item) -> Option<&'static str> {
    COOK.iter().find(|c| c.0 == item.name()).map(|c| c.1)
}

fn near(s: &Session, p: Cell) -> bool {
    s.eye_to(p) <= REACH + 0.9
}

/// Съесть: сытость и её запас
fn feed(food: &mut [f64; 2], item: Item) {
    if let Some(g) = item.info().good {
        food[0] = 20f64.min(food[0] + f64::from(g.food));
        food[1] = 12f64.min(food[1] + f64::from(g.saturation));
    }
}

impl Farm {
    pub fn load(a: &Value) -> Self {
        let num = |v: &Value, or: f64| Some(js::number(v)).filter(|n| n.is_finite() && *n != 0.0).unwrap_or(or);
        let mut farm = Self {
            clock: num(&a["clock"], 0.0),
            weather: a["weather"].as_u64().map_or(1, |w| w as usize).min(WEATHER.len() - 1),
            auto: a["auto"] != false,
            hunger: a["hunger"] != false,
            next: num(&a["next"], 180.0),
            pulse: 0.0,
            cover: FastMap::default(),
            lights: FastMap::default(),
            plots: Plots::default(),
            kitchens: IndexMap::new(),
            troughs: IndexSet::new(),
            roasts: IndexMap::new(),
        };
        let pairs = |key: &str| a[key].as_array().cloned().unwrap_or_default();
        let cell = |v: &Value| v.as_str().and_then(parse_cell);
        for e in pairs("plots") {
            if let (Some(p), Some(seen), Some(grown), Some(water)) =
                (cell(&e[0]), e[1][0].as_f64(), e[1][1].as_f64(), e[1][2].as_f64())
            {
                farm.plots.set(p, Plot { seen, grown, water });
            }
        }
        for e in pairs("kitchens") {
            if let (Some(p), Some(heat), Some(t)) = (cell(&e[0]), e[1]["heat"].as_f64(), e[1]["t"].as_f64()) {
                let out = COOK.iter().find(|c| e[1]["id"] == c.1).map(|c| c.1);
                farm.kitchens.insert(p, Kitchen { heat, t, out, shown: None });
            }
        }
        farm.troughs = pairs("troughs").iter().filter_map(cell).collect();
        for e in pairs("campfires") {
            if let (Some(p), Some(item), Some(t)) =
                (cell(&e[0]), e[1][0].as_str().and_then(Item::find).filter(|&i| cooked(i).is_some()), e[1][1].as_f64())
            {
                farm.roasts.insert(p, (item, t));
            }
        }
        farm
    }

    pub fn save(&self) -> Value {
        let n = js::num;
        let plots: Vec<Value> =
            self.plots.list.values().map(|(p, q)| json!([cell_key(*p), [n(q.seen), n(q.grown), n(q.water)]])).collect();
        let kitchen = |(p, k): (&Cell, &Kitchen)| {
            let mut out = json!({ "heat": n(k.heat), "t": n(k.t) });
            if let Some(id) = k.out {
                out["id"] = json!(id);
            }
            json!([cell_key(*p), out])
        };
        let roast = |(p, (item, t)): (&Cell, &(Item, f64))| json!([cell_key(*p), [item.name(), n(*t)]]);
        json!({
            "clock": n(self.clock), "weather": self.weather, "auto": self.auto, "hunger": self.hunger, "next": n(self.next),
            "plots": plots, "kitchens": self.kitchens.iter().map(kitchen).collect::<Vec<_>>(),
            "troughs": self.troughs.iter().map(|&p| cell_key(p)).collect::<Vec<_>>(),
            "campfires": self.roasts.iter().map(roast).collect::<Vec<_>>(),
        })
    }

    /// Дождь и гроза: гасит костры
    fn raining(&self) -> bool {
        self.weather >= 4
    }
}

impl Game {
    fn field_at(&self, p: Cell) -> Option<&'static dreamland_core::blocks::farm::Farm> {
        field(self.block(p))
    }

    pub(super) fn farm_fx(&mut self, p: Cell, name: &'static str) {
        self.around_cell(p, FromServer::FarmFx(p, name));
    }

    /// Что выпадает из растения
    fn yields(&mut self, id: Id) -> Vec<Stack> {
        self.loot(id, None)
    }

    pub(super) fn farm_changed(&mut self, p: Cell, was: Id, id: Id) {
        let (f, g) = (field(was), field(id));
        let farm = &mut self.farm;
        if opaque(was) != opaque(id) || is_torch(was) || is_torch(id) || was == CAMPFIRE_LIT || id == CAMPFIRE_LIT {
            farm.lights.clear();
        }
        if opaque(was) != opaque(id) || solid(was) != solid(id) {
            farm.cover.remove(&(p[0], p[2]));
        }
        let (had, has) = (f.is_some_and(|f| f.soil), g.is_some_and(|g| g.soil));
        if has && !had {
            farm.plots.set(p, Plot { seen: farm.clock, grown: 0.0, water: 0.0 });
        }
        if had && !has {
            farm.plots.remove(p);
        }
        if g.is_some_and(|g| g.item == "trough" && g.state > 0) {
            farm.troughs.insert(p);
        } else if f.is_some_and(|f| f.item == "trough") {
            farm.troughs.shift_remove(&p);
        }
        if was == FURNACE {
            farm.kitchens.shift_remove(&p);
        }
        if was == CAMPFIRE_LIT
            && let Some((item, _)) = farm.roasts.shift_remove(&p)
        {
            self.drop_at(p, &[Stack::new(item, 1)]);
            self.show_roast(p, None);
        }
        if f.is_some_and(|f| f.plant) && is_water(id) {
            let stacks = self.yields(was);
            self.drop_at(p, &stacks);
        }
        if f.and_then(|f| f.crop) != g.and_then(|g| g.crop) {
            let seen = self.farm.clock;
            if let Some(q) = self.farm.plots.get_mut(down(p)) {
                (q.grown, q.seen) = (0.0, seen);
            }
        }
        // Чучело ломается целиком
        if let Some(f) = f.filter(|f| f.item == "scarecrow" && g.is_none_or(|g| g.item != "scarecrow")) {
            let other = if f.top { down(p) } else { up(p) };
            if self.field_at(other).is_some_and(|o| o.item == "scarecrow" && o.top != f.top) {
                self.change(other, AIR);
            }
        }
        self.drop_unheld(p, was, id, had && !has);
    }

    /// Опора пропала: у растения и горшка — твёрдый блок или грядка, у кувшинки — вода
    fn drop_unheld(&mut self, p: Cell, was: Id, id: Id, plowed: bool) {
        let above = up(p);
        let plant = self.block(above);
        let Some(a) = field(plant) else { return };
        let lost = if a.on == Some("water") { !plant_holds(plant, id) } else { solid(was) && !solid(id) || plowed };
        let falls = a.plant || a.item == "pot" || a.item == "scarecrow" && !a.top;
        if lost && falls && self.change(above, AIR) {
            let stacks = self.yields(plant);
            self.drop_at(above, &stacks);
        }
    }

    /// Есть ли над высотой y крыша. rain — от дождя: спасает и стекло
    fn roof(&mut self, x: i32, y: i32, z: i32, rain: bool) -> bool {
        if let Some(col) = self.farm.cover.get(&(x, z)) {
            return col[usize::from(rain)] > y;
        }
        let (mut hard, mut dark) = (0, 0);
        for j in (1..HEIGHT as i32).rev() {
            let b = self.land.world.get(x, j, z);
            if hard == 0 && solid(b) {
                hard = j;
            }
            if opaque(b) || tables().leaf_kind[b as usize] != 0 {
                dark = j;
                break;
            }
        }
        let col = [dark, hard.max(dark)];
        if self.farm.cover.len() > REMEMBER {
            self.farm.cover.clear();
        }
        self.farm.cover.insert((x, z), col);
        col[usize::from(rain)] > y
    }

    /// Влажная ли грядка: дождь или вода в четырёх блоках
    fn watered(&mut self, [x, y, z]: Cell) -> bool {
        if self.farm.weather >= 3 && !self.roof(x, y, z, true) {
            return true;
        }
        let wet = |id: Id| is_water(id) || tables().home[id as usize].as_ref().is_some_and(|h| h.wet > 0);
        (-4..=4).any(|i: i32| {
            let near = |j: &i32| i * i + j * j <= 16;
            (-4..=4).filter(near).any(|j| (0..=1).any(|dy| wet(self.land.world.get(x + i, y + dy, z + j))))
        })
    }

    /// Хватает ли посеву света: небо днём, факел или костёр не дальше пяти шагов
    fn has_light(&mut self, p @ [x, y, z]: Cell) -> bool {
        if self.land.world.time < DAY_LENGTH / 2.0 && !self.roof(x, y, z, false) {
            return true;
        }
        if let Some(&known) = self.farm.lights.get(&p) {
            return known;
        }
        if self.farm.lights.len() >= REMEMBER {
            self.farm.lights.clear();
        }
        let found = self.find_light(up(p));
        self.farm.lights.insert(p, found);
        found
    }

    fn find_light(&self, from: Cell) -> bool {
        let mut queue = vec![(from, 0)];
        let mut seen: FastSet<Cell> = [from].into_iter().collect();
        let mut i = 0;
        while let Some(&([a, b, c], d)) = queue.get(i) {
            i += 1;
            if d >= 5 {
                continue;
            }
            for p in [[a - 1, b, c], [a + 1, b, c], [a, b - 1, c], [a, b + 1, c], [a, b, c - 1], [a, b, c + 1]] {
                if !seen.insert(p) {
                    continue;
                }
                let id = self.block(p);
                if is_torch(id) || id == CAMPFIRE_LIT {
                    return true;
                }
                if !opaque(id) && !field(id).is_some_and(|f| f.soil) {
                    queue.push((p, d + 1));
                }
            }
        }
        false
    }

    /// Посмотреть на грядку. force — удобрили: растёт сразу
    fn grow(&mut self, p: Cell, force: f64) {
        let Some(ground) = self.field_at(p).filter(|f| f.soil) else { return self.farm.plots.remove(p) };
        let clock = self.farm.clock;
        let Some(q) = self.farm.plots.get_mut(p) else { return };
        let dt = (clock - q.seen).max(0.0);
        if dt < 8.0 && force == 0.0 {
            return;
        }
        q.seen = clock;
        let wet = self.watered(p);
        let Some(q) = self.farm.plots.get_mut(p) else { return };
        q.water = if wet { 110.0 } else { (q.water - dt).max(-400.0) };
        let water = q.water;
        if ground.wet != (water > 0.0) {
            self.change(p, ids("soil")[usize::from(water > 0.0)]);
        }
        let above = up(p);
        let Some((g, crop)) = self.field_at(above).and_then(|g| Some((g, g.crop?))) else {
            if water < -240.0 {
                self.change(p, DIRT); // без посева и воды грядка зарастает
            }
            return;
        };
        if g.ripe {
            return;
        }
        let light = f64::from(u8::from(self.has_light(p)));
        let Some(q) = self.farm.plots.get_mut(p) else { return };
        q.grown += force + dt * if water > 0.0 { 1.0 } else { 0.55 } * light;
        let stages = ids(g.item);
        let steps = stages.len() - 1;
        let full = DAY_LENGTH * if crop == "wheat" { 1.55 } else { 1.25 };
        let next = steps.min((q.grown * steps as f64 / full).floor() as usize);
        if next > g.state as usize {
            self.change(above, stages[next]);
        }
    }

    // --- Действия игрока ---

    /// Едят, удерживая: начал — и подтвердил, когда доел
    fn eat(&mut self, id: i32, slot: usize, op: FarmOp) {
        let now = self.now();
        let s = self.who_mut(id);
        if op == FarmOp::Cancel {
            s.meal = None;
            return;
        }
        let food = s.item(Some(slot)).filter(|i| i.info().good.is_some_and(|g| g.food > 0));
        let Some(item) = food.filter(|_| s.chest.is_none() && !s.asleep && s.respawn_at.is_none()) else { return };
        if op == FarmOp::Eat {
            s.meal = Some(Meal { slot, item, since: now });
            return;
        }
        let Some(meal) = s.meal.take().filter(|m| m.slot == slot && m.item == item) else { return };
        if now - meal.since < MEAL.0 || now - meal.since > MEAL.1 {
            return;
        }
        feed(&mut s.food, item);
        let milk = item.name() == "milk";
        if milk {
            s.needs.poison = 0.0;
            s.needs.thirst = 20f64.min(s.needs.thirst + 3.0);
        } else if ["beef", "chicken", "mutton"].contains(&item.name()) && self.random.next() < 0.35 {
            self.who_mut(id).needs.poison = 15.0; // сырое мясо
        }
        self.spend(id, slot, milk.then_some("bucket"));
        self.tell_season(id, true);
    }

    /// Потратить одну штуку; give — что остаётся в руке взамен
    pub(super) fn spend(&mut self, id: i32, slot: usize, give: Option<&str>) {
        let survival = self.survival();
        let s = self.who_mut(id);
        if survival {
            s.inv.take(From::Slot(slot), 1);
        }
        let endless = s.item(Some(slot)).is_some_and(|i| i.name() == "water_bucket");
        if let Some(give) = give.filter(|_| survival || !endless) {
            s.inv.slots[slot] = Some(one(give));
        }
        self.send_inv(id);
        self.remember(id);
    }

    /// Не загораживает ли что-нибудь клетку от глаз
    fn sees(&self, id: i32, p: Cell) -> bool {
        let s = self.who(id);
        let eye = [s.at.x, s.at.y + s.eye(), s.at.z];
        let d: [f64; 3] = std::array::from_fn(|i| f64::from(p[i]) + 0.5 - eye[i]);
        let steps = (hypot(&d) * 20.0).ceil();
        for n in 1..steps as i32 {
            let q: [f64; 3] = std::array::from_fn(|i| eye[i] + d[i] * f64::from(n) / steps);
            let b = q.map(floor);
            if b == p {
                return true;
            }
            if contains_point(self.block(b), b[0], b[1], b[2], q[0], q[1], q[2]) {
                return false;
            }
        }
        true
    }

    pub(super) fn farm_action(&mut self, id: i32, slot: usize, op: FarmOp) {
        if matches!(op, FarmOp::Eat | FarmOp::Finish | FarmOp::Cancel) {
            return self.eat(id, slot, op);
        }
        let now = self.now();
        let s = self.who_mut(id);
        if s.chest.is_some() || s.asleep || s.respawn_at.is_some() || now - s.last_farm < 120.0 {
            return;
        }
        s.last_farm = now;
        s.meal = None;
        let item = s.item(Some(slot));
        let name = item.map_or("", Item::name);
        let (FarmOp::Till(p) | FarmOp::Fill(p) | FarmOp::Pour(p) | FarmOp::Touch(p)) = op else {
            if let FarmOp::Throw(power) = op
                && dreamland_core::throwing::speed(name).is_some()
            {
                // Силу копят только сидя
                let power = if s.crouch { power } else { 1.0 };
                if !self.land.old_rules {
                    self.broadcast(Some(id), FromServer::Gesture { id: i64::from(id), place: false, item });
                }
                if name != "egg" {
                    return self.throw_lump(id, slot, name == "snowball", power);
                }
                return self.stock_action(id, slot, item, FarmOp::Throw(power));
            }
            return self.stock_action(id, slot, item, op);
        };
        if !near(s, p) || matches!(op, FarmOp::Fill(_) | FarmOp::Pour(_)) && !self.sees(id, p) {
            return;
        }
        let done = match op {
            FarmOp::Till(_) if name.ends_with("_hoe") => self.till(id, slot, p),
            FarmOp::Fill(_) => self.scoop(id, slot, p, name),
            FarmOp::Pour(_) => self.pour(id, slot, p, name),
            _ => false,
        };
        if !done {
            self.tend(id, slot, p, item);
        }
    }

    /// Вспахать
    fn till(&mut self, id: i32, slot: usize, p: Cell) -> bool {
        let (b, above) = (self.block(p), up(p));
        if tables().soil_kind[b as usize] == 0 || self.block(above) != AIR {
            return false;
        }
        if !self.change(p, ids("soil")[0]) {
            return true;
        }
        if self.survival() {
            self.who_mut(id).inv.wear(slot);
            let w = &self.land.world;
            if b == GRASS && !w.generator.features.flora {
                let kinds = ["seeds", "seeds", "carrot", "potato", "tomato_seed"];
                let kind = kinds[(hash2(p[0], p[2], w.seed()) * 5.0) as usize];
                self.drop_at(above, &[one(kind)]);
            }
        }
        self.farm_fx(p, "hoe");
        self.send_inv(id);
        true
    }

    /// Зачерпнуть воду или лаву. false — не вышло
    fn scoop(&mut self, id: i32, slot: usize, p: Cell, item: &str) -> bool {
        let b = self.block(p);
        if item == "iron_bucket" && b == LAVA && self.change(p, AIR) {
            self.spend(id, slot, Some("lava_bucket"));
            return true;
        }
        let slab = tables().home[b as usize].as_ref().filter(|h| h.wet > 0);
        if item != "bucket" || !is_water_source(b) && slab.is_none() {
            return false;
        }
        let left = slab.and_then(|h| variant(h.item, h.d, u8::from(h.up))).unwrap_or(AIR);
        if !self.change(p, left) {
            return false;
        }
        self.farm_fx(p, "water");
        self.spend(id, slot, Some("water_bucket"));
        true
    }

    fn pour(&mut self, id: i32, slot: usize, p: Cell, item: &str) -> bool {
        let b = self.block(p);
        if item == "lava_bucket" && b == AIR && self.change(p, LAVA) {
            self.spend(id, slot, Some("iron_bucket"));
            return true;
        }
        if item != "water_bucket" {
            return false;
        }
        if let Some(soil) = field(b).filter(|f| f.soil) {
            let Some(q) = self.farm.plots.get_mut(p) else { return true };
            q.water = 200.0;
            if !soil.wet {
                self.change(p, ids("soil")[1]);
            }
        } else if b == CAMPFIRE || b == CAMPFIRE_LIT {
            if !self.change(p, CAMPFIRE_WET) {
                return true;
            }
            self.soak(p);
        } else if let Some(h) = tables().home[b as usize].as_ref().filter(|h| h.slab) {
            let wet = variant(h.item, h.d, u8::from(h.up) + 2).filter(|_| h.wet == 0);
            if !wet.is_some_and(|wet| self.change(p, wet)) {
                return true;
            }
        } else if is_water_source(b) || !is_washable(b) || !self.change(p, WATER) {
            return true;
        }
        self.farm_fx(p, "water");
        self.spend(id, slot, Some("bucket"));
        true
    }

    /// Посадить, удобрить, собрать, наполнить кормушку, горшок и компостер, положить на костёр
    fn tend(&mut self, id: i32, slot: usize, p: Cell, item: Option<Item>) {
        let (b, above) = (self.block(p), up(p));
        let name = item.map_or("", Item::name);
        let g = field(b);
        if g.is_some_and(|g| g.soil) && self.block(above) == AIR && soft(above) {
            let crop = CROPS.iter().find(|c| c.2 == name);
            if crop.is_some_and(|c| self.change(above, ids(&format!("crop_{}", c.0))[0])) {
                return self.spend(id, slot, None);
            }
        }
        if let Some(g) = g.filter(|g| g.crop.is_some()) {
            if g.ripe {
                return self.harvest(p, b, g);
            }
            if MANURE.contains(&name) {
                if self.farm.plots.get(down(p)).is_none() {
                    return;
                }
                self.grow(down(p), 400.0);
                self.farm_fx(p, "grow");
                return self.spend(id, slot, None);
            }
        }
        if MANURE.contains(&name) && self.feed_sapling(p) {
            self.farm_fx(p, "grow");
            return self.spend(id, slot, None);
        }
        let next = |g: &dreamland_core::blocks::farm::Farm| ids(g.item)[g.state as usize + 1];
        match g.map(|g| (g.item, g)) {
            Some(("trough", g)) if name == "wheat" && g.state < 4 && self.change(p, next(g)) => {
                return self.spend(id, slot, None);
            }
            Some(("pot", g)) if g.potted.is_none() => {
                let flower = FLOWERS.iter().position(|&f| f == name);
                if flower.is_some_and(|i| self.change(p, ids("pot")[1 + i])) {
                    return self.spend(id, slot, None);
                }
            }
            Some(("composter", g)) if g.state == 4 => {
                if self.change(p, ids("composter")[0]) {
                    self.drop_at(above, &[one("fertilizer")]);
                }
                return;
            }
            Some(("composter", g)) => {
                let green = COMPOST.contains(&name)
                    || FLOWERS.contains(&name)
                    || PLANTS.iter().any(|p| p.0 == name)
                    || item.and_then(Item::block).is_some_and(is_sapling);
                if green && self.change(p, next(g)) {
                    return self.spend(id, slot, None);
                }
            }
            _ => {}
        }
        if let Some(item) = item.filter(|_| b == CAMPFIRE_LIT) {
            let sandy = item.block().is_some_and(|b| tables().sand_kind[b as usize] != 0);
            let meal = cooked(item).is_some() && !name.ends_with("_ore") && !sandy && name != "egg";
            if meal && !self.farm.roasts.contains_key(&p) {
                self.farm.roasts.insert(p, (item, 0.0));
                self.show_roast(p, None);
                self.spend(id, slot, None);
            }
        }
    }

    /// Собрать урожай: помидор остаётся расти дальше
    fn harvest(&mut self, p: Cell, b: Id, g: &dreamland_core::blocks::farm::Farm) {
        if g.crop == Some("tomato") {
            if !self.change(p, ids(g.item)[2]) {
                return;
            }
            let seen = self.farm.clock;
            if let Some(q) = self.farm.plots.get_mut(down(p)) {
                (q.grown, q.seen) = (300.0, seen);
            }
        } else if !self.change(p, AIR) {
            return;
        }
        let stacks = self.yields(b);
        self.drop_at(p, &stacks);
        self.farm_fx(p, "grow");
    }

    /// Поставить растение, горшок, чучело, бочку. false — нельзя
    pub(super) fn place_farm(&mut self, p: Cell, id: Id) -> bool {
        let Some(g) = field(id) else { return false };
        let under = self.block(down(p));
        if (self.block(p) != AIR && !dreamland_core::blocks::land::replaces_snow(id, self.block(p))) || self.in_the_way(p, id) {
            return false;
        }
        if if g.plant { !plant_holds(id, under) } else { !solid(under) && under != GLASS } {
            return false;
        }
        if g.item != "scarecrow" {
            return self.change(p, id);
        }
        let head = ids("scarecrow")[1 + (hash2(p[0], p[2], self.land.world.seed()) * 3.0) as usize];
        let top = up(p);
        if !soft(top) || self.block(top) != AIR || self.in_the_way(top, head) || !self.put_many(&[(p, id), (top, head)]) {
            return false;
        }
        self.publish(p, id);
        self.publish(top, head);
        true
    }

    /// Игрок передвинулся: силы, падение на грядку
    pub(super) fn farm_moved(&mut self, id: i32, to: Point, dh: f64, dy: f64) {
        let s = self.who_mut(id);
        if s.fly {
            return;
        }
        s.cost += dh * if s.sprint { 0.008 } else { 0.002 } + dy.max(0.0) * 0.018;
        if dy < -0.01 {
            s.fell -= dy;
        } else if std::mem::take(&mut s.fell) > 3.0 {
            let p = [floor(to.x), floor(to.y - 0.2), floor(to.z)];
            if self.field_at(p).is_some_and(|f| f.soil) {
                self.change(p, DIRT); // вытоптал
            }
        }
    }

    /// Сытость и погода — игроку, когда изменились
    pub(super) fn tell_season(&mut self, id: i32, force: bool) {
        let on = self.farm.hunger && self.survival();
        let weather = self.farm.weather as u8;
        let s = self.who_mut(id);
        let n = s.food[0].ceil() as i32;
        let now = Some((on, n, weather));
        if force || s.told_season != now {
            s.told_season = now;
            self.send(id, FromServer::Season { n, on, weather });
        }
    }

    /// Команды /weather и /hunger
    pub(super) fn set_weather(&mut self, id: i32, arg: &str) {
        if !self.who(id).host {
            return self.say(id, "Только для хоста");
        }
        if arg == "авто" {
            self.farm.auto = true;
            self.farm.next = 30.0;
        } else if let Some(i) = WEATHER.iter().position(|&w| w == arg) {
            self.farm.auto = false;
            self.farm.weather = i;
        } else {
            return self.say(id, "/weather ясно, облачно, пасмурно, морось, дождь, гроза или авто");
        }
        self.say(id, format!("Погода — {arg}"));
        self.season_changed();
    }

    pub(super) fn set_hunger(&mut self, id: i32, arg: &str) {
        if !self.who(id).host {
            return self.say(id, "Только для хоста");
        }
        if !["вкл", "выкл"].contains(&arg) {
            return self.say(id, "/hunger вкл или выкл");
        }
        self.farm.hunger = arg == "вкл";
        self.say(id, format!("Голод — {arg}"));
        self.season_changed();
    }

    fn season_changed(&mut self) {
        self.dirty();
        for id in self.joined() {
            self.tell_season(id, true);
        }
    }

    // --- Огонь и печи ---

    /// Что жарится на костре: всем рядом или одному — вошедшему
    pub(super) fn show_roast(&mut self, p: Cell, to: Option<i32>) {
        let (item, t) =
            self.farm.roasts.get(&p).map_or((None, 0.0), |&(item, t)| (COOK.iter().find(|c| c.0 == item.name()).map(|c| c.0), t));
        let m = FromServer::Roast(p, item, t);
        match to {
            Some(id) => self.send(id, m),
            None => self.around_cell(p, m),
        }
    }

    pub(super) fn roasting_in(&self, cx: i32, cz: i32) -> Vec<Cell> {
        self.farm.roasts.keys().filter(|p| p[0] >> 4 == cx && p[2] >> 4 == cz).copied().collect()
    }

    fn cook(&mut self, dt: f64) {
        for i in 0..self.homes.boxes.len() {
            let Some((&p, slots)) = self.homes.boxes.get_index_mut(i).filter(|(_, s)| s.len() == 3) else { continue };
            let (raw, fuel, out) = (slots[0], slots[1], slots[2]);
            let id = raw.and_then(|r| cooked(r.item));
            if id.is_none() && !self.farm.kitchens.contains_key(&p) {
                continue;
            }
            let q = self.farm.kitchens.entry(p).or_default();
            if q.out != id {
                (q.out, q.t) = (id, 0.0);
            }
            let fits = |name: &str| out.is_none_or(|o| o.item.name() == name && o.n < 64);
            if let Some(name) = id.filter(|&name| fits(name)) {
                let burns = fuel.and_then(|f| FUELS.iter().find(|b| b.0 == f.item.name()));
                if let Some(&(_, secs)) = burns.filter(|_| q.heat <= 0.0) {
                    q.heat = secs;
                    slots[1] = less(fuel);
                }
                if q.heat > 0.0 {
                    q.t += dt;
                    if q.t >= 8.0 {
                        slots[0] = less(raw);
                        slots[2] = Some(Stack::of(name, out.map_or(0, |o| o.n) + 1));
                        q.t = 0.0;
                    }
                }
            }
            q.heat = (q.heat - dt).max(0.0);
            let now = Some((q.out, q.heat.floor() as i64, (q.t * 4.0).floor() as i64, out.map(|o| o.n)));
            if q.shown != now {
                q.shown = now;
                self.dirty();
                for viewer in self.viewers(p) {
                    self.show_box(viewer);
                }
            }
        }
        for p in self.farm.roasts.keys().copied().collect::<Vec<_>>() {
            let lit = self.block(p) == CAMPFIRE_LIT;
            let Some((item, t)) = self.farm.roasts.get_mut(&p) else { continue };
            let item = *item;
            *t += dt;
            let ready = *t >= 14.0;
            if !lit {
                self.farm.roasts.shift_remove(&p);
                self.drop_at(p, &[Stack::new(item, 1)]);
            } else if ready {
                self.farm.roasts.shift_remove(&p);
                self.drop_at(up(p), &[one(cooked(item).unwrap_or(item.name()))]);
            }
            self.show_roast(p, None);
        }
    }

    pub(super) fn tick_farm(&mut self, dt: f64, passed: f64) {
        self.farm.clock += passed;
        self.farm.pulse += dt;
        if self.farm.auto {
            self.farm.next -= passed;
            if self.farm.next <= 0.0 {
                self.farm.next = 140.0 + self.random.next() * 240.0;
                self.farm.weather = self.random.below(6) as usize;
            }
        }
        self.tick_snow(dt);
        let plots = self.farm.plots.list.len();
        if plots > 0 {
            for _ in 0..plots.min((plots as f64 * dt / 7.0).ceil() as usize + 2) {
                let Some(p) = self.farm.plots.next() else { break };
                self.grow(p, 0.0);
            }
        }
        if self.farm.pulse < 0.5 {
            return;
        }
        let h = std::mem::take(&mut self.farm.pulse);
        if self.farm.raining() {
            for p in self.fires.list.keys().copied().collect::<Vec<_>>() {
                if self.random.next() < 0.08 && !self.roof(p[0], p[1], p[2], true) {
                    self.change(p, CAMPFIRE);
                }
            }
        }
        self.cook(h);
        for id in self.joined() {
            self.starve(id, h);
            self.who_mut(id).cost = 0.0;
            self.tell_season(id, false);
        }
    }

    /// Голод: сначала уходит запас, потом сытость, потом здоровье
    fn starve(&mut self, id: i32, dt: f64) {
        if !self.farm.hunger || !self.survival() || self.who(id).respawn_at.is_some() {
            return;
        }
        let at = self.who(id).at;
        let wet = is_water(self.at(at.x, at.y, at.z));
        let s = self.who_mut(id);
        let loss = dt * if wet { 0.028 } else { 0.011 } + s.cost;
        let spare = loss.min(s.food[1]);
        s.food[1] -= spare;
        s.food[0] = (s.food[0] - loss + spare).max(0.0);
        if s.food[0] >= 0.0001 {
            s.starve = 0.0;
            return;
        }
        s.starve += dt;
        if s.starve >= 5.0 {
            s.starve = 0.0;
            self.send(id, FromServer::Harm { cause: Cause::Hunger, amount: 1, floor: 0 });
        }
    }

    // --- Животные: корм, молоко, яйца ---

    /// Хозяйство рядом с игроками. Что оно попросило, делаем после
    fn with_barn(&mut self, act: impl FnOnce(&mut crate::stock::Stock, &mut Barn<'_, Shown<'_>>)) -> Vec<Effect> {
        let mut flock = std::mem::replace(&mut self.flock, crate::sheep::Flock::new(0));
        let mut stock = std::mem::take(&mut self.stock);
        let mut random = self.random.clone();
        let mut out = Vec::new();
        let troughs: Vec<Cell> = self.farm.troughs.iter().copied().collect();
        let (clock, now_ms, storm) = (self.farm.clock, self.now(), self.farm.raining());
        act(
            &mut stock,
            &mut Barn {
                world: &mut Shown(self),
                flock: &mut flock,
                random: &mut random,
                out: &mut out,
                clock,
                now_ms,
                storm,
                troughs: &troughs,
            },
        );
        (self.flock, self.stock, self.random) = (flock, stock, random);
        out
    }

    fn stock_action(&mut self, id: i32, slot: usize, item: Option<Item>, op: FarmOp) {
        let s = self.who(id);
        let hand = Hand { at: s.at, yaw: s.yaw, pitch: s.pitch, crouch: s.crouch, slot, item };
        let out = self.with_barn(|stock, barn| match op {
            FarmOp::Animal(Some(animal)) => stock.feed(barn, &hand, i32::try_from(animal).unwrap_or(0)),
            FarmOp::Throw(power) => stock.throw(barn, &hand, power),
            _ => {}
        });
        self.after_barn(out, Some(id));
    }

    pub(super) fn tick_stock(&mut self, dt: f64, players: &[dreamland_core::mobs::sheep::Watcher]) {
        let out = self.with_barn(|stock, barn| stock.step(barn, dt, players));
        self.after_barn(out, None);
    }

    fn after_barn(&mut self, out: Vec<Effect>, who: Option<i32>) {
        for e in out {
            match e {
                Effect::Fx(p, name) => self.farm_fx(p, name),
                Effect::Egg(egg) => self.around(egg.at.x, egg.at.z, None, FromServer::Egg { at: egg.at, speed: egg.speed }),
                Effect::Spend { slot, give } => {
                    if let Some(id) = who {
                        self.spend(id, slot, give);
                    }
                }
                Effect::Drop(p, st) => self.drop_at(p, &[st]),
                Effect::Dung { at, speed } => self.dung(at, speed),
                Effect::Dirty => self.dirty(),
            }
        }
    }
}

/// На одну штуку меньше
fn less(st: Option<Stack>) -> Option<Stack> {
    st.filter(|s| s.n > 1).map(|s| Stack { n: s.n - 1, ..s })
}
