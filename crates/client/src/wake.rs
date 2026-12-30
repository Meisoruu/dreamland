//! Пробуждение в новом одиночном мире: игрок лежит на спине, открывает глаза — яркий свет и размытие, через пару секунд
//! зрение возвращается, а он садится и встаёт. Всё считается от одного времени, на паузе оно стоит.

use crate::camera::{Camera, free_distance};
use dreamland_core::blocks::shapes::Blocks;
use dreamland_core::math::{Point, cos, sin};

/// Столько секунд игрок не управляет собой
pub const TIME: f64 = 4.4;
/// Панель, сердца и карта возвращаются
pub const HUD_BACK: f64 = 3.9;

/// Время, высота глаз в долях роста, назад от ног, наклон взгляда вверх, крен
const POSE: [[f64; 5]; 7] = [
    [0.0, 0.17, 0.85, 1.22, 0.1],
    [1.2, 0.17, 0.85, 1.18, 0.05],
    [1.6, 0.2, 0.82, 0.98, -0.03],    // приподнял голову
    [2.4, 0.5, 0.3, 0.08, -0.07],     // сел
    [2.85, 0.51, 0.24, -0.26, -0.02], // смотрит на ноги
    [3.55, 0.7, 0.08, -0.42, 0.06],   // поднимается, наклонившись вперёд
    [TIME, 1.0, 0.0, 0.0, 0.0],
];
/// Веки: 0 — закрыты, 1 — открыты; с одним морганием
const LIDS: [[f64; 2]; 5] = [[0.0, 0.0], [0.35, 0.0], [0.6, 0.38], [0.78, 0.14], [1.2, 1.0]];
const GLARE: [[f64; 2]; 4] = [[0.0, 1.0], [0.8, 1.0], [1.5, 0.55], [2.6, 0.0]];
const BLUR: [[f64; 2]; 4] = [[0.0, 1.0], [1.0, 1.0], [1.7, 0.6], [2.6, 0.0]];

/// Плавная кривая по точкам: без остановки в каждой и без вылета за их пределы
fn curve<const N: usize>(keys: &[[f64; N]], t: f64, i: usize) -> f64 {
    let last = keys.len() - 1;
    if t <= keys[0][0] {
        return keys[0][i];
    }
    if t >= keys[last][0] {
        return keys[last][i];
    }
    let k = keys.iter().rposition(|key| t >= key[0]).unwrap_or(0);
    let slope = |a: usize| (keys[a + 1][i] - keys[a][i]) / (keys[a + 1][0] - keys[a][0]);
    let tangent = |a: usize| {
        if a == 0 || a == last {
            return 0.0;
        }
        let (l, r) = (slope(a - 1), slope(a));
        if l * r <= 0.0 { 0.0 } else { 2.0 * l * r / (l + r) }
    };
    let h = keys[k + 1][0] - keys[k][0];
    let u = (t - keys[k][0]) / h;
    let (u2, u3) = (u * u, u * u * u);
    keys[k][i] * (2.0 * u3 - 3.0 * u2 + 1.0)
        + tangent(k) * h * (u3 - 2.0 * u2 + u)
        + keys[k + 1][i] * (3.0 * u2 - 2.0 * u3)
        + tangent(k + 1) * h * (u3 - u2)
}

/// Что застилает глаза: веки, свет, размытие — всё 0…1
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sight {
    pub lids: f64,
    pub glare: f64,
    pub blur: f64,
}

#[derive(Clone, Copy, Debug)]
pub struct WakeUp {
    pub t: f64,
    /// Ударили — вскакивает сразу
    pub hp: i32,
}

impl WakeUp {
    /// false — встал
    pub fn update(&mut self, dt: f64, hp: i32) -> bool {
        self.t += dt;
        self.t < TIME && hp >= self.hp
    }

    pub fn sight(&self) -> Sight {
        let at = |keys| curve::<2>(keys, self.t, 1);
        Sight { lids: at(&LIDS), glare: at(&GLARE), blur: at(&BLUR) }
    }

    /// Камера уже в глазах стоящего игрока: опускаем её к земле
    pub fn place(&self, camera: &mut Camera, w: &impl Blocks, feet: Point, eye: f64, yaw: f64) {
        let at = |i| curve(&POSE, self.t, i);
        let from = Point::new(feet.x, feet.y + eye * at(1), feet.z);
        let dir = Point::new(sin(yaw), 0.0, cos(yaw));
        // За спиной склон — голова не в нём
        let back = if at(2) > 0.001 { free_distance(w, from, dir, at(2)) } else { 0.0 };
        camera.at = Point::new(from.x + dir.x * back, from.y, from.z + dir.z * back);
        camera.pitch += at(3);
        (camera.yaw, camera.roll) = (yaw, at(4));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eyes_open_and_he_stands_up() {
        let at = |t| WakeUp { t, hp: 20 }.sight();
        assert_eq!(at(0.0), Sight { lids: 0.0, glare: 1.0, blur: 1.0 });
        assert_eq!(at(3.0), Sight { lids: 1.0, glare: 0.0, blur: 0.0 });
        assert!((curve(&POSE, 2.4, 1) - 0.5).abs() < 1e-12);
        assert!((0..440).all(|i| (0.0..=1.0).contains(&at(f64::from(i) / 100.0).lids)));
        let mut w = WakeUp { t: 0.0, hp: 20 };
        assert!(w.update(1.0, 20) && !w.update(0.1, 19));
    }
}
