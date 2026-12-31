//! Модели из Blockbench: суставы и коробки, у каждой своя ячейка на картинке. Файлы пишет `golden/gen-mobs.mjs`.

use glam::{DAffine3, DVec3};
use serde_json::Value;

/// Коробка: ячейка картинки, середина, размер, светится ли
#[derive(Clone, Copy, Debug)]
pub struct Brick {
    pub tile: u32,
    pub mid: DVec3,
    pub size: DVec3,
    pub glow: bool,
}

pub struct Bone {
    pub name: String,
    pub parent: Option<usize>,
    pub at: [f64; 3],
    pub bricks: Vec<Brick>,
    /// У меча вместо коробок своя модель; это коробка вокруг неё
    pub around: Option<Brick>,
}

/// Коробка в позе: сустав, место на нём, светлота (у каждого существа чуть своя)
#[derive(Clone, Copy, Debug)]
pub struct Part {
    pub bone: usize,
    pub shape: DAffine3,
    pub tile: u32,
    pub light: f64,
    pub glow: bool,
}

pub fn read(text: &str) -> Vec<Bone> {
    let raw: Vec<Value> = serde_json::from_str(text).expect("модель моба");
    let brick = |v: &Value| {
        let n: Vec<f64> = v.as_array().into_iter().flatten().filter_map(Value::as_f64).collect();
        Brick {
            tile: n[0] as u32,
            mid: DVec3::new(n[1], n[2], n[3]),
            size: DVec3::new(n[4], n[5], n[6]),
            glow: n.get(7) == Some(&1.0),
        }
    };
    let name = |v: &Value| v.as_str().map(str::to_owned);
    let names: Vec<_> = raw.iter().map(|b| name(&b[0])).collect();
    raw.iter()
        .map(|b| Bone {
            name: name(&b[0]).unwrap_or_default(),
            parent: name(&b[1]).and_then(|p| names.iter().position(|n| n.as_ref() == Some(&p))),
            at: std::array::from_fn(|k| b[2][k].as_f64().unwrap_or(0.0)),
            bricks: b[3].as_array().into_iter().flatten().map(brick).collect(),
            around: Some(&b[4]).filter(|v| v.is_array()).map(brick),
        })
        .collect()
}

/// Номер сустава по имени
pub fn bone(model: &[Bone], name: &str) -> usize {
    model.iter().position(|b| b.name == name).unwrap_or_else(|| panic!("нет сустава {name}"))
}
