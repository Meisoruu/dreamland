//! Бутылка и еда в руке из глаз игрока: вторая рука открывает пробку, питьё, набор воды, укусы.
//! Вода внутри настоящая: её поверхность стоит по горизонту мира, отстаёт от поворотов камеры и плещется,
//! а объём не меняется, как бутылку ни наклони.

use std::f64::consts::PI;
use std::sync::LazyLock;

use dreamland_core::items::Item;
use dreamland_core::math::smoothstep as smooth;
use dreamland_core::survival::SURVIVAL;
use glam::{DAffine3, DQuat, DVec3, EulerRot};

use crate::season::{BITE, FIRST_BITE, MEAL};

/// Бутылка в руке крупнее своей модели
const SIZE: f64 = 1.15;
/// Высота модели до венчика
const TALL: f64 = 0.294;
/// Поднести ко рту, опустить, закрыть
const LIFT: f64 = 0.24;
const LOWER: f64 = 0.22;
const CLOSE: f64 = 0.3;
/// Следующая бутылка или кусок поднимаются из-под экрана
const RAISE: f64 = 0.26;
const DROP: f64 = 0.12;
/// На столько укусов хватает куска
pub const BITES: usize = 4;
/// Набрать воду: сколько всего; пробка снята, погружение, пробка на месте
pub const FILL: f64 = 1.25;
const UNCORK: f64 = 0.3;
const DIPPED: f64 = 0.42;
const RECORK: f64 = 0.95;
/// Полная бутылка: доля полости, занятая водой
const FULL: f64 = 0.86;

/// Полость бутылки: высота и радиус, как у модели (tools/make-diamond-tools.py), чуть меньше стекла
const INSIDE: [[f64; 2]; 5] = [[0.012, 0.058], [0.17, 0.058], [0.203, 0.041], [0.226, 0.0195], [0.27, 0.0175]];
const SIDES: usize = 8;

/// Пустая бутылка или с водой
pub fn is_flask(item: Item) -> bool {
    item.name() == "bottle" || item.info().dirty.is_some()
}

/// Едят: у пустого ведра и зерна сытости нет
pub fn is_food(item: Item) -> bool {
    item.info().good.as_ref().is_some_and(|g| g.food > 0)
}

/// Из миски и ведра пьют через край, остальное кусают
pub fn is_dish(item: Item) -> bool {
    matches!(item.name(), "milk" | "soup" | "salad")
}

// --- Вода ---

/// Куда смотрит верх воды в пространстве камеры: маятник с затуханием
#[derive(Clone, Copy, Debug)]
pub struct Slosh {
    pub up: DVec3,
    speed: DVec3,
    was: Option<([f64; 2], DVec3)>,
}

impl Default for Slosh {
    fn default() -> Self {
        Self { up: DVec3::Y, speed: DVec3::ZERO, was: None }
    }
}

impl Slosh {
    /// Частота плеска, 1/с, и доля затухания
    const RATE: f64 = 10.0;
    const CALM: f64 = 0.13;
    /// Поворот камеры и разгон: как сильно вода отстаёт
    const TURN: [f64; 2] = [22.0, 6.0];
    const PUSH: f64 = 0.035;

    /// `velocity` — скорость игрока в мире
    pub fn update(&mut self, dt: f64, yaw: f64, pitch: f64, velocity: DVec3) {
        if dt <= 0.0 {
            return;
        }
        let ([was_yaw, was_pitch], was) = self.was.unwrap_or(([yaw, pitch], velocity));
        self.was = Some(([yaw, pitch], velocity));
        let to_camera = DQuat::from_euler(EulerRot::YXZ, yaw, pitch, 0.0).inverse();
        let push = ((velocity - was) / dt).clamp_length_max(24.0) * Self::PUSH;
        let level = (to_camera * (DVec3::Y + push)).normalize();
        let turn = (yaw - was_yaw + PI).rem_euclid(2.0 * PI) - PI;
        let [side, nod] = [turn, pitch - was_pitch].map(|v| v.clamp(-0.5, 0.5));
        self.speed += DVec3::new(side * Self::TURN[0], 0.0, nod * Self::TURN[1]);
        // Мелкими шагами: и на 30 кадрах в секунду маятник не разгоняется
        let steps = (dt / 0.004).ceil().clamp(1.0, 50.0);
        let h = dt / steps;
        for _ in 0..steps as usize {
            self.speed += ((level - self.up) * Self::RATE * Self::RATE - self.speed * (2.0 * Self::CALM * Self::RATE)) * h;
            self.up += self.speed * h;
        }
        // Больше чем на полрадиана от горизонта вода не выплёскивается
        let off = (self.up - level).clamp_length_max(0.55);
        self.up = (level + off).normalize_or(DVec3::Y);
    }
}

/// Точки, равномерно заполняющие полость: по ним уровень находится для любого наклона
static DROPS: LazyLock<Vec<DVec3>> = LazyLock::new(|| {
    let [low, high] = [INSIDE[0][0], INSIDE[INSIDE.len() - 1][0]];
    let wide = INSIDE[0][1];
    (1..9000)
        .filter_map(|i| {
            let [a, b, c] = [0.819_172_513, 0.671_043_607, 0.549_700_478].map(|k| (0.5 + f64::from(i) * k).fract());
            let p = DVec3::new((a * 2.0 - 1.0) * wide, low + (high - low) * b, (c * 2.0 - 1.0) * wide);
            let [from, to] = INSIDE.windows(2).map(|w| [w[0], w[1]]).find(|w| p.y <= w[1][0])?;
            let r = from[1] + (to[1] - from[1]) * (p.y - from[0]) / (to[0] - from[0]);
            let (x, z) = (p.x.abs(), p.z.abs());
            (x.max(z).max((x + z) * std::f64::consts::FRAC_1_SQRT_2) <= r).then_some(p) // восьмигранник, как у модели
        })
        .collect()
});

/// Треугольник воды в пространстве бутылки
#[derive(Clone, Copy, Debug)]
pub struct Face {
    pub at: [DVec3; 3],
    pub normal: DVec3,
    /// Поверхность, а не вода за стеклом
    pub top: bool,
}

fn ring([y, r]: [f64; 2]) -> [DVec3; SIDES] {
    std::array::from_fn(|k| {
        let a = 2.0 * PI * (k as f64 + 0.5) / SIDES as f64;
        let r = r / (PI / SIDES as f64).cos();
        DVec3::new(r * a.cos(), y, r * a.sin())
    })
}

/// Вода: `level` 0…1, `up` — верх в пространстве бутылки
pub fn water(level: f64, up: DVec3) -> Vec<Face> {
    let mut out = Vec::new();
    if level <= 0.002 {
        return out;
    }
    let mut heights: Vec<f64> = DROPS.iter().map(|p| p.dot(up)).collect();
    let n = ((level.min(1.0) * FULL * heights.len() as f64) as usize).min(heights.len() - 1);
    let limit = *heights.select_nth_unstable_by(n, f64::total_cmp).1;
    let mut fan = |points: &[DVec3], normal: DVec3, top: bool| {
        for i in 2..points.len() {
            let [a, b, c] = [points[0], points[i - 1], points[i]];
            // Обход против часовой, если смотреть снаружи
            let at = if (b - a).cross(c - a).dot(normal) >= 0.0 { [a, b, c] } else { [a, c, b] };
            out.push(Face { at, normal, top });
        }
    };
    let below = |points: &[DVec3]| {
        let mut kept = Vec::with_capacity(points.len() + 1);
        for (i, &p) in points.iter().enumerate() {
            let q = points[(i + 1) % points.len()];
            let (a, b) = (p.dot(up) - limit, q.dot(up) - limit);
            if a <= 0.0 {
                kept.push(p);
            }
            if (a < 0.0 && b > 0.0) || (a > 0.0 && b < 0.0) {
                kept.push(p + (q - p) * (a / (a - b)));
            }
        }
        kept
    };
    fan(&below(&ring(INSIDE[0])), DVec3::NEG_Y, false);
    fan(&below(&ring(INSIDE[INSIDE.len() - 1])), DVec3::Y, false); // дошла до горлышка
    for w in INSIDE.windows(2) {
        let (low, high) = (ring(w[0]), ring(w[1]));
        let mut edge = Vec::new();
        let mut cross = |p: DVec3, q: DVec3| {
            let (a, b) = (p.dot(up) - limit, q.dot(up) - limit);
            if (a <= 0.0) != (b <= 0.0) {
                edge.push(p + (q - p) * (a / (a - b)));
            }
        };
        for k in 0..SIDES {
            let j = (k + 1) % SIDES;
            let wall = [low[k], low[j], high[j], high[k]];
            let middle = (low[k] + low[j]) * DVec3::new(1.0, 0.0, 1.0);
            let slope = (w[0][1] - w[1][1]) / (w[1][0] - w[0][0]);
            fan(&below(&wall), (middle.normalize() + DVec3::Y * slope).normalize(), false);
            cross(low[k], high[k]);
            cross(low[k], low[j]);
            cross(high[k], high[j]);
        }
        if edge.len() < 3 {
            continue;
        }
        let middle = edge.iter().sum::<DVec3>() / edge.len() as f64;
        let (u, v) = up.any_orthonormal_pair();
        edge.sort_by(|a, b| {
            let turn = |p: &DVec3| (*p - middle).dot(v).atan2((*p - middle).dot(u));
            turn(a).total_cmp(&turn(b))
        });
        fan(&edge, up, true);
    }
    out
}

// --- Движения ---

/// Что рисовать вместо предмета в руке
#[derive(Clone, Copy, Debug)]
pub struct Bottle {
    /// Из пространства бутылки: дно в нуле, вверх по Y
    pub at: DAffine3,
    /// Место пробки; None — её уже не видно
    pub cork: Option<DAffine3>,
    pub level: f64,
    pub dirty: bool,
    /// Верх воды там же, куда переводит `at`
    pub up: DVec3,
}

/// Кулак и направление к плечу
#[derive(Clone, Copy, Debug)]
pub struct Fist {
    pub at: DVec3,
    pub to: DVec3,
}

/// Поза: бутылка или место обычного предмета, и руки. `right` — None, пока рука держит как всегда
#[derive(Clone, Copy, Debug)]
pub struct Pose {
    pub bottle: Option<Bottle>,
    /// Ладонь с едой
    pub food: DAffine3,
    /// Правая рука и насколько она ушла от обычного места, 0…1
    pub right: (Fist, f64),
    pub left: Option<Fist>,
    /// На сколько рука опущена под экран
    pub sunk: f64,
}

/// Бутылка и еда в руке: что с ними происходит
#[derive(Clone, Debug, Default)]
pub struct Table {
    pub slosh: Slosh,
    held: Option<(Item, usize)>,
    /// 0 — закрыта, 1 — пробка снята
    open: f64,
    /// 0 — у груди, 1 — у рта
    lift: f64,
    /// 1 — под экраном
    low: f64,
    /// Кончилось: уходит вниз, оттуда поднимется следующее
    swap: bool,
    /// Набирает: сколько уже, с
    fill: Option<f64>,
    /// Сколько пьёт и сколько ест, с
    drink: Option<f64>,
    meal: Option<f64>,
    /// Часы укусов: идут и после последнего
    chew: f64,
    level: f64,
    dirty: bool,
    /// Выпита, а пустую ещё не убрал
    spent: bool,
}

impl Table {
    /// Набирает воду прямо сейчас
    pub fn fill(&mut self, dirty: bool) {
        if self.fill.is_none() && self.held.is_some_and(|h| is_flask(h.0)) {
            (self.fill, self.dirty, self.swap) = (Some(0.0), dirty, false);
        }
    }

    /// Горлышко уже в воде
    pub fn dipped(&self) -> bool {
        self.fill.is_none_or(|t| t > DIPPED)
    }

    pub fn filling(&self) -> bool {
        self.fill.is_some()
    }

    /// Предмет в руке, если его держит эта поза, а не обычная
    pub fn item(&self) -> Option<Item> {
        self.held.map(|h| h.0).filter(|&i| is_flask(i) || is_food(i))
    }

    /// Сколько раз уже откусил
    pub fn bites(&self) -> usize {
        if self.chew < FIRST_BITE { 0 } else { (((self.chew - FIRST_BITE) / BITE) as usize + 1).min(BITES) }
    }

    /// Каждый кадр: предмет в руке, сколько секунд его пьют или едят
    pub fn update(&mut self, dt: f64, held: Option<Item>, slot: usize, drink: Option<f64>, meal: Option<f64>) {
        let step = |v: &mut f64, up: bool, rise: f64, fall: f64| {
            *v = (*v + if up { dt / rise } else { -dt / fall }).clamp(0.0, 1.0);
        };
        let held = held.map(|i| (i, slot));
        if self.held != held {
            let flask = |h: Option<(Item, usize)>| h.is_some_and(|h| h.1 == slot && is_flask(h.0));
            // Та же бутылка опустела или наполнилась — движение продолжается
            if !(flask(held) && flask(self.held)) {
                *self = Self { slosh: self.slosh, held, low: 1.0, ..Self::default() };
            }
            self.held = held;
        }
        step(&mut self.low, self.swap, DROP, RAISE);
        if self.swap && self.low >= 1.0 {
            (self.swap, self.spent, self.open, self.lift, self.chew) = (false, false, 0.0, 0.0, 0.0);
        }
        match held {
            Some((item, _)) if is_flask(item) => self.pour(dt, item, drink),
            _ => {
                let over = self.meal.is_some() && meal.is_none_or(|t| Some(t) < self.meal);
                self.swap |= over && self.bites() > 0;
                self.meal = meal;
                if self.swap {
                    self.chew += dt;
                } else {
                    self.chew = meal.unwrap_or(0.0);
                    step(&mut self.lift, meal.is_some(), 0.17, LOWER);
                }
            }
        }
    }

    fn pour(&mut self, dt: f64, item: Item, drink: Option<f64>) {
        let step = |v: &mut f64, up: bool, rise: f64, fall: f64| {
            *v = (*v + if up { dt / rise } else { -dt / fall }).clamp(0.0, 1.0);
        };
        let full = item.info().dirty;
        if let Some(t) = self.fill {
            let t = t + dt;
            self.open = if t < RECORK { t / UNCORK } else { 1.0 - (t - RECORK) / (FILL - RECORK) }.clamp(0.0, 1.0);
            (self.level, self.lift) = (smooth(0.48, 0.86, t), 0.0);
            self.fill = (t < FILL).then_some(t);
            // Набрал одну из стопки: полная ушла в сумку, в руке следующая пустая
            (self.spent, self.swap) = (false, self.fill.is_none() && full.is_none());
            return;
        }
        let (open, hold) = (SURVIVAL.drink.open_time, SURVIVAL.drink.hold_time);
        if self.drink.is_some() && drink.is_none() {
            self.spent = self.drink.is_some_and(|t| t > open + hold - 0.1);
        }
        if self.drink.is_none() && drink.is_some() && (self.spent || self.open > 0.0) {
            self.swap = true; // сразу следующая: новая поднимается снизу закрытой
        }
        self.drink = drink;
        if self.swap {
            return;
        }
        if let Some(t) = drink {
            self.dirty = full.unwrap_or(self.dirty);
            self.open = (t / open).min(1.0);
            step(&mut self.lift, t >= open, LIFT, LOWER);
            self.level = 1.0 - ((t - open - 0.16) / (hold - 0.16)).clamp(0.0, 1.0);
            return;
        }
        step(&mut self.lift, false, 1.0, LOWER);
        if self.lift < 0.3 {
            step(&mut self.open, false, 1.0, CLOSE);
        }
        if self.spent && full.is_some() {
            // Пустую убрал, в руке — следующая из стопки
            (self.level, self.swap) = (0.0, self.lift == 0.0);
            return;
        }
        self.spent = false;
        self.dirty = full.unwrap_or(self.dirty);
        let to = f64::from(u8::from(full.is_some()));
        self.level = if self.low > 0.6 { to } else { self.level + (to - self.level) * (1.0 - (-dt * 9.0).exp()) };
    }

    /// Где что рисовать. `grip` — обычное место ладони
    pub fn pose(&self, grip: DVec3) -> Pose {
        let sunk = 0.85 * smooth(0.0, 1.0, self.low);
        let grip = grip - DVec3::Y * sunk;
        if self.held.is_some_and(|h| !is_flask(h.0)) {
            return self.eat(grip, sunk);
        }
        let turned = |x: f64, z: f64| DQuat::from_rotation_z(z) * DQuat::from_rotation_x(x);
        // У груди: стоит в кулаке; пока открывают — ближе к середине, навстречу левой руке
        let near = smooth(0.0, 0.4, self.open) * (1.0 - smooth(0.0, 1.0, self.lift));
        let pop = smooth(0.42, 0.5, self.open) * (1.0 - smooth(0.5, 0.85, self.open));
        let mut base = grip + DVec3::new(-0.02 - grip.x * 0.52 * near, -0.075 + 0.04 * near - 0.03 * pop, -0.06 + 0.12 * near);
        let mut turn = turned(0.1 + 0.12 * near, 0.06 + 0.12 * near);
        let mut shoulder = DVec3::new(0.8, -0.78, 0.5);
        let mut grab = 0.095;
        // У рта: горлышко к глазам, дно поднимается, пока вода кончается
        let lift = smooth(0.0, 1.0, self.lift);
        if lift > 0.0 {
            let t = self.drink.unwrap_or(9.0) - SURVIVAL.drink.open_time;
            let gulp = (((t - 0.2) / 0.2 * PI).sin().max(0.0)) * f64::from(u8::from(self.drink.is_some() && t > 0.2));
            let angle = 1.28 + 0.62 * smooth(0.0, 1.0, 1.0 - self.level) + 0.05 * gulp;
            let up = turned(angle, 0.05);
            let mouth = DVec3::new(0.012, -0.165 - 0.008 * gulp - sunk, -0.27);
            base = base.lerp(mouth - up * DVec3::Y * (TALL * SIZE), lift);
            turn = turn.slerp(up, lift);
            grab += 0.02 * lift;
        }
        // Набирает: пробка снята, бутылка ложится боком в воду и выходит полной
        if let Some(t) = self.fill {
            let dip = smooth(0.24, 0.52, t) * (1.0 - smooth(0.8, 1.02, t));
            let sway = (t * 15.0).sin() * 0.012 * dip;
            base = base.lerp(DVec3::new(0.1 + sway, -0.2, -1.3), dip);
            turn = turn.slerp(turned(-1.12, 0.32), dip);
            shoulder = shoulder.lerp(DVec3::new(0.5, -0.75, 0.75), dip);
        }
        let at = DAffine3::from_scale_rotation_translation(DVec3::splat(SIZE), turn, base);
        let side = DVec3::new(0.088, 0.0, 0.012); // ладонь сбоку: воду видно
        let right = Fist { at: base + turn * DVec3::Y * (grab * SIZE) + side, to: shoulder.normalize() };
        // Левая рука: пришла, сжала пробку, вытащила, унесла вниз
        let (o, mut left, mut cork) = (self.open, None, Some(at));
        if o > 0.0 {
            let come = smooth(0.0, 0.36, o);
            let pull = smooth(0.42, 0.66, o);
            let gone = smooth(0.68, 1.0, o);
            let shift = turn * DVec3::Y * (0.1 * pull) + DVec3::new(-0.13 * pull - 0.3 * gone, -0.75 * gone, 0.04 * pull);
            let twist = DQuat::from_rotation_z(0.5 * pull) * DQuat::from_rotation_y(0.7 * smooth(0.3, 0.5, o));
            let top = DVec3::Y * TALL;
            cork = (gone < 1.0).then(|| {
                DAffine3::from_translation(shift)
                    * at
                    * DAffine3::from_translation(top)
                    * DAffine3::from_quat(twist)
                    * DAffine3::from_translation(-top)
            });
            let fist = at.transform_point3(DVec3::Y * (TALL + 0.045)) + shift - DVec3::new(0.34, 0.62, 0.0) * (1.0 - come);
            left = (gone < 1.0)
                .then(|| Fist { at: fist + DVec3::new(-0.045, 0.0, 0.02), to: DVec3::new(-0.72, -0.62, 0.42).normalize() });
        }
        let bottle = Bottle { at, cork, level: self.level, dirty: self.dirty, up: self.slosh.up };
        Pose { bottle: Some(bottle), food: DAffine3::IDENTITY, right: (right, 1.0), left, sunk }
    }

    /// Еда у рта: подносит, на каждый укус — рывок к себе
    fn eat(&self, grip: DVec3, sunk: f64) -> Pose {
        let rest = Fist { at: grip, to: DVec3::new(0.62, -0.95, 0.45).normalize() };
        let near = smooth(0.0, 1.0, self.lift);
        if near == 0.0 {
            return Pose { bottle: None, food: DAffine3::from_translation(grip), right: (rest, 0.0), left: None, sunk };
        }
        let t = self.chew;
        let bite: f64 = (0..4).map(|k| (-((t - FIRST_BITE - f64::from(k) * BITE) / 0.075).powi(2)).exp()).sum();
        let chew = (t * 26.0).sin() * 0.006 * near * (1.0 - bite);
        let dish = self.held.is_some_and(|h| is_dish(h.0));
        let pour = if dish { smooth(0.1, MEAL, t) } else { 0.0 };
        let to = DVec3::new(0.06, -0.27 + 0.055 * bite + chew + 0.05 * pour, -0.62 + 0.1 * bite);
        let to = to - DVec3::Y * sunk;
        let turn = DQuat::from_euler(EulerRot::YXZ, 0.35, 0.16 * bite + 0.95 * pour, 0.2 - 0.12 * bite);
        let at = grip.lerp(to, near);
        let food = DAffine3::from_rotation_translation(DQuat::IDENTITY.slerp(turn, near), at);
        let fist = Fist { at: at + DVec3::new(0.15, -0.01, -0.03), to: DVec3::new(0.62, -0.8, 0.42).normalize() };
        Pose { bottle: None, food, right: (fist, near), left: None, sunk }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Объём замкнутой воды по её граням
    fn volume(faces: &[Face]) -> f64 {
        faces.iter().map(|f| f.at[0].dot(f.at[1].cross(f.at[2])) / 6.0).sum()
    }

    #[test]
    fn water_keeps_its_volume_and_stays_inside() {
        let want = volume(&water(0.5, DVec3::Y));
        assert!(want > 0.0);
        for i in 0..60 {
            let (a, b) = (f64::from(i) * 0.7, f64::from(i) * 0.11);
            let up = DQuat::from_rotation_y(a) * DQuat::from_rotation_z(b) * DVec3::Y;
            let faces = water(0.5, up);
            assert!((volume(&faces) / want - 1.0).abs() < 0.03, "наклон {b}: {} и {want}", volume(&faces));
            for p in faces.iter().flat_map(|f| f.at) {
                assert!((0.0119..=0.2701).contains(&p.y) && p.x.hypot(p.z) < 0.0633, "{p}");
            }
            let top = faces.iter().filter(|f| f.top).flat_map(|f| f.at).map(|p| p.dot(up));
            let (lo, hi) = top.fold((f64::MAX, f64::MIN), |(lo, hi), v| (lo.min(v), hi.max(v)));
            assert!(hi - lo < 1e-9, "поверхность плоская");
        }
        assert!(water(0.0, DVec3::Y).is_empty());
    }

    #[test]
    fn water_follows_the_camera_and_calms_down() {
        let mut s = Slosh::default();
        for _ in 0..60 {
            s.update(1.0 / 60.0, 0.0, 0.0, DVec3::ZERO);
        }
        assert!(s.up.distance(DVec3::Y) < 1e-9);
        let mut most = 0.0f64;
        for i in 0..20 {
            s.update(1.0 / 60.0, f64::from(i) * 0.06, 0.0, DVec3::ZERO);
            most = most.max(s.up.x.abs());
        }
        assert!(most > 0.1, "повернул голову — вода качнулась: {most}");
        // Посмотрел вниз — поверхность осталась по горизонту мира
        for _ in 0..400 {
            s.update(1.0 / 60.0, 1.14, -0.8, DVec3::ZERO);
        }
        let level = DQuat::from_euler(EulerRot::YXZ, 1.14, -0.8, 0.0).inverse() * DVec3::Y;
        assert!(s.up.distance(level) < 1e-3, "{} и {level}", s.up);
        for dt in [0.1, 0.03, 0.002] {
            for i in 0..300 {
                s.update(dt, (f64::from(i) * 0.9).sin(), 0.5, DVec3::X * f64::from(i % 7));
                assert!(s.up.is_finite() && (s.up.length() - 1.0).abs() < 1e-9);
            }
        }
    }

    #[test]
    fn bottle_opens_in_half_a_second_then_empties() {
        let clean = Some(Item::of("bottle_clean"));
        let mut t = Table::default();
        for _ in 0..60 {
            t.update(1.0 / 60.0, clean, 0, None, None);
        }
        let at = |t: &Table| t.pose(DVec3::new(0.36, -0.3, -1.0));
        assert_eq!((t.open, t.lift, t.low), (0.0, 0.0, 0.0));
        assert!(t.level > 0.99 && at(&t).left.is_none());
        let mut time = 0.0;
        while time < 1.69 {
            time += 1.0 / 60.0;
            t.update(1.0 / 60.0, clean, 0, Some(time), None);
            if time < 0.49 {
                assert!(t.open < 1.0 && t.lift == 0.0 && at(&t).left.is_some(), "ещё открывает");
            }
        }
        assert!(t.open == 1.0 && t.lift == 1.0 && t.level < 0.05, "{}", t.level);
        // Сервер отдал пустую — она и остаётся пустой, пробка возвращается
        for _ in 0..60 {
            t.update(1.0 / 60.0, Some(Item::of("bottle")), 0, None, None);
        }
        assert!(t.level < 0.01 && t.open == 0.0 && at(&t).bottle.unwrap().cork.is_some());
        // Набрал — полная
        t.fill(true);
        for _ in 0..80 {
            t.update(1.0 / 60.0, Some(Item::of("bottle_dirty")), 0, None, None);
        }
        assert!(!t.filling() && t.level > 0.99 && t.dirty);
    }

    #[test]
    fn food_is_bitten_four_times() {
        let apple = Some(Item::of("apple"));
        let mut t = Table::default();
        let mut bites = Vec::new();
        for i in 0..80 {
            t.update(1.0 / 60.0, apple, 0, None, Some(f64::from(i) / 60.0));
            bites.push(t.bites());
        }
        assert!(bites.is_sorted() && bites.last() == Some(&3), "{bites:?}");
        t.update(1.0 / 60.0, apple, 0, None, None);
        assert!(t.swap, "остаток уходит вниз");
        for _ in 0..40 {
            t.update(1.0 / 60.0, apple, 0, None, None);
        }
        assert_eq!((t.bites(), t.low, t.lift), (0, 0.0, 0.0), "следующее поднялось снизу");
    }
}
