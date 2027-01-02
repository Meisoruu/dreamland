//! Игровой сервер: хранит мир, проверяет действия игроков, двигает животных, врагов и воду, рассылает обновления.
//!
//! Здесь нет ни сети, ни потоков, ни диска: кто-то снаружи ([`crate::host`]) приносит сообщения и настоящее время, а
//! забирает [`Out`] — что кому отправить. Поэтому одиночная игра, сервер для друзей и проверки живут одним кодом.
//!
//! Порядок действий и обращений к случайным числам — часть правил: по нему сверяется запись прежней игры.

mod blocks;
mod chat;
mod farm;
mod fights;
mod homes;
mod items;
mod login;
mod moves;
mod needs;
mod poop;
mod saplings;
mod session;
mod snow;

use std::collections::BTreeMap;

use dreamland_core::blocks::saplings::is_sapling;
use dreamland_core::blocks::shapes::{Aabb, Blocks, World, intersects};
use dreamland_core::blocks::{Id, tables};
use dreamland_core::config::{CHUNK, HEIGHT, TICK_RATE, WORLD_LIMIT};
use dreamland_core::hash::FastMap;
use dreamland_core::items::{Item, Stack, drops};
use dreamland_core::math::{Mulberry32, Point, cents, floor};
use dreamland_core::protocol::Cell;
use dreamland_core::protocol::from_client::FromClient;
use dreamland_core::protocol::from_server::{FromServer, Moved, Online};
use dreamland_core::sky::clouds::{Weather, world_clock};
use dreamland_core::survival::{SURVIVAL, Survival};
use serde_json::Value;

use crate::clock::Clock;
use crate::drops::Drops;
use crate::enemies::Enemies;
use crate::graves::Graves;
use crate::land::{self, Ground, Land, News};
use crate::sheep::Flock;
use crate::stock::Stock;
use crate::store::{Save, SaveNews, WorldStore};

pub use session::Conn;
use session::{Session, chunk_of};

/// Сколько сообщение ждёт приветствия, мс
const HELLO_TIMEOUT: f64 = 5000.0;
/// Дальше от игрока чанк считается выгруженным: изменения в нём не шлём
const CHUNK_KEEP: i32 = 24;
/// В одном сообщении о многих блоках — не больше
const BLOCKS_AT_ONCE: usize = 80;

/// Что сделать снаружи, по порядку
pub enum Out {
    Send(Vec<Conn>, FromServer),
    /// Попрощаться и закрыть: код и причина
    Close(Conn, u16, &'static str),
    /// Оборвать: на прощание там уже не ответят
    Cut(Conn),
    /// Проверить, что все на связи
    Ping(Vec<Conn>),
    /// Записать на диск, а ответ вернуть в [`WorldStore::saved`]
    Save(Save),
}

/// Живость подключений, мс
#[derive(Clone, Copy, Debug)]
pub struct Timing {
    /// Молчит дольше — связь потеряна
    pub idle: f64,
    pub ping: f64,
    /// Прежнее подключение молчит дольше — игрок с тем же ником займёт его место и без ключа
    pub takeover: f64,
}

pub struct Options {
    /// Одиночная игра: только хозяин в этой же программе
    pub local: bool,
    /// Пропуск хозяина для подключений по сети
    pub token: Option<String>,
    /// Режим мира, в сохранении которого режима нет
    pub creative: bool,
    /// Животные и враги появляются сами
    pub natural: bool,
    /// Коровы думают как в прежней игре: только для сверки с её записями
    pub classic: bool,
    pub cfg: Survival,
    /// Зерно случайностей: добыча, погода, поведение
    pub seed: u32,
    pub timing: Timing,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            local: false,
            token: None,
            creative: false,
            natural: true,
            classic: false,
            cfg: SURVIVAL.clone(),
            seed: crate::worlds::random_seed() as u32,
            timing: Timing { idle: 20_000.0, ping: 10_000.0, takeover: 5_000.0 },
        }
    }
}

/// Дела по расписанию; порядок — как заводила прежняя игра
#[derive(Clone, Copy, PartialEq, Debug)]
enum Chore {
    Save,
    Players,
    Time,
    Scan,
    Ping,
    Obstacles,
}

pub struct Game {
    pub land: Land,
    pub cfg: Survival,
    pub clock: Clock,
    pub random: Mulberry32,
    snowfall: snow::Snowfall,
    /// Накопилось для отправки: забирает [`Game::take_out`]
    out: Vec<Out>,
    /// Настоящее время, мс: его приносит каждый вызов
    real: f64,
    local: bool,
    token: Option<String>,
    timing: Timing,
    chores: Vec<(Chore, f64, f64)>,

    /// По номерам, то есть по порядку входа
    sessions: BTreeMap<i32, Session>,
    conns: FastMap<Conn, i32>,
    next_id: i32,
    /// Ключи возвращения и кому разрешён полёт — по нику строчными, до перезапуска
    keys: FastMap<String, String>,
    flyers: Vec<String>,

    weather: Weather,
    drops: Drops,
    graves: Graves,
    grave_tick: u32,
    flock: Flock,
    /// Накопленное время животных: они думают реже
    flock_dt: f64,
    enemies: Enemies,
    homes: homes::Homes,
    farm: farm::Farm,
    saplings: saplings::Saplings,
    stock: Stock,
    fires: needs::Fires,
    /// Какашки в воздухе
    poops: Vec<crate::poop::Lump>,
}

impl Game {
    pub fn new(mut world: WorldStore, options: Options, real: f64) -> Self {
        world.creative.get_or_insert(options.creative);
        world.pvp.get_or_insert(true);
        world.thirst.get_or_insert(true);
        let saved = |key: &str| world.level.get(key).cloned().unwrap_or(Value::Null);
        let saplings_saved = saved("saplings");
        let (graves_saved, flock_saved, home_saved, farm_saved, bones_saved) =
            (saved("graves"), saved("sheep"), saved("home"), saved("farm"), saved("bones"));
        let (mut drops, mut graves) = (Drops::default(), Graves::default());
        graves.load(&mut drops, 0.0, &graves_saved);
        let mut flock = Flock::new(world.seed());
        (flock.natural, flock.classic) = (options.natural, options.classic);
        flock.load(&flock_saved);
        let mut enemies = Enemies::new(world.difficulty);
        enemies.bones.load(&bones_saved);
        let mut game = Self {
            homes: homes::Homes::load(&home_saved, &world),
            farm: farm::Farm::load(&farm_saved),
            saplings: saplings::Saplings::load(&saplings_saved),
            weather: Weather::new(world.seed()),
            land: Land::new(world),
            cfg: options.cfg,
            clock: Clock::new(real),
            random: Mulberry32::new(options.seed),
            snowfall: snow::Snowfall::new(options.seed),
            out: Vec::new(),
            real,
            local: options.local,
            token: options.token,
            timing: options.timing,
            chores: Vec::new(),
            sessions: BTreeMap::new(),
            conns: FastMap::default(),
            next_id: 1,
            keys: FastMap::default(),
            flyers: Vec::new(),
            drops,
            graves,
            grave_tick: 0,
            flock,
            flock_dt: 0.0,
            enemies,
            stock: Stock::default(),
            fires: needs::Fires::default(),
            poops: Vec::new(),
        };
        game.chore(Chore::Save, 30_000.0);
        if !game.local {
            game.chore(Chore::Players, 2000.0);
        }
        game.chore(Chore::Time, 10_000.0);
        game.chore(Chore::Scan, 5000.0);
        if !game.local {
            game.chore(Chore::Ping, options.timing.ping);
        }
        // Карта построек для облаков — пачкой: облака отзываются на стройку плавно, задержка незаметна
        game.chore(Chore::Obstacles, 250.0);
        game
    }

    fn chore(&mut self, chore: Chore, every: f64) {
        self.chores.push((chore, every, self.real + every));
    }

    pub fn take_out(&mut self) -> Vec<Out> {
        std::mem::take(&mut self.out)
    }

    pub fn world(&self) -> &WorldStore {
        &self.land.world
    }

    pub fn paused(&self) -> bool {
        self.clock.paused()
    }

    /// Игроков в мире
    pub fn players(&self) -> usize {
        self.sessions.values().filter(|s| s.joined).count()
    }

    /// Одиночную игру открыли для других: мир идёт дальше, хозяин остаётся хозяином
    pub fn open_lan(&mut self, real: f64) -> bool {
        self.real = real;
        let Some(host) = self.sessions.values().find(|s| s.local && s.joined).map(|s| s.id) else { return false };
        if self.local {
            self.pause(host, false);
            self.local = false;
            self.chore(Chore::Players, 2000.0);
            self.chore(Chore::Ping, self.timing.ping);
        }
        true
    }

    /// Доступ закрыт: гости выходят, а мир снова только хозяина
    pub fn close_lan(&mut self, real: f64) {
        self.real = real;
        if self.local {
            return;
        }
        self.local = true;
        self.chores.retain(|c| !matches!(c.0, Chore::Players | Chore::Ping));
        let guests: Vec<(i32, Conn)> = self.sessions.values().filter(|s| !s.local).map(|s| (s.id, s.conn)).collect();
        for (id, conn) in guests {
            self.reject(id, "kicked", "Хозяин закрыл доступ к миру.");
            self.disconnect(conn, real);
        }
        self.do_chore(Chore::Players); // в списке у хозяина остался он один
    }

    // --- Подключения ---

    pub fn connect(&mut self, conn: Conn, local: bool, real: f64) {
        self.real = real;
        let id = self.next_id;
        self.next_id += 1;
        let mut s = Session::new(id, conn, local, real, &self.cfg);
        if !local {
            s.hello_by = real + HELLO_TIMEOUT;
        }
        self.sessions.insert(id, s);
        self.conns.insert(conn, id);
    }

    /// Подключение закрылось
    pub fn disconnect(&mut self, conn: Conn, real: f64) {
        self.real = real;
        let Some(id) = self.conns.remove(&conn) else { return };
        let Some(s) = self.sessions.get_mut(&id).filter(|s| s.conn == conn) else { return };
        s.open = false;
        if !s.joined {
            self.sessions.remove(&id);
            return;
        }
        // Прежняя игра убирала игрока из списка раньше, чем закрывала его сундук: сам он об этом уже не узнает
        s.joined = false;
        self.leave_home(id);
        self.remember(id);
        let Some(s) = self.sessions.remove(&id) else { return };
        self.broadcast(None, FromServer::Leave(i64::from(id)));
        if !s.local {
            let why = s.why.map_or(String::new(), |w| format!(" ({w})"));
            self.announce(format!("{} вышел{why}", s.nick));
        }
    }

    /// Вошёл в мир
    pub fn is_in(&self, conn: Conn) -> bool {
        self.conns.get(&conn).is_some_and(|id| self.sessions[id].joined)
    }

    /// Слишком много сообщений
    pub fn flood(&mut self, conn: Conn, real: f64) {
        self.real = real;
        if let Some(&id) = self.conns.get(&conn) {
            self.reject(id, "flood", "Слишком много сообщений.");
        }
    }

    /// Пришло хоть что-то, пусть и непонятное: связь есть
    pub fn heard(&mut self, conn: Conn, real: f64) {
        if let Some(s) = self.conns.get(&conn).and_then(|id| self.sessions.get_mut(id)) {
            s.seen = real;
        }
    }

    pub fn receive(&mut self, conn: Conn, m: FromClient, real: f64) {
        self.real = real;
        self.heard(conn, real);
        let Some(&id) = self.conns.get(&conn) else { return };
        let s = &self.sessions[&id];
        if !s.open {
            return;
        }
        if !s.joined {
            if let FromClient::Hello(hello) = m {
                self.hello(id, hello);
            }
            return;
        }
        if let FromClient::Difficulty(d) = m {
            return self.set_difficulty(id, d);
        }
        if s.local && self.paused() && !matches!(m, FromClient::Pause(_)) {
            return;
        }
        use FromClient as C;
        let busy = matches!(
            m,
            C::Set(_)
                | C::Dig(_)
                | C::Attack { .. }
                | C::Move(_)
                | C::Use { .. }
                | C::UseStart(_)
                | C::HitSheep { .. }
                | C::HitEnemy { .. }
                | C::Shear { .. }
        );
        if s.asleep && busy {
            return;
        }
        match m {
            C::Hello(_) | C::Difficulty(_) => {}
            C::Farm { slot, op } => self.farm_action(id, slot, op),
            C::Home(cell) => self.use_home(id, cell),
            C::Wake => self.wake(id),
            C::ChestMove { token, seq, slot, click } => self.chest_move(id, token, seq, slot, click),
            C::ChestClose => self.close_box(id),
            C::Shear { id: sheep, slot } => self.hit_sheep(id, sheep, slot, true),
            C::HitSheep { id: sheep, slot } => self.hit_sheep(id, sheep, slot, false),
            C::Pause(on) => self.pause(id, on),
            C::CaveVisit(cell) => self.visit_cave(id, cell),
            C::Swing(slot) => self.swing(id, slot),
            C::Move(m) => self.move_player(id, m),
            C::Skin(data) => self.set_skin(id, data),
            C::Chunks(list) => self.ask_chunks(id, &list),
            C::Set(m) => self.set_block(id, m),
            C::Chat(text) => self.chat(id, &text),
            C::Ping { t, rtt } => self.pong(id, t, rtt),
            C::Kick(nick) => self.kick(id, &nick),
            C::Respawn { by } => self.die(id, by),
            C::Attack { id: other, slot } => self.attack(id, other, slot),
            C::HitEnemy { id: enemy, slot } => self.hit_enemy(id, enemy, slot),
            C::EnemyDebug { open, aggressive, spawn } => self.enemy_debug(id, open, aggressive, spawn),
            C::Dig(cell) => self.dig(id, cell),
            C::Inv { seq, op } => self.inventory(id, seq, op),
            C::UseStart(start) => self.start_drinking(id, start),
            C::UseStop => self.who_mut(id).drinking = None,
            C::Use { seq, act, slot, cell } => self.use_item(id, seq, act, slot, cell),
            C::Hp { v, rev } => self.hear_hp(id, v, rev),
        }
    }

    fn pong(&mut self, id: i32, t: Option<f64>, rtt: Option<i32>) {
        if self.who(id).local {
            return;
        }
        if let Some(t) = t {
            self.send(id, FromServer::Pong(t));
        }
        if let Some(rtt) = rtt {
            self.who_mut(id).ping = rtt.clamp(0, 9999);
        }
    }

    // --- Отправка ---

    fn who(&self, id: i32) -> &Session {
        &self.sessions[&id]
    }

    fn who_mut(&mut self, id: i32) -> &mut Session {
        self.sessions.get_mut(&id).expect("игрок есть в списке")
    }

    fn joined(&self) -> Vec<i32> {
        self.sessions.values().filter(|s| s.joined).map(|s| s.id).collect()
    }

    fn send(&mut self, id: i32, m: FromServer) {
        if let Some(s) = self.sessions.get(&id).filter(|s| s.open) {
            self.out.push(Out::Send(vec![s.conn], m));
        }
    }

    fn send_if(&mut self, m: FromServer, wanted: impl Fn(&Session) -> bool) {
        let to: Vec<Conn> = self.sessions.values().filter(|s| s.joined && s.open && wanted(s)).map(|s| s.conn).collect();
        if !to.is_empty() {
            self.out.push(Out::Send(to, m));
        }
    }

    /// Всем, кроме одного
    fn broadcast(&mut self, except: Option<i32>, m: FromServer) {
        self.send_if(m, |s| Some(s.id) != except);
    }

    /// Тем, у кого загружен чанк точки: остальные узнают, когда попросят чанк
    fn around(&mut self, x: f64, z: f64, except: Option<i32>, m: FromServer) {
        self.send_if(m, |s| Some(s.id) != except && s.has_chunk(x, z));
    }

    fn around_cell(&mut self, [x, _, z]: Cell, m: FromServer) {
        self.around(f64::from(x), f64::from(z), None, m);
    }

    /// Сообщение игры одному
    fn say(&mut self, id: i32, text: impl Into<String>) {
        self.send(id, FromServer::Chat { id: None, nick: None, text: text.into() });
    }

    /// Сообщение игры всем
    fn announce(&mut self, text: impl Into<String>) {
        self.broadcast(None, FromServer::Chat { id: None, nick: None, text: text.into() });
    }

    /// Отказать с понятной причиной и закрыть
    fn reject(&mut self, id: i32, code: &'static str, message: impl Into<String>) {
        self.send(id, FromServer::Error { code: code.into(), message: message.into() });
        self.close(id, 4000, code);
    }

    fn close(&mut self, id: i32, code: u16, reason: &'static str) {
        if let Some(s) = self.sessions.get_mut(&id).filter(|s| s.open) {
            s.open = false;
            self.out.push(Out::Close(s.conn, code, reason));
        }
    }

    // --- Мир ---

    fn survival(&self) -> bool {
        self.land.world.creative != Some(true)
    }

    fn dirty(&mut self) {
        self.land.world.level_dirty = true;
    }

    fn now(&self) -> f64 {
        self.clock.now()
    }

    /// Время мира без скачка через полночь: по нему идут облака и животные
    fn world_time(&self) -> f64 {
        world_clock(self.land.world.day, self.land.world.time)
    }

    fn block(&self, [x, y, z]: Cell) -> Id {
        self.land.world.get(x, y, z)
    }

    fn put(&mut self, [x, y, z]: Cell, id: Id) -> bool {
        self.set(x, y, z, id)
    }

    fn put_many(&mut self, list: &[(Cell, Id)]) -> bool {
        let list: Vec<_> = list.iter().map(|&([x, y, z], id)| (x, y, z, id)).collect();
        self.set_many(&list)
    }

    /// Показать блок игрокам и проверить, не осыплется ли что рядом
    fn publish(&mut self, cell @ [x, y, z]: Cell, id: Id) {
        self.around_cell(cell, FromServer::Block(cell, id));
        land::notify(self, x, y, z);
    }

    /// Что выпадает из блока
    fn loot(&mut self, id: Id, tool: Option<Item>) -> Vec<Stack> {
        let mut out = drops(id, tool, &mut self.random);
        if self.land.old_rules {
            out.retain(|s| s.item.block().is_none_or(|b| !is_sapling(b)));
        }
        out
    }

    /// Поменять блок и показать
    fn change(&mut self, cell: Cell, id: Id) -> bool {
        let ok = soft(cell) && self.put(cell, id);
        if ok {
            self.publish(cell, id);
        }
        ok
    }

    /// Свободен ли хитбокс игрока высотой h с ногами в точке
    fn free(&self, p: Point, h: f64) -> bool {
        let w = &self.land.world;
        let solid = |x: i32, y: i32, z: i32, b: Option<&Aabb>| intersects(w.get(x, y, z), x, y, z, b);
        dreamland_core::physics::box_free(&solid, p.x, p.y, p.z, h)
    }

    // --- Ход времени ---

    pub fn step(&mut self, real: f64) {
        self.real = real;
        let dt = self.clock.step(real);
        if !self.paused() {
            self.tick(dt);
        }
        for i in 0..self.chores.len() {
            let (chore, every, due) = self.chores[i];
            if real >= due {
                self.chores[i].2 = if due + every > real { due + every } else { real + every };
                self.do_chore(chore);
            }
        }
        let late: Vec<i32> = self.sessions.values().filter(|s| !s.joined && real >= s.hello_by).map(|s| s.id).collect();
        for id in late {
            self.reject(id, "timeout", "Нет приветствия от клиента.");
        }
    }

    fn do_chore(&mut self, chore: Chore) {
        match chore {
            Chore::Save => {
                for id in self.joined() {
                    self.remember(id);
                }
                self.dirty(); // время мира — в каждое сохранение: облака после сбоя пойдут без скачка
                self.save();
            }
            Chore::Players => {
                let one =
                    |s: &Session| Online { id: i64::from(s.id), nick: s.nick.clone(), ping: i64::from(s.ping), host: s.host };
                let list = self.sessions.values().filter(|s| s.joined).map(one).collect();
                self.broadcast(None, FromServer::Players(list));
            }
            Chore::Time => self.send_time(),
            Chore::Scan => {
                for id in self.joined() {
                    self.scan_around(id);
                    let s = self.who_mut(id);
                    let (cx, cz) = chunk_of(s.at.x, s.at.z);
                    s.loaded.retain(|c| (c.0 - cx).abs().max((c.1 - cz).abs()) <= CHUNK_KEEP);
                }
            }
            Chore::Ping => {
                let open: Vec<Conn> = self.sessions.values().filter(|s| s.open && !s.local).map(|s| s.conn).collect();
                if !open.is_empty() {
                    self.out.push(Out::Ping(open));
                }
            }
            Chore::Obstacles => self.send_obstacles(),
        }
    }

    fn send_time(&mut self) {
        let w = &self.land.world;
        let m = FromServer::Time { t: w.time, day: Some(w.day) };
        self.broadcast(None, m);
    }

    /// Искать кактусы рядом с игроком, чтобы они росли
    fn scan_around(&mut self, id: i32) {
        let (cx, cz) = chunk_of(self.who(id).at.x, self.who(id).at.z);
        let now = self.now();
        for dz in -2..=2 {
            for dx in -2..=2 {
                land::scan(self, cx + dx, cz + dz, now);
            }
        }
    }

    fn send_obstacles(&mut self) {
        let cells = self.land.obstacles.take_dirty();
        if cells.is_empty() {
            return;
        }
        let per = CHUNK as i32 / 4;
        for id in self.joined() {
            let s = self.who(id);
            let mine: Vec<[i32; 3]> =
                cells.iter().filter(|c| s.loaded.contains(&(c[0].div_euclid(per), c[1].div_euclid(per)))).copied().collect();
            if !mine.is_empty() {
                self.send(id, FromServer::Obst(mine));
            }
        }
    }

    fn tick(&mut self, dt: f64) {
        let now = self.now();
        let before = self.world_time();
        self.land.world.advance_time(dt);
        self.tick_homes(dt);
        let passed = dt.max(self.world_time() - before); // во сне время мира бежит быстрее
        self.tick_farm(dt, passed);
        self.tick_saplings();
        for s in self.sessions.values_mut() {
            if !s.local && s.joined && s.why.is_none() && self.real - s.seen > self.timing.idle {
                s.why = Some("нет связи");
                s.open = false;
                self.out.push(Out::Cut(s.conn));
            }
        }
        for id in self.joined() {
            if self.who(id).respawn_at.is_some_and(|at| at <= now) {
                self.respawn(id);
            }
        }
        land::tick(self, now, dt);
        self.tick_drops(dt);
        self.tick_needs(dt);
        self.tick_poops(dt);
        self.flock_dt += dt;
        if self.flock_dt >= 0.1 {
            let dt = std::mem::take(&mut self.flock_dt);
            self.tick_flock(dt);
        }
        self.tick_enemies(dt);
        for id in self.joined() {
            if !self.who(id).queue.is_empty() {
                self.serve_chunks(id);
            }
        }
        self.show_players();
    }

    /// Что в руке и на теле, кто куда передвинулся
    fn show_players(&mut self) {
        let mut moved = Vec::new();
        for id in self.joined() {
            let s = self.who_mut(id);
            let item = s.in_hand();
            let changed = s.shown_item != Some(item);
            s.shown_item = Some(item);
            if changed {
                self.broadcast(Some(id), FromServer::Equip { id: i64::from(id), item });
            }
            let s = self.who_mut(id);
            let list = s.inv.worn();
            let changed = s.shown_worn != Some(list);
            s.shown_worn = Some(list);
            if changed {
                self.broadcast(Some(id), FromServer::Worn { id: i64::from(id), list });
            }
            let s = self.who_mut(id);
            if std::mem::take(&mut s.moved) {
                moved.push(Moved {
                    id: i64::from(id),
                    at: rounded(s.at),
                    yaw: cents(s.yaw),
                    pitch: cents(s.pitch),
                    pose: if s.crouch { 1.0 } else { s.climb },
                });
            }
        }
        if !moved.is_empty() {
            self.broadcast(None, FromServer::Pos(moved));
        }
    }

    // --- Сохранение ---

    fn save(&mut self) {
        self.fill_level();
        if let Some(save) = self.land.world.begin_save() {
            self.out.push(Out::Save(save));
        }
    }

    /// Животные, дом, ферма, места гибели, скелеты — в запись мира
    fn fill_level(&mut self) {
        let parts = [
            ("sheep", self.flock.save()),
            ("home", self.homes.save()),
            ("farm", self.farm.save()),
            ("graves", self.graves.save(&self.drops)),
            ("bones", self.enemies.bones.save()),
            ("saplings", self.saplings.save()),
            ("woods", self.land.grown.save()),
        ];
        self.land.world.level.extend(parts.map(|(key, v)| (key.to_owned(), v)));
    }

    /// Записать здесь и сейчас: сбой, выключение компьютера
    pub fn save_now(&mut self) -> SaveNews {
        for id in self.joined() {
            self.remember(id);
        }
        self.dirty();
        self.fill_level();
        self.land.world.save_now()
    }

    /// Мир закрывается: запомнить всех, попрощаться, досыпать листву. Записать его — дело [`Self::save_now`]
    pub fn goodbye(&mut self) {
        for id in self.joined() {
            self.remember(id);
            self.who_mut(id).joined = false;
        }
        for id in self.sessions.keys().copied().collect::<Vec<_>>() {
            self.close(id, 1001, "server stopped");
        }
        land::finish(self);
    }
}

/// Клетка, которую можно менять: самый низ мира нельзя
fn soft([x, y, z]: Cell) -> bool {
    x.abs() <= WORLD_LIMIT && z.abs() <= WORLD_LIMIT && (1..HEIGHT as i32).contains(&y)
}

fn up([x, y, z]: Cell) -> Cell {
    [x, y + 1, z]
}

fn down([x, y, z]: Cell) -> Cell {
    [x, y - 1, z]
}

fn cell_of(p: Point) -> Cell {
    [floor(p.x), floor(p.y), floor(p.z)]
}

fn rounded(p: Point) -> Point {
    Point::new(cents(p.x), cents(p.y), cents(p.z))
}

/// Клетка в сохранении — «x,y,z»
fn cell_key([x, y, z]: Cell) -> String {
    format!("{x},{y},{z}")
}

fn parse_cell(key: &str) -> Option<Cell> {
    let mut parts = key.split(',').map(|p| p.parse().ok());
    let cell = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(cell)
}

impl Blocks for Game {
    fn get(&self, x: i32, y: i32, z: i32) -> Id {
        self.land.world.get(x, y, z)
    }
    fn loaded(&self, x: i32, y: i32, z: i32) -> Option<Id> {
        self.land.world.loaded(x, y, z)
    }
    fn is_chunk_loaded(&self, cx: i32, cz: i32) -> bool {
        self.land.world.is_chunk_loaded(cx, cz)
    }
}

impl Game {
    /// Каждое изменение блока проходит здесь. Об одном изменении узнают все по очереди, и каждый может тут же
    /// поменять что-то ещё: порядок — часть правил
    fn write(&mut self, at @ (x, y, z): (i32, i32, i32), id: Id, simulation: bool) -> bool {
        let Some(was) = self.land.replace(at, id, simulation) else { return false };
        if was != id {
            self.farm_changed([x, y, z], was, id);
            self.sapling_changed([x, y, z], was, id);
            self.home_changed([x, y, z], was, id);
            self.fire_changed([x, y, z], was, id);
            self.land.changed(at, was, id);
            self.check_snow([x, y, z], was, id);
        }
        true
    }
}

impl World for Game {
    fn set(&mut self, x: i32, y: i32, z: i32, id: Id) -> bool {
        self.write((x, y, z), id, false)
    }
    fn simulate(&mut self, x: i32, y: i32, z: i32, id: Id) -> bool {
        self.write((x, y, z), id, true)
    }
    fn set_many(&mut self, list: &[(i32, i32, i32, Id)]) -> bool {
        let fits = self.land.world.fits(list);
        if fits {
            for (x, y, z, id) in self.land.world.in_order(list) {
                self.set(x, y, z, id);
            }
        }
        fits
    }
    fn changed(&self, x: i32, y: i32, z: i32) -> bool {
        self.land.world.changed(x, y, z)
    }
}

impl Ground for Game {
    fn land(&self) -> &Land {
        &self.land
    }
    fn land_mut(&mut self) -> &mut Land {
        &mut self.land
    }
    fn random(&mut self) -> &mut Mulberry32 {
        &mut self.random
    }
    fn tell(&mut self, news: News) {
        match news {
            News::Block((x, y, z), id) => self.around_cell([x, y, z], FromServer::Block([x, y, z], id)),
            News::Blocks(list) => {
                for id in self.joined() {
                    let s = self.who(id);
                    let seen = |c: &(i32, i32, i32)| s.has_chunk(f64::from(c.0), f64::from(c.2));
                    let mine: Vec<(Cell, Id)> =
                        list.iter().filter(|(c, _)| seen(c)).map(|&((x, y, z), id)| ([x, y, z], id)).collect();
                    for part in mine.chunks(BLOCKS_AT_ONCE) {
                        self.send(id, FromServer::Blocks(part.to_vec()));
                    }
                }
            }
            News::Fall { from: (x, y, z), to, id, left } => {
                self.around_cell([x, y, z], FromServer::Fall { at: [x, y, z], to, id, origin: left });
            }
            News::Broken((x, y, z), id) => {
                if self.survival() {
                    let stacks = self.loot(id, None);
                    self.drop_at([x, y, z], &stacks);
                }
            }
        }
    }
}

/// Мир для хозяйства: изменённый блок тут же видят игроки
struct Shown<'a>(&'a mut Game);

impl Blocks for Shown<'_> {
    fn get(&self, x: i32, y: i32, z: i32) -> Id {
        self.0.get(x, y, z)
    }
    fn loaded(&self, x: i32, y: i32, z: i32) -> Option<Id> {
        self.0.loaded(x, y, z)
    }
}

impl World for Shown<'_> {
    fn set(&mut self, x: i32, y: i32, z: i32, id: Id) -> bool {
        self.0.change([x, y, z], id)
    }
    fn set_many(&mut self, list: &[(i32, i32, i32, Id)]) -> bool {
        self.0.set_many(list)
    }
    fn changed(&self, x: i32, y: i32, z: i32) -> bool {
        self.0.changed(x, y, z)
    }
}

/// Один предмет
fn one(name: &str) -> Stack {
    Stack::of(name, 1)
}

fn block_item(id: Id) -> Option<Item> {
    Item::find(&tables().blocks[id as usize].name)
}

/// Шагов в секунду — для дел «раз в секунду»
const TICKS: u32 = TICK_RATE as u32;
