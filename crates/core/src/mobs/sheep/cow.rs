//! Как живёт корова: те же заботы, что у овцы, но дела собраны из клипов Blender и идут их чередом.
//!
//! Стоит → идёт → стоит; опускает голову → щиплет → поднимает; ложится → спит → встаёт; удар → испуг → бег. Клип сам
//! ничего не двигает: шаг и бег идут на месте, а вперёд корову ведёт здесь скорость, с которой копыта не скользят.

use super::clips::Clip;
use super::faces::Face;
use super::rig::Hitbox;
use super::*;
use crate::mobs::cow::{BOXES, CowAnimation, GAIT, grown};

/// Голова и бок впереди середины тела: ступеньку корова видит раньше, чем упрётся
const REACH: f64 = 0.55;
/// Столько бежит с испуга, с
const RUN_TIME: f64 = 4.0;
/// Ещё раз заинтересуется игроком не раньше, с: от и до
const CURIOUS_AGAIN: (f64, f64) = (10.0, 20.0);
/// Спят не ближе друг к другу
const ROOM: f64 = 1.5;
/// За едой: дальше — трусит, ближе — подходит шагом
const HURRY: f64 = 3.5;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Whim {
    Walk,
    Eat,
    Stand,
    Look,
    Swish,
    Moo,
    Lick,
    Shake,
    Hop,
    Nap,
}

/// Веса дел в покое. Есть можно только на траве
const WHIMS: [(Whim, f64); 10] = [
    (Whim::Walk, 3.5),
    (Whim::Eat, 3.5),
    (Whim::Stand, 1.6),
    (Whim::Look, 1.6),
    (Whim::Swish, 1.2),
    (Whim::Moo, 1.0),
    (Whim::Lick, 0.6),
    (Whim::Shake, 0.5),
    (Whim::Hop, 0.15),
    (Whim::Nap, 0.12),
];
/// Телёнок скачет чаще
const PLAYFUL: f64 = 1.2;

/// Прыжок на ступеньку: откуда и куда
#[derive(Clone, Copy, PartialEq, Debug)]
struct Leap {
    from: Point,
    to: Point,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Life {
    /// Клип и когда начался, по общему времени: ровно это видят все игроки
    pub anim: CowAnimation,
    pub start: f64,
    /// Когда кончится то, чем занята сейчас
    until: f64,
    /// Раньше этого игрок ей не интересен
    curious: f64,
    leap: Option<Leap>,
    /// Уже бежала, когда ударили: второй раз замирать от испуга не будет
    bolted: bool,
}

impl Life {
    fn play(&mut self, anim: CowAnimation, start: f64) {
        // Цикл, который уже идёт, заново не начинается
        if anim != self.anim || !anim.looped() {
            (self.anim, self.start) = (anim, start);
        }
    }

    /// Занята разовым делом: его доигрывает до конца
    fn busy(&self, clock: f64) -> bool {
        !self.anim.looped() && clock < self.start + self.anim.duration()
    }

    /// Ближайший конец круга: отсюда следующий клип продолжает без шва
    fn round(&self, clock: f64) -> f64 {
        let all = self.anim.duration();
        self.start + ((clock - self.start) / all).ceil().max(1.0) * all
    }

    pub fn lying(&self) -> bool {
        matches!(self.anim, CowAnimation::LieDown | CowAnimation::Sleep)
    }
}

impl CowAnimation {
    /// Ближайшее по смыслу из клипов прежней коровы — для игроков, у которых игра старее
    fn before(self) -> Clip {
        match self {
            Self::Walk => Clip::Walk,
            Self::Run => Clip::PanicRun,
            Self::Jump => Clip::Jump,
            Self::EatStart | Self::EatLoop | Self::EatEnd => Clip::Graze,
            Self::LieDown | Self::Sleep => Clip::Sleep,
            Self::WakeUp => Clip::Wake,
            Self::Hurt => Clip::Hurt,
            Self::Scared => Clip::Scared,
            Self::Moo => Clip::Yawn,
            Self::Curious => Clip::NoticePlayer,
            Self::ShakeBody => Clip::Stretch,
            Self::Death => Clip::Death,
            Self::Idle | Self::IdleLookAround | Self::Chew | Self::LickNose | Self::TailSwish => Clip::Idle,
        }
    }
}

impl Sheep {
    /// У коровы начинается своя жизнь
    pub fn come_alive(&mut self, clock: f64) {
        if self.kind != 1 || self.cow.is_some() {
            return;
        }
        let sleeps = self.state == State::Sleep;
        let anim = if sleeps { CowAnimation::Sleep } else { CowAnimation::Idle };
        // Стадо не шагает и не дышит в ногу
        let start = clock - f64::from(self.id % 13) * 0.29;
        let until = clock + self.timer;
        self.cow = Some(Life { anim, start, until, curious: clock, leap: None, bolted: false });
        self.dress();
    }

    /// Телёнок меньше — и шаг у него короче
    fn stride(&self, run: bool) -> f64 {
        grown(self.young) * if run { GAIT.run } else { GAIT.walk }
    }

    /// По чему попадают; у остальных зверей коробка одна на всех
    pub fn hitbox(&self) -> Hitbox {
        let Some(life) = &self.cow else { return *super::rig::HITBOX };
        let (b, k) = (BOXES[usize::from(life.lying())], grown(self.young));
        Hitbox { x: b.x.map(|v| v * k), y: b.y.map(|v| v * k), z: b.z.map(|v| v * k) }
    }

    /// То же самое словами прежней игры: состояние, клип, лицо
    fn dress(&mut self) {
        let Some(life) = &self.cow else { return };
        (self.clip, self.clip_start) = (life.anim.before(), life.start);
        self.speed = self.goal_speed;
        self.expr = match self.state {
            State::Act => Face::Happy,
            _ => self.rest_face(),
        };
    }

    pub(super) fn step_cow(&mut self, ctx: &mut Ctx<'_, impl Blocks + ?Sized>) {
        let Some(mut life) = self.cow.take() else { return };
        let clock = ctx.clock;
        self.moving = false;
        self.goal_speed = 0.0;
        self.hurt_t = (self.hurt_t - ctx.dt).max(0.0);
        // После удара на бегу замирать некогда
        let end = life.start + life.anim.duration();
        if life.anim == CowAnimation::Hurt && life.bolted && clock >= end {
            life.play(CowAnimation::Run, end);
            life.until = end + RUN_TIME;
        }
        (life.anim, life.start) = life.anim.settled(life.start, clock);
        if !self.leap(&mut life, clock) {
            self.fall(ctx);
            self.live(&mut life, ctx);
        }
        self.cow = Some(life);
        self.dress();
    }

    /// Прыжок: приседает на месте, летит вперёд, пока копыта в воздухе, и приземляется. Дугу рисует клип, здесь — только
    /// путь с одной высоты на другую: дважды корова не подпрыгивает
    fn leap(&mut self, life: &mut Life, clock: f64) -> bool {
        let Some(l) = life.leap else { return false };
        let (up, down) = GAIT.air;
        let t = clock - life.start;
        let k = ((t - up) / (down - up)).clamp(0.0, 1.0);
        let part = |a: f64, b: f64, k: f64| a + (b - a) * k;
        // Наверху — раньше, чем над краем: в блок не войдёт
        self.x = part(l.from.x, l.to.x, k);
        self.z = part(l.from.z, l.to.z, k);
        self.y = part(l.from.y, l.to.y, (k * 2.0).min(1.0));
        if k > 0.0 && k < 1.0 {
            self.goal = (l.to.x, l.to.z);
            self.goal_speed = l.from.flat(l.to) / (down - up);
            self.moving = true;
        }
        if t >= life.anim.duration() {
            life.leap = None;
        }
        self.top = Some(self.y);
        true
    }

    /// Шаг к точке. false — дальше не пройти
    fn go(&mut self, life: &mut Life, (tx, tz): (f64, f64), run: bool, ctx: &Ctx<'_, impl Blocks + ?Sized>) -> bool {
        let speed = self.stride(run);
        let (dx, dz) = (tx - self.x, tz - self.z);
        let d = hypot2(dx, dz);
        if d < 0.05 {
            return true;
        }
        let (ux, uz) = (dx / d, dz / d);
        let s = d.min(speed * ctx.dt);
        let ahead = |far: f64| stand_at(ctx.world, self.x + ux * far, self.z + uz * far, self.y);
        let Some(ny) = ahead(s + REACH) else { return false };
        self.yaw = atan2(-ux, -uz);
        if ny > self.y + 0.5 {
            // Ступенька: прыгает, только если там хватит места
            let far = REACH * 2.0;
            if ahead(far) != Some(ny) {
                return false;
            }
            let from = self.pos();
            life.leap = Some(Leap { from, to: Point::new(self.x + ux * far, ny, self.z + uz * far) });
            life.play(CowAnimation::Jump, ctx.clock);
            return true;
        }
        self.goal = (tx, tz);
        self.goal_speed = speed;
        (self.x, self.z) = (self.x + ux * s, self.z + uz * s);
        self.y = self.y.max(ny);
        self.moving = true;
        life.play(if run { CowAnimation::Run } else { CowAnimation::Walk }, ctx.clock);
        true
    }

    /// Встать и постоять столько кругов
    fn rest(&mut self, life: &mut Life, clock: f64, rounds: i32) {
        self.state = State::Idle;
        let was = life.anim;
        life.play(CowAnimation::Idle, clock);
        let from = if was == CowAnimation::Idle { clock } else { life.start };
        life.until = from + f64::from(rounds.max(1)) * CowAnimation::Idle.duration();
    }

    /// Свободна ли: стоит на ногах с поднятой головой. Жующая сперва дощипывает и поднимает голову, лежащая — встаёт
    fn free(&mut self, life: &mut Life, clock: f64) -> bool {
        match life.anim {
            CowAnimation::EatLoop => {
                life.until = life.until.min(life.round(clock));
                self.graze(life, clock);
                false
            }
            CowAnimation::Sleep => {
                self.rise(life, clock);
                false
            }
            _ => !life.busy(clock),
        }
    }

    /// Щиплет траву; дощипав — поднимает голову
    fn graze(&mut self, life: &mut Life, clock: f64) -> bool {
        let done = life.anim == CowAnimation::EatLoop && clock >= life.until;
        if done {
            life.play(CowAnimation::EatEnd, life.until);
            self.state = State::Idle;
            life.until = life.start + life.anim.duration();
        }
        done
    }

    fn rise(&mut self, life: &mut Life, clock: f64) {
        self.state = State::Idle;
        self.nap = false;
        life.play(CowAnimation::WakeUp, clock);
        life.until = clock + CowAnimation::WakeUp.duration() + 1.0;
        self.wake_delay = f64::from(self.id % 7) * 0.6;
    }

    fn once(&mut self, life: &mut Life, anim: CowAnimation, clock: f64) {
        self.state = State::Act;
        life.play(anim, clock);
        life.until = clock + anim.duration();
    }

    fn live(&mut self, life: &mut Life, ctx: &mut Ctx<'_, impl Blocks + ?Sized>) {
        let clock = ctx.clock;
        let mut near: Option<(&Watcher, f64)> = None;
        for p in ctx.players.iter().filter(|p| (p.y - self.y).abs() <= 4.0) {
            let d = self.away(p.x, p.z);
            if near.is_none_or(|n| d < n.1) {
                near = Some((p, d));
            }
        }
        self.look_id = 0;
        // За едой, парой или матерью
        if let Some(lead) = self.lead.filter(|_| self.state != State::Flee) {
            return self.follow(life, lead, ctx);
        }
        // Не крадущийся игрок совсем рядом — убегает, и соседи с ней
        if let Some((p, d)) = near
            && d < SCARE_R
            && !p.sneak
            && self.state != State::Flee
        {
            self.fright(life, (p.x, p.z), clock);
            ctx.events.push(Event::Scare { x: self.x, z: self.z, from: (p.x, p.z) });
        }
        let part = day_part(ctx.phase);
        if self.state == State::Flee {
            self.bolt(life, ctx);
        } else if self.state == State::Sleep {
            self.sleep(life, part, ctx);
        } else if life.busy(clock) || (self.state == State::Act && clock < life.until) {
            // Разовое дело доигрывает
        } else if part != Part::Day {
            self.settle_down(life, part, ctx);
        } else {
            self.sleep_delay = f64::from(self.id % 7) * 0.6;
            self.graze_and_roam(life, near.filter(|n| n.1 < ALERT_R).map(|n| n.0), ctx);
        }
    }

    fn follow(&mut self, life: &mut Life, lead: Lead, ctx: &Ctx<'_, impl Blocks + ?Sized>) {
        let clock = ctx.clock;
        if !self.free(life, clock) {
            return;
        }
        self.nap = false;
        self.look_id = lead.player;
        let d = self.away(lead.x, lead.z);
        // К человеку — не вплотную: голова у неё впереди; к своим и к кормушке — ближе
        let stop = if lead.player != 0 { 1.9 } else { 1.3 };
        let going = matches!(life.anim, CowAnimation::Walk | CowAnimation::Run);
        let run = d > if life.anim == CowAnimation::Run { HURRY - 1.0 } else { HURRY };
        if d > if going { stop } else { stop + 0.4 } && self.go(life, (lead.x, lead.z), run, ctx) {
            self.state = State::Walk;
            self.target = Some((lead.x, lead.z));
            life.until = clock + 0.4;
        } else if going || self.state != State::Idle {
            self.rest(life, clock, 1);
        }
    }

    fn fright(&mut self, life: &mut Life, from: (f64, f64), clock: f64) {
        let ran = self.state == State::Flee;
        self.state = State::Flee;
        self.nap = false;
        self.flee_from = from;
        self.target = Some(self.flee_target(0.0));
        if ran {
            life.until = clock + RUN_TIME;
        } else if life.leap.is_none() {
            life.play(CowAnimation::Scared, clock);
        }
    }

    pub(super) fn scare_cow(&mut self, from: (f64, f64), clock: f64) {
        let Some(mut life) = self.cow.take() else { return };
        // От удара уже идёт Hurt: за ним испуг придёт сам
        if life.anim == CowAnimation::Hurt {
            (self.state, self.nap, self.flee_from) = (State::Flee, false, from);
            self.target = Some(self.flee_target(0.0));
        } else {
            self.fright(&mut life, from, clock);
        }
        self.cow = Some(life);
        self.dress();
    }

    pub(super) fn hurt_cow(&mut self, clock: f64) {
        if let Some(life) = &mut self.cow {
            life.leap = None;
            life.bolted = life.anim == CowAnimation::Run || (life.anim == CowAnimation::Hurt && life.bolted);
            life.play(CowAnimation::Hurt, clock);
        }
    }

    /// Замерла от испуга — и бежит, а отбежав, переходит на шаг
    fn bolt(&mut self, life: &mut Life, ctx: &mut Ctx<'_, impl Blocks + ?Sized>) {
        let clock = ctx.clock;
        if matches!(life.anim, CowAnimation::Hurt | CowAnimation::Scared) {
            life.until = life.start + life.anim.duration() + RUN_TIME;
            if life.anim == CowAnimation::Hurt && !life.bolted {
                life.until += CowAnimation::Scared.duration();
            }
            return;
        }
        if clock >= life.until {
            life.bolted = false;
            let to = (self.x - sin(self.yaw) * 2.0, self.z - cos(self.yaw) * 2.0);
            (self.state, self.target) = (State::Walk, Some(to));
            life.until = clock + 6.0;
            return self.walk(life, ctx);
        }
        for _ in 0..5 {
            let to = self.target.unwrap_or_else(|| self.flee_target(0.0));
            if self.go(life, to, true, ctx) {
                self.target = Some(if self.away(to.0, to.1) < 0.3 { self.flee_target(0.0) } else { to });
                return;
            }
            // Упёрлась — вбок, то в одну сторону, то в другую
            self.flee_side = (self.flee_side + 1) % 4;
            let side = if self.flee_side % 2 != 0 { 1.0 } else { -1.0 } * (PI / 2.5);
            self.target = Some(self.flee_target(side * if self.flee_side > 1 { 1.6 } else { 1.0 }));
        }
        life.play(CowAnimation::Idle, clock); // бежать некуда
    }

    fn walk(&mut self, life: &mut Life, ctx: &mut Ctx<'_, impl Blocks + ?Sized>) {
        let to = self.target.unwrap_or((self.x, self.z));
        if ctx.clock >= life.until || self.away(to.0, to.1) < 0.1 || !self.go(life, to, false, ctx) {
            self.rest(life, ctx.clock, 1 + ctx.random.below(2));
        }
    }

    fn sleep(&mut self, life: &mut Life, part: Part, ctx: &mut Ctx<'_, impl Blocks + ?Sized>) {
        if life.anim != CowAnimation::Sleep {
            return; // ещё ложится
        }
        if self.nap {
            if ctx.clock >= life.until {
                self.rise(life, ctx.clock);
            }
        } else if part == Part::Day {
            // Рассвет: встают по одной
            self.wake_delay -= ctx.dt;
            if self.wake_delay <= 0.0 {
                self.rise(life, ctx.clock);
            }
        }
    }

    fn lie_down(&mut self, life: &mut Life, clock: f64, nap: Option<f64>) {
        self.state = State::Sleep;
        self.nap = nap.is_some();
        life.play(CowAnimation::LieDown, clock);
        life.until = clock + CowAnimation::LieDown.duration() + nap.unwrap_or(0.0);
        self.sleep_delay = f64::from(self.id % 7) * 0.6;
    }

    /// Вечер и ночь: идёт к своим, выбирает место и ложится
    fn settle_down(&mut self, life: &mut Life, part: Part, ctx: &mut Ctx<'_, impl Blocks + ?Sized>) {
        let clock = ctx.clock;
        if !self.free(life, clock) {
            return;
        }
        let herd = ctx.herd.filter(|h| h.members.len() >= 2);
        let far = |s: &Self, h: &Herd| s.away(h.x, h.z) >= 1.4 + 0.6 * h.members.len() as f64;
        if let Some(h) = herd.filter(|h| far(self, h)) {
            self.state = State::Gather;
            if self.go(life, (h.x, h.z), false, ctx) {
                return;
            }
        }
        // Место занято — отходит та, что пришла позже
        let close = |o: &&Spot| o.id < self.id && self.away(o.x, o.z) < ROOM && (o.y - self.y).abs() < 1.5;
        if let Some(o) = ctx.herd.and_then(|h| h.members.iter().find(close)) {
            let (dx, dz) = (self.x - o.x, self.z - o.z);
            let d = hypot2(dx, dz);
            let id = f64::from(self.id);
            let (ux, uz) = if d > 1e-4 { (dx / d, dz / d) } else { (cos(id), sin(id)) };
            self.state = State::Gather;
            if self.go(life, (o.x + ux * (ROOM + 0.3), o.z + uz * (ROOM + 0.3)), false, ctx) {
                return;
            }
        }
        if life.anim != CowAnimation::Idle {
            self.rest(life, clock, 1);
        }
        self.state = State::Gather;
        if part == Part::Night {
            self.sleep_delay -= ctx.dt;
            if self.sleep_delay <= 0.0 {
                self.lie_down(life, clock, None);
            }
        }
    }

    fn graze_and_roam(&mut self, life: &mut Life, near: Option<&Watcher>, ctx: &mut Ctx<'_, impl Blocks + ?Sized>) {
        let clock = ctx.clock;
        // Заметила, что на неё смотрят: повернулась и разглядывает
        if let Some(p) = near.filter(|p| clock >= life.curious && p.looks_at(self))
            && self.free(life, clock)
        {
            self.state = State::Alert;
            self.look_id = p.id;
            self.yaw = atan2(self.x - p.x, self.z - p.z);
            life.play(CowAnimation::Curious, clock);
            life.until = clock + CowAnimation::Curious.duration();
            life.curious = life.until + between(ctx.random, CURIOUS_AGAIN);
            return;
        }
        match self.state {
            State::Eat => {
                if self.graze(life, clock) {
                    let at = [floor(self.x), floor(self.y) - 1, floor(self.z)];
                    ctx.events.push(Event::Eat { id: self.id, at });
                    // Наелась — часто ещё и жуёт жвачку
                    self.act_name = (ctx.random.next() < 0.6).then_some(Clip::Graze);
                }
            }
            State::Walk => self.walk(life, ctx),
            State::Idle => {
                if self.act_name.take().is_some() {
                    life.play(CowAnimation::Chew, clock);
                    life.until = life.start + f64::from(3 + ctx.random.below(3)) * CowAnimation::Chew.duration();
                } else if let Some(h) = ctx.herd.filter(|h| self.storm && self.away(h.x, h.z) > 2.5) {
                    (self.state, self.target) = (State::Walk, Some((h.x, h.z)));
                    life.until = clock + 6.0;
                } else if clock >= life.until {
                    self.fancy(life, ctx);
                }
            }
            _ => self.rest(life, clock, 1),
        }
    }

    /// Постояла — чем заняться дальше
    fn fancy(&mut self, life: &mut Life, ctx: &mut Ctx<'_, impl Blocks + ?Sized>) {
        let clock = ctx.clock;
        let herd = ctx.herd.filter(|h| h.members.len() > 1);
        let lost = herd.is_some_and(|h| self.away(h.x, h.z) > HERD_R);
        let below = ctx.world.get(floor(self.x), floor(self.y) - 1, floor(self.z));
        let grass = tables().tuft[below as usize] > 0;
        let weight = |&(w, k): &(Whim, f64)| match w {
            Whim::Eat if !grass => 0.0,
            Whim::Hop if self.young > 0 => k + PLAYFUL,
            _ => k,
        };
        let mut r = ctx.random.next() * WHIMS.iter().map(weight).sum::<f64>();
        let mut pick = Whim::Stand;
        for w in &WHIMS {
            r -= weight(w);
            if r <= 0.0 {
                pick = w.0;
                break;
            }
        }
        // Следующий клип — точно с конца круга: поза там та же самая
        let from = if life.anim == CowAnimation::Idle { clock.min(life.until.max(clock - 0.2)) } else { clock };
        match if lost { Whim::Walk } else { pick } {
            Whim::Stand => self.rest(life, clock, 1 + ctx.random.below(2)),
            Whim::Look => {
                life.play(CowAnimation::IdleLookAround, from);
                life.until = life.start + life.anim.duration();
            }
            Whim::Swish => self.once(life, CowAnimation::TailSwish, from),
            Whim::Moo => self.once(life, CowAnimation::Moo, from),
            Whim::Lick => self.once(life, CowAnimation::LickNose, from),
            Whim::Shake => self.once(life, CowAnimation::ShakeBody, from),
            Whim::Hop => self.once(life, CowAnimation::Jump, from),
            Whim::Nap => self.lie_down(life, clock, Some(between(ctx.random, (12.0, 25.0)))),
            Whim::Eat => self.start_eating(life, from, 2 + ctx.random.below(3)),
            Whim::Walk => {
                let center = herd.map_or((self.x, self.z), |h| (h.x, h.z));
                let from = if lost { center } else { (self.x, self.z) };
                let (r, a) = (1.5 + ctx.random.next() * 3.5, ctx.random.next() * TAU);
                self.target = Some((from.0 + cos(a) * r, from.1 + sin(a) * r));
                self.state = State::Walk;
                life.until = clock + between(ctx.random, (5.0, 12.0));
                self.walk(life, ctx);
            }
        }
    }

    fn start_eating(&mut self, life: &mut Life, clock: f64, rounds: i32) {
        self.state = State::Eat;
        life.play(CowAnimation::EatStart, clock);
        life.until = clock + CowAnimation::EatStart.duration() + f64::from(rounds) * CowAnimation::EatLoop.duration();
    }

    /// Команда хоста или фермы: состояние по-овечьи или клип по имени из Blender
    pub(super) fn force_cow(&mut self, name: &str, clock: f64, from: Option<&Watcher>, random: &mut Mulberry32) -> bool {
        let Some(mut life) = self.cow.take() else { return false };
        life.leap = None;
        self.act_name = None;
        let mut known = true;
        let danger = from.map_or((self.x + 1.0, self.z), |p| (p.x, p.z));
        match name {
            "idle" => self.rest(&mut life, clock, 1),
            "walk" => {
                let a = random.next() * TAU;
                (self.state, self.target) = (State::Walk, Some((self.x + cos(a) * 5.0, self.z + sin(a) * 5.0)));
                life.until = clock + 12.0;
            }
            "eat" => self.start_eating(&mut life, clock, 2),
            "sleep" => self.lie_down(&mut life, clock, Some(12.0)),
            "alert" => {
                self.state = State::Alert;
                if let Some(p) = from {
                    self.yaw = atan2(self.x - p.x, self.z - p.z);
                }
                life.play(CowAnimation::Curious, clock);
            }
            "flee" => {
                self.state = State::Idle;
                self.fright(&mut life, danger, clock);
            }
            "gather" => (self.state, self.target, life.until) = (State::Walk, None, clock),
            // Покормили — облизывается
            "joy_hop" => self.once(&mut life, CowAnimation::LickNose, clock),
            "yawn" => self.once(&mut life, CowAnimation::Moo, clock),
            "stretch" => self.once(&mut life, CowAnimation::ShakeBody, clock),
            "act" | "crouch" => self.once(&mut life, CowAnimation::TailSwish, clock),
            other => match CowAnimation::find(other) {
                None | Some(CowAnimation::Death) => known = false,
                // Остальные клипы — как есть; цикл повторится столько раз, чтобы его разглядеть
                Some(anim) if anim.looped() => {
                    self.state = State::Act;
                    life.play(anim, clock);
                    life.until = clock + (6.0 / anim.duration()).ceil() * anim.duration();
                }
                Some(anim) => self.once(&mut life, anim, clock),
            },
        }
        self.cow = Some(life);
        self.dress();
        known
    }
}
