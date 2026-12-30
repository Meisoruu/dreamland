//! Подвижные части построек: двери, калитки, крышки сундуков, пламя факелов. Пока часть поворачивается, меняются только
//! её грани в готовой модели чанка.

use dreamland_core::blocks::home::{DIR, rotate_xz};
use dreamland_core::blocks::{Id, tables};
use dreamland_core::mesh::Moving as Found;
use dreamland_core::mesh::pack::{FINE, QuadBits};
use dreamland_core::protocol::Cell;

use crate::crew::At;

/// Крышка сундука откидывается на столько
const LID: f64 = 1.43;

#[derive(Clone, Debug)]
pub struct Moving {
    /// Клетка в мире
    pub cell: Cell,
    pub id: Id,
    pub part: u8,
    /// Номер первой грани среди свободных граней чанка
    pub first: u32,
    base: Vec<QuadBits>,
    /// Насколько сейчас повёрнута: 0 — как собрана
    pub t: f64,
}

/// Угол `k` свободной грани
fn corner(q: &QuadBits, k: usize) -> [f64; 3] {
    let y = q[4 + k / 2] >> (k % 2 * 16) & 0xffff;
    let n = [q[k] & 0xffff, y, q[k] >> 16];
    std::array::from_fn(|a| f64::from(n[a]) / f64::from(FINE[a]) - 1.0)
}

fn set_corner(q: &mut QuadBits, k: usize, p: [f64; 3]) {
    let n: [u32; 3] = std::array::from_fn(|a| ((p[a] + 1.0) * f64::from(FINE[a])).round().clamp(0.0, 65535.0) as u32);
    q[k] = n[0] | n[2] << 16;
    let shift = k % 2 * 16;
    let w = &mut q[4 + k / 2];
    *w = *w & !(0xffff << shift) | n[1] << shift;
}

impl Moving {
    pub fn new((cx, cz): At, m: &Found, detail: &[QuadBits]) -> Self {
        let [x, y, z] = m.cell.map(i32::from);
        Self {
            cell: [cx * 16 + x, y, cz * 16 + z],
            id: m.id,
            part: m.motion,
            first: m.quads.start,
            base: detail[m.quads.start as usize..m.quads.end as usize].to_vec(),
            t: 0.0,
        }
    }

    /// Грани, повёрнутые вокруг петель на долю `t`
    pub fn turned(&self, t: f64) -> Vec<QuadBits> {
        let mut out = self.base.clone();
        let Some(h) = &tables().home[self.id as usize] else { return out };
        let (chest, gate) = (h.item == "chest", h.item == "gate");
        let right = if gate { self.part == 2 } else { h.right };
        let (u, v) = match (chest, gate, right) {
            (true, ..) => (8.0, 1.0),
            (_, true, right) => (if right { 15.0 } else { 1.0 }, 8.0),
            (.., right) => (if right { 14.0 } else { 2.0 }, 13.5),
        };
        let hinge = rotate_xz(u, v, h.d).map(|v| v / 16.0);
        let [x, z] = [self.cell[0], self.cell[2]].map(|v| f64::from(v.rem_euclid(16)));
        let o = [x + hinge[0], f64::from(self.cell[1]) + 9.0 / 16.0, z + hinge[1]];
        let [dx, dz] = DIR[usize::from(h.d)].map(f64::from);
        let angle = t * if chest { LID } else { std::f64::consts::FRAC_PI_2 * if right { 1.0 } else { -1.0 } };
        let (s, c) = angle.sin_cos();
        for q in &mut out {
            for k in 0..4 {
                let p = corner(q, k);
                let [x, y, z] = std::array::from_fn(|a| p[a] - o[a]);
                let to = if chest {
                    let forward = -dx * x - dz * z;
                    let off = forward * (c - 1.0) - y * s;
                    [o[0] + x - off * dx, o[1] + y * c + forward * s, o[2] + z - off * dz]
                } else {
                    [o[0] + x * c - z * s, p[1], o[2] + x * s + z * c]
                };
                set_corner(q, k, to);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corners_survive_packing() {
        let mut q = [0; 12];
        for k in 0..4 {
            set_corner(&mut q, k, [k as f64, 100.5 + k as f64, 15.25]);
        }
        assert_eq!(corner(&q, 3), [3.0, 103.5, 15.25]);
        assert_eq!(corner(&q, 0), [0.0, 100.5, 15.25]);
    }
}
