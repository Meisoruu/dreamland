//! Рука и предмет в ней из глаз игрока: доставание, взмахи, удары, копание, подбрасывание топора, ладони на уступе.
//! Здесь только движение; у руки своя камера: угол обзора 50°, отсечение 0,01…4, без наклона.
//!
//! Деревянные, железные и алмазные инструменты берут позы и длительности каменных.

use std::f64::consts::PI;

use dreamland_core::items::Item;
use dreamland_core::math::{Mulberry32, smoothstep as smooth};
use glam::{DAffine3, DQuat, DVec3, EulerRot};

use crate::flask::{Bottle, Fist, Table, is_flask};

/// Угол обзора камеры руки
pub const FOV: f64 = 50.0;
/// Пиксель скина в блоках: игрок ростом 32 пикселя — 1,8 блока
pub const PX: f64 = 1.8 / 32.0;

const DRAW_SECONDS: f64 = 0.36;
const HOE_SECONDS: f64 = 0.55;
/// Доля взмаха мотыгой: удар закончен, можно начинать следующий
const HOE_NEXT: f64 = 0.6;
const SPIN_SECONDS: f64 = 1.0;
const SPIN_CHANCE: f64 = 0.2;
const TOSS_CHANCE: f64 = 0.2;
/// Ударили или копаем — подброшенный топор возвращается в руку за столько
const TOSS_CANCEL: f64 = 0.12;
/// Столько вторая рука ещё держит лопату после последнего взмаха
const DIG_HOLD: f64 = 0.45;
/// Место левой ладони на черенке лопаты
const LEFT_HAND: f64 = 0.27;
/// Бросок: вещь ушла из руки, потом снизу поднимается следующая
const THROW_SECONDS: f64 = 0.5;
const RELEASE: f64 = 0.2;
const NEXT: f64 = 0.62;
/// Подъём на уступ: предмет убирается и возвращается, ладони ложатся на край и отпускают его
const STOW_IN: f64 = 0.07;
const STOW_OUT: f64 = 0.24;
const HOLD_IN: f64 = 0.08;
const HOLD_OUT: f64 = 0.13;

/// Покачивание руки: дышит на месте, на ходу — в такт шагам. Размахи — в долях высоты кадра на расстоянии руки
const BREATH: DVec3 = DVec3::new(0.005, 0.009, 0.004);
const BREATH_SECONDS: f64 = 3.6;
const WALK: DVec3 = DVec3::new(0.016, 0.013, 0.006);
/// Два шага — одно качание из стороны в сторону. На бегу шаг длиннее: рука не мельтешит
fn two_steps(speed: f64) -> f64 {
    2.4 + 0.28 * speed
}

/// Каменный близнец инструмента; остальные предметы — как есть
pub fn like_stone(name: &str) -> &str {
    match name {
        "wood_axe" | "iron_axe" | "diamond_axe" => "stone_axe",
        "wood_pickaxe" | "iron_pickaxe" | "diamond_pickaxe" => "stone_pickaxe",
        "wood_shovel" | "iron_shovel" | "diamond_shovel" => "stone_shovel",
        "wood_hoe" | "iron_hoe" | "diamond_hoe" => "stone_hoe",
        "iron_sword" | "diamond_sword" => "stone_sword",
        _ => name,
    }
}

pub fn is_blade(name: &str) -> bool {
    matches!(name, "iron_sword" | "diamond_sword" | "blunt_stone_sword" | "stone_sword" | "fang_knife" | "dusk_blade")
}

/// У предмета своя модель, а не плитка или блок
pub fn has_model(name: &str) -> bool {
    is_blade(name) || matches!(like_stone(name), "stone_axe" | "stone_pickaxe" | "stone_shovel" | "stone_hoe")
}

/// Размер, поворот вокруг рукояти, крен и наклон модели
fn rest_pose(name: &str) -> (f64, DQuat) {
    let (scale, yaw, roll, pitch) = match like_stone(name) {
        "stone_axe" => (1.12, -0.76, -0.51, -0.48),
        "stone_pickaxe" => (0.99, -1.12, -0.27, -0.48),
        "stone_shovel" => (0.79, -0.86, -0.44, -0.48),
        "stone_hoe" => (0.65, -2.25, -0.44, -0.48),
        _ => (0.94, PI - 1.19, -0.64, -0.25),
    };
    (scale, zxy(pitch, yaw, roll))
}

/// Углы в порядке ZXY и YXZ, как их складывает прежняя игра
fn zxy(x: f64, y: f64, z: f64) -> DQuat {
    DQuat::from_euler(EulerRot::ZXY, z, x, y)
}
fn yxz(x: f64, y: f64, z: f64) -> DQuat {
    DQuat::from_euler(EulerRot::YXZ, y, x, z)
}

/// Тяжёлый инструмент: доставание складывается со взмахом
fn heavy(kind: &str) -> Option<f64> {
    Some(match kind {
        "stone_pickaxe" | "stone_hoe" => 0.5,
        "stone_axe" => 0.55,
        "stone_shovel" => 0.45,
        _ => return None,
    })
}

fn strike_seconds(kind: &str) -> f64 {
    match kind {
        "fang_knife" => 0.32,
        "stone_axe" => 0.45,
        _ => 0.44,
    }
}

/// Простой взмах рукой: предмет обычный или блок
#[derive(Clone, Copy, Debug)]
pub struct Gesture {
    pub item: Option<Item>,
    pub place: bool,
    pub t: f64,
    pub wind: f64,
    pub reach: f64,
}

impl Default for Gesture {
    fn default() -> Self {
        Self { item: None, place: false, t: 1.0, wind: 0.0, reach: 0.0 }
    }
}

impl Gesture {
    pub fn start(&mut self, item: Option<Item>, place: bool) {
        (self.item, self.place, self.t) = (item, place, 0.0);
    }

    /// Возвращает предмет, который показывать: взмах заканчивает то, с чем начат
    pub fn update(&mut self, dt: f64, held: Option<Item>) -> Option<Item> {
        self.t = (self.t + dt / if self.place { 0.27 } else { 0.32 }).min(1.0);
        let t = self.t;
        let pulse = |x: f64| if x <= 0.0 || x >= 1.0 { 0.0 } else { (PI * x).sin().powi(2) };
        self.wind = if self.place { 0.0 } else { pulse(t / 0.46) };
        self.reach = if self.place { pulse(t.powf(0.78)) } else { pulse((t - 0.19) / 0.81) };
        if t < 0.48 { self.item } else { held }
    }
}

/// Редкое доставание топора: вынимает, подкидывает и ловит
mod toss {
    use std::f64::consts::PI;

    pub const SECONDS: f64 = 1.0;
    /// Топор уже в руке к моменту броска
    pub const DRAW: f64 = 0.36;
    const THROW: f64 = 0.36;
    const CATCH: f64 = 0.8;
    const HEIGHT: f64 = 0.3;
    /// Где ладонь отпускает и ловит, и насколько проседает
    const PALM: f64 = 0.05;
    const DIP: f64 = -0.09;

    fn smooth(v: f64) -> f64 {
        let v = v.clamp(0.0, 1.0);
        v * v * (3.0 - 2.0 * v)
    }

    fn palm(t: f64) -> f64 {
        if t < THROW - 0.1 {
            DIP * smooth((t - 0.1) / (THROW - 0.2))
        } else if t < THROW {
            DIP + (PALM - DIP) * ((t - THROW + 0.1) / 0.1).powi(2)
        } else if t < CATCH {
            PALM * (1.0 - smooth((t - THROW) / 0.16) * smooth((CATCH - t) / 0.12))
        } else if t < CATCH + 0.07 {
            DIP + (PALM - DIP) * (1.0 - (t - CATCH) / 0.07).powi(2)
        } else {
            DIP * (1.0 - smooth((t - CATCH - 0.07) / (SECONDS - CATCH - 0.07)))
        }
    }

    #[derive(Clone, Copy, Debug, PartialEq)]
    pub struct Pose {
        pub palm: f64,
        /// Топор над ладонью
        pub lift: f64,
        /// Поворот колесом перед собой: за полёт ровно один оборот
        pub angle: f64,
        pub air: bool,
    }

    pub fn pose(t: f64) -> Pose {
        let hand = palm(t);
        let u = (t - THROW) / (CATCH - THROW);
        if (0.0..1.0).contains(&u) {
            return Pose { palm: hand, lift: PALM + 4.0 * HEIGHT * u * (1.0 - u) - hand, angle: 2.0 * PI * u, air: true };
        }
        let v = ((t - CATCH) / (SECONDS - CATCH)).clamp(0.0, 1.0);
        let angle = if u < 0.0 { 0.0 } else { 0.3 * (PI * v).sin() * (1.0 - v) };
        Pose { palm: hand, lift: 0.0, angle, air: false }
    }
}

/// Лёгкое покачивание: рука не застывает в кадре
#[derive(Clone, Copy, Debug, Default)]
struct Sway {
    time: f64,
    /// Место в качании на ходу, в кругах
    phase: f64,
    /// 0 — стоит, 1 — идёт, на бегу чуть больше
    walk: f64,
    /// 1 — рука занята делом и не качается
    busy: f64,
}

impl Sway {
    fn update(&mut self, dt: f64, speed: f64, busy: bool) {
        self.time = (self.time + dt) % (BREATH_SECONDS * 2.0);
        self.phase = (self.phase + speed * dt / two_steps(speed)).fract();
        let ease = |v: &mut f64, to: f64, pace: f64| *v += (to - *v) * (1.0 - (-dt * pace).exp());
        ease(&mut self.walk, (speed / 4.3).min(1.3), 7.0);
        ease(&mut self.busy, f64::from(u8::from(busy)), 14.0);
    }

    /// Сдвиг и крен
    fn pose(&self) -> (DVec3, f64) {
        let calm = 1.0 - 0.85 * self.busy;
        // Вбок дышит вдвое медленнее, чем вверх: рука рисует пологую восьмёрку, а не ходит по прямой
        let (b, w) = (2.0 * PI * self.time / BREATH_SECONDS, 2.0 * PI * self.phase);
        let still = 1.0 - 0.6 * self.walk.min(1.0);
        let breath = BREATH * DVec3::new((b * 0.5).sin(), b.sin(), (b + 0.8).sin()) * still;
        let walk = WALK * DVec3::new(w.sin(), -w.sin().powi(2), (2.0 * w).sin()) * self.walk;
        ((breath + walk) * calm, (0.007 * (b * 0.5 + 0.6).sin() * still - 0.014 * w.sin() * self.walk) * calm)
    }
}

#[derive(Clone, Copy, Debug)]
struct Hoe {
    t: f64,
    /// Замах, удар, протяжка на себя
    pose: [f64; 3],
    from: [f64; 3],
    again: bool,
}

const HOE_REST: Hoe = Hoe { t: 1.0, pose: [0.0; 3], from: [0.0; 3], again: false };

/// Звуки руки
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Noise {
    /// Топор подброшен, пойман
    Toss,
    Catch,
    /// Меч крутится столько секунд; оборван
    Spin(f64),
    StopSpin,
}

/// Что нарисовать: места предмета и рук в пространстве камеры руки
#[derive(Clone, Copy, Debug)]
pub struct Shot {
    pub item: Option<Item>,
    /// Место модели или простого предмета; None — руки заняты уступом или пусто
    pub at: Option<DAffine3>,
    pub right: DAffine3,
    pub left: Option<DAffine3>,
    /// Бутылка вместо предмета
    pub bottle: Option<Bottle>,
    /// Сколько раз откусили от еды в руке
    pub bites: usize,
}

#[derive(Clone, Copy, Debug)]
struct Arm {
    scale: DVec3,
    turn: DQuat,
    at: DVec3,
}

impl Arm {
    fn matrix(self) -> DAffine3 {
        DAffine3::from_scale_rotation_translation(self.scale, self.turn, self.at)
    }

    /// Правая рука: вытянута на `reach`, повёрнута на `twist`, локоть в сторону на `out`
    fn right(reach: f64, twist: f64, out: f64) -> Self {
        let turn = yxz(2.17 + 0.29 * reach, 0.76 - 0.13 * reach + out, 0.0) * DQuat::from_rotation_y(twist);
        let scale = DVec3::new(0.58, 0.58 + 0.44 * reach, 0.58);
        // Рука скина начинается десятью пикселями ниже плеча: кулак ставим на рукоять
        Self { scale, turn, at: turn * DVec3::Y * (0.265 + (scale.y - 0.58) * 10.0 * PX) }
    }

    /// От кулака по направлению к плечу, вытянутая
    fn stretched(fist: DVec3, dir: DVec3) -> Self {
        let at = fist + dir * (0.265 + (1.25 - 0.58) * 10.0 * PX);
        Self { scale: DVec3::new(0.58, 1.25, 0.58), turn: DQuat::from_rotation_arc(DVec3::Y, dir), at }
    }
}

/// Место рукояти и модели на ней, пока складываются движения
struct Pose {
    grip: DVec3,
    roll: f64,
    size: f64,
    scale: f64,
    turn: DQuat,
    shift: DVec3,
    right: Arm,
    left: Option<Arm>,
}

impl Pose {
    fn tilt(&mut self, q: DQuat) {
        self.turn = q * self.turn;
    }

    /// Кирка и мотыга поднимаются снизу; тяжёлый боёк отстаёт, проходит вперёд и оседает
    fn draw_pick(&mut self, t: f64) {
        let low = (1.0 - (t / 0.55).min(1.0)).powi(3);
        let sway = (-3.6 * t).exp() * (5.2 * t).cos() * (1.0 - smooth(0.75, 1.0, t));
        self.grip += DVec3::new(0.1 * low, 0.035 * smooth(0.15, 0.45, t) * (1.0 - smooth(0.45, 0.9, t)) - 0.95 * low, 0.08 * low);
        self.roll = -0.2 * sway;
        self.tilt(zxy(0.75 * sway, 0.0, -0.6 * sway));
    }

    /// Лопата поднимается почти прямо и доворачивается черенком в ладони
    fn draw_shovel(&mut self, t: f64) {
        let low = (1.0 - (t / 0.65).min(1.0)).powi(3);
        let turn = 1.0 - smooth(0.1, 0.9, t);
        self.grip += DVec3::new(0.05 * low, 0.03 * smooth(0.3, 0.6, t) * (1.0 - smooth(0.6, 1.0, t)) - 0.95 * low, 0.0);
        self.roll = 0.12 * turn;
        self.tilt(zxy(0.3 * turn, 0.0, -0.2 * turn));
        self.turn *= DQuat::from_rotation_y(1.1 * turn);
    }

    /// Топор выносится справа лезвием вбок, встаёт в руке и чуть качается
    fn draw_axe(&mut self, t: f64) {
        let low = (1.0 - (t / 0.6).min(1.0)).powi(3);
        let sway = (-3.3 * t).exp() * (5.6 * t).cos() * (1.0 - smooth(0.75, 1.0, t));
        let dip = 0.95 * low + 0.03 * smooth(0.3, 0.52, t) * (1.0 - smooth(0.52, 0.95, t));
        self.grip += DVec3::new(0.3 * low, -dip, -0.1 * low);
        self.roll = -0.3 * sway;
        self.tilt(zxy(-0.25 * sway, 0.5 * sway, -1.05 * sway));
    }

    fn draw_sword(&mut self, t: f64) {
        let lift = smooth(0.0, 0.78, t);
        let (settle, low) = (smooth(0.78, 1.0, t), 1.0 - lift);
        self.grip += DVec3::new(0.08 * low, 0.025 * (lift - settle) - 0.86 * low, -0.09 * low);
        self.roll = 0.22 * (1.0 - smooth(0.12, 1.0, t));
    }

    fn spin_sword(&mut self, rest: DQuat, t: f64) {
        let reach = smooth(0.0, 0.27, t) * (1.0 - smooth(0.70, 1.0, t));
        let turn = 2.0 * PI * smooth(0.09, 0.93, t);
        let sweep = turn.sin();
        self.grip.x *= 1.0 - reach * (0.39 + 0.07 * sweep);
        self.grip.y += reach * (0.155 - 0.032 * turn.cos()) - 0.95 * (1.0 - smooth(0.0, 0.19, t));
        self.grip.z -= 0.54 * reach;
        self.right = Arm::right(reach, reach * (0.25 - 0.45 * sweep), 0.0);
        // Плоскость вращения отклонена от запястья: клинок проходит мимо руки
        let from = if t < 0.5 { zxy(-0.48, -0.82, -0.48) } else { rest };
        self.turn =
            from.slerp(yxz(0.77, 0.16, -0.26), reach) * DQuat::from_rotation_z(turn) * DQuat::from_rotation_y(-0.37 * sweep);
    }

    fn swing_pick(&mut self, wind: f64, hit: f64) {
        self.grip += DVec3::new(0.055 * wind - 0.27 * hit, 0.115 * wind + 0.085 * hit, 0.065 * wind - 0.32 * hit);
        self.right = Arm::right(0.92 * hit, -0.18 * hit, 0.0);
        self.tilt(zxy(0.38 * wind - 0.53 * hit, -0.29 * hit, 0.55 * hit - 0.23 * wind));
    }

    /// Добыча топором — сбоку: отвести вправо и вогнать лезвие справа налево
    fn swing_axe(&mut self, wind: f64, hit: f64) {
        self.grip += DVec3::new(0.08 * wind - 0.19 * hit, 0.04 * wind + 0.06 * hit, 0.02 * wind - 0.3 * hit);
        self.right = Arm::right(0.6 * hit, 0.0, 0.75 * hit);
        self.tilt(yxz(-0.3 * wind - 0.3 * hit, 0.4 * hit - 0.55 * wind, 0.35 * hit - 0.32 * wind));
    }

    /// Удар топором: замах вверх и вправо, рубящий наискось вниз и влево
    fn strike_axe(&mut self, t: f64) {
        let wind = smooth(0.0, 0.24, t) * (1.0 - smooth(0.24, 0.44, t));
        let hit = smooth(0.26, 0.48, t) * (1.0 - smooth(0.58, 1.0, t));
        self.grip += DVec3::new(0.09 * wind - 0.35 * hit, 0.17 * wind - 0.02 * hit, 0.06 * wind - 0.34 * hit);
        self.right = Arm::right(0.95 * hit, -0.2 * hit, 0.0);
        self.tilt(zxy(0.42 * wind - 0.75 * hit, -0.15 * hit, 1.7 * hit - 0.55 * wind));
    }

    /// Удар мечом; `stab` — ножом: укол вперёд
    fn strike_sword(&mut self, t: f64, stab: bool) {
        let wind = smooth(0.0, 0.16, t) * (1.0 - smooth(0.16, 0.36, t));
        let swing = smooth(0.14, if stab { 0.45 } else { 0.55 }, t) * (1.0 - smooth(0.61, 1.0, t));
        let reach = smooth(0.08, 0.42, t) * (1.0 - smooth(0.49, 0.97, t));
        let pick = |a: f64, b: f64| if stab { a } else { b };
        self.grip += DVec3::new(
            0.09 * wind - pick(0.14, 0.33) * reach,
            0.06 * wind + 0.23 * reach - pick(0.0, 0.12) * swing,
            0.05 * wind - pick(0.58, 0.29) * reach,
        );
        self.right = Arm::right(reach, -0.22 * swing, 0.0);
        self.tilt(zxy(pick(-1.02, -0.47) * reach, 0.0, pick(0.85, 2.43) * swing - 0.32 * wind));
    }

    /// Мотыга: занести над плечом, опустить лезвием в землю и протянуть на себя
    fn hoe(&mut self, [wind, hit, drag]: [f64; 3]) {
        self.grip +=
            DVec3::new(0.03 * wind - 0.16 * hit, 0.14 * wind - 0.02 * hit - 0.05 * drag, 0.08 * wind - 0.34 * hit + 0.16 * drag);
        self.right = Arm::right(0.6 * hit, 0.0, 0.75 * hit);
        self.turn *= DQuat::from_rotation_y(-0.7 * hit);
        self.tilt(yxz(0.42 * wind - 0.62 * hit, 0.1 * hit, 0.3 * hit - 0.12 * wind));
    }

    /// Копание двумя руками: оттянуть лопату на себя и вогнать полотно вперёд, в прицел
    fn dig(&mut self, both: f64, wind: f64, hit: f64) {
        let k = smooth(0.0, 1.0, both);
        if k == 0.0 {
            return;
        }
        self.grip += DVec3::new(
            (-0.1 + 0.05 * wind) * k - 0.09 * hit,
            (-0.02 + 0.05 * wind) * k + 0.02 * hit,
            (0.16 + 0.1 * wind) * k - 0.26 * hit,
        );
        self.right = Arm::right(0.4 * k, 0.0, 0.7 * k);
        // Черенок идёт от правой ладони к прицелу, левая держит его ближе к полотну
        let aim = DVec3::new(-0.27, 0.28, -0.6).normalize();
        self.turn = self.turn.slerp(DQuat::from_rotation_arc(DVec3::Y, aim) * DQuat::from_rotation_y(0.35), k);
        self.tilt(zxy(0.24 * wind - 0.07 * hit, 0.0, -0.08 * wind));
        // Левая рука тянется от плеча к черенку; пока лопата в одной руке — она под экраном
        let fist = self.turn * DVec3::new(0.0, LEFT_HAND * self.scale, 0.0) - DVec3::new(0.2, 0.8, 0.0) * (1.0 - k);
        self.left = Some(Arm::stretched(fist, (DVec3::new(-0.95, -0.55, 0.55) - fist).normalize()));
    }

    /// Бросок: рука отводится назад за плечо, выбрасывается вперёд и снизу приносит следующую вещь
    fn throw(&mut self, t: f64, from: f64, cock: f64) {
        let (mut back, mut hit, mut low) = (cock, 0.0, 0.0);
        if t < 1.0 {
            back = back.max(from * (1.0 - smooth(0.0, 0.18, t))).max(0.5 * smooth(0.0, 0.07, t) * (1.0 - smooth(0.07, 0.2, t)));
            hit = smooth(0.06, 0.28, t) * (1.0 - smooth(0.34, 0.6, t));
            low = smooth(0.4, NEXT, t) * (1.0 - smooth(NEXT, 1.0, t));
        }
        self.grip += DVec3::new(0.1 * back - 0.3 * hit, 0.13 * back + 0.12 * hit - 0.95 * low, 0.16 * back - 0.4 * hit);
        self.roll += 0.4 * hit - 0.25 * back;
        self.right = Arm::right(hit, 0.0, 0.0);
    }

    /// Ладонь двигает руку, а топор летит отдельно и крутится вокруг своей тяжёлой головы
    fn toss(&mut self, rest: DQuat, t: f64, hold: f64) {
        let (pose, k) = (toss::pose(t), hold.max(0.0));
        self.grip.y += pose.palm * k;
        let turn = DQuat::from_rotation_z(pose.angle);
        if pose.air {
            let centre = rest * DVec3::new(-0.05, 0.36, 0.0) * self.scale;
            self.shift = (centre - turn * centre + DVec3::Y * (pose.lift / self.size)) * k;
        }
        self.tilt(DQuat::IDENTITY.slerp(turn, k));
    }
}

#[derive(Debug)]
pub struct Hand {
    pub gesture: Gesture,
    held: Option<Item>,
    slot: usize,
    shown: Option<Item>,
    /// 0 — лопата в одной руке, 1 — в двух
    both: f64,
    dig_hold: f64,
    draw: f64,
    /// Удар: 1 — закончен
    pub strike: f64,
    wind: f64,
    hit: f64,
    toss: Option<f64>,
    toss_hold: f64,
    hoe: Hoe,
    spin: bool,
    /// Лезет на уступ — ставит игра, вместе с ладонями на краю
    pub climbing: bool,
    pub palms: [DVec3; 2],
    /// 0 — предмет на месте, 1 — убран вниз
    stow: f64,
    /// 0 — ладони под экраном, 1 — на краю
    hold: f64,
    sway: Sway,
    random: Mulberry32,
    pub noises: Vec<Noise>,
    /// Бутылка и еда
    pub table: Table,
    /// Целится: рука отведена, 0…1; ставит игра
    pub aim: f64,
    cock: f64,
    /// Бросок: 1 — закончен; что бросили и как далеко была отведена рука
    throw: f64,
    thrown: Option<Item>,
    from: f64,
}

/// Рука на пути из `a` в `b`
fn between(a: DAffine3, b: DAffine3, k: f64) -> DAffine3 {
    let ((sa, qa, ta), (sb, qb, tb)) = (a.to_scale_rotation_translation(), b.to_scale_rotation_translation());
    DAffine3::from_scale_rotation_translation(sa.lerp(sb, k), qa.slerp(qb, k), ta.lerp(tb, k))
}

impl Hand {
    pub fn new(seed: u32) -> Self {
        Self {
            gesture: Gesture::default(),
            held: None,
            slot: 0,
            shown: None,
            both: 0.0,
            dig_hold: 0.0,
            draw: 1.0,
            strike: 1.0,
            wind: 0.0,
            hit: 0.0,
            toss: None,
            toss_hold: 1.0,
            hoe: HOE_REST,
            spin: false,
            climbing: false,
            palms: [DVec3::ZERO; 2],
            stow: 0.0,
            hold: 0.0,
            sway: Sway::default(),
            random: Mulberry32::new(seed),
            noises: Vec::new(),
            table: Table::default(),
            aim: 0.0,
            cock: 0.0,
            throw: 1.0,
            thrown: None,
            from: 0.0,
        }
    }

    /// Бросил яйцо, какашку или снежок
    pub fn toss_away(&mut self, item: Option<Item>) {
        (self.throw, self.thrown, self.from, self.cock) = (0.0, item, self.cock, 0.0);
    }

    fn kind(&self) -> &'static str {
        self.held.map_or("", |i| like_stone(i.name()))
    }

    /// Удар по врагу или по воздуху
    pub fn attack(&mut self, item: Option<Item>, slot: usize) {
        let name = item.map_or("", Item::name);
        let axe = like_stone(name) == "stone_axe";
        if !axe && !is_blade(name) {
            return;
        }
        self.stop_spin();
        if !axe {
            self.draw = 1.0;
        } else if item != self.held || slot != self.slot {
            (self.draw, self.toss) = (0.0, None); // выбрали и ударили в одном кадре
        }
        (self.held, self.slot, self.strike) = (item, slot, 0.0);
    }

    fn stop_spin(&mut self) {
        if std::mem::take(&mut self.spin) {
            self.noises.push(Noise::StopSpin);
        }
    }

    /// Взмах мотыгой. Нажали снова — новый плавно начинается с того места, где она сейчас; удар ещё не дошёл до земли —
    /// он закончится и сразу перейдёт в следующий
    pub fn till(&mut self, item: Option<Item>, slot: usize) {
        if item.is_none_or(|i| like_stone(i.name()) != "stone_hoe") {
            return;
        }
        if item != self.held || slot != self.slot {
            self.update(0.0, item, slot, false);
        }
        if self.hoe.t < HOE_NEXT {
            self.hoe.again = true;
        } else {
            self.hoe = Hoe { t: 0.0, pose: self.hoe.pose, from: self.hoe.pose, again: false };
        }
    }

    /// Добыча: место внутри взмаха, 0…1
    pub fn mine(&mut self, phase: f64, first: bool) {
        let kind = self.kind();
        if heavy(kind).is_none() || kind == "stone_hoe" || self.strike < 1.0 {
            return;
        }
        if kind == "stone_shovel" {
            self.dig_hold = DIG_HOLD;
        }
        self.wind = smooth(0.0, 0.5, phase) * (1.0 - smooth(0.5, 0.92, phase));
        self.hit = smooth(0.52, 1.0, phase) + if first { 0.0 } else { 1.0 - smooth(0.0, 0.46, phase) };
    }

    /// Покачивание; `speed` — как быстро идёт по земле, блоков в секунду
    pub fn swing(&mut self, dt: f64, speed: f64) {
        let busy = self.strike < 1.0 || self.hoe.t < 1.0 || self.wind + self.hit > 0.05 || self.toss.is_some();
        self.sway.update(dt, speed, busy);
    }

    /// `hidden` — вид снаружи: руки не видно, поэтому без трюков со звуком
    pub fn update(&mut self, dt: f64, item: Option<Item>, slot: usize, hidden: bool) {
        self.shown = self.gesture.update(dt, item);
        self.throw = (self.throw + dt / THROW_SECONDS).min(1.0);
        if slot != self.slot {
            self.throw = 1.0;
        }
        let aim = if self.throw < NEXT { 0.0 } else { self.aim };
        self.cock += (aim - self.cock) * (1.0 - (-dt * 12.0).exp());
        self.reach_ledge(dt);
        let recover = (-dt * 19.0).exp();
        self.wind *= recover;
        self.hit *= recover;
        self.dig_hold -= dt;
        self.both = (self.both + if self.dig_hold > 0.0 { dt / 0.1 } else { -dt / 0.2 }).clamp(0.0, 1.0);
        if item != self.held || slot != self.slot {
            self.stop_spin();
            (self.wind, self.hit, self.both, self.dig_hold) = (0.0, 0.0, 0.0, 0.0);
            (self.strike, self.hoe, self.held, self.slot) = (1.0, HOE_REST, item, slot);
            let (name, kind) = (item.map_or("", Item::name), self.kind());
            let sword = is_blade(name);
            self.spin = sword && !hidden && self.random.next() < SPIN_CHANCE;
            self.draw = if sword || heavy(kind).is_some() { 0.0 } else { 1.0 };
            self.toss = (kind == "stone_axe" && !hidden && self.random.next() < TOSS_CHANCE).then_some(0.0);
            self.toss_hold = 1.0;
            return;
        }
        self.swing_hoe(dt);
        let kind = self.kind();
        let heavy = heavy(kind);
        // Уже копаем или бьём — достаём вдвое быстрее, чтобы взмах не спорил с подъёмом
        let hurry = self.strike < 1.0 || self.hoe.t < 1.0 || self.wind + self.hit > 0.05;
        let striking = self.strike < 1.0;
        self.play_toss(dt, hurry);
        if striking {
            self.strike = (self.strike + dt / strike_seconds(kind)).min(1.0);
            if heavy.is_none() {
                return;
            }
        }
        if self.draw < 1.0 {
            let duration = match heavy {
                Some(h) => (if self.toss.is_some() { toss::DRAW } else { h }) / if hurry { 2.0 } else { 1.0 },
                None if self.spin => SPIN_SECONDS,
                None => DRAW_SECONDS,
            };
            if self.spin && self.draw == 0.0 && dt > 0.0 {
                self.noises.push(Noise::Spin(duration));
            }
            self.draw = (self.draw + dt / duration).min(1.0);
        }
    }

    fn swing_hoe(&mut self, dt: f64) {
        let h = &mut self.hoe;
        if h.t >= 1.0 {
            return;
        }
        h.t = (h.t + dt / HOE_SECONDS).min(1.0);
        let (t, blend) = (h.t, smooth(0.0, 0.3, h.t));
        let now = [
            smooth(0.0, 0.28, t) * (1.0 - smooth(0.28, 0.46, t)),
            smooth(0.28, 0.47, t) * (1.0 - smooth(0.64, 1.0, t)),
            smooth(0.45, 0.64, t) * (1.0 - smooth(0.7, 1.0, t)),
        ];
        h.pose = std::array::from_fn(|i| h.from[i] + (now[i] - h.from[i]) * blend);
        if h.again && t >= HOE_NEXT {
            *h = Hoe { t: 0.0, pose: h.pose, from: h.pose, again: false };
        }
    }

    /// Сначала предмет уходит вниз, потом ладони ложатся на край; влез — в обратном порядке
    fn reach_ledge(&mut self, dt: f64) {
        let step = |v: f64, d: f64| (v + d).clamp(0.0, 1.0);
        if !self.climbing {
            self.hold = step(self.hold, -dt / HOLD_OUT);
        } else if self.stow >= 1.0 {
            self.hold = step(self.hold, dt / HOLD_IN);
        }
        self.stow = step(self.stow, if self.climbing || self.hold > 0.3 { dt / STOW_IN } else { -dt / STOW_OUT });
    }

    fn play_toss(&mut self, dt: f64, stop: bool) {
        let Some(t) = self.toss else { return };
        if stop || self.toss_hold < 1.0 {
            self.toss_hold -= dt / TOSS_CANCEL;
        }
        let (before, now) = (toss::pose(t).air, toss::pose(t + dt).air);
        if self.toss_hold <= 0.0 || t + dt >= toss::SECONDS {
            self.toss = None;
            return;
        }
        self.toss = Some(t + dt);
        if before != now {
            self.noises.push(if now { Noise::Toss } else { Noise::Catch });
        }
    }

    /// Где что рисовать. `aspect` — ширина кадра к высоте
    pub fn shot(&self, aspect: f64) -> Shot {
        let throwing = self.throw < 1.0;
        let item = match self.throw {
            ..RELEASE => self.thrown,
            ..NEXT => None,
            _ => self.shown,
        };
        let name = item.map_or("", Item::name);
        let simple = !has_model(name);
        let (scale, rest) = if simple { (1.0, DQuat::IDENTITY) } else { rest_pose(name) };
        let mut p = Pose {
            grip: DVec3::new(0.226 * aspect.min(1.93), -0.305, -1.0),
            roll: 0.0,
            size: (aspect / 1.65).min(1.0),
            scale,
            turn: rest,
            shift: DVec3::ZERO,
            right: Arm::right(0.0, 0.0, 0.0),
            left: None,
        };
        let (kind, sword, t) = (like_stone(name), is_blade(name), self.draw);
        if sword {
            let spinning = self.spin && t < 1.0;
            if spinning {
                p.spin_sword(rest, t);
            }
            let settle = if self.spin { smooth(0.70, 1.0, t) } else { 1.0 };
            p.grip.x *= 1.0 - 0.31 * settle;
            p.grip.y -= 0.14 * settle;
            if !self.spin && t < 1.0 {
                p.draw_sword(t);
            }
            if self.strike < 1.0 {
                p.strike_sword(self.strike, name == "fang_knife");
            }
        }
        match kind {
            "stone_pickaxe" => {
                p.swing_pick(self.wind, self.hit);
                if t < 1.0 {
                    p.draw_pick(t);
                }
            }
            "stone_hoe" => {
                p.hoe(self.hoe.pose);
                if t < 1.0 {
                    p.draw_pick(t);
                }
            }
            "stone_shovel" => {
                p.dig(self.both, self.wind, self.hit);
                if t < 1.0 {
                    p.draw_shovel(t);
                }
            }
            "stone_axe" => {
                if self.strike < 1.0 {
                    p.strike_axe(self.strike);
                } else {
                    p.swing_axe(self.wind, self.hit);
                }
                if t < 1.0 {
                    p.draw_axe(t);
                }
                if let Some(t) = self.toss {
                    p.toss(rest, t, self.toss_hold);
                }
            }
            _ => {}
        }
        if simple || (!sword && kind != "stone_axe" && self.wind + self.hit < 0.01 && self.hoe.t >= 1.0) {
            let Gesture { reach, wind, place, .. } = self.gesture;
            let far = |a: f64, b: f64| if place { a } else { b };
            p.grip += DVec3::new(
                0.05 * wind - far(0.19, 0.27) * reach,
                0.08 * wind + 0.09 * reach,
                0.04 * wind - far(0.32, 0.22) * reach,
            );
            p.roll = 0.35 * reach - 0.18 * wind;
            p.right = Arm::right(reach, 0.0, 0.0);
        }
        if throwing || self.cock > 0.001 {
            p.throw(self.throw, self.from, self.cock);
        }
        if self.hold > 0.0 {
            return self.ledge(item);
        }
        if self.stow > 0.0 {
            let low = smooth(0.0, 1.0, self.stow);
            p.grip.y -= 0.98 * low;
            p.roll += 0.22 * low;
        }
        let (shift, roll) = self.sway.pose();
        p.grip += shift;
        p.roll += roll;
        let grip = DAffine3::from_scale_rotation_translation(DVec3::splat(p.size), DQuat::from_rotation_z(p.roll), p.grip);
        let at = DAffine3::from_scale_rotation_translation(DVec3::splat(p.scale), p.turn, p.shift);
        let mut shot = Shot {
            item,
            at: item.map(|_| grip * at),
            right: grip * p.right.matrix(),
            left: p.left.map(|arm| grip * arm.matrix()),
            bottle: None,
            bites: 0,
        };
        if simple
            && !throwing
            && self.table.item().is_some_and(|i| Some(i) == item || (is_flask(i) && item.is_some_and(is_flask)))
        {
            let pose = self.table.pose(p.grip);
            let arm = |f: Fist| Arm::stretched(f.at, f.to).matrix();
            shot.right.translation -= DVec3::Y * pose.sunk;
            shot.right = between(shot.right, arm(pose.right.0), pose.right.1);
            shot.left = pose.left.map(arm);
            (shot.at, shot.bottle, shot.bites) = (Some(pose.food), pose.bottle, self.table.bites());
        }
        shot
    }

    /// Ладони на краю уступа: приходят снизу и уходят вниз
    fn ledge(&self, item: Option<Item>) -> Shot {
        let k = smooth(0.0, 1.0, self.hold);
        let arm = |i: usize| {
            let palm = self.palms[i] - DVec3::Y * (0.8 * (1.0 - k));
            let shoulder = DVec3::new(if i == 1 { 0.46 } else { -0.46 }, palm.y - 0.62, 0.12);
            Arm::stretched(palm, (shoulder - palm).normalize()).matrix()
        };
        Shot { item, at: None, right: arm(1), left: Some(arm(0)), bottle: None, bites: 0 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Бросок идёт без рывков, вещь уходит из руки и возвращается, только если она ещё есть
    #[test]
    fn the_throw_is_smooth() {
        let ball = Some(Item::of("snowball"));
        for (left, aim) in [(ball, 0.0), (None, 1.0)] {
            let (mut hand, dt) = (Hand::new(1), 1.0 / 240.0);
            hand.aim = aim;
            (0..240).for_each(|_| hand.update(dt, ball, 0, false));
            let mut was = hand.shot(1.6).right.translation;
            (hand.aim, _) = (0.0, hand.toss_away(ball));
            let (mut gone, mut far) = (false, 0.0_f64);
            for _ in 0..240 {
                hand.update(dt, left, 0, false);
                let shot = hand.shot(1.6);
                assert!(shot.right.translation.distance(was) < 0.09, "рывок: {}", shot.right.translation.distance(was));
                far = far.min(shot.right.translation.z + 1.0);
                gone |= shot.at.is_none();
                was = shot.right.translation;
            }
            assert!(gone && far < -0.1, "{gone} {far}");
            assert_eq!(hand.shot(1.6).item, left);
        }
    }

    /// Рука качается и стоя, и на ходу, но слабо и без рывков, даже когда игрок трогается и встаёт
    #[test]
    fn the_hand_sways_softly() {
        for fps in [30.0, 240.0] {
            let (mut hand, dt) = (Hand::new(1), 1.0 / fps);
            let mut far = |seconds: f64, speed: f64| {
                let (mut low, mut high) = (DVec3::INFINITY, DVec3::NEG_INFINITY);
                let mut was = hand.shot(1.6).right.translation;
                for _ in 0..(seconds * fps) as usize {
                    hand.update(dt, None, 0, false);
                    hand.swing(dt, speed);
                    let at = hand.shot(1.6).right.translation;
                    assert!(at.distance(was) / dt < 0.35, "рывок: {}", at.distance(was) / dt);
                    (low, high, was) = (low.min(at), high.max(at), at);
                }
                (high - low).length()
            };
            let (still, walk, run) = (far(8.0, 0.0), far(4.0, 4.3), far(4.0, 7.0));
            assert!((0.012..0.04).contains(&still), "стоя {still}");
            assert!(walk > still && walk < 0.08 && run < 0.09, "на ходу {walk}, на бегу {run}");
        }
    }
}
