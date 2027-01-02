//! Игра в мире: от приветствия сервера до выхода. Свои действия видны сразу и помнятся, пока сервер не ответит; его
//! слово последнее. Ни окна, ни видеокарты здесь нет: что нарисовать, читают из полей, что сыграть — из [`Cue`].

mod bag;
mod blocks;
mod effects;
mod health;
mod news;
#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};

use dreamland_core::blocks::shapes::{Blocks, lava_at, wet_at};
use dreamland_core::blocks::{CAMPFIRE_LIT, Id};
use dreamland_core::config::{CHUNK, TICK_RATE, eye_height, speed};
use dreamland_core::items::inventory::{Action, From as Whence, Inventory};
use dreamland_core::items::stations::Station;
use dreamland_core::items::using::{HpSync, Target, UseControl};
use dreamland_core::items::{Item, Stack};
use dreamland_core::math::{Mulberry32, Point, floor, round, smoothstep};
use dreamland_core::mobs::enemies::Difficulty;
use dreamland_core::physics::climb;
use dreamland_core::physics::player::{Input as Steps_, Player};
use dreamland_core::protocol::Cell;
use dreamland_core::protocol::from_client::{FromClient, Move};
use dreamland_core::protocol::from_server::{FromServer, Grave, Online, Welcome};
use dreamland_core::sky::cloud_grid::CloudGrid;
use dreamland_core::sky::clouds::{CloudField, Sky as Weather, world_clock};
use dreamland_core::sky::{Sky, campfire_flicker};
use dreamland_core::survival::air::Breath;
use dreamland_core::survival::burning::Burning;
use dreamland_core::view::{smooth_fov, sprint_fov};
use dreamland_core::world::biomes::BIOMES;
use dreamland_core::world::{Features, Rules};
use glam::{DMat4, DQuat, DVec3, DVec4, EulerRot};

use crate::binds::{Binds, Place, Press};
use crate::camera::{Camera, View};
use crate::cave::Cave;
use crate::chat::Chat;
use crate::creatures::{Foes, Herd};
use crate::drops::{Drops, Falls};
use crate::effects::Effects;
use crate::figure::{Figure, Remotes, at};
use crate::gauge::Gauge;
use crate::hand::{self, Hand, Noise};
use crate::input::{Deed, Input};
use crate::light::{self, Day, Glow, HELD_LIGHTS, HandLight, Rgb, brightest};
use crate::link::{Link, News};
use crate::particles::Kind;
use crate::season::Season;
use crate::settings::Settings;
use crate::sight::Sight;
use crate::sounds::Steps;
use crate::stranger::Stranger;
use crate::wake::WakeUp;
use crate::world::{Hit, World};

/// Глаза при приседании догоняют нужную высоту
const EYE_RATE: f64 = 30.0;
const PITCH_LIMIT: f64 = std::f64::consts::FRAC_PI_2 - 0.01;
/// Чанков вокруг, которые должны быть готовы до старта
const LOAD_RADIUS: i32 = 2;
/// Место — серверу 20 раз в секунду
const SEND_EVERY: f64 = 1.0 / TICK_RATE;
pub const MAX_HP: i32 = 20;
/// Нет ответа на возрождение — спросить ещё раз
const RESPAWN_RETRY: f64 = 5.0;
/// Ниже — край мира
const BOTTOM: f64 = -20.0;
/// Угол обзора, градусы
pub const FOV: f64 = 75.0;
/// Ячеек в панели
pub const BAR: usize = 9;
/// Дальше горящих костров и дверей не слышно и не видно
const FORGET_EVERY: f64 = 1.0;

/// Что сыграть в этом кадре
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Cue {
    /// Громкость до настроек и сторона −1…1
    Sound(&'static str, f64, f64),
    /// То же, но звучит сам мир — животное, враг, капля в пещере: громкость у «Окружения», какой бы ни был звук
    World(&'static str, f64, f64),
    /// Голос врага; последнее число — во сколько раз быстрее записи
    Beast(&'static str, f64, f64, f64),
    /// Меч крутится столько секунд; оборван
    Spin(f64),
    StopSpin,
    /// Звон в ушах при пробуждении; кончился раньше
    Ring(f64),
    StopRing,
    Music(&'static str),
    /// Пауза в своём мире: всё замолкает
    Hush(bool),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Stage {
    Loading,
    Playing,
}

/// Чем кончилась игра
#[derive(Clone, PartialEq, Debug, Default)]
pub struct End {
    pub message: Option<String>,
    /// Предложить подключиться снова
    pub retry: bool,
    /// Упал свой сервер
    pub restart: bool,
}

#[derive(Clone, Debug)]
pub struct Chest {
    pub token: i64,
    pub heat: f64,
    pub progress: f64,
    pub slots: Vec<Option<Stack>>,
}

/// Открытое окно
#[derive(Clone, Debug)]
pub enum Window {
    Bag,
    Station(Station, Cell),
    Chest(Chest),
}

/// Вспышка по краям экрана
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Flash {
    Blood,
    Poison,
    Fire,
}

/// Добыча блока
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Dig {
    pub cell: Cell,
    /// 0…1
    pub progress: f64,
    beat: f64,
}

/// Кипячение на костре
#[derive(Clone, Copy, Debug)]
pub struct Boil {
    pub at: Cell,
    pub time: f64,
    pub t: f64,
    sound: f64,
    steam: f64,
}

/// Кто под прицелом
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Life {
    Player(i64),
    Beast(i32),
    Foe(i64),
}

/// Картинка предмета у края экрана: пока пьёт, ест или работает ведром
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Hold {
    Drink(Item),
    Snack(Item),
    /// Взмах: сколько уже идёт, с
    Swing(Item, f64),
}
/// Столько длится взмах картинкой
const SWING: f64 = 0.44;

/// Дверь, калитка или крышка сундука поворачиваются
#[derive(Clone, Copy, Debug)]
pub struct Turning {
    pub from: Id,
    pub to: Id,
    pub age: f64,
}

/// Настройки и клавиши, общие с меню
pub struct Ctx<'a> {
    pub binds: &'a Binds,
    pub settings: &'a mut Settings,
}

/// Что нужно, кроме приветствия
pub struct Setup {
    /// Одиночная игра: свой сервер, на паузе мир стоит
    pub local: bool,
    /// Свой скин, PNG в base64
    pub skin: Option<String>,
    /// Мир только что создан — игрок просыпается
    pub wake: bool,
    pub radius: i32,
    /// Зовётся в каждом рабочем потоке при запуске
    pub begin: fn(),
    pub seed: u32,
}

pub struct Session {
    link: Link,
    pub world: World,
    pub player: Player,
    pub camera: Camera,
    pub input: Input,
    pub chat: Chat,
    pub hand: Hand,
    pub me: Figure,
    me_was: Point,
    pub remotes: Remotes,
    pub herd: Herd,
    pub foes: Foes,
    pub drops: Drops,
    pub falls: Falls,
    pub season: Season,
    pub fx: Effects,
    pub stranger: Stranger,

    pub id: i64,
    pub nick: String,
    pub host: bool,
    pub local: bool,
    pub stage: Stage,
    /// Идёт сценка: настоящий сервер не слышен
    staged: bool,
    /// Открыта отладочная панель: курсор свободен, игра не слушает клавиши
    pub loose: bool,
    pub paused: bool,
    pub creative: bool,
    pub difficulty: Difficulty,
    pub skin: Option<String>,
    gestures: bool,
    pub ended: Option<End>,
    /// Связь пропала: какая попытка, из скольких и молчал ли сервер
    pub lost: Option<(usize, usize, bool)>,

    /// Время суток и номер суток
    pub time: f64,
    pub day: i64,
    pub day_length: f64,
    clock_fix: f64,
    pub weather: Weather,
    /// Облака и ветер этого мира
    pub clouds: CloudField,
    pub cloud_grid: CloudGrid,
    pub cave: Cave,
    pub sky: Sky,
    pub daylight: Day,
    /// Сколько всего прошло, с
    pub now: f64,

    pub inv: Inventory,
    /// Свои действия, которых сервер ещё не видел
    pending: VecDeque<(u32, Option<Action>)>,
    seq: u32,
    pub selected: usize,
    using: UseControl,
    farming: bool,
    pub window: Option<Window>,
    /// Этот сундук уже закрыт: запоздавшее не открывает его снова
    closed: i64,

    /// Свои изменения блоков, ещё не подтверждённые: что было раньше
    unsure: HashMap<Cell, Id>,
    pub target: Option<Hit>,
    pub life: Option<Life>,
    water: Option<Target>,
    pub crosshair: bool,
    pub dig: Option<Dig>,
    dig_wait: f64,
    attack_wait: f64,

    pub hp: i32,
    hp_sync: HpSync,
    /// Счётчик лечения и время с последнего урона
    regen: f64,
    since_hurt: f64,
    cactus: f64,
    pub flash: Option<(Flash, f64)>,
    /// Какашка на всё лицо: сколько уже прошло, с
    pub smear: Option<f64>,
    pub thirst: f64,
    pub poison: f64,
    /// Жажда действует
    pub thirsty: bool,
    poisoned: bool,
    pub breath: Breath,
    bubble: f64,
    burning: Burning,
    /// Касался лавы в прошлом шаге
    scorched: bool,
    /// Горит сам игрок
    pub on_fire: bool,
    pub boil: Option<Boil>,
    enemy_rev: i64,
    respawning: Option<f64>,

    pub wake: Option<WakeUp>,
    waking: bool,
    /// Спят: своя кровать, все спящие и сколько всего игроков
    pub bed: Option<(Cell, u8)>,
    last_bed: Option<(Cell, u8)>,
    rest: f64,
    pub sleepers: (usize, i64),
    pub lids: BTreeSet<Cell>,
    pub doors: HashMap<Cell, Turning>,
    pub fires: BTreeSet<Cell>,
    /// Таймеры над кострами: горящими и только что потухшими
    pub gauges: BTreeMap<Cell, Gauge>,
    pub roasts: HashMap<Cell, (&'static str, f64)>,
    pub graves: Vec<Grave>,
    pub players: Vec<Online>,

    eye: f64,
    pub fov: f64,
    /// Ширина кадра к высоте: кого не видно, того не считаем
    pub aspect: f64,
    nod: f64,
    /// Надпись над панелью и когда появилась
    pub notice: Option<(String, f64)>,
    pub holding: Option<Hold>,
    /// Сколько секунд целится сидя и чем: сменил вещь или встал — сначала
    pub aiming: f64,
    aim_key: Option<(Item, usize)>,
    /// Вода, к которой тянется бутылка
    dip: Option<Target>,
    pub hand_light: HandLight,
    /// Светящиеся предметы: свой и у ближайших игроков
    pub glows: Vec<Glow>,
    steps: Steps,
    swim: f64,
    leaf: f64,
    /// Под крышей: звуки снаружи тише
    pub indoor: bool,
    indoor_t: f64,
    forget: f64,
    send: f64,
    sent: Option<Move>,
    /// Мир вокруг изменился: не застрял ли игрок
    moved_blocks: bool,
    map_was: Option<&'static str>,
    /// Настройки изменились самой игрой — их пора записать
    pub settings_changed: bool,
    random: Mulberry32,
    pub cues: Vec<Cue>,
}

fn cell_of(p: Point) -> Cell {
    [floor(p.x), floor(p.y), floor(p.z)]
}

fn middle([x, y, z]: Cell) -> Point {
    Point::new(f64::from(x) + 0.5, f64::from(y) + 0.5, f64::from(z) + 0.5)
}

impl Session {
    pub fn new(w: Welcome, link: Link, setup: Setup) -> Self {
        let features = Features { land: w.land, trees: w.trees, version: w.caves, flora: w.flora };
        let rules = Rules { features, old: w.old_land.clone() };
        let mut player = Player::default();
        (player.pos, player.fly_allowed) = (w.at, w.fly);
        let mut remotes = Remotes::default();
        w.players.iter().for_each(|p| remotes.add(p));
        let mut random = Mulberry32::new(setup.seed);
        let mut s = Self {
            world: World::new(w.seed as i32, rules, setup.radius, true, setup.begin),
            player,
            camera: Camera::default(),
            input: Input::default(),
            chat: Chat::default(),
            hand: Hand::new((random.next() * 4294967296.0) as u32),
            me: Figure::default(),
            me_was: w.at,
            remotes,
            herd: Herd::default(),
            foes: Foes::default(),
            drops: Drops::default(),
            falls: Falls::default(),
            season: Season::default(),
            fx: Effects::default(),
            stranger: Stranger::new(w.seed as i32, &w.nick),
            id: w.id,
            nick: w.nick,
            host: w.host,
            local: setup.local,
            stage: Stage::Loading,
            staged: false,
            loose: false,
            paused: false,
            creative: w.creative,
            difficulty: w.difficulty,
            skin: setup.skin,
            gestures: w.gestures,
            ended: None,
            lost: None,
            time: w.time,
            day: w.day,
            day_length: w.day_length,
            clock_fix: 0.0,
            weather: w.sky,
            clouds: CloudField::new(w.seed as i32),
            cloud_grid: CloudGrid::new(4, 8),
            cave: Cave::default(),
            sky: Sky::new(0.0, 0.3),
            daylight: Day { tint: [1.0; 3], level: 14.0, flicker: 1.0 },
            now: 0.0,
            inv: w.inv,
            pending: VecDeque::new(),
            seq: 0,
            selected: 0,
            using: UseControl::default(),
            farming: false,
            window: None,
            closed: 0,
            unsure: HashMap::new(),
            target: None,
            life: None,
            water: None,
            crosshair: true,
            dig: None,
            dig_wait: 0.0,
            attack_wait: 0.0,
            hp: w.hp,
            hp_sync: HpSync::new(w.hp),
            regen: 0.0,
            since_hurt: 0.0,
            cactus: 0.0,
            flash: None,
            smear: None,
            thirst: w.thirst,
            poison: w.poison,
            thirsty: w.thirsty,
            poisoned: w.poison > 0.0,
            breath: Breath::new(&dreamland_core::survival::SURVIVAL.air),
            bubble: 0.0,
            burning: Burning::default(),
            scorched: false,
            on_fire: false,
            boil: None,
            enemy_rev: 0,
            respawning: None,
            wake: None,
            waking: setup.wake,
            bed: None,
            last_bed: None,
            rest: 0.0,
            sleepers: (0, 0),
            lids: BTreeSet::new(),
            doors: HashMap::new(),
            fires: BTreeSet::new(),
            gauges: BTreeMap::new(),
            roasts: HashMap::new(),
            graves: Vec::new(),
            players: Vec::new(),
            eye: eye_height(false),
            fov: FOV,
            aspect: 1.6,
            nod: 0.0,
            notice: None,
            holding: None,
            aiming: 0.0,
            aim_key: None,
            dip: None,
            hand_light: HandLight::default(),
            glows: Vec::new(),
            steps: Steps::default(),
            swim: 0.0,
            leaf: f64::NEG_INFINITY,
            indoor: false,
            indoor_t: 0.0,
            forget: 0.0,
            send: 0.0,
            sent: None,
            moved_blocks: false,
            map_was: None,
            settings_changed: false,
            random,
            cues: Vec::new(),
            link,
        };
        s.send_skin(w.skins);
        s.sync_camera(0.0);
        s.light_up();
        s
    }

    fn send_skin(&self, wanted: bool) {
        if let Some(data) = self.skin.clone().filter(|_| wanted) {
            self.link.send(FromClient::Skin(data));
        }
    }

    /// Игра слушает клавиши и мышь
    pub fn live(&self) -> bool {
        self.stage == Stage::Playing
            && !self.paused
            && self.ended.is_none()
            && self.window.is_none()
            && self.bed.is_none()
            && !self.chat.is_open()
            && !self.loose
    }

    pub fn send(&mut self, m: FromClient) {
        self.link.send(m);
    }

    /// Где на экране точка мира; None — за спиной или далеко за краем
    pub fn on_screen(&self, p: Point, [w, h]: [f32; 2]) -> Option<[f32; 2]> {
        let v = self.view_matrix() * DVec4::new(p.x, p.y, p.z, 1.0);
        let k = 1.0 / (self.fov.to_radians() / 2.0).tan();
        let (x, y) = (v.x * k / (f64::from(w) / f64::from(h)) / -v.z, v.y * k / -v.z);
        (v.z < -0.05 && x.abs() < 1.1 && y.abs() < 1.1).then_some([(x as f32 + 1.0) / 2.0 * w, (1.0 - y as f32) / 2.0 * h])
    }

    /// Спит или ещё не встал: рук не видно, ничего не делает
    pub fn resting(&self) -> bool {
        self.bed.is_some() || self.wake.is_some()
    }

    pub fn dead(&self) -> bool {
        self.respawning.is_some()
    }

    /// Рисовать ли руку поверх кадра
    pub fn hand_shown(&self) -> bool {
        self.stage == Stage::Playing
            && !self.camera.third()
            && !self.dead()
            && !self.resting()
            && !matches!(self.holding, Some(Hold::Swing(..)))
    }

    pub fn rtt(&self) -> u32 {
        self.link.rtt()
    }

    pub fn held(&self) -> Option<Item> {
        self.inv.slots[self.selected].map(|s| s.item)
    }

    /// Готово к началу, 0…1
    pub fn progress(&self) -> f64 {
        self.world.progress(self.player.pos.x, self.player.pos.z, LOAD_RADIUS)
    }

    /// Общее время мира: по нему идут звери и облака
    pub fn clock(&self) -> f64 {
        world_clock(self.day, self.time)
    }

    /// Высота глаз над ногами
    pub fn eye_height(&self) -> f64 {
        self.eye
    }

    pub fn eyes(&self) -> Point {
        let p = self.player.pos;
        Point::new(p.x, p.y + self.eye, p.z)
    }

    // --- Звуки и частицы ---

    fn play(&mut self, name: &'static str, volume: f64) {
        self.cues.push(Cue::Sound(name, volume, 0.0));
    }

    fn play_some(&mut self, name: Option<&'static str>, volume: f64) {
        if let Some(name) = name {
            self.play(name, volume);
        }
    }

    fn puff(&mut self, kind: Kind, p: Point, n: u32) {
        self.fx.fire.emit(kind, p, n, &mut self.random);
    }

    /// Сторона: −1 — слева, 1 — справа
    fn side(&self, p: Point) -> f64 {
        let (c, yaw) = (self.camera.at, self.camera.yaw);
        let d = c.distance(p).max(1.0);
        ((p.x - c.x) * yaw.cos() - (p.z - c.z) * yaw.sin()) / d * 0.86
    }

    /// Звук в мире: тише с расстоянием и за стенами
    fn hear(&mut self, name: Option<&'static str>, volume: f64, p: Point) {
        let d = self.camera.at.distance(p);
        let gain = volume * crate::sounds::fade(d) * if self.indoor && d > 4.0 { 0.33 } else { 1.0 };
        if let Some(name) = name.filter(|_| gain > 0.0) {
            let side = self.side(p);
            self.cues.push(Cue::Sound(name, gain, side));
        }
    }

    /// То же, но дом не глушит: сундуки, двери и осыпающиеся листья
    fn hear_open(&mut self, name: &'static str, volume: f64, p: Point) {
        let gain = volume * crate::sounds::fade(self.camera.at.distance(p));
        if gain > 0.0 {
            let side = self.side(p);
            self.cues.push(Cue::Sound(name, gain, side));
        }
    }

    pub fn say(&mut self, text: impl Into<String>) {
        self.chat.say(text);
    }

    fn note(&mut self, text: impl Into<String>) {
        self.notice = Some((text.into(), self.now));
    }

    // --- Кадр ---

    pub fn update(&mut self, dt: f64, ctx: &mut Ctx) {
        self.take_news(ctx);
        if self.ended.is_some() || (self.local && self.paused) {
            return;
        }
        let dt = dt.min(0.1);
        self.now += dt;
        self.chat.now = self.now;
        self.attack_wait = (self.attack_wait - dt).max(0.0);
        self.pass_time(dt);
        if self.stage == Stage::Loading {
            let p = self.player.pos;
            self.world.update(p.x, p.z, true);
            self.ask_chunks();
            if self.progress() >= 1.0 {
                self.begin();
            }
            return;
        }
        self.listen();
        self.input.sensitivity = ctx.settings.sensitivity;
        self.input.update(dt, ctx.binds);
        let look = self.input.take_look();
        let deeds = self.input.take_deeds();
        self.act(dt, look, deeds, ctx);

        let shown = self.held().filter(|_| !self.dead() && !self.resting());
        self.hand.update(dt, shown, self.selected, self.camera.third());
        let v = self.player.vel;
        let steps = self.player.on_ground && !self.player.fly && !self.player.sliding;
        self.hand.swing(dt, if steps { v.x.hypot(v.z) } else { 0.0 });
        self.hand.table.slosh.update(dt, self.player.yaw, self.player.pitch, DVec3::new(v.x, v.y, v.z));
        let meal = self.season.meal().map(|m| m.1);
        self.hand.table.update(dt, shown, self.selected, self.using.bottle_time(), meal);
        self.dip();
        for n in std::mem::take(&mut self.hand.noises) {
            self.cues.push(match n {
                Noise::Toss => Cue::Sound("toss", 0.65, 0.0),
                Noise::Catch => Cue::Sound("catch", 0.8, 0.0),
                Noise::Spin(t) => Cue::Spin(t),
                Noise::StopSpin => Cue::StopSpin,
            });
        }
        let pace = if self.paused { speed::WALK } else { self.player.target_speed / self.player.pace };
        let target = sprint_fov(FOV, pace, f64::from(ctx.settings.speed_effect) / 100.0);
        self.fov = smooth_fov(self.fov, target, dt);

        self.falls.update(&mut self.world, dt);
        if std::mem::take(&mut self.moved_blocks) {
            self.player.unstuck(&self.world); // на игрока упал или поставлен блок — выталкиваем вверх
        }
        if self.player.pos.y < BOTTOM {
            self.die("Вы упали за край мира", None, false);
        }
        let p = self.player.pos;
        self.world.update(p.x, p.z, false);
        self.ask_chunks();
        self.smear = self.smear.map(|t| t + dt).filter(|&t| t < crate::poop::SMEAR_TIME);
        self.sync_camera(dt);
        self.aim();
        self.mine(dt);
        self.hold_use(dt);
        self.survive(dt);
        let c = self.camera.at;
        self.weather(dt, ctx.settings);
        self.cave.update(dt, &self.world, c, &mut self.random, &mut self.cues);
        self.take_aim(dt);
        self.light_up();
        self.update_glows(dt);
        self.drops.update(dt);
        self.update_home(dt);
        let (me, my_id, clock) = (self.player.pos, self.id, self.clock());
        let remotes = &self.remotes;
        let sight = Sight::new(&self.camera, self.fov, self.aspect);
        let look = |id| if i64::from(id) == my_id { Some(me) } else { remotes.list.get(&i64::from(id)).map(|r| r.pos) };
        let news = self.herd.update(dt, clock, &self.world, &sight, look, &mut self.random);
        self.tell_beasts(news);
        let news = self.foes.update(dt, &self.world, &sight, &mut self.random);
        self.tell_foes(news);
        self.far_away(dt, &sight);
        self.remotes.update(dt);
        self.update_me(dt);
        self.bubbles(dt);
        self.tend_fires(dt);
        self.air(dt);
        self.talk(dt);
    }

    fn pass_time(&mut self, dt: f64) {
        let fix = self.clock_fix.clamp(-dt * 0.1, dt * 0.1);
        self.clock_fix -= fix;
        self.time += dt + fix;
        if self.time < 0.0 {
            self.time += self.day_length;
            self.day -= 1;
        }
        if self.time >= self.day_length {
            self.time -= self.day_length;
            self.day += 1;
        }
    }

    fn ask_chunks(&mut self) {
        while let Some(list) = self.world.ask(self.now) {
            self.link.send(FromClient::Chunks(list));
        }
    }

    fn begin(&mut self) {
        self.stage = Stage::Playing;
        self.player.unstuck(&self.world);
        if std::mem::take(&mut self.waking) {
            self.wake = Some(WakeUp { t: 0.0, hp: self.hp });
            self.cues.push(Cue::Ring(crate::wake::TIME));
        }
        self.send_move(true);
    }

    /// Взгляд, действия и движение
    fn act(&mut self, dt: f64, [lx, ly]: [f64; 2], deeds: Vec<Deed>, ctx: &mut Ctx) {
        if self.paused {
            return;
        }
        if let Some(mut w) = self.wake {
            (self.input.attack, self.input.using) = (false, false);
            let hp = if self.dead() { 0 } else { self.hp };
            self.wake = w.update(dt, hp).then_some(w);
            if self.wake.is_none() && w.t < crate::wake::TIME {
                self.cues.push(Cue::StopRing);
            }
            if deeds.contains(&Deed::Named("pause")) {
                return self.pause();
            }
            return self.player.update(&self.world, dt, &Steps_::default());
        }
        self.player.yaw -= lx;
        self.player.pitch = (self.player.pitch - ly).clamp(-PITCH_LIMIT, PITCH_LIMIT);
        for d in deeds {
            self.deed(d, ctx);
        }
        if self.paused {
            return;
        }
        if let Some(t) = &mut self.respawning {
            // Ждём, пока сервер перенесёт на точку появления
            *t += dt;
            if *t > RESPAWN_RETRY {
                *t = 0.0;
                self.link.send(FromClient::Respawn { by: None });
            }
            return;
        }
        let (was, ground, water, fall) = (self.player.pos, self.player.on_ground, self.player.in_water, self.player.vel.y);
        self.player.pace = self.inv.gear().speed;
        self.player.exhausted = self.season.exhausted();
        if self.bed.is_none() {
            let i = &self.input;
            let steps = Steps_ { forward: i.forward, strafe: i.strafe, jump: i.jump, sneak: i.sneak, sprint: i.sprint };
            self.player.update(&self.world, dt, &steps);
            if std::mem::take(&mut self.player.cancel_sprint) {
                self.input.cancel_sprint();
            }
        }
        self.health(dt);
        self.landing();
        self.player_sounds(dt, self.player.pos.flat(was), ground, water, fall);
    }

    fn deed(&mut self, d: Deed, ctx: &mut Ctx) {
        match d {
            Deed::Hit => self.hit(),
            Deed::Place { repeat } => self.right_click(repeat),
            Deed::Pick => self.pick_block(),
            Deed::FlyJump => self.toggle_fly(false),
            Deed::Slot(i) => self.select(i),
            Deed::Named(id) => match id {
                "fly" => self.toggle_fly(true),
                "pause" => self.pause(),
                "camera" => self.camera.next(),
                "chat" => self.chat.open(),
                "inventory" => self.open(Window::Bag),
                "drop" | "dropAll" => {
                    self.bag_act(Action::Drop(Whence::Slot(self.selected), id == "dropAll"));
                }
                "slotNext" => self.select((self.selected + 1) % BAR),
                "slotPrev" => self.select((self.selected + BAR - 1) % BAR),
                "map" => {
                    let s = &mut ctx.settings;
                    if s.minimap == "off" {
                        s.minimap = self.map_was.unwrap_or("north");
                    } else {
                        self.map_was = Some(s.minimap);
                        s.minimap = "off";
                    }
                    self.settings_changed = true;
                }
                "mapZoomIn" | "mapZoomOut" if ctx.settings.minimap != "off" => {
                    let z = ctx.settings.minimap_zoom;
                    let next = if id == "mapZoomIn" { z.saturating_sub(1) } else { (z + 1).min(2) };
                    self.settings_changed |= next != z;
                    ctx.settings.minimap_zoom = next;
                }
                _ => {}
            },
        }
    }

    /// Нажали клавишу или кнопку мыши. Чат, окна и пауза получают их раньше, чем игра
    /// Слышит ли игра клавиши: да, пока игрок в мире и поверх ничего не открыто
    fn listen(&mut self) {
        let live = self.live();
        if live != self.input.enabled {
            self.input.enabled = live;
            self.input.release();
        }
    }

    pub fn press(&mut self, press: &Press, ctx: &Ctx) {
        self.listen(); // мир мог появиться только что, и ждать следующего кадра клавиша не должна
        let acts = ctx.binds.matches(press, Place::Play);
        if self.bed.is_some() && !self.paused {
            if acts.iter().any(|a| ["jump", "pause", "inventory"].contains(a)) {
                self.link.send(FromClient::Wake);
            }
        } else if self.window.is_some() {
            if acts.iter().any(|a| ["inventory", "pause"].contains(a)) {
                self.close_window();
            }
        } else if self.paused && !self.chat.is_open() {
            if acts.contains(&"pause") {
                self.resume();
            }
        } else {
            self.input.press(press, ctx.binds);
        }
    }

    /// Полёт: `explain` — сказать, что он не разрешён; двойной прыжок часто случаен, про него молчим
    fn toggle_fly(&mut self, explain: bool) {
        if self.player.toggle_fly() {
            self.note(if self.player.fly { "Полёт" } else { "Посадка" });
        } else if explain {
            self.note("Полёт не разрешён — его включает хост командой /fly");
        }
    }

    pub fn pause(&mut self) {
        if self.stage != Stage::Playing || self.paused {
            return;
        }
        self.chat.close();
        self.paused = true;
        if self.local {
            self.link.send(FromClient::Pause(true));
            self.cues.push(Cue::Hush(true));
        }
        self.input.enabled = false;
        self.input.release();
    }

    pub fn resume(&mut self) {
        if !std::mem::take(&mut self.paused) {
            return;
        }
        if self.local {
            self.link.send(FromClient::Pause(false));
            self.cues.push(Cue::Hush(false));
        }
    }

    /// Свой мир открыт для сети: пауза его больше не останавливает
    pub fn opened(&mut self) {
        if std::mem::take(&mut self.local) && self.paused {
            self.cues.push(Cue::Hush(false)); // часы мира сервер пустил сам
        }
    }

    /// Доступ по сети закрыт: мир снова только свой, и пауза его останавливает
    pub fn closed(&mut self) {
        if !std::mem::replace(&mut self.local, true) && self.paused {
            self.link.send(FromClient::Pause(true));
            self.cues.push(Cue::Hush(true));
        }
    }

    pub fn leave(&mut self) {
        self.ended.get_or_insert_default();
    }

    pub fn send_chat(&mut self) {
        if let Some(text) = self.chat.send() {
            self.command(&text);
        }
    }

    pub fn kick(&self, nick: &str) {
        self.link.send(FromClient::Kick(nick.to_owned()));
    }

    pub fn wake_up(&self) {
        self.link.send(FromClient::Wake);
    }

    pub fn set_difficulty(&self, d: Difficulty) {
        self.link.send(FromClient::Difficulty(Some(d)));
    }

    /// Строка чата или команда
    pub fn command(&mut self, text: &str) {
        if self.host && text == "/figure" {
            return self.stranger.call();
        }
        self.link.send(FromClient::Chat(text.to_owned()));
    }

    // --- Камера ---

    /// dt = 0 — сразу на место: вход в мир
    fn sync_camera(&mut self, dt: f64) {
        let to = eye_height(self.player.crouch);
        self.eye += (to - self.eye) * if dt > 0.0 { 1.0 - (-dt * EYE_RATE).exp() } else { 1.0 };
        self.player.step_lift *= (-dt * 14.0).exp();
        let p = &self.player;
        let eye = Point::new(p.pos.x, p.pos.y + self.eye - p.step_lift, p.pos.z);
        let mode = if self.last_bed.is_some() || self.wake.is_some() { View::First } else { self.camera.mode };
        self.camera.place(&self.world, dt, eye, p.yaw, p.pitch, mode);
        if let Some(w) = &self.wake {
            w.place(&mut self.camera, &self.world, p.pos, self.eye, p.yaw);
        }
        self.climb_view(dt);
        if let Some(t) = self.smear {
            self.camera.roll += 0.055 * crate::poop::sway(t) * (t * 5.2).sin();
        }
        if let Some((cell, d)) = self.last_bed {
            // Ложится: глаза плавно переходят на подушку
            let want = f64::from(u8::from(self.bed.is_some()));
            self.rest += (want - self.rest) * (1.0 - (-dt * 6.0).exp());
            let (t, c, m) = (self.rest, &mut self.camera, middle(cell));
            c.at = Point::new(c.at.x + (m.x - c.at.x) * t, c.at.y + (m.y + 0.36 - c.at.y) * t, c.at.z + (m.z - c.at.z) * t);
            let (yaw, pitch) = (self.player.yaw, self.player.pitch);
            let to = std::f64::consts::PI - f64::from(d) * std::f64::consts::FRAC_PI_2;
            c.pitch = pitch + (0.33 - pitch) * t;
            c.yaw = yaw + crate::figure::turn_to(yaw, to) * t;
            c.roll = 0.0;
            if self.bed.is_none() && t < 0.001 {
                self.last_bed = None;
            }
        }
    }

    /// Своя модель видна: вид не из глаз
    pub fn body_shown(&self) -> bool {
        self.camera.body() && self.respawning.is_none()
    }

    /// Место ног своей модели; на ступеньку она поднимается плавно
    pub fn my_root(&self) -> glam::DAffine3 {
        let p = &self.player;
        glam::DAffine3::from_translation(DVec3::new(p.pos.x, p.pos.y - p.step_lift, p.pos.z))
    }

    /// Мир → камера
    pub fn view_matrix(&self) -> DMat4 {
        let c = &self.camera;
        let turn = DQuat::from_euler(EulerRot::YXZ, c.yaw, c.pitch, c.roll);
        DMat4::from_rotation_translation(turn, at(c.at)).inverse()
    }

    /// Лезет на уступ: взгляд чуть кивает, а ладони лежат на самой кромке. У рук своя камера с другим углом обзора.
    /// Чем выше глаза над краем, тем глубже ладони, и из кадра вниз они не выпадают
    fn climb_view(&mut self, dt: f64) {
        let climb = self.player.climb;
        let done = climb.map_or(0.0, |c| (c.t / (c.hang + c.time)).min(1.0));
        self.nod += ((std::f64::consts::PI * done).sin() - self.nod) * (1.0 - (-dt * 16.0).exp());
        let first = !self.camera.third();
        if first && self.nod > 1e-3 {
            self.camera.pitch -= 0.1 * self.nod;
            self.camera.roll = 0.025 * self.nod;
        }
        // Под конец руки уже отпускают край
        let Some(c) = climb.filter(|c| done < 0.8 && first && c.top - c.from > 0.6) else {
            self.hand.climbing = false;
            return;
        };
        self.hand.climbing = true;
        let half = (hand::FOV.to_radians() / 2.0).tan();
        let zoom = half / (self.fov.to_radians() / 2.0).tan();
        let depth = 0.36 * smoothstep(-0.1, 0.5, self.camera.at.y - c.top);
        let view = self.view_matrix();
        self.hand.palms = c.hands.map(|h| {
            let mut v = view.transform_point3(DVec3::new(h.x + c.dx * depth, h.y + 0.04, h.z + c.dz * depth));
            v.z = v.z.min(-0.3);
            v.x *= zoom;
            v.y = (v.y * zoom).max(0.74 * half * v.z);
            // Вплотную руки закрыли бы пол-экрана: место в кадре то же, а сами дальше
            if v.z > -0.62 { v * (-0.62 / v.z) } else { v }
        });
    }

    // --- Свет ---

    fn light_up(&mut self) {
        self.sky = Sky::new(self.time / self.day_length, self.cover());
        let k = 1.0 - 0.18 * self.season.rain + self.season.flash;
        self.daylight = Day { tint: self.sky.tint().map(|c| c * k), level: self.sky.level, flicker: campfire_flicker(self.now) };
        self.season.shade(&mut self.sky);
        if !self.underwater() {
            self.cave.shade(&mut self.sky);
        }
    }

    /// Облачность: своя у мира или заданная хостом, вместе с погодой
    pub fn cover(&self) -> f64 {
        self.season.cover(self.clouds.weather.cover(&self.weather, self.clock()))
    }

    fn update_glows(&mut self, dt: f64) {
        let me = self.player.pos;
        let mut others: Vec<Glow> = Vec::new();
        for r in self.remotes.list.values_mut() {
            let item = brightest(r.figure.item, r.figure.worn[0]);
            r.glow.update(dt, item, Point::new(r.pos.x, r.pos.y + 1.25, r.pos.z));
            if r.glow.level > 0.0 {
                others.push(r.glow);
            }
        }
        others.sort_by(|a, b| a.at.distance(me).total_cmp(&b.at.distance(me)));
        others.truncate(HELD_LIGHTS - 1);
        let item = if self.dead() || self.bed.is_some() { None } else { brightest(self.held(), self.inv.gear().light) };
        let eye = self.eyes();
        self.hand_light.update(dt, &self.world, &self.daylight, eye, item, &others);
        self.glows = std::iter::once(self.hand_light.glow).chain(others).collect();
        let lights: Vec<(i64, Rgb)> =
            self.remotes.list.iter().map(|(&id, r)| (id, self.light_at(Point::new(r.pos.x, r.pos.y + 1.4, r.pos.z)))).collect();
        for (id, light) in lights {
            if let Some(r) = self.remotes.list.get_mut(&id) {
                r.light = light;
            }
        }
    }

    /// Свет места: небо или огонь — что ярче
    pub fn light_at(&self, p: Point) -> Rgb {
        light::at(&self.world, &self.daylight, &self.glows, p)
    }

    /// Сколько дымки ложится на вещь в этом месте вдали, 0…1: как у блоков — под землёй её нет
    pub fn air_at(&self, p: Point) -> f32 {
        (f32::from(self.world.light(floor(p.x), floor(p.y), floor(p.z))) / 7.0).min(1.0)
    }

    // --- Свой игрок снаружи, чужие ---

    fn update_me(&mut self, dt: f64) {
        let held = self.held();
        let p = &self.player;
        let f = &mut self.me;
        let visible = self.camera.body() && self.respawning.is_none();
        (f.yaw, f.pitch, f.item) = (p.yaw, p.pitch, held);
        f.to_crouch = p.crouch && !p.fly;
        f.climbs = p.climb.map(|c| c.top - p.pos.y);
        f.drinks = matches!(self.holding, Some(Hold::Drink(_) | Hold::Snack(_)));
        f.dips = self.hand.table.filling();
        f.worn = self.inv.worn();
        if !visible {
            f.face(); // модель появляется лицом туда же, куда взгляд
        }
        f.step(dt, if dt > 0.0 && !p.sliding { p.pos.flat(self.me_was) / dt } else { 0.0 });
        self.me_was = p.pos;
    }

    /// Отравленные: пузырьки над головой время от времени
    fn bubbles(&mut self, dt: f64) {
        let c = self.camera.at;
        let mut out = Vec::new();
        for r in self.remotes.list.values_mut().filter(|r| r.poison) {
            r.bubble -= dt;
            if r.bubble > 0.0 {
                continue;
            }
            r.bubble = 0.3 + self.random.next() * 0.35;
            if r.pos.distance(c) <= 48.0 {
                let mut near = || (self.random.next() - 0.5) * 0.4;
                let y = r.pos.y + 1.85 - 0.3 * r.figure.crouch;
                out.push(Point::new(r.pos.x + near(), y, r.pos.z + near()));
            }
        }
        for p in out {
            self.puff(Kind::Bubble, p, 1);
        }
    }

    /// Двери, крышки сундуков, костры; в доме ли игрок
    fn update_home(&mut self, dt: f64) {
        self.doors.retain(|_, d| {
            d.age += dt;
            d.age <= 0.8
        });
        if let Some(Hold::Swing(_, t)) = &mut self.holding {
            *t += dt;
            if *t >= SWING {
                self.holding = None;
            }
        }
        if let Some((_, t)) = &mut self.flash {
            *t += dt;
        }
        self.indoor_t -= dt;
        if self.indoor_t <= 0.0 {
            self.indoor_t = 0.35;
            self.indoor = self.is_indoor();
        }
        self.forget += dt;
        if self.forget >= FORGET_EVERY {
            self.forget = 0.0;
            let w = &self.world;
            let loaded = |c: &Cell| w.loaded(c[0], c[1], c[2]).is_some();
            self.lids.retain(&loaded);
            self.roasts.retain(|c, _| loaded(c));
            let cold: Vec<_> = self.fires.iter().copied().filter(|c| w.get(c[0], c[1], c[2]) != CAMPFIRE_LIT).collect();
            cold.into_iter().for_each(|c| self.fire(c, false));
        }
        self.move_parts(dt);
    }

    /// Стена, стекло или закрытая дверь не дальше восьми блоков сверху и с четырёх сторон
    fn is_indoor(&self) -> bool {
        use dreamland_core::blocks::{full, tables};
        let (c, t) = (cell_of(self.camera.at), tables());
        let wall = |id: Id| {
            full(id) || t.home[id as usize].as_ref().is_some_and(|h| h.slab || h.stairs || (h.item == "door" && !h.open))
        };
        [[0, 1, 0], [0, 0, -1], [1, 0, 0], [0, 0, 1], [-1, 0, 0]]
            .into_iter()
            .all(|d| (1..=8).any(|i| wall(self.world.get(c[0] + i * d[0], c[1] + i * d[1], c[2] + i * d[2]))))
    }

    /// Камера в лаве
    pub fn in_lava(&self) -> bool {
        let c = self.camera.at;
        lava_at(&self.world, c.x, c.y, c.z)
    }

    pub fn underwater(&self) -> bool {
        let c = self.camera.at;
        wet_at(&self.world, c.x, c.y, c.z)
    }

    // --- Связь ---

    fn talk(&mut self, dt: f64) {
        if let Some(v) = self.hp_sync.tick(dt) {
            self.link.send(FromClient::Hp { v, rev: self.enemy_rev });
        }
        self.send += dt;
        if self.send >= SEND_EVERY {
            self.send = 0.0;
            self.send_move(false);
        }
    }

    fn send_move(&mut self, force: bool) {
        let p = &self.player;
        let r = |v: f64| round(v * 100.0) / 100.0;
        let crouch = p.crouch && !p.fly;
        let climb = p.climb.filter(|_| !crouch).map_or(0.0, |c| climb::pose(c.top, p.pos.y));
        let m = Move { at: Some(p.pos), yaw: r(p.yaw), pitch: r(p.pitch), crouch, climb, slot: Some(self.selected) };
        if force || self.sent != Some(m) {
            self.sent = Some(m);
            self.link.send(FromClient::Move(m));
        }
    }

    /// Сценка для записи движений: настоящий сервер больше не слышен, сообщения даёт [`Self::tell`]
    pub fn stage_play(&mut self) {
        self.staged = true;
        self.world.go_offline();
    }

    pub fn tell(&mut self, m: FromServer, ctx: &Ctx) {
        self.on_message(m, ctx);
    }

    fn take_news(&mut self, ctx: &Ctx) {
        while let Some(n) = self.link.take() {
            match n {
                News::Welcome { welcome, .. } => self.resync(*welcome),
                News::Refused(r) => self.ended = Some(End { message: Some(r.message), ..End::default() }),
                News::Message(_) if self.staged => {}
                News::Message(m) => self.on_message(m, ctx),
                News::Status(s) => self.on_status(s),
            }
            if self.ended.is_some() {
                return;
            }
        }
    }

    /// Строка со сведениями в углу
    pub fn info(&self, fps: Option<u32>) -> String {
        let [x, y, z] = cell_of(self.player.pos);
        let g = &self.world.generator;
        let biome = BIOMES[g.column(x, z).biome as usize].name;
        let hour = ((self.time / self.day_length * 24.0 + 6.0) % 24.0).floor();
        let mut out = format!("{x} {} {z} · {biome} · {hour:02}:00 · игроков: {}", y - g.offset, self.remotes.list.len() + 1);
        if !self.local {
            out += &format!(" · пинг {} мс", self.rtt());
        }
        if let Some(fps) = fps {
            out += &format!(" · {fps} FPS");
        }
        out
    }

    /// Чанк, в котором игрок
    pub fn chunk(&self) -> (i32, i32) {
        let c = |v: f64| floor(v).div_euclid(CHUNK as i32);
        (c(self.player.pos.x), c(self.player.pos.z))
    }
}
