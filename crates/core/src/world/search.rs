//! Поиск ближайшего родника, шахты и биома: для команды `/locate` и отладки пещер. Чанки не генерируются.

use std::f64::consts::PI;
use std::rc::Rc;

use super::generator::Generator;
use super::places::{Place, Plan};
use crate::config::WORLD_LIMIT;
use crate::math::{cos, floor, hypot, round, sin};

/// Дальше этого `/locate` не ищет
pub const PLACE_FAR: f64 = 2000.0;
pub const BIOME_FAR: i32 = 2400;
/// Через сколько блоков смотреть биом
const STEP: i32 = 32;

impl Generator {
    /// Ближайшее к (x, z) сооружение не дальше `far` блоков
    pub fn locate(&self, kind: Place, x: f64, z: f64, far: f64) -> Option<Rc<Plan>> {
        let cell = kind.cell();
        let (ci, cj) = (floor(x).div_euclid(cell), floor(z).div_euclid(cell));
        let (mut best, mut near) = (None, f64::INFINITY);
        // Кольцами клеток: ближе (r − 1) клеток в кольце r ничего нет
        for r in 0.. {
            if f64::from((r - 1) * cell) > near.min(far) {
                break;
            }
            for j in -r..=r {
                for i in (-r..=r).filter(|&i: &i32| i.abs().max(j.abs()) == r) {
                    let Some(p) = self.plan(kind, ci + i, cj + j) else { continue };
                    let d = hypot(&[f64::from(p.x) - x, f64::from(p.z) - z]);
                    if d <= far && d < near {
                        (best, near) = (Some(p), d);
                    }
                }
            }
        }
        best
    }

    /// Ближайшее место биома: кольцами через `STEP` блоков, за край мира не заглядывает
    pub fn locate_biome(&self, biome: u8, x: i32, z: i32, far: i32) -> Option<(i32, i32, i32)> {
        for r in (0..=far).step_by(STEP as usize) {
            let r = f64::from(r);
            let n = round(2.0 * PI * r / f64::from(STEP)).max(1.0) as i32;
            for k in 0..n {
                let a = f64::from(k) / f64::from(n) * PI * 2.0;
                let (x, z) = (round(f64::from(x) + cos(a) * r) as i32, round(f64::from(z) + sin(a) * r) as i32);
                if x.abs().max(z.abs()) > WORLD_LIMIT {
                    continue;
                }
                if self.rough(x, z).biome != biome {
                    continue;
                }
                let col = self.column(x, z);
                if col.biome == biome {
                    return Some((x, col.h.max(self.sea), z));
                }
            }
        }
        None
    }

    /// Сооружения, задевающие прямоугольник: сначала родники, потом шахты
    pub fn places_in(&self, a: (i32, i32), b: (i32, i32)) -> Vec<Rc<Plan>> {
        let (x0, x1, z0, z1) = (a.0.min(b.0), a.0.max(b.0), a.1.min(b.1), a.1.max(b.1));
        let mut out = Vec::new();
        for kind in [Place::Spring, Place::Mine] {
            let s = kind.cell();
            for j in z0.div_euclid(s)..=z1.div_euclid(s) {
                for i in x0.div_euclid(s)..=x1.div_euclid(s) {
                    let plan = self.plan(kind, i, j).filter(|p| {
                        let q = &p.bounds;
                        q.x0 <= x1 && q.x1 >= x0 && q.z0 <= z1 && q.z1 >= z0
                    });
                    out.extend(plan);
                }
            }
        }
        out
    }
}
