//! Фигурка игрока: шаги, присед, питьё, подъём на уступ, взмахи — одно и то же у других игроков и у своего в третьем
//! лице. Здесь позы; из чего сложена модель — в [`crate::models`].

use std::collections::BTreeMap;
use std::f64::consts::PI;

use dreamland_art::gear::Part as Limb;
use dreamland_core::config::PLAYER_HALF_W;
use dreamland_core::items::Item;
use dreamland_core::items::gear::Worn;
use dreamland_core::math::{Point, smoothstep};
use dreamland_core::protocol::from_server::{Moved, Player};
use dreamland_core::survival::SURVIVAL;
use glam::{DAffine3, DQuat, DVec3, EulerRot};

use crate::flask::is_flask;
use crate::hand::{Gesture, PX, has_model};
use crate::light::{Glow, Rgb};

/// Наклон туловища в приседе, ноги отведены назад, модель ниже
const CROUCH_LEAN: f64 = 0.49;
const CROUCH_LEGS: f64 = 0.3;
const CROUCH_DROP: f64 = 0.1;
/// Пьёт: рука вперёд и вверх и чуть внутрь — кисть у рта, голова запрокинута
const DRINK_ARM: f64 = 2.1;
const DRINK_IN: f64 = -0.45;
const DRINK_HEAD: f64 = 0.2;
/// Край уступа в стольких блоках перед плечом
const CLIMB_REACH: f64 = 0.42;
const SHOULDER: f64 = 22.0 * PX;
/// Плащ чуть отставлен, на бегу откидывается и колышется
const CAPE_AT: DVec3 = DVec3::new(0.0, 11.9 * PX, 3.1 * PX);
const CAPE_REST: f64 = 0.07;
const CAPE_RUN: f64 = 0.62;
const CAPE_WAVE: f64 = 0.09;

const CROUCH_RATE: f64 = 30.0;
const DRINK_RATE: f64 = 12.0;
const FLOW_RATE: f64 = 5.0;
const CLIMB_IN: f64 = 26.0;
const CLIMB_OUT: f64 = 9.0;
const EDGE_RATE: f64 = 20.0;
/// Присланное место догоняется за столько
const FOLLOW: f64 = 15.0;
/// Попали — модель краснеет на столько секунд
pub const FLASH: f64 = 0.35;

pub fn turn_to(a: f64, b: f64) -> f64 {
    (b - a).sin().atan2((b - a).cos())
}

pub fn at(p: Point) -> DVec3 {
    DVec3::new(p.x, p.y, p.z)
}

fn ease(rate: f64, dt: f64) -> f64 {
    if dt > 0.0 { 1.0 - (-dt * rate).exp() } else { 0.0 }
}

/// Места частей и предмета в руке
#[derive(Clone, Copy, Debug)]
pub struct Joints {
    pub limbs: [(Limb, DAffine3); 7],
    /// None — руки заняты уступом
    pub hand: Option<DAffine3>,
}

#[derive(Clone, Debug, Default)]
pub struct Figure {
    pub item: Option<Item>,
    /// Предмет, который сейчас в руке у модели: взмах заканчивает то, с чем начат
    pub shown: Option<Item>,
    pub worn: Worn,
    pub yaw: f64,
    pub pitch: f64,
    body: f64,
    phase: f64,
    pub gesture: Gesture,
    pub crouch: f64,
    pub to_crouch: bool,
    pub drinks: bool,
    drink: f64,
    /// Сколько уже пьёт: сначала вторая рука открывает бутылку
    drinking: f64,
    /// Набирает воду
    pub dips: bool,
    dip: f64,
    uncork: f64,
    /// Край уступа: на сколько блоков он выше ног
    pub climbs: Option<f64>,
    climb: f64,
    edge: f64,
    to_edge: f64,
    pub flash: f64,
    flow: f64,
    look: f64,
    swing: f64,
    clock: f64,
    /// Тонкие руки у скина
    pub slim: bool,
}

impl Figure {
    pub fn new(yaw: f64, pitch: f64, crouch: bool) -> Self {
        Self { yaw, pitch, body: yaw, crouch: f64::from(u8::from(crouch)), to_crouch: crouch, ..Self::default() }
    }

    /// Фигурка в окне инвентаря: стоит к нам лицом и поглядывает на указатель
    pub fn portrait([yaw, pitch]: [f64; 2], item: Option<Item>, worn: Worn, slim: bool) -> Self {
        let look = yaw * 0.25;
        Self { body: PI + yaw * 0.12, pitch: -pitch * 0.4, look, item, shown: item, worn, slim, ..Self::default() }
    }

    pub fn face(&mut self) {
        self.body = self.yaw;
    }

    /// Кадр анимации: yaw и pitch уже новые, `speed` — скорость по земле
    pub fn step(&mut self, dt: f64, speed: f64) {
        self.clock += dt;
        self.phase += dt * speed * 2.2;
        self.flash = (self.flash - dt).max(0.0);
        let near = |now: &mut f64, to: f64, rate: f64| {
            *now += (to - *now) * ease(rate, dt);
            if (to - *now).abs() < 1e-3 {
                *now = to;
            }
        };
        near(&mut self.crouch, f64::from(u8::from(self.to_crouch)), CROUCH_RATE);
        self.drinking = if self.drinks { self.drinking + dt } else { 0.0 };
        let opening = self.drinking < SURVIVAL.drink.open_time && self.item.is_some_and(is_flask);
        near(&mut self.uncork, f64::from(u8::from(self.drinks && opening)), DRINK_RATE);
        near(&mut self.drink, f64::from(u8::from(self.drinks && !opening)), DRINK_RATE);
        near(&mut self.dip, f64::from(u8::from(self.dips)), DRINK_RATE);
        if let Some(edge) = self.climbs {
            self.to_edge = edge;
        }
        if self.climb < 0.05 {
            self.edge = self.to_edge;
        }
        self.edge += (self.to_edge - self.edge) * ease(EDGE_RATE, dt);
        let (up, rate) = if self.climbs.is_some() { (1.0, CLIMB_IN) } else { (0.0, CLIMB_OUT) };
        self.climb += (up - self.climb) * ease(rate, dt);
        if up == 0.0 && self.climb < 1e-3 {
            self.climb = 0.0;
        }
        self.flow += ((speed / 5.0).min(1.0) - self.flow) * ease(FLOW_RATE, dt);
        self.shown = self.gesture.update(dt, self.item);
        // Голова поворачивается сразу, тело догоняет
        let turn = turn_to(self.body, self.yaw) * (-dt * if speed > 0.2 { 9.0 } else { 2.0 }).exp();
        self.look = turn.clamp(-1.12, 1.12);
        self.body = self.yaw - self.look;
        self.swing = self.phase.sin() * (speed / 4.0).min(1.0) * 0.8;
    }

    /// `root` — место ног; `lie` 0…1 — лежит в кровати, тело не поворачивается само
    pub fn joints(&self, root: DAffine3, lie: f64) -> Joints {
        let pivot = |x: f64, y: f64, turn: DQuat| DAffine3::from_rotation_translation(turn, DVec3::new(x * PX, y * PX, 0.0));
        let yxz = |x: f64, y: f64, z: f64| DQuat::from_euler(EulerRot::YXZ, y, x, z);
        let (crouch, drink, look, swing) = (self.crouch, self.drink, self.look, self.swing);
        let Gesture { reach, wind, .. } = self.gesture;
        let lean = CROUCH_LEAN * crouch;
        let model = root
            * DAffine3::from_rotation_translation(
                DQuat::from_rotation_y(self.body * (1.0 - lie)),
                DVec3::Y * (-CROUCH_DROP * crouch),
            );
        let torso = model * pivot(0.0, 12.0, DQuat::from_rotation_x(-lean));
        let head = DQuat::from_rotation_x(lean) * yxz(self.pitch + DRINK_HEAD * drink, look, 0.0);
        let carrying = self.shown.is_some();
        let rest = if carrying { 0.53 + swing * 0.32 } else { swing };
        let arm = rest + lean * 0.4 + (1.58 + 0.72 * self.pitch + lean * 0.6 - rest) * reach + wind * 1.8;
        let mut right = DVec3::new(
            arm + (DRINK_ARM + lean - arm) * drink,
            look * reach,
            DRINK_IN * drink - 0.32 * reach + 0.22 * wind + if carrying { 0.16 * (1.0 - drink) } else { 0.0 },
        );
        // Открывает: обе кисти сходятся перед грудью; набирает — рука вниз и вперёд
        right.x += (1.05 + lean - right.x) * self.uncork + (0.85 - right.x) * self.dip;
        right.z += (-0.5 - right.z) * self.uncork;
        let mut left = -swing + lean * 0.4;
        left += (1.3 + lean - left) * self.uncork;
        let mut legs = [-swing - CROUCH_LEGS * crouch, swing - CROUCH_LEGS * crouch];
        if self.climb > 0.0 {
            let to = |from: f64, value: f64| from + (value - from) * self.climb;
            // Под конец правое колено уже наверху
            let step = 1.0 - smoothstep(0.25, 1.0, self.edge);
            let raised = CLIMB_REACH.atan2(SHOULDER - self.edge - 0.1);
            right = DVec3::new(to(right.x, raised), right.y * (1.0 - self.climb), right.z * (1.0 - self.climb));
            left = to(left, raised);
            legs = [to(legs[0], 0.28 + 0.85 * step), to(legs[1], -0.12 - 0.2 * step)];
        }
        let side = 4.0 + if self.slim { 1.5 } else { 2.0 };
        let right_arm = torso * pivot(side, 10.0, yxz(right.x, right.y, right.z));
        let cape = -(CAPE_REST + CAPE_RUN * self.flow + CAPE_WAVE * self.flow * (self.clock * 1000.0 / 130.0).sin());
        // Предмет смотрит чуть наружу — его видно и со спины; инструмент — не ребром к тем, кто сзади
        let tool = self.shown.is_some_and(|i| has_model(i.name()));
        let hand = right_arm
            * DAffine3::from_scale_rotation_translation(
                DVec3::splat(1.2),
                DQuat::from_rotation_y(if tool { -0.3 } else { 0.0 }) * DQuat::from_rotation_z(-0.45),
                DVec3::new(0.06, -8.6 * PX, -0.12),
            );
        Joints {
            limbs: [
                (Limb::Torso, torso),
                (Limb::Head, torso * pivot(0.0, 12.0, head)),
                (Limb::RightArm, right_arm),
                (Limb::LeftArm, torso * pivot(-side, 10.0, yxz(left, 0.0, 0.62 * self.uncork))),
                (Limb::RightLeg, model * pivot(2.0, 12.0, DQuat::from_rotation_x(legs[0]))),
                (Limb::LeftLeg, model * pivot(-2.0, 12.0, DQuat::from_rotation_x(legs[1]))),
                (Limb::Cape, torso * DAffine3::from_rotation_translation(DQuat::from_rotation_x(cape), CAPE_AT)),
            ],
            hand: (self.climb < 0.5).then_some(hand),
        }
    }
}

/// Другой игрок
#[derive(Clone, Debug)]
pub struct Remote {
    pub nick: String,
    pub figure: Figure,
    pub pos: Point,
    target: Point,
    to_yaw: f64,
    to_pitch: f64,
    pub poison: bool,
    /// До следующего пузырька над отравленным
    pub bubble: f64,
    /// Свет от предмета в руке
    pub glow: Glow,
    pub light: Rgb,
    /// Кровать и поворот; лежит — плавно
    pub bed: Option<([i32; 3], u8)>,
    last_bed: Option<([i32; 3], u8)>,
    pub lie: f64,
    pub root: DAffine3,
    /// Свой скин, PNG в base64
    pub skin: Option<String>,
}

impl Remote {
    fn new(p: &Player) -> Self {
        let mut figure = Figure::new(p.yaw, p.pitch, p.crouch);
        (figure.item, figure.worn) = (p.item, p.worn);
        Self {
            nick: p.nick.clone(),
            figure,
            pos: p.at,
            target: p.at,
            to_yaw: p.yaw,
            to_pitch: p.pitch,
            poison: p.poison,
            bubble: 0.0,
            glow: Glow::default(),
            light: [1.0; 3],
            bed: None,
            last_bed: None,
            lie: 0.0,
            root: DAffine3::from_translation(at(p.at)),
            skin: None,
        }
    }

    /// Коробка для прицела: с запасом на сеть
    pub fn aabb(&self) -> [f64; 6] {
        let (p, w) = (self.pos, PLAYER_HALF_W + 0.05);
        let h = dreamland_core::config::body_height(self.figure.crouch > 0.5) + 0.05;
        [p.x - w, p.y, p.z - w, p.x + w, p.y + h, p.z + w]
    }

    /// Место таблички с ником
    pub fn name_at(&self) -> DVec3 {
        self.root.translation + DVec3::Y * (2.1 - 0.3 * self.figure.crouch - self.lie)
    }

    fn step(&mut self, dt: f64) {
        let k = ease(FOLLOW, dt);
        let was = self.pos;
        let near = |a: f64, b: f64| a + (b - a) * k;
        self.pos = Point::new(near(was.x, self.target.x), near(was.y, self.target.y), near(was.z, self.target.z));
        self.figure.yaw += turn_to(self.figure.yaw, self.to_yaw) * k;
        self.figure.pitch = near(self.figure.pitch, self.to_pitch);
        let speed = if dt > 0.0 { self.pos.flat(was) / dt } else { 0.0 };
        self.figure.step(dt, speed);
        self.last_bed = self.bed.or(self.last_bed);
        self.lie += (f64::from(u8::from(self.bed.is_some())) - self.lie) * ease(CROUCH_RATE, dt);
        let (mut place, mut turn) = (at(self.pos), DQuat::IDENTITY);
        if self.lie > 0.001
            && let Some((c, d)) = self.last_bed
        {
            let angle = -f64::from(d) * PI / 2.0;
            let c = DVec3::new(f64::from(c[0]), f64::from(c[1]), f64::from(c[2]));
            let pillow = c + DVec3::new(0.5 + angle.sin() * 1.28, 0.86, 0.5 + angle.cos() * 1.28);
            place = place.lerp(pillow, self.lie);
            turn = DQuat::from_euler(EulerRot::YXZ, angle * self.lie, -PI / 2.0 * self.lie, 0.0);
        }
        self.root = DAffine3::from_rotation_translation(turn, place);
    }
}

#[derive(Clone, Debug, Default)]
pub struct Remotes {
    pub list: BTreeMap<i64, Remote>,
}

impl Remotes {
    pub fn add(&mut self, p: &Player) {
        self.list.insert(p.id, Remote::new(p));
    }

    pub fn moved(&mut self, m: &Moved) {
        if let Some(p) = self.list.get_mut(&m.id) {
            (p.target, p.to_yaw, p.to_pitch) = (m.at, m.yaw, m.pitch);
            p.figure.to_crouch = m.pose == 1.0;
            p.figure.climbs = (m.pose >= 2.0).then_some(m.pose - 2.0);
        }
    }

    pub fn update(&mut self, dt: f64) {
        self.list.values_mut().for_each(|p| p.step(dt));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn standing_figure_is_as_tall_as_the_player() {
        let mut f = Figure::new(0.0, 0.0, false);
        f.step(0.016, 0.0);
        let j = f.joints(DAffine3::IDENTITY, 0.0);
        let head = j.limbs[1].1.transform_point3(DVec3::Y * (8.0 * PX));
        assert!((head.y - 1.8).abs() < 1e-9, "{head}");
        let leg = j.limbs[4].1.transform_point3(DVec3::Y * (-12.0 * PX));
        assert!(leg.y.abs() < 1e-9);
        // Присел — ниже
        f.to_crouch = true;
        for _ in 0..60 {
            f.step(0.016, 0.0);
        }
        let head = f.joints(DAffine3::IDENTITY, 0.0).limbs[1].1.transform_point3(DVec3::Y * (8.0 * PX));
        assert!((1.45..1.75).contains(&head.y), "{head}");
    }
}
