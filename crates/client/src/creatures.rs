//! Животные и враги рядом: где они сейчас, куда смотрят и на каком расстоянии под прицелом. Поведение считает сервер,
//! здесь — плавный показ его снимков. Позы и рисование — отдельно.

use std::collections::{BTreeMap, HashMap};
use std::f64::consts::{PI, TAU};

use dreamland_core::blocks::shapes::{Blocks, ray_box};
use dreamland_core::math::{Mulberry32, Point, atan2, clamp, exp, floor, hypot2};
use dreamland_core::mobs::anim::{Action, Animator};
use dreamland_core::mobs::cow::{BOXES, grown};
use dreamland_core::mobs::enemies::{Blow, Kind, Species, State as FoeState, body, rules};
use dreamland_core::mobs::motion::{Corpse, Playback, Track};
use dreamland_core::mobs::sheep::clips::{self, Clip};
use dreamland_core::mobs::sheep::faces::Face;
use dreamland_core::mobs::sheep::rig::{HITBOX, Hitbox, to_local, turned};
use dreamland_core::mobs::sheep::{LOOK_PITCH, LOOK_YAW, Pack, Segment};
use dreamland_core::protocol::from_server::Enemies;
use glam::DAffine3;

use crate::figure::{at, turn_to};
use crate::light::Rgb;
use crate::mobs::bones::SNAPS;
use crate::mobs::flock::Body;
use crate::mobs::foe::Moment;
use crate::mobs::{bear, bones, cow, crag, foe, stock};
use crate::particles::Kind as Mote;
use crate::sight::Sight;

/// Погибшая овца лежит на боку столько секунд
const LIE: f64 = 3.2;
/// Мобов в кадре
const CROWD: usize = 256;
/// Половина ширины тела животного: по ней видно, на чём оно лежит
const HALF: f64 = 0.3;
/// Пасть открыта — через столько секунд, как встал на рёв
const ROAR: f64 = 0.5;
/// Спящая ниже на столько блоков
const SLEEP_DROP: f64 = 3.0 / 16.0;

/// Что случилось в стаде за кадр
#[derive(Clone, PartialEq, Debug)]
pub enum BeastNews {
    /// Погибшая исчезла
    Gone(Point),
    /// Голос или шаг: звук, громкость, слышно не дальше
    Sound { id: i32, name: String, gain: f64, near: f64 },
    /// Частицы: вид, где и сколько
    Puff(String, Point, u32),
}

#[derive(Clone, Debug)]
pub struct Beast {
    pub at: Point,
    off: Point,
    pub yaw: f64,
    pub head_yaw: f64,
    pub head_pitch: f64,
    pub seg: Segment,
    /// 0 — овца, 1 — корова, 2 — курица
    pub kind: u8,
    /// 15 — новорождённый, 0 — взрослый
    pub young: i32,
    pub coat: i32,
    pub sheared: bool,
    pub growing: bool,
    pub falling: bool,
    pub state: usize,
    pub look: i32,
    pub face: Face,
    pub clip: Clip,
    pub clip_start: f64,
    pub speed: f64,
    pub asleep: bool,
    /// Попали — краснеет, с
    pub flash: f64,
    /// Погибла в этот момент общего времени
    pub died: Option<f64>,
    corpse: Corpse,
    /// До следующего голоса, с
    pub voice: f64,
    /// Насколько спит курица, 0…1
    pub nap: f64,
    pub body: Body,
    /// Лицо в этом кадре
    pub shown: Face,
    /// В кадре
    pub seen: bool,
    /// Коробки курицы: место и цвет
    pub boxes: Vec<(DAffine3, Rgb)>,
    /// Корова из Blender
    pub cow: Option<Box<cow::Puppet>>,
    /// Клип, выбранный отладкой, и до какого момента его играть
    pub forced: Option<(Clip, f64)>,
}

impl Beast {
    pub fn running(&self) -> bool {
        self.seg.speed > 0.0
    }

    #[cfg(test)]
    pub fn set_running(&mut self, on: bool) {
        self.seg.speed = f64::from(u8::from(on));
    }

    /// Как она звучит вместо овечьего голоса
    pub fn voice(&self, name: &str) -> Option<&'static str> {
        let who = usize::from(self.kind.min(2));
        let own = name == "bleat" || (name == "sheepHurt" && (who > 0 || self.young > 0));
        own.then(|| if self.young > 0 { ["lamb", "calf", "chick"] } else { ["bleat", "moo", "cluck"] }[who])
    }

    pub fn scale(&self) -> f64 {
        grown(self.young) * [1.0, 1.25, 0.65][usize::from(self.kind.min(2))]
    }

    /// Коробка, в которую целятся, — в системе зверя
    pub fn hitbox(&self) -> Hitbox {
        let mut b = *HITBOX;
        let mut k = self.scale();
        if let Some(cow) = &self.cow {
            (b, k) = (BOXES[usize::from(cow.lying())], grown(self.young));
        } else if self.asleep {
            b.y[1] -= SLEEP_DROP;
        }
        Hitbox { x: b.x.map(|v| v * k), y: b.y.map(|v| v * k), z: b.z.map(|v| v * k) }
    }
}

pub struct Herd {
    pub list: BTreeMap<i32, Beast>,
    pub clock: f64,
    animator: Animator,
    frame: i64,
    /// Звук клипа → когда можно снова: на всё стадо
    quiet: HashMap<String, f64>,
}

impl Default for Herd {
    fn default() -> Self {
        Self { list: BTreeMap::new(), clock: 0.0, animator: clips::animator(), frame: 0, quiet: HashMap::new() }
    }
}

/// Звук от клипов — не чаще
fn pause(sound: &str) -> f64 {
    match sound {
        "step:grass" => 0.12,
        "snore" => 1.8,
        "break:grass" => 0.3,
        _ => 0.1,
    }
}

impl Herd {
    pub fn upsert(&mut self, list: &[Pack], random: &mut Mulberry32) {
        for p in list {
            let [id, state, clip, start, x, y, z, yaw, tx, tz, t0, speed, face, flags, look] = *p;
            let (id, flags) = (id as i32, flags as i32);
            let seg = Segment { x, y, z, yaw, tx, tz, t0, speed };
            let now = seg.at(self.clock);
            let clip = Clip::ALL[clip as usize];
            let new = !self.list.contains_key(&id);
            let b = self.list.entry(id).or_insert_with(|| Beast {
                at: now,
                off: Point::default(),
                yaw,
                head_yaw: 0.0,
                head_pitch: 0.0,
                seg,
                kind: 0,
                young: 0,
                coat: 0,
                sheared: false,
                growing: false,
                falling: false,
                state: 0,
                look: 0,
                face: Face::ALL[0],
                clip,
                clip_start: start,
                speed: 0.0,
                asleep: false,
                flash: 0.0,
                died: None,
                corpse: Corpse::default(),
                voice: 3.0 + random.next() * 8.0,
                nap: 0.0,
                body: Body::new(&self.animator, id),
                shown: Face::ALL[0],
                seen: false,
                boxes: Vec::new(),
                cow: None,
                forced: None,
            });
            let before = (b.clip_start, b.speed);
            // Новый отрезок: разница с тем, что на экране, плавно уйдёт; далеко — сразу на место
            b.seg = seg;
            b.off = Point::new(b.at.x - now.x, b.at.y - now.y, b.at.z - now.z);
            if b.off.x.powi(2) + b.off.y.powi(2) + b.off.z.powi(2) > 9.0 {
                b.off = Point::default();
            }
            (b.sheared, b.growing) = (flags & 1 != 0, flags & 2 != 0);
            (b.kind, b.young, b.coat) = (((flags >> 2) & 3) as u8, (flags >> 4) & 15, (flags >> 8) & 255);
            b.falling = y < b.at.y - 0.08;
            (b.state, b.look, b.face) = (state as usize, look as i32, Face::ALL[face as usize]);
            let changed = std::mem::replace(&mut b.clip, clip) != clip;
            b.clip_start = start;
            if speed > 0.0 {
                b.speed = speed; // стоит — темп шага прежний
            }
            b.asleep = clip == Clip::Sleep;
            if b.kind == 1 {
                let puppet = b.cow.get_or_insert_with(|| Box::new(cow::Puppet::new(flags, b.state, clip, start, speed > 0.0)));
                puppet.tell(flags, b.state, clip, start, speed > 0.0, self.clock);
                b.asleep = puppet.lying();
            }
            (b.body.show.sent, b.body.show.asleep) = (b.face, b.asleep);
            if (new || changed || before != (b.clip_start, b.speed)) && b.forced.is_none() {
                b.body.play(&self.animator, clip as usize, start, b.speed, self.clock);
            }
        }
    }

    /// `when` — погибла в этот момент: падает, где стояла, и лежит; None — просто ушла
    pub fn remove(&mut self, id: i32, when: Option<f64>) {
        match (self.list.get_mut(&id), when) {
            (Some(b), Some(when)) => {
                b.died = Some(when);
                b.forced = None;
                b.body.die(&self.animator, when, self.clock);
                if let Some(cow) = &mut b.cow {
                    cow.die(when, self.clock);
                }
            }
            _ => drop(self.list.remove(&id)),
        }
    }

    /// `look` — где игрок с таким номером
    pub fn update(
        &mut self,
        dt: f64,
        clock: f64,
        world: &impl Blocks,
        sight: &Sight,
        look: impl Fn(i32) -> Option<Point>,
        random: &mut Mulberry32,
    ) -> Vec<BeastNews> {
        self.clock = clock;
        self.frame += 1;
        let (k, fade) = (1.0 - exp(-dt * 10.0), exp(-dt * 8.0));
        let (mut news, mut drawn) = (Vec::new(), 0);
        self.list.retain(|&id, b| {
            if b.died.is_some() {
                let r = HALF * b.scale();
                b.corpse.settle(world, &mut b.at, r, dt);
            } else {
                let to = b.seg.at(clock);
                b.off = Point::new(b.off.x * fade, b.off.y * fade, b.off.z * fade);
                b.at = Point::new(to.x + b.off.x, to.y + b.off.y, to.z + b.off.z);
                let moving = b.seg.speed > 0.0 && hypot2(to.x - b.seg.tx, to.z - b.seg.tz) > 0.02;
                let want = if moving { atan2(b.seg.x - b.seg.tx, b.seg.z - b.seg.tz) } else { b.seg.yaw };
                b.yaw += turn_to(b.yaw, want) * (dt * 12.0).min(1.0);
                // Голова — к игроку, на которого смотрит
                let seen = Some(b.look).filter(|&id| id != 0).and_then(&look);
                let (yaw, pitch) = seen.map_or((0.0, 0.0), |p| {
                    let d = hypot2(p.x - b.at.x, p.z - b.at.z);
                    let yaw = turn_to(b.yaw, atan2(b.at.x - p.x, b.at.z - p.z));
                    let up = atan2(p.y + 1.62 - (b.at.y + 0.9), d.max(0.5));
                    (clamp(yaw, -LOOK_YAW, LOOK_YAW), clamp(up, -LOOK_PITCH, LOOK_PITCH))
                });
                b.head_yaw += (yaw - b.head_yaw) * k;
                b.head_pitch += (pitch - b.head_pitch) * k;
            }
            b.flash = (b.flash - dt).max(0.0);
            if b.died.is_some_and(|t| clock >= t + LIE) {
                news.push(BeastNews::Gone(b.at));
                return false;
            }
            if b.forced.is_some_and(|(_, until)| clock >= until) {
                b.forced = None;
                b.body.play(&self.animator, b.clip as usize, b.clip_start, b.speed, clock);
            }
            b.shown = b.body.show.step(dt, random);
            // Корова мычит, когда открывает рот; остальные — когда вздумается
            let mouth = b.cow.as_mut().filter(|c| c.known);
            if let Some(cow) = mouth {
                if b.died.is_none() && cow.moos(clock) {
                    news.push(BeastNews::Sound { id, name: "bleat".into(), gain: 0.8, near: 16.0 });
                }
            } else if !b.asleep && b.died.is_none() {
                b.voice -= dt;
                if b.voice <= 0.0 {
                    b.voice = 6.0 + random.next() * 12.0;
                    news.push(BeastNews::Sound { id, name: "bleat".into(), gain: 0.8, near: 16.0 });
                }
            }
            let r = if b.cow.is_some() { 1.7 } else { 1.1 }; // корова длиннее, а погибшая ложится вбок
            b.seen = drawn < CROWD && sight.sees(Point::new(b.at.x, b.at.y + 0.6, b.at.z), r);
            drawn += usize::from(b.seen);
            if !b.seen {
                b.body.hide();
                if let Some(cow) = &mut b.cow {
                    cow.hide();
                }
                return true;
            }
            if let Some(cow) = &mut b.cow {
                cow.step(clock);
                return true;
            }
            let far = sight.eye.distance(b.at);
            if b.kind > 0 {
                let mut boxes = std::mem::take(&mut b.boxes);
                boxes.clear();
                stock::draw(b, id, clock, far, dt, &mut |place, color| boxes.push((place, color)));
                b.boxes = boxes;
                return true;
            }
            let place = (at(b.at), b.yaw);
            let turn = self.frame + i64::from(id);
            let head = [b.head_yaw, b.head_pitch];
            for e in b.body.step(&mut self.animator, clock, dt, far, turn, place, head) {
                match e.action {
                    Action::Face { face, dur } => b.body.show.event = Face::find(&face).map(|f| (f, dur)),
                    Action::Particles { kind, part, at, n } => {
                        news.push(BeastNews::Puff(kind, b.body.pivot(part, place, at), n));
                    }
                    Action::Sound { name, gain, near } => {
                        if self.quiet.get(&name).is_none_or(|&t| t <= clock) {
                            self.quiet.insert(name.clone(), clock + pause(&name));
                            news.push(BeastNews::Sound { id, name, gain, near });
                        }
                    }
                }
            }
            true
        });
        news
    }

    /// Живые от ближних к дальним
    pub fn by_distance(&self, p: Point) -> Vec<i32> {
        let mut near: Vec<_> =
            self.list.iter().filter(|(_, b)| b.died.is_none()).map(|(&id, b)| (b.at.distance(p), id)).collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        near.into_iter().map(|n| n.1).collect()
    }

    pub fn nearest(&self, p: Point, max: f64) -> Option<i32> {
        self.by_distance(p).first().copied().filter(|id| self.list[id].at.distance(p) < max)
    }

    /// Отладка: лицо только на этом экране; None — снова от сервера
    pub fn set_face(&mut self, id: i32, face: Option<Face>) -> Option<Face> {
        let b = self.list.get_mut(&id)?;
        b.body.show.forced = face.map(|f| (f, f64::INFINITY));
        Some(face.unwrap_or(b.face))
    }

    /// Отладка: клип только на этом экране. Цикл играет столько секунд, разовый — один раз
    pub fn set_clip(&mut self, id: i32, clip: Option<Clip>, seconds: f64) -> Option<Clip> {
        let b = self.list.get_mut(&id)?;
        b.forced = clip.map(|c| {
            let of = &clips::CLIPS.list[c as usize];
            (c, self.clock + if of.looped { seconds } else { of.duration + 0.4 })
        });
        match clip {
            Some(c) => b.body.try_on(&self.animator, c as usize, self.clock),
            None => b.body.play(&self.animator, b.clip as usize, b.clip_start, b.speed, self.clock),
        }
        Some(clip.unwrap_or(b.clip))
    }

    /// Ближайшая на луче; хитбокс повёрнут вместе с ней
    pub fn pick(&self, eye: Point, dir: Point, max: f64) -> Option<(i32, f64)> {
        let mut best = (0, max);
        for (&id, b) in self.list.iter().filter(|(_, b)| b.died.is_none()) {
            let Hitbox { x, y, z } = b.hitbox();
            let area = [x[0], y[0], z[0], x[1], y[1], z[1]];
            let d = ray_box(to_local(eye, b.at, b.yaw), turned(dir, b.yaw), &area);
            if d < best.1 {
                best = (id, d);
            }
        }
        (best.1 < max).then_some(best)
    }
}

/// Враг
#[derive(Clone, Debug)]
pub struct Foe {
    pub kind: Kind,
    pub armed: bool,
    /// Каким приёмом бьёт Камнеспин или медведь
    pub blow: Option<Blow>,
    pub at: Point,
    track: Track,
    /// Погиб: снимки сервера его больше не двигают
    corpse: Option<Corpse>,
    pub yaw: f64,
    heading: f64,
    pub state: FoeState,
    /// Сколько уже в этом состоянии, с
    pub age: f64,
    pub hp: i64,
    pub target: i64,
    pub fire: bool,
    serial: i64,
    pub fade: f64,
    pub flash: f64,
    pub route: Option<Vec<Point>>,
    pub body: Frame,
    /// Фаза шага: полный круг — два шага
    phase: f64,
    /// Ударил: звук уже был
    struck: bool,
    /// Сколько костей уже встало на место
    snap: usize,
    /// Когда подаст голос; когда вспыхнет, бросит искры или поднимет пыль снова
    next: f64,
    flame: f64,
}

/// Модель врага и где её части в этом кадре
#[derive(Clone, Debug)]
pub struct Frame {
    pub rig: Rig,
    /// Места коробок; пусто — ещё не показывали
    pub places: Vec<DAffine3>,
    pub blade: Option<DAffine3>,
    /// В кадре
    pub seen: bool,
}

#[derive(Clone, Debug)]
pub enum Rig {
    Plain(foe::Rig),
    Bony(bones::Rig),
    Rocky(crag::Rig),
    Furry(bear::Rig),
}

impl Frame {
    fn new(kind: Kind, id: i64, armed: bool) -> Self {
        let rig = match kind {
            Kind::Skeleton => Rig::Bony(bones::Rig::new(id, armed)),
            Kind::Crag => Rig::Rocky(crag::Rig::new(id)),
            Kind::Bear => Rig::Furry(bear::Rig::new(id)),
            _ => Rig::Plain(foe::Rig::new(kind, id)),
        };
        Self { rig, places: Vec::new(), blade: None, seen: false }
    }
}

impl Foe {
    /// Поза вблизи — каждый кадр, издали — только место
    fn pose(&mut self, id: i64, t: f64, dt: f64, travel: f64, near: bool) {
        let c = self.species();
        let still = !near && !self.body.places.is_empty() && !matches!(self.state, FoeState::Death | FoeState::Rise);
        let m = Moment {
            id,
            at: at(self.at),
            yaw: self.yaw,
            state: self.state,
            blow: self.blow,
            age: self.age,
            flash: self.flash,
            fade: self.fade,
            hunts: self.target != 0,
            dt,
            t,
            speed: travel / dt.max(0.001),
            phase: self.phase,
        };
        let (root, body) = (m.root(), &mut self.body);
        (body.places, body.blade) = match &mut body.rig {
            Rig::Plain(r) if still => (r.place(root), None),
            Rig::Plain(r) => (r.pose(&m, c), None),
            Rig::Rocky(r) if still => (r.place(root), None),
            Rig::Rocky(r) => (r.pose(&m, c), None),
            Rig::Furry(r) if still => (r.place(root), None),
            Rig::Furry(r) => (r.pose(&m, c), None),
            Rig::Bony(r) if still => r.place(root),
            Rig::Bony(r) => r.pose(&m, c),
        };
    }

    fn sounds(&mut self, t: f64, before: f64, random: &mut Mulberry32, news: &mut Vec<FoeNews>) {
        let c = self.species();
        let mut say = |event| news.push(FoeNews::Sound(self.kind, event, self.at));
        if (before / PI).floor() != (self.phase / PI).floor() && self.state != FoeState::Attack {
            say("step");
        }
        // Кости, со стуком встающие на место
        while self.state == FoeState::Rise && SNAPS.get(self.snap).is_some_and(|k| self.age >= k * c.rise) {
            self.snap += 1;
            say("bone");
        }
        // Медведь в погоне голоса не подаёт: он уже проревел
        let bear = self.kind == Kind::Bear;
        if self.hp != 0 && t > self.next && !matches!(self.state, FoeState::Bones | FoeState::Rise) && !(bear && self.target != 0)
        {
            say("idle");
            self.next = t + rules::QUIET + random.next() * rules::QUIET_EXTRA;
        }
        if self.kind == Kind::Crag {
            self.pound(t, news);
        } else if bear && self.state == FoeState::Alert && !self.struck && self.age >= ROAR {
            self.struck = true;
            say("roar");
        } else if self.state == FoeState::Attack && !self.struck && self.age >= self.blow.map_or(c.contact, |b| b.rules().contact)
        {
            self.struck = true;
            say(if self.armed { "blade" } else { "strike" });
        }
    }

    /// Приёмы Камнеспина: искры в замахе, пыль за тараном, волна от удара
    fn pound(&mut self, t: f64, news: &mut Vec<FoeNews>) {
        let Some(blow) = self.blow else { return };
        let (a, at, yaw) = (blow.rules(), self.at, self.yaw);
        let (ram, slam) = (blow == Blow::Rush, blow == Blow::Slam);
        let spot = |angle: f64, r: f64, up: f64| Point::new(at.x + angle.sin() * r, at.y + up, at.z + angle.cos() * r);
        if self.state == FoeState::PrepareAttack && t >= self.flame {
            self.flame = t + 0.08;
            news.push(FoeNews::Puff(Mote::Spark, spot(yaw, 0.55, 1.35), 2));
        }
        if ram && self.state == FoeState::Attack && t >= self.flame {
            self.flame = t + 0.055;
            news.push(FoeNews::Puff(Mote::Dust, spot(yaw, 0.0, 0.12), 3));
        }
        // Таран бьёт, когда остановился
        let landed = if ram { self.state == FoeState::Recovery } else { self.state == FoeState::Attack && self.age >= a.contact };
        if self.struck || !landed {
            return;
        }
        self.struck = true;
        news.push(FoeNews::Sound(self.kind, "strike", at));
        let n = if slam { 32 } else { 13 };
        let (kind, up) = match blow {
            Blow::Slam => (Mote::Dust, 0.1),
            Blow::Rush => (Mote::Dust, 0.45),
            _ => (Mote::Spark, 1.18),
        };
        for i in 0..n {
            let k = f64::from(i);
            let angle = if slam { TAU * k / f64::from(n) } else { (k / f64::from(n - 1) - 0.5) * 2.0 * a.arc.acos() };
            let r = a.range * if slam { 0.93 } else { 0.76 };
            news.push(FoeNews::Puff(kind, spot(yaw + angle, r, up), if slam { 2 } else { 1 }));
        }
    }

    pub fn species(&self) -> &'static Species {
        self.kind.species(self.armed)
    }
    /// Рост и половина ширины сейчас
    pub fn size(&self) -> (f64, f64) {
        body(self.species(), self.state)
    }
}

/// Что сыграть и пустить из-за врагов
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum FoeNews {
    /// Голос, шаг, удар: какой враг, что и где
    Sound(Kind, &'static str, Point),
    Puff(Mote, Point, u32),
}

#[derive(Default)]
pub struct Foes {
    pub list: BTreeMap<i64, Foe>,
    t: f64,
    playback: Playback,
    pub count: i64,
    pub ms: f64,
    pub aggressive: bool,
}

impl Foes {
    pub fn receive(&mut self, m: &Enemies, random: &mut Mulberry32) -> Vec<FoeNews> {
        let t = m.t.unwrap_or(0.0);
        self.playback.receive(t);
        let shown = self.playback.at.unwrap_or(t);
        (self.count, self.ms, self.aggressive) = (m.count, m.ms, m.aggressive);
        self.list.retain(|id, _| m.list.iter().any(|e| e.id == *id));
        let mut news = Vec::new();
        for e in &m.list {
            let new = !self.list.contains_key(&e.id);
            let f = self.list.entry(e.id).or_insert_with(|| Foe {
                kind: e.kind,
                armed: e.armed,
                blow: e.blow,
                at: e.at,
                track: Track::default(),
                corpse: None,
                yaw: e.yaw,
                heading: e.yaw,
                state: e.state,
                age: e.age,
                hp: e.hp,
                target: e.target,
                fire: e.fire,
                serial: e.serial,
                fade: e.fade,
                flash: 0.0,
                route: None,
                body: Frame::new(e.kind, e.id, e.armed),
                phase: 0.0,
                struck: false,
                snap: 0,
                next: self.t + random.next() * 6.0,
                flame: 0.0,
            });
            let above = |up: f64| Point::new(e.at.x, e.at.y + up, e.at.z);
            if f.serial != e.serial {
                f.flash = 0.23;
                news.push(FoeNews::Puff(Mote::Hit, above(f.size().0 * 0.6), 4));
            }
            if new || f.state != e.state {
                f.struck = false;
                let mut say = |event| news.push(FoeNews::Sound(e.kind, event, f.at));
                match e.state {
                    FoeState::Rise => {
                        // Пришёл, когда скелет уже собирается: стук прошлых костей не догоняем
                        f.snap = SNAPS.iter().filter(|&k| k * f.species().rise < e.age - 0.2).count();
                        say("rise");
                        news.push(FoeNews::Puff(Mote::Dust, above(0.2), 7));
                    }
                    // Плиты рассыпаются в пыль
                    FoeState::Death if e.kind == Kind::Crag => news.push(FoeNews::Puff(Mote::Dust, above(0.25), 14)),
                    FoeState::Death => say("death"),
                    FoeState::Attack if e.armed => say("swing"),
                    FoeState::PrepareAttack => say("ready"),
                    FoeState::Recovery if e.kind == Kind::Rustle => say("land"),
                    _ => {}
                }
            }
            f.track.push(t, e.at, shown);
            if e.state == FoeState::Death {
                f.corpse.get_or_insert_default();
            }
            (f.state, f.age, f.hp, f.target, f.blow) = (e.state, e.age, e.hp, e.target, e.blow);
            (f.fire, f.serial, f.fade) = (e.fire, e.serial, e.fade);
            f.heading = if f.corpse.is_some() { f.yaw } else { e.yaw };
            f.route.clone_from(&e.route);
        }
        news
    }

    pub fn update(&mut self, dt: f64, world: &impl Blocks, sight: &Sight, random: &mut Mulberry32) -> Vec<FoeNews> {
        let mut news = Vec::new();
        self.t += dt;
        self.playback.step(dt);
        let (t, Some(shown)) = (self.t, self.playback.at) else { return news };
        for (&id, f) in &mut self.list {
            let was = f.at;
            if let Some(corpse) = &mut f.corpse {
                corpse.settle(world, &mut f.at, f.kind.species(f.armed).r, dt);
            } else {
                f.at = f.track.read(shown, dt);
            }
            let travel = f.at.flat(was);
            f.yaw += turn_to(f.yaw, f.heading) * (1.0 - exp(-dt * 16.0));
            f.age += dt;
            f.flash = (f.flash - dt).max(0.0);
            let (c, far, before) = (f.species(), sight.eye.distance(f.at), f.phase);
            let walk = c.walking.filter(|w| travel / dt.max(0.001) < w.0);
            f.phase += travel * TAU / walk.map_or(c.stride, |w| w.1);
            if far < rules::SOUND_RANGE {
                f.sounds(t, before, random, &mut news);
            }
            let middle = Point::new(f.at.x, f.at.y + c.h * 0.5, f.at.z);
            let loaded = world.loaded(floor(f.at.x), 0, floor(f.at.z)).is_some();
            f.body.seen = far <= rules::RENDER && sight.sees(middle, c.h + 1.0) && loaded;
            if !f.body.seen {
                continue;
            }
            if f.fire && t > f.flame {
                f.flame = t + 0.07;
                news.push(FoeNews::Puff(Mote::Flame, Point::new(f.at.x, f.at.y + random.next() * c.h, f.at.z), 3));
            }
            f.pose(id, t, dt, travel, far < rules::STRIDE_RANGE);
        }
        news
    }

    pub fn pick(&self, eye: Point, dir: Point, max: f64) -> Option<(i64, f64)> {
        let mut best = (0, max);
        for (&id, f) in self.list.iter().filter(|(_, f)| f.hp > 0) {
            let (h, r) = f.size();
            let Point { x, y, z } = f.at;
            let d = ray_box(eye, dir, &[x - r, y, z - r, x + r, y + h, z + r]);
            if d < best.1 {
                best = (id, d);
            }
        }
        (best.1 < max).then_some(best)
    }
}
