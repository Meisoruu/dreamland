//! Овца (а с ней корова и курица): поведение. Запускает сервер.
//!
//! Стоит, бредёт, жуёт траву, зевает, потягивается, приседает и подпрыгивает, спит (ночью — стадом, днём изредка
//! дремлет), замечает игрока, который на неё смотрит, убегает от удара или испуга, вечером идёт к своему стаду.
//! В покое следующее дело выбирается по весам со случайными таймерами. Лицо и анимация выводятся из состояния.

pub mod clips;
pub mod cow;
pub mod faces;
pub mod rig;

use std::f64::consts::PI;

use crate::blocks::Id;
use crate::blocks::shapes::{Blocks, solid_at};
use crate::blocks::{is_water, tables};
use crate::items::Item;
use crate::math::{Mulberry32, Point, atan2, clamp, cos, floor, hypot, hypot2, round, sin};
use crate::physics::fall::landing;
use clips::Clip;
use faces::Face;

/// 4 сердца
pub const HP: f64 = 8.0;
/// Блоков/с
pub const WALK: f64 = 1.1;
pub const FLEE: f64 = 3.6;
/// Днём не дальше этого от середины стада
const HERD_R: f64 = 9.0;
/// Игрок ближе — насторожилась; ещё ближе — убегает (если не крадётся)
pub const ALERT_R: f64 = 6.0;
const SCARE_R: f64 = 3.0;
/// Испуг передаётся соседям в этом радиусе
pub const SPREAD_R: f64 = 5.0;
pub const FLEE_TIME: f64 = 4.0;
/// Спящие — не ближе друг к другу
const SLEEP_GAP: f64 = 0.9;
/// Не спускается с обрыва глубже
const MAX_DROP: i32 = 2;
/// Убегает к точке на столько блоков от источника
const FLEE_DIST: f64 = 9.0;
/// Голова поворачивается к игроку до 60° и наклоняется до 25°
pub const LOOK_YAW: f64 = PI / 3.0;
pub const LOOK_PITCH: f64 = 25.0 * PI / 180.0;
/// Новый отрезок пути — когда настоящее положение ушло от предсказанного на столько блоков
const SEG_TOLERANCE: f64 = 0.35;

const TAU: f64 = PI * 2.0;

/// Порядок = номер состояния в сети
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum State {
    Idle,
    Walk,
    Eat,
    Yawn,
    Stretch,
    Act,
    Sleep,
    Alert,
    Flee,
    Gather,
}

impl State {
    pub const COUNT: usize = 10;
}

/// Для сети: номер, состояние, клип, его начало, место, поворот, цель, начало пути, скорость, лицо, признаки, взгляд
pub type Pack = [f64; 15];

const STATES: [(&str, State); State::COUNT] = [
    ("idle", State::Idle),
    ("walk", State::Walk),
    ("eat", State::Eat),
    ("yawn", State::Yawn),
    ("stretch", State::Stretch),
    ("act", State::Act),
    ("sleep", State::Sleep),
    ("alert", State::Alert),
    ("flee", State::Flee),
    ("gather", State::Gather),
];

/// Имена состояний: по ним включает их команда хоста
pub const STATE_NAMES: [&str; State::COUNT] = {
    let mut out = [""; State::COUNT];
    let mut i = 0;
    while i < out.len() {
        out[i] = STATES[i].0;
        i += 1;
    }
    out
};

impl State {
    pub const ALL: [Self; Self::COUNT] = {
        let mut out = [Self::Idle; Self::COUNT];
        let mut i = 0;
        while i < out.len() {
            out[i] = STATES[i].1;
            i += 1;
        }
        out
    };

    pub fn name(self) -> &'static str {
        STATE_NAMES[self as usize]
    }

    /// Разовое дело: стоит, пока играет клип
    fn acting(self) -> bool {
        matches!(self, Self::Yawn | Self::Stretch | Self::Act)
    }
}

/// Дела в покое
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Plan {
    Walk,
    Eat,
    Idle,
    Yawn,
    Stretch,
    Crouch,
    JoyHop,
    Headbutt,
    Nap,
}

/// Веса выбора: ленивая — постоять и зевнуть любит, дремать днём — редко. Есть можно только на траве
const WEIGHTS: [(Plan, f64); 9] = [
    (Plan::Walk, 4.0),
    (Plan::Eat, 3.0),
    (Plan::Idle, 2.0),
    (Plan::Yawn, 0.8),
    (Plan::Stretch, 0.5),
    (Plan::Crouch, 0.3),
    (Plan::JoyHop, 0.25),
    (Plan::Headbutt, 0.25),
    (Plan::Nap, 0.12),
];
/// Случайные таймеры, с: от и до; еда — сколько кругов жевания
const IDLE_TIME: (f64, f64) = (1.5, 5.5);
const WALK_TIME: (f64, f64) = (4.0, 8.0);
const EAT_TIMES: (f64, f64) = (1.0, 2.0);
const NAP_TIME: (f64, f64) = (8.0, 16.0);

fn between(random: &mut Mulberry32, (a, b): (f64, f64)) -> f64 {
    a + random.next() * (b - a)
}

/// За кем идёт: игрок с едой или кормушка — точка, пара или мать — сама овца (её место обновляет сервер)
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Lead {
    pub x: f64,
    pub z: f64,
    /// На кого смотреть (игрок с едой)
    pub player: i32,
    /// Номер овцы, за которой идёт
    pub sheep: Option<i32>,
}

#[derive(Clone, Copy, Debug)]
struct Knock {
    x: f64,
    z: f64,
    t: f64,
}

/// Отрезок пути «с точки в момент t0 — к цели (tx, tz) со скоростью»: клиенты сами ведут овцу по нему
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Segment {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub yaw: f64,
    pub tx: f64,
    pub tz: f64,
    pub t0: f64,
    pub speed: f64,
}

impl Segment {
    pub fn at(&self, clock: f64) -> Point {
        let (dx, dz) = (self.tx - self.x, self.tz - self.z);
        let d = hypot2(dx, dz);
        if d <= 1e-6 {
            return Point::new(self.x, self.y, self.z);
        }
        let s = d.min((self.speed * (clock - self.t0)).max(0.0));
        Point::new(self.x + dx / d * s, self.y, self.z + dz / d * s)
    }
}

/// Разовый клип поверх обычного
#[derive(Clone, Copy, Debug)]
struct Playing {
    clip: Clip,
    start: f64,
    end: f64,
}

#[derive(Clone, Debug)]
pub struct Sheep {
    pub id: i32,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub yaw: f64,
    pub herd: i32,
    pub hp: f64,
    pub sheared: bool,
    pub head_yaw: f64,
    pub head_pitch: f64,
    pub state: State,
    timer: f64,
    target: Option<(f64, f64)>,
    flee_from: (f64, f64),
    flee_side: i32,
    vy: f64,
    top: Option<f64>,
    knock: Option<Knock>,
    pub expr: Face,
    face_t: f64,
    winked: bool,
    pub hurt_t: f64,
    /// Анимация для клиентов: клип, его начало по общему времени, скорость шага
    pub clip: Clip,
    pub clip_start: f64,
    pub speed: f64,
    act: Option<Playing>,
    act_name: Option<Clip>,
    pub now: f64,
    pub look_id: i32,
    nap: bool,
    nap_t: f64,
    alert_hold: f64,
    gather_hold: f64,
    /// По одной: каждая со своей задержкой
    wake_delay: f64,
    sleep_delay: f64,
    moving: bool,
    jumped: bool,
    goal: (f64, f64),
    goal_speed: f64,
    pub seg: Option<Segment>,
    /// 0 — овца, 1 — корова, 2 — курица
    pub kind: u8,
    pub coat: i32,
    /// Минут до взрослой, 0 — взрослая
    pub young: i32,
    pub lead: Option<Lead>,
    /// Гроза — идёт к своим
    pub storm: bool,
    /// Жизнь коровы: свои клипы и свой распорядок. None — овца, курица или корова из прежней игры
    pub cow: Option<cow::Life>,
}

impl Sheep {
    pub fn new(id: i32, at: Point, herd: i32, yaw: f64) -> Self {
        let delay = f64::from(id % 7) * 0.6;
        Self {
            id,
            x: at.x,
            y: at.y,
            z: at.z,
            yaw,
            herd,
            hp: HP,
            sheared: false,
            head_yaw: 0.0,
            head_pitch: 0.0,
            state: State::Idle,
            timer: 1.0 + f64::from(id % 5) * 0.4,
            target: None,
            flee_from: (0.0, 0.0),
            flee_side: 0,
            vy: 0.0,
            top: None,
            knock: None,
            expr: Face::Base,
            face_t: 0.0,
            winked: false,
            hurt_t: 0.0,
            clip: Clip::Idle,
            clip_start: 0.0,
            speed: 0.0,
            act: None,
            act_name: None,
            now: 0.0,
            look_id: 0,
            nap: false,
            nap_t: 0.0,
            alert_hold: 0.0,
            gather_hold: 0.0,
            wake_delay: delay,
            sleep_delay: delay,
            moving: false,
            jumped: false,
            goal: (0.0, 0.0),
            goal_speed: 0.0,
            seg: None,
            kind: 0,
            coat: id % 255,
            young: 0,
            lead: None,
            storm: false,
            cow: None,
        }
    }

    /// Уже спит (из сохранения)
    pub fn put_to_sleep(&mut self) {
        (self.state, self.expr, self.clip) = (State::Sleep, Face::Sleepy, Clip::Sleep);
    }

    pub fn pos(&self) -> Point {
        Point::new(self.x, self.y, self.z)
    }

    fn away(&self, x: f64, z: f64) -> f64 {
        hypot2(x - self.x, z - self.z)
    }

    fn play(&mut self, clip: Clip, clock: f64) {
        self.act = Some(Playing { clip, start: clock, end: clock + clip.duration() });
    }

    /// Разовое дело в покое: стоит, пока клип играет
    fn start_act(&mut self, state: State, clip: Clip, clock: f64) {
        self.state = state;
        self.act_name = Some(clip);
        self.play(clip, clock);
        self.timer = clip.duration() + 0.2;
        self.expr = Face::Base;
    }

    fn show(&mut self, face: Face) {
        self.expr = face;
        self.face_t = if face == Face::Wink { 1.2 } else { 1.3 };
    }

    /// Лицо по состоянию
    fn rest_face(&self) -> Face {
        match self.state {
            State::Sleep => Face::Sleepy,
            State::Eat => Face::Happy,
            State::Flee if self.hurt_t > 0.0 => Face::Knocked,
            State::Flee => Face::Scared,
            State::Alert => Face::Surprised,
            _ => Face::Base,
        }
    }

    fn loop_clip(&self) -> Clip {
        match self.state {
            State::Sleep => Clip::Sleep,
            State::Eat => Clip::Graze,
            State::Flee => Clip::PanicRun,
            State::Alert => Clip::NoticePlayer, // разовый: заметила и держит позу, пока смотрит
            s if s.acting() && self.act_name.is_some() => self.act_name.unwrap_or(Clip::Idle),
            State::Walk => Clip::Walk, // шагает с первого же шага
            _ if self.moving => Clip::Walk,
            _ => Clip::Idle,
        }
    }

    fn update_clip(&mut self, clock: f64) {
        self.act = self.act.filter(|a| clock < a.end);
        let want = self.act.map_or_else(|| self.loop_clip(), |a| a.clip);
        if want != self.clip || self.act.is_some_and(|a| a.start != self.clip_start) {
            self.clip = want;
            self.clip_start = self.act.map_or(clock, |a| a.start);
        }
        self.speed = match want {
            Clip::PanicRun => FLEE,
            Clip::Walk => WALK,
            _ => 0.0,
        };
    }

    /// Голова — к игроку
    fn look_at(&mut self, p: &Watcher) {
        self.look_id = p.id;
        let want = atan2(-(p.x - self.x), -(p.z - self.z));
        let d = ((want - self.yaw + PI) % TAU + TAU) % TAU - PI;
        self.head_yaw = clamp(d, -LOOK_YAW, LOOK_YAW);
        let pitch = atan2(p.y + 1.62 - (self.y + 0.9), self.away(p.x, p.z).max(0.5));
        self.head_pitch = clamp(pitch, -LOOK_PITCH, LOOK_PITCH);
    }

    /// Шаг к точке. false — дальше не пройти
    fn step_toward(&mut self, tx: f64, tz: f64, speed: f64, dt: f64, w: &(impl Blocks + ?Sized)) -> bool {
        self.goal = (tx, tz); // цель движения — уходит клиентам
        self.goal_speed = speed;
        let (dx, dz) = (tx - self.x, tz - self.z);
        let d = hypot2(dx, dz);
        if d < 0.05 {
            return true;
        }
        let (ux, uz) = (dx / d, dz / d);
        self.yaw = atan2(-ux, -uz);
        let s = d.min(speed * dt);
        let (nx, nz) = (self.x + ux * s, self.z + uz * s);
        // Проверяем край тела в сторону движения
        let Some(ny) = stand_at(w, nx + ux * 0.45, nz + uz * 0.45, self.y) else { return false };
        if ny > self.y + 0.5 {
            self.jumped = true;
        }
        (self.x, self.z) = (nx, nz);
        self.y = self.y.max(ny); // вверх — сразу, вниз — падением
        true
    }

    /// Отодвинуться от соседей ближе gap: спящие и собирающиеся не залезают друг в друга
    fn separate(&mut self, others: &[Spot], w: &(impl Blocks + ?Sized)) {
        for o in others.iter().filter(|o| o.id != self.id) {
            let (dx, dz) = (self.x - o.x, self.z - o.z);
            let d = hypot2(dx, dz);
            if d >= SLEEP_GAP || (self.y - o.y).abs() > 1.5 {
                continue;
            }
            let push = (SLEEP_GAP - d) * 0.5 + 0.01;
            let id = f64::from(self.id);
            let (ux, uz) = if d > 1e-4 { (dx / d, dz / d) } else { (cos(id), sin(id)) };
            let ny = stand_at(w, self.x + ux * push, self.z + uz * push, self.y);
            if ny.is_some_and(|ny| (ny - self.y).abs() < 0.6) {
                self.x += ux * push;
                self.z += uz * push;
            }
        }
    }

    /// Куда бежать: прочь от точки испуга; side — отклонение, если прямо не пробежать
    fn flee_target(&self, side: f64) -> (f64, f64) {
        let (dx, dz) = (self.x - self.flee_from.0, self.z - self.flee_from.1);
        let d = nonzero(hypot2(dx, dz));
        let a = atan2(dz / d, dx / d) + side;
        (self.x + cos(a) * FLEE_DIST, self.z + sin(a) * FLEE_DIST)
    }

    /// Испугаться: убегать от (x, z) столько секунд; спящая просыпается
    pub fn scare(&mut self, x: f64, z: f64, time: f64, clock: f64) {
        if self.cow.is_some() {
            return self.scare_cow((x, z), clock);
        }
        if self.hurt_t <= 0.0 {
            self.play(Clip::Scared, clock);
        }
        self.state = State::Flee;
        self.nap = false;
        self.flee_from = (x, z);
        self.target = Some(self.flee_target(0.0));
        self.timer = time;
        self.face_t = 0.0;
        self.expr = self.rest_face();
    }

    /// Удар: урон, отскок, испуг. true — погибла
    pub fn hurt(&mut self, damage: f64, x: f64, z: f64, clock: f64) -> bool {
        self.hp -= damage;
        self.hurt_t = 0.6;
        if self.cow.is_some() {
            self.hurt_cow(clock);
        } else {
            self.play(Clip::Hurt, clock);
        }
        let (dx, dz) = (self.x - x, self.z - z);
        let d = nonzero(hypot2(dx, dz));
        self.knock = Some(Knock { x: dx / d * 4.0, z: dz / d * 4.0, t: 0.25 });
        self.vy = 4.0;
        self.scare(x, z, FLEE_TIME, clock);
        self.hp <= 0.0
    }

    /// Команда хоста: включить состояние. from — откуда «опасность» (игрок)
    pub fn force(&mut self, name: &str, clock: f64, from: Option<&Watcher>, random: &mut Mulberry32) -> bool {
        if self.cow.is_some() {
            return self.force_cow(name, clock, from, random);
        }
        match name {
            "crouch" | "joy_hop" => {
                self.start_act(State::Act, if name == "crouch" { Clip::Crouch } else { Clip::JoyHop }, clock);
                return true;
            }
            _ => {}
        }
        let Some(&(_, state)) = STATES.iter().find(|s| s.0 == name) else { return false };
        self.act = None;
        self.nap = false;
        self.alert_hold = 0.0;
        self.face_t = 0.0;
        match state {
            State::Flee => {
                let (x, z) = from.map_or((self.x + 1.0, self.z), |p| (p.x, p.z));
                self.scare(x, z, FLEE_TIME, clock);
                return true;
            }
            State::Yawn => {
                self.start_act(State::Yawn, Clip::Yawn, clock);
                return true;
            }
            State::Stretch => {
                self.start_act(State::Stretch, Clip::Stretch, clock);
                return true;
            }
            State::Act => {
                self.start_act(State::Act, Clip::JoyHop, clock);
                return true;
            }
            State::Sleep => (self.nap, self.nap_t) = (true, 12.0),
            State::Alert => {
                self.alert_hold = 5.0;
                if let Some(p) = from {
                    self.look_at(p);
                }
            }
            State::Eat => self.timer = 4.8,
            State::Walk => {
                let a = random.next() * TAU;
                self.target = Some((self.x + cos(a) * 5.0, self.z + sin(a) * 5.0));
                self.timer = 8.0;
            }
            State::Gather => self.gather_hold = 6.0,
            State::Idle => self.timer = 3.0,
        }
        self.state = state;
        self.expr = self.rest_face();
        true
    }

    /// Шаг поведения
    pub fn step(&mut self, ctx: &mut Ctx<'_, impl Blocks + ?Sized>) {
        self.now = ctx.clock;
        if self.cow.is_some() {
            return self.step_cow(ctx);
        }
        self.behave(ctx);
        if self.jumped && self.act.is_none() {
            self.play(Clip::Jump, ctx.clock);
        }
        self.update_clip(ctx.clock);
    }

    /// Падение, отскок от удара, всплытие
    fn fall(&mut self, ctx: &mut Ctx<'_, impl Blocks + ?Sized>) {
        let (w, dt) = (ctx.world, ctx.dt);
        self.top = self.top.or(Some(self.y));
        if let Some(k) = &mut self.knock {
            let (x, z) = (self.x + k.x * dt, self.z + k.z * dt);
            k.t -= dt;
            if k.t <= 0.0 {
                self.knock = None;
            }
            if stand_at(w, x, z, self.y + 0.5).is_some() {
                (self.x, self.z) = (x, z);
            }
        }
        if !solid_at(w, self.x, self.y - 0.05, self.z) || self.vy > 0.0 {
            let chicken = self.kind == 2;
            self.vy = (self.vy - 20.0 * dt).max(if chicken { -2.4 } else { -50.0 });
            let mut y = self.y + self.vy * dt;
            if self.vy < 0.0 && solid_at(w, self.x, y, self.z) {
                y = y.floor() + 1.0;
                self.vy = 0.0;
            }
            self.y = y;
        } else {
            self.vy = 0.0;
        }
        if water_at(w, self.x, self.y + 0.3, self.z) {
            self.y += 1.5 * dt;
        }
        let ground = solid_at(w, self.x, self.y - 0.05, self.z) && self.vy <= 0.0;
        let n = landing(w, self.pos(), &mut self.top, ground);
        if n > 0 && self.kind != 2 {
            ctx.events.push(Event::Fall { id: self.id, damage: n }); // курица слетает, хлопая крыльями
        }
    }

    fn behave(&mut self, ctx: &mut Ctx<'_, impl Blocks + ?Sized>) {
        let (w, dt, clock) = (ctx.world, ctx.dt, ctx.clock);
        let part = day_part(ctx.phase);
        self.moving = false;
        self.jumped = false;
        self.goal_speed = 0.0;
        if self.hurt_t > 0.0 {
            self.hurt_t -= dt;
        }
        // Короткое лицо прошло — лицо по состоянию
        if self.face_t > 0.0 {
            self.face_t -= dt;
            if self.face_t <= 0.0 {
                self.expr = self.rest_face();
            }
        }
        self.fall(ctx);

        if let Some(lead) = self.lead
            && self.hurt_t <= 0.0
            && !matches!(self.state, State::Act | State::Flee)
        {
            self.look_id = lead.player;
            self.expr = Face::Happy;
            let speed = WALK * if self.young != 0 { 1.35 } else { 1.15 };
            self.moving = self.away(lead.x, lead.z) > 1.2 && self.step_toward(lead.x, lead.z, speed, dt, w);
            self.state = if self.moving { State::Walk } else { State::Idle };
            self.target = Some((lead.x, lead.z));
            self.timer = 0.4;
            return;
        }
        let herd = ctx.herd;
        if let Some(h) = herd.filter(|_| self.storm && self.state == State::Idle)
            && self.away(h.x, h.z) > 2.0
        {
            (self.target, self.state, self.timer) = (Some((h.x, h.z)), State::Walk, 2.0);
        }
        // Ближний игрок
        let mut near: Option<(&Watcher, f64)> = None;
        for p in ctx.players.iter().filter(|p| (p.y - self.y).abs() <= 4.0) {
            let d = self.away(p.x, p.z);
            if near.is_none_or(|n| d < n.1) {
                near = Some((p, d));
            }
        }

        // Не крадущийся игрок совсем рядом — убегаем (и будим)
        if let Some((p, d)) = near
            && d < SCARE_R
            && !p.sneak
            && self.state != State::Flee
        {
            self.scare(p.x, p.z, FLEE_TIME, clock);
            ctx.events.push(Event::Scare { x: self.x, z: self.z, from: (p.x, p.z) });
        }
        let near = near.filter(|n| n.1 < ALERT_R).map(|n| n.0);
        if self.state == State::Flee {
            self.flee(ctx);
        } else if part != Part::Day || self.state == State::Sleep {
            self.night(ctx, part, near);
        } else {
            self.sleep_delay = f64::from(self.id % 7) * 0.6;
            self.day(ctx, near);
        }
    }

    fn flee(&mut self, ctx: &mut Ctx<'_, impl Blocks + ?Sized>) {
        self.timer -= ctx.dt;
        let (tx, tz) = self.target.unwrap_or_else(|| self.flee_target(0.0));
        self.target = Some((tx, tz));
        if !self.step_toward(tx, tz, FLEE, ctx.dt, ctx.world) {
            // Упёрлась — новая цель вбок (то в одну, то в другую сторону)
            self.flee_side = (self.flee_side + 1) % 4;
            let side = if self.flee_side % 2 != 0 { 1.0 } else { -1.0 } * (PI / 2.5);
            self.target = Some(self.flee_target(side * if self.flee_side > 1 { 1.6 } else { 1.0 }));
        } else if self.away(tx, tz) < 0.3 {
            self.target = Some(self.flee_target(0.0));
        }
        self.moving = true;
        if self.timer <= 0.0 {
            self.state = State::Idle;
            self.timer = 1.0 + ctx.random.next() * 2.0;
            self.expr = Face::Base;
        }
    }

    fn wake(&mut self, clock: f64, extra: f64) {
        self.state = State::Idle;
        self.play(Clip::Wake, clock);
        self.timer = Clip::Wake.duration() + extra;
        self.show(Face::Yawn);
    }

    /// Вечер и ночь: стадо собирается и спит рядом друг с другом
    fn night(&mut self, ctx: &mut Ctx<'_, impl Blocks + ?Sized>, part: Part, near: Option<&Watcher>) {
        let (w, dt) = (ctx.world, ctx.dt);
        let members = ctx.herd.map_or(&[][..], |h| h.members);
        if self.state == State::Sleep {
            if self.nap {
                // Дрёма (днём или по команде): по таймеру
                self.nap_t -= dt;
                if self.nap_t <= 0.0 {
                    self.nap = false;
                    self.wake(ctx.clock, ctx.random.next() * 2.0);
                } else if let Some(p) = near {
                    self.look_at(p);
                }
                return;
            }
            if part == Part::Day {
                // Рассвет: просыпаемся по одной
                self.wake_delay -= dt;
                if self.wake_delay <= 0.0 {
                    self.wake(ctx.clock, ctx.random.next() * 3.0);
                    self.wake_delay = f64::from(self.id % 7) * 0.6;
                }
            } else if let Some(p) = near {
                self.look_at(p); // к крадущемуся только поворачивает голову
            }
            self.separate(members, w);
            return;
        }
        // Идём к своим и ложимся (одиночка — где застало)
        let herd = ctx.herd.filter(|h| h.members.len() >= 2);
        if let Some(h) = herd
            && self.away(h.x, h.z) >= 0.6 + 0.3 * h.members.len() as f64
        {
            self.state = State::Gather;
            self.expr = Face::Base;
            if !self.step_toward(h.x, h.z, WALK, dt, w) {
                self.timer = 0.0;
            }
            self.moving = true;
            self.separate(members, w);
            return;
        }
        self.separate(members, w);
        if part == Part::Night {
            self.sleep_delay -= dt; // засыпают по одной — отсчёт с наступления ночи
        }
        if part == Part::Night && self.sleep_delay <= 0.0 {
            self.state = State::Sleep;
            self.face_t = 0.0;
            self.expr = Face::Sleepy;
            self.sleep_delay = f64::from(self.id % 7) * 0.6;
        } else {
            self.state = State::Gather;
        }
    }

    fn day(&mut self, ctx: &mut Ctx<'_, impl Blocks + ?Sized>, near: Option<&Watcher>) {
        let (w, dt, clock) = (ctx.world, ctx.dt, ctx.clock);
        if self.alert_hold > 0.0 {
            self.alert_hold -= dt;
        }
        if self.state == State::Alert && self.alert_hold > 0.0 {
            return; // включено командой — держит
        }
        // Насторожилась, если рядом не крадущийся игрок; к крадущемуся — только поворачивает голову
        if let Some(p) = near {
            self.look_at(p);
            if p.sneak && !self.winked && self.state != State::Eat {
                self.winked = true;
                self.show(Face::Wink);
            }
            if !p.sneak && p.looks_at(self) && !self.state.acting() {
                self.state = State::Alert;
                self.expr = Face::Surprised;
                return;
            }
        } else {
            let k = (1.0 - dt * 3.0).max(0.0);
            self.head_yaw *= k;
            self.head_pitch *= k;
            if self.head_yaw.abs() < 0.02 {
                self.look_id = 0;
            }
            self.winked = false; // ушёл — в следующий раз снова подмигнёт
        }
        if self.state == State::Alert {
            self.state = State::Idle;
            self.timer = 0.5 + ctx.random.next();
            self.expr = Face::Base;
        }
        let herd = ctx.herd.filter(|h| h.members.len() > 1);
        if let Some(h) = herd.filter(|_| self.state == State::Gather && self.gather_hold > 0.0) {
            // Включено командой днём: идёт к своим, пока не дойдёт (или 6 с)
            self.gather_hold -= dt;
            if self.away(h.x, h.z) > 0.6 + 0.3 * h.members.len() as f64 && self.step_toward(h.x, h.z, WALK, dt, w) {
                self.moving = true;
                self.separate(h.members, w);
                return;
            }
            self.gather_hold = 0.0;
        }
        if self.state == State::Gather {
            self.state = State::Idle;
        }
        match self.state {
            s if s.acting() => {
                self.timer -= dt;
                if self.timer <= 0.0 {
                    self.state = State::Idle;
                    self.timer = between(ctx.random, IDLE_TIME);
                    self.act_name = None;
                }
            }
            State::Eat => {
                self.timer -= dt;
                if self.timer <= 0.0 {
                    // Отрастание подтверждает сервер после проверки травы
                    let at = [floor(self.x), floor(self.y) - 1, floor(self.z)];
                    ctx.events.push(Event::Eat { id: self.id, at });
                    self.state = State::Idle;
                    self.timer = 2.0 + ctx.random.next() * 3.0;
                    self.expr = Face::Base;
                }
            }
            State::Walk => {
                let (tx, tz) = self.target.unwrap_or((self.x, self.z));
                let ok = self.step_toward(tx, tz, WALK, dt, w);
                self.moving = true;
                self.timer -= dt;
                if !ok || self.timer <= 0.0 || self.away(tx, tz) < 0.15 {
                    self.state = State::Idle;
                    self.timer = 1.5 + ctx.random.next() * 4.0;
                }
            }
            _ => {
                self.timer -= dt;
                if self.timer <= 0.0 {
                    self.choose(ctx.world, herd, ctx.random, clock);
                }
            }
        }
    }

    /// Постояла — следующее дело по весам
    fn choose(&mut self, w: &(impl Blocks + ?Sized), herd: Option<Herd>, random: &mut Mulberry32, clock: f64) {
        let far = herd.is_some_and(|h| self.away(h.x, h.z) > HERD_R);
        let below: Id = w.get(floor(self.x), floor(self.y) - 1, floor(self.z));
        let next = if far { Plan::Walk } else { pick(random, tables().tuft[below as usize] > 0) };
        match next {
            Plan::Idle => self.timer = between(random, IDLE_TIME),
            Plan::Eat => {
                self.state = State::Eat;
                self.timer = 2.4 * round(between(random, EAT_TIMES)); // целыми кругами жевания
                self.expr = Face::Happy;
            }
            Plan::Nap => {
                self.state = State::Sleep;
                self.nap = true;
                self.nap_t = between(random, NAP_TIME);
                self.face_t = 0.0;
                self.expr = Face::Sleepy;
            }
            Plan::Yawn => self.start_act(State::Yawn, Clip::Yawn, clock),
            Plan::Stretch => self.start_act(State::Stretch, Clip::Stretch, clock),
            Plan::Crouch => self.start_act(State::Act, Clip::Crouch, clock),
            Plan::JoyHop => self.start_act(State::Act, Clip::JoyHop, clock),
            Plan::Headbutt => self.start_act(State::Act, Clip::Headbutt, clock),
            Plan::Walk => {
                // Новая цель рядом со стадом (отставшая — сначала к своим)
                let r = if far { 2.0 } else { 3.0 + random.next() * 5.0 };
                let a = random.next() * TAU;
                let center = herd.map_or((self.x, self.z), |h| (h.x, h.z));
                let from = if far { center } else { (self.x, self.z) };
                let (mut tx, mut tz) = (from.0 + cos(a) * r, from.1 + sin(a) * r);
                let k = hypot2(tx - center.0, tz - center.1);
                if herd.is_some() && k > HERD_R {
                    tx = center.0 + (tx - center.0) * HERD_R / k;
                    tz = center.1 + (tz - center.1) * HERD_R / k;
                }
                self.target = Some((tx, tz));
                self.state = State::Walk;
                self.timer = between(random, WALK_TIME);
            }
        }
    }

    /// После шага: нужен ли новый отрезок пути? true — обновлён
    pub fn update_segment(&mut self, clock: f64) -> bool {
        let moving = self.goal_speed > 0.0;
        let same = self.seg.is_some_and(|seg| {
            let p = seg.at(clock);
            moving == (seg.speed > 0.0)
                && !(moving && (hypot2(self.goal.0 - seg.tx, self.goal.1 - seg.tz) > 0.5 || self.goal_speed != seg.speed))
                && hypot2(p.x - self.x, p.z - self.z) <= SEG_TOLERANCE
                && (p.y - self.y).abs() <= 0.3
                && (moving || (((self.yaw - seg.yaw + PI * 3.0) % TAU) - PI).abs() <= 0.3)
        });
        if same {
            return false;
        }
        let (tx, tz) = if moving { self.goal } else { (self.x, self.z) };
        let speed = if moving { self.goal_speed } else { 0.0 };
        self.seg = Some(Segment { x: self.x, y: self.y, z: self.z, yaw: self.yaw, tx, tz, t0: clock, speed });
        true
    }
}

fn nonzero(d: f64) -> f64 {
    if d == 0.0 || d.is_nan() { 1.0 } else { d }
}

fn pick(random: &mut Mulberry32, on_grass: bool) -> Plan {
    let list = || WEIGHTS.iter().filter(|(p, _)| *p != Plan::Eat || on_grass);
    let mut r = random.next() * list().map(|w| w.1).sum::<f64>();
    for (plan, w) in list() {
        r -= w;
        if r <= 0.0 {
            return *plan;
        }
    }
    Plan::Idle
}

fn water_at(w: &(impl Blocks + ?Sized), x: f64, y: f64, z: f64) -> bool {
    is_water(w.at(x, y, z))
}

/// Где можно встать рядом с высотой y: новая высота ног; None — стена, обрыв, вода
pub fn stand_at(w: &(impl Blocks + ?Sized), x: f64, z: f64, y: f64) -> Option<f64> {
    let solid = |y: f64| solid_at(w, x, y, z);
    let foot = y.floor();
    let here = &tables().home[w.at(x, foot, z) as usize];
    if here.as_ref().is_some_and(|h| h.barrier) {
        return None;
    }
    if solid(foot) {
        // Ступенька в 1 блок — запрыгнуть, если над ней свободно на высоту овцы
        return (!solid(foot + 1.0) && !solid(foot + 2.0)).then_some(foot + 1.0);
    }
    if solid(foot + 1.0) {
        return None; // голова упрётся
    }
    for k in 0..=MAX_DROP {
        let y = foot - f64::from(k);
        if water_at(w, x, y, z) {
            return None;
        }
        if solid(y - 1.0) {
            return (!water_at(w, x, y - 1.0, z)).then_some(y);
        }
    }
    None
}

/// Что делает стадо: ночью спит, на закате собирается
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Part {
    Day,
    Evening,
    Night,
}

/// phase: 0 — восход, 0.25 — полдень, 0.5 — закат, 0.75 — полночь
pub fn day_part(phase: f64) -> Part {
    let h = sin(phase * TAU);
    if h < 0.02 {
        Part::Night
    } else if phase > 0.25 && phase < 0.75 && h < 0.2 {
        Part::Evening // солнце садится
    } else {
        Part::Day
    }
}

/// Игрок глазами животных
#[derive(Clone, Copy, Debug, Default)]
pub struct Watcher {
    pub id: i32,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    /// Куда смотрит; None — неизвестно, считаем, что на овцу
    pub yaw: Option<f64>,
    pub pitch: f64,
    pub sneak: bool,
    /// Что в руке
    pub feed: Option<Item>,
}

impl Watcher {
    /// Овца в пределах 30° от взгляда
    pub fn looks_at(&self, sh: &Sheep) -> bool {
        let Some(yaw) = self.yaw else { return true };
        let cp = cos(self.pitch);
        let (dx, dy, dz) = (-sin(yaw) * cp, sin(self.pitch), -cos(yaw) * cp);
        let (tx, ty, tz) = (sh.x - self.x, sh.y + 0.7 - (self.y + 1.62), sh.z - self.z);
        (dx * tx + dy * ty + dz * tz) / nonzero(hypot(&[tx, ty, tz])) > cos(30.0 * PI / 180.0)
    }
}

/// Где сейчас овца стада
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Spot {
    pub id: i32,
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

/// Стадо: середина (овца, ближайшая к среднему положению, — она стоит на земле) и где кто сейчас
#[derive(Clone, Copy, Debug)]
pub struct Herd<'a> {
    pub x: f64,
    pub z: f64,
    pub members: &'a [Spot],
}

impl<'a> Herd<'a> {
    pub fn of(members: &'a [Spot]) -> Option<Self> {
        let n = members.len() as f64;
        let mx = members.iter().map(|m| m.x).sum::<f64>() / n;
        let mz = members.iter().map(|m| m.z).sum::<f64>() / n;
        let mut best: Option<(&Spot, f64)> = None;
        for m in members {
            let d = hypot2(m.x - mx, m.z - mz);
            if best.is_none_or(|(b, bd)| d < bd || (d == bd && m.id < b.id)) {
                best = Some((m, d));
            }
        }
        best.map(|(m, _)| Self { x: m.x, z: m.z, members })
    }
}

/// Что случилось за шаг — разбирает сервер
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Event {
    /// Съела дёрн под собой
    Eat {
        id: i32,
        at: [i32; 3],
    },
    /// Испугалась — соседи тоже
    Scare {
        x: f64,
        z: f64,
        from: (f64, f64),
    },
    Fall {
        id: i32,
        damage: i32,
    },
}

/// Всё, что нужно овце для шага. clock — общее игровое время, с
pub struct Ctx<'a, W: ?Sized> {
    pub world: &'a W,
    pub dt: f64,
    pub phase: f64,
    pub clock: f64,
    pub players: &'a [Watcher],
    pub herd: Option<Herd<'a>>,
    pub random: &'a mut Mulberry32,
    pub events: &'a mut Vec<Event>,
}
