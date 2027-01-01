//! Позы и модели мобов: каждая — список коробок с местом и цветом. Чисел и правил здесь столько же, сколько в прежней
//! игре: позы сверяются с её выгрузкой (`golden/rigs.mjs`, новые модели — `golden/foes.mjs`).

pub mod bear;
pub mod bones;
pub mod cow;
pub mod crag;
pub mod flock;
pub mod foe;
pub mod model;
pub mod stock;
#[cfg(test)]
pub mod tests;

use glam::{DAffine3, DQuat, DVec3, EulerRot};

/// Сустав: место и поворот относительно родителя
#[derive(Clone, Copy, Debug, Default)]
struct Joint {
    parent: Option<usize>,
    at: DVec3,
    turn: DVec3,
}

impl Joint {
    fn new(parent: Option<usize>, at: [f64; 3]) -> Self {
        Self { parent, at: DVec3::from_array(at), turn: DVec3::ZERO }
    }

    fn local(&self) -> DAffine3 {
        let r = self.turn;
        DAffine3::from_rotation_translation(DQuat::from_euler(EulerRot::XYZ, r.x, r.y, r.z), self.at)
    }
}

/// Места всех суставов; родитель всегда раньше детей
fn solve(joints: &[Joint], root: DAffine3) -> Vec<DAffine3> {
    let mut out: Vec<DAffine3> = Vec::with_capacity(joints.len());
    for j in joints {
        let base = j.parent.map_or(root, |p| out[p]);
        out.push(base * j.local());
    }
    out
}

/// Коробка: сдвиг середины и размер
fn cube(at: DVec3, size: DVec3) -> DAffine3 {
    DAffine3::from_scale_rotation_translation(size, DQuat::IDENTITY, at)
}

fn sat(x: f64) -> f64 {
    x.clamp(0.0, 1.0)
}

/// Плавный ход от 0 до 1
fn smooth(x: f64) -> f64 {
    let x = sat(x);
    x * x * (3.0 - 2.0 * x)
}

/// Плавно подвести к нужному
fn ease_to(v: &mut f64, to: f64, k: f64) {
    *v += (to - *v) * k;
}
