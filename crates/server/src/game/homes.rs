//! Дом: сундуки, бочки и печи, двери, кровати и сон, заборы, ступени, плиты и факелы.

use dreamland_core::blocks::home::{DIR, Home, variant};
use dreamland_core::blocks::shapes::{Blocks, intersects};
use dreamland_core::blocks::{
    AIR, CACTUS, FURNACE, Id, PLANKS, SPRING_WATER, STONE, WATER, WATER_FLOW_1, full, is_water, tables,
};
use dreamland_core::config::{DAY_LENGTH, HEIGHT, PLAYER_HALF_W as W, REACH, body_height};
use dreamland_core::items::inventory::{Button, clean_stack, named_stack};
use dreamland_core::items::{Item, Stack};
use dreamland_core::math::{Point, round};
use dreamland_core::protocol::Cell;
use dreamland_core::protocol::from_client::Set;
use dreamland_core::protocol::from_server::FromServer;
use indexmap::{IndexMap, IndexSet};
use serde_json::{Map, Value, json};

use super::session::{Opened, Session};
use super::{Game, cell_key, down, one, parse_cell, soft, up};
use crate::store::WorldStore;

/// Ячеек в сундуке, бочке и печи
const CHEST: usize = 27;
const BARREL: usize = 18;
const STOVE: usize = 3;

type Slots = Vec<Option<Stack>>;

#[derive(Default)]
pub struct Homes {
    pub boxes: IndexMap<Cell, Slots>,
    /// Сундуки шахт, которые уже открывали
    looted: IndexSet<Cell>,
    /// Рядом что-то изменилось: проверить опору и вид
    dirty: IndexSet<Cell>,
    serial: i64,
    /// Все спят: во сколько раз быстрее идёт время; 0 — как обычно
    fast: f64,
}

fn home(id: Id) -> Option<&'static Home> {
    tables().home[id as usize].as_ref()
}

fn is(id: Id, item: &str) -> bool {
    home(id).is_some_and(|h| h.item == item)
}

/// Сколько ячеек внутри; 0 — не хранилище
fn room(id: Id) -> usize {
    if is(id, "chest") {
        CHEST
    } else if tables().farm[id as usize].as_ref().is_some_and(|f| f.item == "barrel") {
        BARREL
    } else if id == FURNACE {
        STOVE
    } else {
        0
    }
}

/// Держит дверь, факел и забор
fn support(id: Id) -> bool {
    id != CACTUS && (full(id) || home(id).is_some_and(|h| h.up))
}

fn empty(id: Id) -> bool {
    id == AIR || is_water(id)
}

fn shift([x, y, z]: Cell, d: u8, k: i32) -> Cell {
    let [dx, dz] = DIR[d as usize];
    [x + dx * k, y, z + dz * k]
}

/// Вторая половина двери, кровати или ковра
fn other_half(p: Cell, h: &Home) -> Cell {
    match h.item {
        "door" if h.upper => down(p),
        "door" => up(p),
        _ if h.rug && h.wall => {
            if h.head {
                down(p)
            } else {
                up(p)
            }
        }
        _ => shift(p, h.d, if h.head { -1 } else { 1 }),
    }
}

/// Занимает две клетки
fn double(h: &Home) -> bool {
    h.rug || h.item == "door" || h.item == "bed"
}

/// Куда смотрит игрок: одна из четырёх сторон
fn facing(yaw: f64) -> u8 {
    ((round(-yaw / (std::f64::consts::PI / 2.0)) as i32 + 8) % 4) as u8
}

fn near(s: &Session, p: Cell) -> bool {
    s.eye_to(p) <= REACH + 1.0
}

impl Homes {
    pub fn load(saved: &Value, w: &WorldStore) -> Self {
        let cells = |v: &Value| v.as_str().and_then(parse_cell);
        let mut out = Self {
            looted: saved["looted"].as_array().map_or_else(IndexSet::new, |a| a.iter().filter_map(cells).collect()),
            ..Self::default()
        };
        for (key, list) in saved["boxes"].as_object().into_iter().flatten() {
            let Some(p) = parse_cell(key).filter(|&p| soft(p) && list.is_array()) else { continue };
            let size = room(w.get(p[0], p[1], p[2]));
            if size > 0 {
                out.boxes.insert(p, (0..size).map(|i| list.get(i).and_then(clean_stack)).collect());
            }
        }
        out
    }

    pub fn save(&self) -> Value {
        let full = self.boxes.iter().filter(|(_, b)| b.iter().any(Option::is_some));
        let boxes: Map<String, Value> = full.map(|(&p, b)| (cell_key(p), b.iter().map(|&s| named_stack(s)).collect())).collect();
        json!({ "looted": self.looted.iter().map(|&p| cell_key(p)).collect::<Vec<_>>(), "boxes": boxes })
    }
}

impl Game {
    fn home_at(&self, p: Cell) -> Option<&'static Home> {
        home(self.block(p))
    }

    fn home_fx(&mut self, p: Cell, name: &'static str) {
        self.around_cell(p, FromServer::HomeFx(p, name));
    }

    pub(super) fn home_changed(&mut self, p: Cell, was: Id, id: Id) {
        let (old, new) = (home(was), home(id));
        if room(was) > 0 && was != id {
            for s in self.viewers(p) {
                self.close_box(s);
            }
            self.find_treasure(p);
            let stacks: Vec<Stack> = self.homes.boxes.shift_remove(&p).into_iter().flatten().flatten().collect();
            self.drop_at(p, &stacks);
            self.dirty();
        }
        if let Some(old) = old.filter(|h| h.item == "bed" && !is(id, "bed")) {
            let head = if old.head { p } else { other_half(p, old) };
            for s in self.joined() {
                if self.who(s).bed == Some(head) {
                    self.who_mut(s).bed = None;
                    self.wake(s);
                }
            }
            for saved in self.land.world.players.values_mut().filter(|s| s.bed == Some(head)) {
                saved.bed = None;
            }
            self.dirty();
        }
        if old.is_some_and(|h| h.torch) && is_water(id) {
            self.drop_at(p, &[one("torch")]);
        }
        if new.is_some_and(|h| h.stairs || h.item == "fence") {
            self.homes.dirty.insert(p);
        }
        if old.is_none() && new.is_none() && support(was) == support(id) {
            return;
        }
        self.homes.dirty.extend((0..4).map(|d| shift(p, d, 1)).chain([up(p)]));
    }

    /// Проверить изменившееся: заборы и ступени меняют вид, факелы и двери без опоры падают
    pub(super) fn settle_homes(&mut self) {
        for p in std::mem::take(&mut self.homes.dirty) {
            if !soft(p) {
                continue;
            }
            let block = self.block(p);
            let Some(h) = home(block) else { continue };
            let mut id = block;
            if h.item == "fence" {
                let joins = |d: &u8| {
                    let near = self.block(shift(p, *d, 1));
                    support(near) || is(near, "fence") || is(near, "gate")
                };
                let mask = (0..4).filter(joins).fold(0, |m, d| m | 1 << d);
                id = variant("fence", 0, mask).unwrap_or(block);
            } else if h.stairs {
                id = variant(h.item, h.d, u8::from(h.up) + 2 * self.corner(p, h)).unwrap_or(block);
            } else if h.torch {
                let base = if h.wall { shift(p, h.d, 1) } else { down(p) };
                if !support(self.block(base)) {
                    id = AIR;
                }
            } else if double(h) && !h.upper && !support(self.block(if h.rug && h.wall { shift(p, h.d, 1) } else { down(p) })) {
                if self.break_home(p, block, AIR) {
                    self.drop_at(p, &[one(h.item)]);
                }
                continue;
            }
            if id != block && self.put(p, id) {
                self.publish(p, id);
                if id == AIR {
                    self.drop_at(p, &[one(h.item)]);
                }
            }
        }
    }

    /// Угол, которым ступени сходятся с соседними; 0 — прямые
    fn corner(&self, p: Cell, h: &Home) -> u8 {
        for side in [1, -1] {
            let Some(n) = self.home_at(shift(p, h.d, side)).filter(|n| n.stairs) else { continue };
            if n.up != h.up || n.d % 2 == h.d % 2 {
                continue;
            }
            let guard = self.home_at(shift(p, n.d, -side));
            if guard.is_some_and(|g| g.stairs && g.d == h.d && g.up == h.up) {
                continue;
            }
            return if side > 0 { 1 } else { 3 } + u8::from(n.d == (h.d + 1) % 4);
        }
        0
    }

    /// Сломать: дверь и кровать — вместе со второй половиной
    pub(super) fn break_home(&mut self, p: Cell, id: Id, result: Id) -> bool {
        let Some(h) = home(id) else { return false };
        let mut list = vec![(p, result)];
        if double(h) {
            let n = other_half(p, h);
            let mine = |o: &&Home| o.item == h.item && o.d == h.d && o.wall == h.wall && other_half(n, o) == p;
            if self.home_at(n).filter(mine).is_some() {
                list.push((n, if is_water(self.block(up(n))) { WATER_FLOW_1 } else { AIR }));
            }
        }
        match h.wet {
            0 => {}
            2 => list[0].1 = SPRING_WATER,
            _ => list[0].1 = WATER,
        }
        let ok = self.put_many(&list);
        if ok {
            for (cell, id) in list {
                self.publish(cell, id);
            }
        }
        ok
    }

    /// Мешает ли кто-то из игроков блоку
    pub(super) fn in_the_way(&self, [x, y, z]: Cell, id: Id) -> bool {
        self.sessions.values().filter(|s| s.joined).any(|s| {
            let body = [s.at.x - W, s.at.y, s.at.z - W, s.at.x + W, s.at.y + body_height(s.crouch), s.at.z + W];
            intersects(id, x, y, z, Some(&body))
        })
    }

    pub(super) fn place_home(&mut self, player: i32, p: Cell, id: Id, m: &Set) -> bool {
        let Some(h) = home(id) else { return false };
        let (item, cur, mut p) = (h.item, self.block(p), p);
        let mut extra: Option<(Cell, Id)> = None;
        let placed = if !empty(cur) {
            // Вторая плита в ту же клетку — целый блок
            if !h.slab || !is(cur, item) {
                return false;
            }
            Some(if item == "wood_slab" { PLANKS } else { STONE })
        } else {
            let floor = support(self.block(down(p)));
            let (mut d, mut state) = (facing(self.who(player).yaw), 0);
            if item == "door" {
                if !floor {
                    return false;
                }
                state = if self.hinge(p, d) { 2 } else { 0 };
                extra = variant(item, d, state + 1).map(|b| (up(p), b));
            } else if item == "bed" {
                let head = shift(p, d, 1);
                if !floor || !support(self.block(down(head))) {
                    return false;
                }
                extra = variant(item, d, 1).map(|b| (head, b));
            } else if h.rug {
                let free = |q: Cell| soft(q) && self.block(q) == AIR;
                let (head, back) = match m.wall {
                    Some(wall) => {
                        (d, state) = (wall, 2);
                        // Над целью занято — вешаем головой сюда, а хвостом ниже
                        if !free(up(p)) {
                            p = down(p);
                        }
                        (up(p), [shift(p, d, 1), shift(up(p), d, 1)])
                    }
                    None => (shift(p, d, 1), [down(p), down(shift(p, d, 1))]),
                };
                if !free(p) || !free(head) || !near(self.who(player), p) || !back.iter().all(|&q| support(self.block(q))) {
                    self.say(player, "Ковру нужны две свободные клетки, и обе — с опорой");
                    return false;
                }
                extra = variant(item, d, state + 1).map(|b| (head, b));
            } else if h.torch {
                if is_water(cur) {
                    return false;
                }
                let held = match m.wall {
                    Some(wall) => {
                        (d, state) = (wall, 1);
                        support(self.block(shift(p, d, 1)))
                    }
                    None => {
                        d = 0;
                        floor
                    }
                };
                if !held {
                    return false;
                }
            } else if h.stairs || h.slab {
                state = u8::from(m.up);
                if h.slab {
                    d = 0;
                    state += match cur {
                        WATER => 2,
                        SPRING_WATER => 4,
                        _ => 0,
                    };
                }
            } else if item == "fence" {
                d = 0;
            }
            variant(item, d, state)
        };
        if let Some((q, b)) = extra
            && (!soft(q) || !near(self.who(player), q) || !empty(self.block(q)) || self.in_the_way(q, b))
        {
            return false;
        }
        let Some(id) = placed.filter(|&id| !self.in_the_way(p, id)) else { return false };
        let list: Vec<(Cell, Id)> = [(p, id)].into_iter().chain(extra).collect();
        if !self.put_many(&list) {
            return false;
        }
        for (cell, id) in list {
            self.publish(cell, id);
        }
        self.settle_homes();
        true
    }

    /// С какой стороны петли у новой двери: рядом с другой дверью — створками, у стены — к стене
    fn hinge(&self, p: Cell, d: u8) -> bool {
        let r = (d + 1) % 4;
        let door = |k: i32| self.home_at(shift(p, r, k)).filter(|h| h.item == "door" && h.d == d);
        if let Some(left) = door(-1) {
            !left.right
        } else if let Some(right) = door(1) {
            !right.right
        } else {
            support(self.block(shift(p, r, 1))) && !support(self.block(shift(p, r, -1)))
        }
    }

    /// Открыть хранилище, лечь, открыть дверь
    pub(super) fn use_home(&mut self, id: i32, p: Cell) {
        let now = self.now();
        let s = self.who_mut(id);
        if !near(s, p) || s.respawn_at.is_some() || s.asleep || s.chest.is_some() || now - s.last_home < 150.0 {
            return;
        }
        s.last_home = now;
        let size = room(self.block(p));
        if size > 0 {
            return self.open_box(id, p, size);
        }
        match self.home_at(p) {
            Some(h) if h.item == "bed" => self.use_bed(id, p, h),
            Some(h) if h.item == "door" || h.item == "gate" => self.use_door(id, p, h),
            _ => {}
        }
    }

    fn open_box(&mut self, id: i32, p: Cell, size: usize) {
        if !self.lid_free(p) {
            return self.say(id, "Крышке что-то мешает");
        }
        if self.viewers(p).is_empty() {
            self.home_fx(
                p,
                if size == CHEST {
                    "open"
                } else if size == BARREL {
                    "barrel"
                } else {
                    "transfer"
                },
            );
        }
        self.find_treasure(p);
        self.homes.boxes.entry(p).or_insert_with(|| vec![None; size]);
        self.homes.serial += 1;
        let token = self.homes.serial;
        self.who_mut(id).chest = Some(Opened { at: p, token, seq: 0 });
        self.show_box(id);
    }

    fn use_bed(&mut self, id: i32, p: Cell, h: &Home) {
        let head = if h.head { p } else { other_half(p, h) };
        if !is(self.block(head), "bed") {
            return;
        }
        if self.sessions.values().any(|s| s.joined && s.asleep && s.bed == Some(head)) {
            return self.say(id, "Кровать занята");
        }
        self.who_mut(id).bed = Some(head);
        self.remember(id);
        self.say(id, "Точка возрождения сохранена");
        if self.land.world.time >= DAY_LENGTH / 2.0 {
            self.who_mut(id).asleep = true;
            self.tell_sleep();
        } else {
            self.say(id, "Спать можно ночью");
        }
    }

    fn use_door(&mut self, id: i32, p: Cell, h: &Home) {
        let at = self.who(id).at;
        let mut list = Vec::new();
        if h.item == "door" {
            let n = other_half(p, h);
            let state = h.state ^ 4;
            let pair = |o: &&Home| o.item == "door" && o.d == h.d && o.state == h.state ^ 1;
            if self.home_at(n).filter(pair).is_none() {
                return;
            }
            list.push((p, variant("door", h.d, state)));
            list.push((n, variant("door", h.d, state ^ 1)));
        } else {
            // Калитка открывается от игрока
            let [dx, dz] = DIR[h.d as usize].map(f64::from);
            let delta = (at.x - f64::from(p[0]) - 0.5) * dx + (at.z - f64::from(p[2]) - 0.5) * dz;
            let state = if h.open {
                0
            } else if delta > 0.0 {
                2
            } else {
                1
            };
            list.push((p, variant("gate", h.d, state)));
        }
        let list: Vec<(Cell, Id)> = list.into_iter().filter_map(|(c, b)| Some((c, b?))).collect();
        if list.iter().any(|&(c, b)| self.in_the_way(c, b)) || !self.put_many(&list) {
            return;
        }
        for (cell, id) in list {
            self.publish(cell, id);
        }
        self.home_fx(p, h.item);
    }

    // --- Хранилища ---

    /// Сундук шахты открывают или ломают впервые: внутри находка
    fn find_treasure(&mut self, p @ [x, y, z]: Cell) {
        let w = &self.land.world;
        if w.generator.features.version < 2 || self.homes.looted.contains(&p) || self.homes.boxes.contains_key(&p) {
            return;
        }
        let chunk = w.chunk(x >> 4, z >> 4);
        if !is(chunk.data[(y * 256 + (z & 15) * 16 + (x & 15)) as usize], "chest") {
            return;
        }
        self.homes.looted.insert(p);
        self.dirty();
        let mut slots = vec![None; CHEST];
        for (i, item, n, d) in [(1, "coal", 5, 0), (8, "torch", 4, 0), (13, "iron_ore", 2, 0), (19, "stone_pickaxe", 1, 30)] {
            slots[i] = Some(Stack { item: Item::of(item), n, d });
        }
        self.homes.boxes.insert(p, slots);
    }

    /// Ничто не мешает поднять крышку сундука
    fn lid_free(&self, p: Cell) -> bool {
        let above = self.block(up(p));
        room(self.block(p)) != CHEST || empty(above) || home(above).is_some_and(|h| h.slab && h.up)
    }

    pub(super) fn viewers(&self, p: Cell) -> Vec<i32> {
        self.sessions.values().filter(|s| s.joined && s.chest.is_some_and(|c| c.at == p)).map(|s| s.id).collect()
    }

    /// Показать игроку, что внутри
    pub(super) fn show_box(&mut self, id: i32) {
        let Some(open) = self.who(id).chest else { return };
        let (heat, progress) = self.farm.kitchens.get(&open.at).map_or((0.0, 0.0), |k| (k.heat, k.t));
        let slots = self.homes.boxes.get(&open.at).cloned().unwrap_or_default();
        self.send(id, FromServer::Chest { token: open.token, heat, progress, slots });
    }

    pub(super) fn close_box(&mut self, id: i32) {
        let Some(Opened { at, .. }) = self.who_mut(id).chest.take() else { return };
        self.send(id, FromServer::ChestClose);
        if !self.viewers(at).is_empty() {
            return;
        }
        let slots = self.homes.boxes.get(&at);
        let chest = slots.is_some_and(|s| s.len() == CHEST);
        let bare = slots.is_some_and(|s| s.iter().all(Option::is_none));
        self.home_fx(at, if chest { "close" } else { "transfer" });
        if bare {
            self.homes.boxes.shift_remove(&at);
        }
    }

    pub(super) fn chest_move(&mut self, id: i32, token: i64, seq: i64, slot: usize, click: Option<Button>) {
        let s = self.who(id);
        let Some(open) = s.chest.filter(|c| c.token == token && seq > c.seq) else { return };
        if !near(s, open.at) || !self.lid_free(open.at) || room(self.block(open.at)) == 0 {
            return self.close_box(id);
        }
        let s = self.sessions.get_mut(&id).expect("игрок есть в списке");
        s.chest = Some(Opened { seq, ..open });
        let Some(slots) = self.homes.boxes.get_mut(&open.at) else { return };
        if s.inv.chest_move(slots, slot, click) {
            self.dirty();
            self.remember(id);
            for viewer in self.viewers(open.at) {
                self.show_box(viewer);
            }
        }
        self.send_inv(id);
    }

    // --- Кровать и сон ---

    /// Где появится игрок: у своей кровати, если рядом с ней есть место, иначе в начале мира
    pub(super) fn respawn_point(&self, bed: Option<Cell>) -> Point {
        let w = &self.land.world;
        let start = Point::new(w.spawn.x, w.spawn.y, w.spawn.z);
        let Some(bed) = bed.filter(|&b| soft(b) && self.home_at(b).is_some_and(|h| h.head)) else { return start };
        for dy in [0, 1, -1] {
            for d in 0..4 {
                let [x, y, z] = shift(bed, d, 1);
                let p = [x, y + dy, z];
                if !soft(p) || p[1] + 1 >= HEIGHT as i32 || !support(self.block(down(p))) {
                    continue;
                }
                // На снегу у кровати встают сверху покрова
                let depth = dreamland_core::blocks::land::snow_depth(self.block(p));
                if (self.block(p) == AIR || depth.is_some()) && self.block(up(p)) == AIR {
                    let y = f64::from(p[1]) + f64::from(depth.unwrap_or(0)) / 8.0;
                    return Point::new(f64::from(x) + 0.5, y, f64::from(z) + 0.5);
                }
            }
        }
        start
    }

    pub(super) fn tell_sleep(&mut self) {
        let total = self.players() as i64;
        let turn = |bed: Cell| self.home_at(bed).map_or(0, |h| h.d);
        let list = self
            .sessions
            .values()
            .filter(|s| s.joined && s.asleep)
            .filter_map(|s| s.bed.map(|bed| (i64::from(s.id), bed, turn(bed))))
            .collect();
        self.broadcast(None, FromServer::Sleep { total, list });
    }

    pub(super) fn wake(&mut self, id: i32) {
        if std::mem::take(&mut self.who_mut(id).asleep) {
            self.tell_sleep();
        }
    }

    /// Игрок уходит из мира: закрыть его сундук, разбудить
    pub(super) fn leave_home(&mut self, id: i32) {
        self.close_box(id);
        self.who_mut(id).asleep = false;
        self.tell_sleep();
    }

    pub(super) fn tick_homes(&mut self, dt: f64) {
        if !self.homes.dirty.is_empty() {
            self.settle_homes();
        }
        for id in self.joined() {
            let s = self.who(id);
            if s.chest.is_some_and(|c| !near(s, c.at) || !self.lid_free(c.at)) {
                self.close_box(id);
            }
        }
        let sleeping: Vec<i32> = self.sessions.values().filter(|s| s.joined && s.asleep).map(|s| s.id).collect();
        if sleeping.is_empty() {
            self.homes.fast = 0.0;
            return;
        }
        let night = |g: &Self| g.land.world.time >= DAY_LENGTH / 2.0;
        if sleeping.len() == self.players() && night(self) {
            if self.homes.fast == 0.0 {
                self.homes.fast = (DAY_LENGTH - self.land.world.time) / 5.0;
            }
            self.land.world.advance_time(dt * self.homes.fast);
            self.send_time();
        } else {
            self.homes.fast = 0.0;
        }
        if !night(self) {
            for id in sleeping {
                self.who_mut(id).asleep = false;
            }
            self.homes.fast = 0.0;
            self.tell_sleep();
            self.send_time();
        }
    }
}
