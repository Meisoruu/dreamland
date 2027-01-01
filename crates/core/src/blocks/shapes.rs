//! Столкновения и луч для блоков с несколькими коробками, и где внутри клетки вода.

use super::{AIR, Id, WATER, is_lava, is_water, lava_height, liquid_height, tables};
use crate::math::{Point, floor, sign};

/// Коробка: x0, y0, z0, x1, y1, z1
pub type Aabb = [f64; 6];

/// Блоки мира по целым координатам — всё, что нужно правилам
pub trait Blocks {
    fn get(&self, x: i32, y: i32, z: i32) -> Id;
    /// Блок, если чанк в памяти; None — чанка ещё нет
    fn loaded(&self, x: i32, y: i32, z: i32) -> Option<Id> {
        Some(self.get(x, y, z))
    }
    fn is_chunk_loaded(&self, _cx: i32, _cz: i32) -> bool {
        true
    }
    /// Блок в клетке, где точка
    fn at(&self, x: f64, y: f64, z: f64) -> Id {
        self.get(floor(x), floor(y), floor(z))
    }
}

/// Мир, в котором можно менять блоки
pub trait World: Blocks {
    /// false — не записан: предел изменений мира
    fn set(&mut self, x: i32, y: i32, z: i32, id: Id) -> bool;
    /// Вода и лава: предела изменений для них нет
    fn simulate(&mut self, x: i32, y: i32, z: i32, id: Id) -> bool {
        self.set(x, y, z, id)
    }
    /// Либо все, либо ни одного
    fn set_many(&mut self, list: &[(i32, i32, i32, Id)]) -> bool;
    /// Блок поставлен или изменён в игре, а не создан генератором
    fn changed(&self, x: i32, y: i32, z: i32) -> bool;
}

#[inline]
fn overlaps(a0: f64, a1: f64, b0: f64, b1: f64) -> bool {
    a0 < b1 - 1e-8 && a1 > b0 + 1e-8
}

fn meets(a: &Aabb, b: &Aabb) -> bool {
    (0..3).all(|i| overlaps(a[i], a[i + 3], b[i], b[i + 3]))
}

fn moved(b: &Aabb, x: f64, y: f64, z: f64) -> Aabb {
    [x + b[0] / 16.0, y + b[1] / 16.0, z + b[2] / 16.0, x + b[3] / 16.0, y + b[4] / 16.0, z + b[5] / 16.0]
}

/// Задевает ли блок коробку; без коробки — твёрдый ли он вообще
pub fn intersects(id: Id, bx: i32, by: i32, bz: i32, aabb: Option<&Aabb>) -> bool {
    let t = tables();
    let i = id as usize;
    if t.solid[i] == 0 {
        return false;
    }
    let Some(aabb) = aabb else { return true };
    let (x, y, z) = (f64::from(bx), f64::from(by), f64::from(bz));
    let model = &t.models[i];
    if model.is_empty() {
        return meets(aabb, &[x, y, z, x + 1.0, y + 1.0, z + 1.0]);
    }
    if t.home[i].as_ref().is_some_and(|h| h.barrier || h.item == "door" || h.item == "bed") {
        let mut hit = false;
        for_each_box(id, bx, by, bz, |b| hit |= meets(aabb, &b));
        return hit;
    }
    model.iter().any(|m| meets(aabb, &moved(&m.bounds, x, y, z)))
}

/// Коробки, об которые останавливается игрок
pub fn for_each_box(id: Id, bx: i32, by: i32, bz: i32, mut f: impl FnMut(Aabb)) {
    let t = tables();
    let i = id as usize;
    if t.solid[i] == 0 {
        return;
    }
    let (x, y, z) = (f64::from(bx), f64::from(by), f64::from(bz));
    let model = &t.models[i];
    match t.home[i].as_ref() {
        // Только полотно и матрас. Ручка, ножки и швы не цепляют игрока
        Some(h) if h.item == "bed" => f([x, y, z, x + 1.0, y + 9.0 / 16.0, z + 1.0]),
        Some(h) if h.item == "door" => {
            let (a, b) = (&model[0].bounds, &model[1].bounds);
            f([
                x + a[0].min(b[0]) / 16.0,
                y,
                z + a[2].min(b[2]) / 16.0,
                x + a[3].max(b[3]) / 16.0,
                y + 1.0,
                z + a[5].max(b[5]) / 16.0,
            ]);
        }
        Some(h) if h.barrier => {
            for m in model {
                let b = moved(&m.bounds, x, y, z);
                f([b[0], y, b[2], b[3], y + 1.5, b[5]]);
            }
        }
        _ if !model.is_empty() => {
            for m in model {
                f(moved(&m.bounds, x, y, z));
            }
        }
        _ => f([x, y, z, x + 1.0, y + 1.0, z + 1.0]),
    }
}

/// Луч и коробка: расстояние до входа или бесконечность; начало внутри — 0
pub fn ray_box(eye: Point, dir: Point, b: &Aabb) -> f64 {
    let (mut near, mut far) = (0.0_f64, f64::INFINITY);
    for axis in 0..3 {
        let (o, d) = (eye.axis(axis), dir.axis(axis));
        if d.abs() < 1e-9 {
            if o < b[axis] || o > b[axis + 3] {
                return f64::INFINITY;
            }
            continue;
        }
        let (a, c) = ((b[axis] - o) / d, (b[axis + 3] - o) / d);
        near = near.max(a.min(c));
        far = far.min(a.max(c));
        if near > far {
            return f64::INFINITY;
        }
    }
    near
}

/// Точка внутри твёрдой части блока
pub fn contains_point(id: Id, bx: i32, by: i32, bz: i32, x: f64, y: f64, z: f64) -> bool {
    let t = tables();
    let i = id as usize;
    if t.solid[i] == 0 {
        return false;
    }
    let model = &t.models[i];
    if model.is_empty() {
        return true;
    }
    let (px, py, pz) = ((x - f64::from(bx)) * 16.0, (y - f64::from(by)) * 16.0, (z - f64::from(bz)) * 16.0);
    model.iter().any(|m| {
        let b = &m.bounds;
        px >= b[0] && px < b[3] && py >= b[1] && py < b[4] && pz >= b[2] && pz < b[5]
    })
}

/// Твёрдо ли в точке мира
pub fn solid_at(w: &(impl Blocks + ?Sized), x: f64, y: f64, z: f64) -> bool {
    let (bx, by, bz) = (floor(x), floor(y), floor(z));
    contains_point(w.get(bx, by, bz), bx, by, bz, x, y, z)
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Hit {
    pub normal: [i32; 3],
    pub distance: f64,
}

/// Ближайшая грань модели блока на пути луча; None — мимо или у блока нет модели
pub fn model_hit(id: Id, bx: i32, by: i32, bz: i32, origin: Point, dir: Point, max: f64) -> Option<Hit> {
    let model = &tables().models[id as usize];
    let mut best: Option<Hit> = None;
    'boxes: for m in model {
        let b = moved(&m.bounds, f64::from(bx), f64::from(by), f64::from(bz));
        let (mut near, mut far, mut normal) = (0.0_f64, max, [0; 3]);
        for axis in 0..3 {
            let (o, d) = (origin.axis(axis), dir.axis(axis));
            let (lo, hi) = (b[axis], b[axis + 3]);
            if d.abs() < 1e-9 {
                if o < lo || o > hi {
                    continue 'boxes;
                }
                continue;
            }
            let (mut a, mut c) = ((lo - o) / d, (hi - o) / d);
            if a > c {
                (a, c) = (c, a);
            }
            if a > near {
                near = a;
                normal = [0; 3];
                normal[axis] = -(sign(d) as i32);
            }
            far = far.min(c);
            if near > far {
                continue 'boxes;
            }
        }
        if far >= 0.0 && near <= max && best.is_none_or(|h| h.distance > near) {
            best = Some(Hit { normal, distance: near });
        }
    }
    best
}

/// Точка в воде: учитывает высоту воды в клетке и мокрые плиты
pub fn in_water(get: impl Fn(i32, i32, i32) -> Id, x: f64, y: f64, z: f64) -> bool {
    let (bx, by, bz) = (floor(x), floor(y), floor(z));
    let id = get(bx, by, bz);
    let part = y - f64::from(by);
    if let Some(h) = tables().home[id as usize].as_ref().filter(|h| h.wet != 0) {
        return if h.up { part < 0.5 } else { part >= 0.5 && part < liquid_height(WATER, get(bx, by + 1, bz)) };
    }
    is_water(id) && part < liquid_height(id, get(bx, by + 1, bz))
}

/// Точка в лаве, с учётом её высоты в клетке
pub fn lava_at(w: &(impl Blocks + ?Sized), x: f64, y: f64, z: f64) -> bool {
    let (bx, by, bz) = (floor(x), floor(y), floor(z));
    let at = |y| w.loaded(bx, y, bz).unwrap_or(AIR);
    is_lava(at(by)) && y - f64::from(by) < lava_height(at(by), at(by + 1))
}

/// Вода в мире; незагруженный чанк — не вода
pub fn wet_at(w: &(impl Blocks + ?Sized), x: f64, y: f64, z: f64) -> bool {
    in_water(|x, y, z| w.loaded(x, y, z).unwrap_or(AIR), x, y, z)
}
