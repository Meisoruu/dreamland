//! Какашка: модель и картинки из Blockbench — сама кучка, след на стене и след на весь экран.

use crate::models::{Tool, read_png};
use crate::shelf::{Mesh, Picture};

/// Ярус модели: коробка в единицах Blockbench (шестнадцатая блока), поворот вокруг Y и место граней на картинке
struct Tier {
    from: [f32; 3],
    to: [f32; 3],
    turn: f32,
    /// Левый верхний угол граней −X, +X, −Y, +Y, −Z, +Z
    at: [[f32; 2]; 6],
}

const TIERS: [Tier; 3] = [
    Tier {
        from: [-10.0, 0.0, -10.0],
        to: [10.0, 6.0, 10.0],
        turn: 0.0,
        at: [[20.0, 20.0], [0.0, 26.0], [20.0, 0.0], [0.0, 0.0], [0.0, 20.0], [40.0, 20.0]],
    },
    Tier {
        from: [-7.0, 6.0, -7.0],
        to: [7.0, 10.0, 7.0],
        turn: 4.0,
        at: [[34.0, 26.0], [20.0, 30.0], [40.0, 0.0], [40.0, 0.0], [20.0, 26.0], [48.0, 26.0]],
    },
    Tier {
        from: [-4.0, 10.0, -4.0],
        to: [4.0, 13.0, 4.0],
        turn: -5.0,
        at: [[42.0, 30.0], [34.0, 33.0], [54.0, 0.0], [54.0, 0.0], [34.0, 30.0], [50.0, 30.0]],
    },
];
/// Завиток: две плоскости крест-накрест, 8 × 6; поворот и место на картинке
const CURLS: [(f32, [f32; 2]); 2] = [(40.0, [40.0, 14.0]), (-50.0, [48.0, 14.0])];
/// Сторона картинки
const SIDE: f32 = 64.0;
/// Ширина кучки — единица
const SCALE: f32 = 1.0 / 20.0;
/// Высота кучки при ширине 1, без завитка
pub const HIGH: f64 = 13.0 / 20.0;
const SHADE: [f32; 6] = [0.72, 0.72, 0.5, 1.0, 0.86, 0.86];

fn corners(side: usize, [x, y, z]: [f32; 3], [xx, yy, zz]: [f32; 3]) -> [[f32; 3]; 4] {
    match side {
        0 => [[x, yy, z], [x, yy, zz], [x, y, z], [x, y, zz]],
        1 => [[xx, yy, zz], [xx, yy, z], [xx, y, zz], [xx, y, z]],
        2 => [[x, y, zz], [xx, y, zz], [x, y, z], [xx, y, z]],
        3 => [[x, yy, z], [xx, yy, z], [x, yy, zz], [xx, yy, zz]],
        4 => [[xx, yy, z], [x, yy, z], [xx, y, z], [x, y, z]],
        _ => [[x, yy, zz], [xx, yy, zz], [x, y, zz], [xx, y, zz]],
    }
}

/// Кучка шириной в единицу: дно в нуле, вверх по Y
pub fn mesh() -> Mesh {
    let mut m = Mesh::default();
    let mut quad = |list: [[f32; 3]; 4], turn: f32, [u, v, w, h]: [f32; 4], shade: f32| {
        let (s, c) = turn.to_radians().sin_cos();
        let place = list.map(|[x, y, z]| [x * c + z * s, y, z * c - x * s].map(|p| p * SCALE));
        // Чуть внутрь: соседний кусок картинки не просвечивает
        let inset = 0.02_f32;
        let (a, b) = ((u + inset * w.signum()) / SIDE, (u + w - inset * w.signum()) / SIDE);
        let (t, d) = ((v + inset) / SIDE, (v + h - inset) / SIDE);
        m.quad(place, [[a, t], [b, t], [a, d], [b, d]], [shade; 3]);
    };
    for tier in &TIERS {
        let size: [f32; 3] = std::array::from_fn(|k| tier.to[k] - tier.from[k]);
        for (side, [u, v]) in tier.at.into_iter().enumerate() {
            let w = if side < 2 { size[2] } else { size[0] };
            let h = if side == 2 || side == 3 { size[2] } else { size[1] };
            quad(corners(side, tier.from, tier.to), tier.turn, [u, v, w, h], SHADE[side]);
        }
    }
    for (turn, [u, v]) in CURLS {
        let (from, to) = ([-4.0, 13.0, 0.0], [4.0, 19.0, 0.0]);
        quad(corners(4, from, to), turn, [u, v, 8.0, 6.0], 0.93);
        quad(corners(5, from, to), turn, [u + 8.0, v, -8.0, 6.0], 0.93);
    }
    m
}

pub fn picture() -> Picture {
    read_png(include_bytes!("../data/poop.png")).expect("картинка какашки")
}

/// То же моделью инструмента — для значка
pub fn tool() -> Tool {
    let m = mesh();
    Tool {
        at: m.vertices.iter().map(|v| v.at).collect(),
        normal: m.vertices.iter().map(|v| v.normal).collect(),
        uv: m.vertices.iter().map(|v| v.uv).collect(),
        index: m.index,
        picture: picture(),
        view: [-0.55, 0.42, 0.0, 1.0],
    }
}

/// След на стене и полу
pub fn splat() -> Picture {
    read_png(include_bytes!("../data/poop_splat.png")).expect("след какашки")
}

/// След на весь экран
pub fn screen() -> Picture {
    read_png(include_bytes!("../data/poop_screen.png")).expect("след на экране")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_and_model_are_whole() {
        let m = mesh();
        assert_eq!(m.index.len() / 6, 3 * 6 + 4);
        let [lo, hi] = m.bounds();
        assert!(lo[1] == 0.0 && (hi[1] - 0.95).abs() < 1e-6 && (hi[0] - lo[0] - 1.0).abs() < 1e-6, "{lo:?} {hi:?}");
        // Каждая грань кучки закрашена целиком
        let p = picture();
        assert_eq!((p.width, p.height), (64, 64));
        for q in m.vertices.chunks(4).take(18) {
            let mid = [0, 1].map(|k| ((q[0].uv[k] + q[3].uv[k]) / 2.0 * SIDE) as u32);
            assert_eq!(p.at(mid[0], mid[1])[3], 255, "{mid:?}");
        }
        // У следа прозрачная кромка: края клеток за ним не закрашиваются
        let s = splat();
        for k in 0..s.width {
            for (x, y) in [(k, 0), (k, s.height - 1), (0, k), (s.width - 1, k)] {
                assert_eq!(s.at(x, y)[3], 0);
            }
        }
        let e = screen();
        let full = e.pixels.chunks(4).filter(|p| p[3] > 0).count();
        assert!(full * 100 > e.pixels.len() / 4 * 95, "экран закрыт почти целиком: {full}");
    }
}
