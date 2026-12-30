//! Три вида камеры по кругу: из глаз → со спины → спереди на лицо.
//!
//! Камера не проходит сквозь стены: кубик вокруг неё едет из глаз на своё место и встаёт перед первым же блоком.
//! Препятствие приближает её сразу, а отъезжает она плавно. Со спины камера чуть выше глаз, чтобы голова не закрывала
//! прицел, поэтому под прицелом — не совсем то, на что смотрят глаза: см. [`Camera::aim_through`].

use dreamland_core::blocks::AIR;
use dreamland_core::blocks::shapes::{Aabb, Blocks, for_each_box, ray_box};
use dreamland_core::math::{Point, cos, exp, floor, sin};
use glam::{DQuat, EulerRot};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum View {
    #[default]
    First,
    Back,
    Front,
}

/// Блоков от игрока до камеры
const DISTANCE: f64 = 4.0;
/// Со спины — на столько выше глаз
const LIFT: f64 = 0.55;
/// Полуразмер кубика вокруг камеры (от глаз до потолка бывает 0,18)
const RADIUS: f64 = 0.17;
/// Ближняя плоскость из глаз; снаружи она вдвое ближе и помещается в кубик
const NEAR: f64 = 0.1;
/// Препятствие кончилось — камера отъезжает на место примерно за 0,3 с
const RETURN: f64 = 9.0;
/// Ближе к глазам камера внутри головы: своего игрока не рисуем
const IN_HEAD: f64 = 0.45;
/// То же вплотную за затылком: голова закрыла бы весь экран
const BLOCKED: f64 = 0.8;

fn along(from: Point, dir: Point, d: f64) -> Point {
    Point::new(from.x + dir.x * d, from.y + dir.y * d, from.z + dir.z * d)
}

/// Сколько из `dist` пройдёт кубик, не задев блоков. Уже стоим к блоку ближе его края — кубик меньше: вдоль потолка он
/// едет, внутрь не лезет. Чанк ещё не загружен — это стена
pub fn free_distance(w: &impl Blocks, from: Point, dir: Point, dist: f64) -> f64 {
    let range = |a: usize| {
        let (p, to) = (from.axis(a), from.axis(a) + dir.axis(a) * dist);
        (floor(p.min(to) - RADIUS), floor(p.max(to) + RADIUS))
    };
    let ((x0, x1), (y0, y1), (z0, z1)) = (range(0), range(1), range(2));
    let mut boxes: Vec<Aabb> = Vec::new();
    // Ограда выше своей клетки на полблока
    for y in y0 - 1..=y1 {
        for z in z0..=z1 {
            for x in x0..=x1 {
                match w.loaded(x, y, z) {
                    Some(AIR) => {}
                    Some(id) => for_each_box(id, x, y, z, |b| boxes.push(b)),
                    None => {
                        let (x, y, z) = (f64::from(x), f64::from(y), f64::from(z));
                        boxes.push([x, y, z, x + 1.0, y + 1.0, z + 1.0]);
                    }
                }
            }
        }
    }
    let mut r = RADIUS;
    for b in &boxes {
        let gap = (0..3).map(|a| (b[a] - from.axis(a)).max(from.axis(a) - b[a + 3])).fold(f64::NEG_INFINITY, f64::max);
        if gap <= 0.0 {
            return 0.0;
        }
        r = r.min(gap * 0.98);
    }
    boxes.iter().fold(dist, |free, b| free.min(ray_box(from, dir, &[b[0] - r, b[1] - r, b[2] - r, b[3] + r, b[4] + r, b[5] + r])))
}

#[derive(Clone, Debug)]
pub struct Camera {
    /// Выбранный вид
    pub mode: View,
    /// Вид сейчас: в кровати — всегда из глаз
    pub shown: View,
    pub at: Point,
    pub yaw: f64,
    pub pitch: f64,
    pub roll: f64,
    /// Глаза игрока и куда он смотрит
    pub eye: Point,
    pub look: Point,
    /// Начало луча прицела: точка на оси камеры рядом с глазами
    pub from: Point,
    dist: f64,
    lift: f64,
    /// Вид только что сменился — камера сразу на месте
    fresh: bool,
}

impl Default for Camera {
    fn default() -> Self {
        let zero = Point::new(0.0, 0.0, 0.0);
        Self {
            mode: View::First,
            shown: View::First,
            at: zero,
            yaw: 0.0,
            pitch: 0.0,
            roll: 0.0,
            eye: zero,
            look: Point::new(0.0, 0.0, -1.0),
            from: zero,
            dist: 0.0,
            lift: 0.0,
            fresh: true,
        }
    }
}

impl Camera {
    /// Поворот камеры в мире
    pub fn turn(&self) -> DQuat {
        DQuat::from_euler(EulerRot::YXZ, self.yaw, self.pitch, self.roll)
    }

    pub fn next(&mut self) {
        self.mode = match self.mode {
            View::First => View::Back,
            View::Back => View::Front,
            View::Front => View::First,
        };
        self.fresh = true;
    }

    pub fn third(&self) -> bool {
        self.shown != View::First
    }

    pub fn near(&self) -> f64 {
        if self.third() { NEAR / 2.0 } else { NEAR }
    }

    /// Виден ли в кадре свой игрок
    pub fn body(&self) -> bool {
        let min = if self.shown == View::Back && self.lift < LIFT / 2.0 { BLOCKED } else { IN_HEAD };
        self.third() && self.at.distance(self.eye) > min
    }

    /// Каждый кадр после движения игрока: глаза, поворот и наклон взгляда
    pub fn place(&mut self, w: &impl Blocks, dt: f64, eye: Point, yaw: f64, pitch: f64, mode: View) {
        if mode != self.shown {
            self.fresh = true;
        }
        self.shown = mode;
        let (sy, cy, sp, cp) = (sin(yaw), cos(yaw), sin(pitch), cos(pitch));
        self.look = Point::new(-sy * cp, sp, -cy * cp);
        (self.eye, self.from, self.roll) = (eye, eye, 0.0);
        if mode == View::First {
            (self.at, self.yaw, self.pitch) = (eye, yaw, pitch);
            return;
        }
        let up = Point::new(sy * sp, cp, cy * sp);
        let k = if self.fresh { 1.0 } else { 1.0 - exp(-dt * RETURN) };
        let ease = |now: f64, free: f64| if free < now { free } else { now + (free - now) * k };
        let back = mode == View::Back;
        self.lift = ease(self.lift, if back { free_distance(w, eye, up, LIFT) } else { 0.0 });
        self.from = along(eye, up, self.lift);
        let side = if back { -1.0 } else { 1.0 };
        let away = Point::new(self.look.x * side, self.look.y * side, self.look.z * side);
        self.dist = ease(self.dist, free_distance(w, self.from, away, DISTANCE));
        self.fresh = false;
        self.at = along(self.from, away, self.dist);
        (self.yaw, self.pitch) = if back { (yaw, pitch) } else { (yaw + std::f64::consts::PI, -pitch) };
    }

    /// Направление из глаз в точку под прицелом на расстоянии `d` от начала луча: чуть внутрь блока
    pub fn aim_through(&self, d: f64) -> Point {
        let to = along(self.from, self.look, d + 1e-3);
        let v = Point::new(to.x - self.eye.x, to.y - self.eye.y, to.z - self.eye.z);
        let len = (v.x * v.x + v.y * v.y + v.z * v.z).sqrt();
        if len == 0.0 { self.look } else { Point::new(v.x / len, v.y / len, v.z / len) }
    }
}

#[cfg(test)]
mod tests {
    use dreamland_core::blocks::{Id, STONE};

    use super::*;

    /// Пол на нуле и стена по z = 3
    struct Room;
    impl Blocks for Room {
        fn get(&self, _: i32, y: i32, z: i32) -> Id {
            if y < 0 || z >= 3 { STONE } else { AIR }
        }
    }

    #[test]
    fn stops_before_the_wall() {
        let mut c = Camera::default();
        let eye = Point::new(0.5, 1.62, 0.5);
        c.next();
        c.place(&Room, 0.016, eye, 0.0, 0.0, c.mode);
        assert_eq!(c.shown, View::Back);
        // До стены 2,5, кубик не доходит на свой полуразмер
        assert!((c.at.z - (3.0 - RADIUS)).abs() < 1e-9, "{:?}", c.at);
        assert!((c.at.y - eye.y - LIFT).abs() < 1e-9);
        // Под прицелом — точка на оси камеры, а не на уровне глаз
        let aim = c.aim_through(4.0);
        assert!(aim.y > 0.1 && aim.z < -0.9);
        c.next();
        c.place(&Room, 0.016, eye, 0.0, 0.0, c.mode);
        assert!((c.at.z - (0.5 - DISTANCE)).abs() < 1e-9 && c.body());
        c.next();
        c.place(&Room, 0.016, eye, 0.3, -0.2, c.mode);
        assert_eq!((c.at, c.yaw, c.pitch), (eye, 0.3, -0.2));
    }
}
