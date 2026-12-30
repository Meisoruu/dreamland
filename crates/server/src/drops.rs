//! Вещи на земле: выпали из блока или выброшены игроком. Падают, плавают, упираются в стены; одинаковые рядом
//! собираются в одну стопку, через пять минут исчезают.

use std::collections::BTreeMap;

use dreamland_core::blocks::shapes::Blocks;
use dreamland_core::blocks::{liquid_height, tables};
use dreamland_core::items::Stack;
use dreamland_core::math::{Point, floor, sign};

const GRAVITY: f64 = 18.0;
/// Половина размера вещи
const R: f64 = 0.125;
/// Через столько секунд исчезает
const DESPAWN: f64 = 300.0;
/// Больше не бывает: исчезают самые старые
pub const MAX_ITEMS: usize = 500;
const MERGE_DIST: f64 = 0.7;
/// Вещи погибшего без игроков рядом считаются только первые секунды: улеглись — и хватит
const SETTLE: f64 = 15.0;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Dropped {
    pub id: i32,
    pub st: Stack,
    pub at: Point,
    pub v: Point,
    /// Когда появилась и когда её можно подобрать, с
    pub born: f64,
    pub pick_at: f64,
    pub rest: bool,
    /// Место гибели, к которому относится: такие не исчезают
    pub grave: Option<i32>,
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Moves {
    pub moved: Vec<i32>,
    pub gone: Vec<i32>,
}

#[derive(Default)]
pub struct Drops {
    /// По номерам, то есть по порядку появления
    pub list: BTreeMap<i32, Dropped>,
    last: i32,
    merge_t: f64,
}

fn solid(w: &(impl Blocks + ?Sized), x: f64, y: f64, z: f64) -> bool {
    tables().solid[w.at(x, y, z) as usize] != 0
}

/// Кусочек полёта. true — вещь на земле
fn fly(w: &(impl Blocks + ?Sized), e: &mut Dropped, dt: f64) -> bool {
    let (x, y, z) = (floor(e.at.x), floor(e.at.y), floor(e.at.z));
    let id = w.get(x, y, z);
    let surface = f64::from(y) + liquid_height(id, w.get(x, y + 1, z));
    let in_water = tables().liquid[id as usize] != 0 && e.at.y - R < surface;
    // Замурована — выталкиваем наверх
    if solid(w, e.at.x, e.at.y, e.at.z) {
        e.at.y = e.at.y.floor() + 1.0 + R;
        e.v.y = 0.0;
    }
    e.v.y -= if in_water { 0.0 } else { GRAVITY } * dt;
    if in_water {
        if e.at.y <= surface + R && e.v.y <= 0.0 {
            e.at.y = surface + R;
            e.v.y = 0.0;
        } else {
            e.v.y = (e.v.y + 22.0 * dt).min(2.0);
        }
        e.v.x *= 0.9;
        e.v.z *= 0.9;
    }
    let nx = e.at.x + e.v.x * dt;
    if solid(w, nx + sign(e.v.x) * R, e.at.y, e.at.z) {
        e.v.x = 0.0;
    } else {
        e.at.x = nx;
    }
    let nz = e.at.z + e.v.z * dt;
    if solid(w, e.at.x, e.at.y, nz + sign(e.v.z) * R) {
        e.v.z = 0.0;
    } else {
        e.at.z = nz;
    }
    let ny = e.at.y + e.v.y * dt;
    if e.v.y < 0.0 && solid(w, e.at.x, ny - R, e.at.z) {
        e.at.y = (ny - R).floor() + 1.0 + R;
        e.v.y = 0.0;
        return true;
    }
    if e.v.y > 0.0 && solid(w, e.at.x, ny + R, e.at.z) {
        e.v.y = 0.0;
    } else {
        e.at.y = ny;
    }
    false
}

impl Drops {
    /// Новая вещь; delay — через сколько секунд её можно подобрать
    pub fn spawn(&mut self, now: f64, st: Stack, at: Point, v: Point, delay: f64) -> &mut Dropped {
        if self.list.len() >= MAX_ITEMS
            && let Some(old) = self.list.values().find(|e| e.grave.is_none()).map(|e| e.id)
        {
            self.list.remove(&old);
        }
        self.last += 1;
        let id = self.last;
        self.list.entry(id).or_insert(Dropped { id, st, at, v, born: now, pick_at: now + delay, rest: false, grave: None })
    }

    /// Шаг. near — есть ли рядом игрок: улёгшиеся вещи погибших без игроков не считаем, чтобы не держать в памяти
    /// далёкие чанки
    pub fn step(&mut self, w: &(impl Blocks + ?Sized), now: f64, dt: f64, near: impl Fn(&Dropped) -> bool) -> Moves {
        let mut out = Moves::default();
        self.list.retain(|&id, e| {
            if e.grave.is_some() {
                if (e.rest || now - e.born > SETTLE) && !near(e) {
                    return true;
                }
            } else if now - e.born > DESPAWN {
                out.gone.push(id);
                return false;
            }
            if e.rest {
                // Лежит: не убрали ли опору и не замуровали ли её
                if solid(w, e.at.x, e.at.y - R - 0.05, e.at.z) && !solid(w, e.at.x, e.at.y, e.at.z) {
                    return true;
                }
                e.rest = false;
            }
            let ground = fly(w, e, dt);
            if e.at.y < -10.0 {
                out.gone.push(id);
                return false;
            }
            if ground {
                e.v.x *= 0.6;
                e.v.z *= 0.6;
                if e.v.x.abs() < 0.05 && e.v.z.abs() < 0.05 {
                    (e.v.x, e.v.z) = (0.0, 0.0);
                    e.rest = true;
                }
            }
            out.moved.push(id);
            true
        });
        self.merge_t += dt;
        if self.merge_t >= 1.0 {
            self.merge_t = 0.0;
            self.merge(&mut out);
        }
        out
    }

    /// Одинаковые лежащие рядом — в одну стопку
    fn merge(&mut self, out: &mut Moves) {
        let rest: Vec<i32> = self.list.values().filter(|e| e.rest).map(|e| e.id).collect();
        for &i in &rest {
            for &j in rest.iter().filter(|&&j| j != i) {
                let (Some(&a), Some(&b)) = (self.list.get(&i), self.list.get(&j)) else { continue };
                let alike = a.st.item == b.st.item && a.grave == b.grave && a.st.d == 0 && b.st.d == 0;
                if !alike || a.at.distance(b.at) > MERGE_DIST || a.st.n + b.st.n > a.st.item.max() {
                    continue;
                }
                self.list.insert(i, Dropped { st: Stack { n: a.st.n + b.st.n, ..a.st }, born: a.born.max(b.born), ..a });
                self.list.remove(&j);
                out.gone.push(j);
                out.moved.push(i);
            }
        }
    }
}
