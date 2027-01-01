//! Что попадает в кадр: мобы и огни за спиной не считаются и не рисуются.

use dreamland_core::math::Point;
use glam::{DQuat, DVec3, EulerRot};

use crate::camera::Camera;
use crate::figure::at;

/// Глаз и четыре боковые стороны поля зрения
#[derive(Clone, Copy, Debug)]
pub struct Sight {
    pub eye: Point,
    /// Нормали внутрь
    sides: [DVec3; 4],
    /// Куда смотрит, вправо и вверх
    pub turn: DQuat,
    /// Половина угла вширь, радиан
    half: f64,
}

impl Sight {
    /// `fov` — по высоте, градусы; `aspect` — ширина к высоте
    pub fn new(c: &Camera, fov: f64, aspect: f64) -> Self {
        let turn = DQuat::from_euler(EulerRot::YXZ, c.yaw, c.pitch, c.roll);
        let half = fov.to_radians() / 2.0;
        let (sy, cy) = half.sin_cos();
        let (sx, cx) = (half.tan() * aspect).atan().sin_cos();
        let sides = [[cx, 0.0, -sx], [-cx, 0.0, -sx], [0.0, cy, -sy], [0.0, -cy, -sy]];
        Self { eye: c.at, sides: sides.map(|n| turn * DVec3::from_array(n)), turn, half: (half.tan() * aspect).atan() }
    }

    pub fn half_width(&self) -> f64 {
        self.half
    }

    /// Видно ли шар такого радиуса
    pub fn sees(&self, p: Point, r: f64) -> bool {
        let d = at(p) - at(self.eye);
        self.sides.iter().all(|n| n.dot(d) >= -r) && (self.turn * DVec3::NEG_Z).dot(d) >= -r
    }
}
