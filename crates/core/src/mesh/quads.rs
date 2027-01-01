//! Грани, которые выдаёт сборщик: целые грани кубов (одни целые числа) и свободные квадраты с любыми вершинами.

use crate::config::CHUNK;

/// Чанк с каймой в один блок: соседи читаются без проверок
pub(super) const P: usize = CHUNK + 2;
pub(super) const PP: usize = P * P;

/// Угол грани: место вершины и сторона плитки, всё 0 или 1
#[derive(Clone, Copy, Debug)]
pub struct Corner {
    pub at: [u8; 3],
    pub uv: [u8; 2],
}

/// Грань куба. Порядок: −X, +X, −Y, +Y, −Z, +Z
#[derive(Clone, Copy, Debug)]
pub struct Face {
    pub dir: [i8; 3],
    pub shade: f64,
    /// Какая плитка блока: 0 — верх, 1 — бок, 2 — низ
    pub tile: usize,
    /// Углы 0 и 3 противоположны, треугольники по умолчанию — (0, 1, 2) и (2, 1, 3)
    pub corners: [Corner; 4],
    /// Шаг к клетке перед гранью
    pub(super) step: isize,
    /// По углам: три соседа, которые его затеняют, — два сбоку и один по диагонали
    pub(super) ring: [[isize; 3]; 4],
    /// То же для верха низкого блока: он лежит внутри своей клетки, и затеняют его соседи на том же уровне
    pub(super) low_ring: [[isize; 3]; 4],
    /// Шаги к соседям в той же плоскости, порядок — как у [`Near::tiles`]
    pub(super) beside: [isize; 8],
}

impl Face {
    /// Какая плитка на этой грани лежачего бревна и на сколько четвертей повёрнута: кора идёт вдоль него.
    /// `lying` — из таблицы блоков; у остальных блоков всё как есть
    #[inline]
    pub(super) fn lie(&self, tile: usize, lying: u8) -> (usize, u8) {
        let Some(axis) = lying.checked_sub(1).map(usize::from) else { return (tile, 0) };
        if self.dir[axis] != 0 {
            return (1, 0);
        }
        // Идёт ли ось вверх по рисунку: место его нижнего и верхнего края на ней разное
        let edge = |uv| self.corners.iter().find(|c| c.uv == uv).map(|c| c.at[axis]);
        (0, u8::from(edge([0, 0]) == edge([0, 1])))
    }
}

const fn step(d: [isize; 3]) -> isize {
    d[1] * PP as isize + d[2] * P as isize + d[0]
}

/// Шаг между клетками, отвечающими двум углам
const fn toward(from: [u8; 5], to: [u8; 5]) -> isize {
    step([to[0] as isize - from[0] as isize, to[1] as isize - from[1] as isize, to[2] as isize - from[2] as isize])
}

const fn face(dir: [i8; 3], shade: f64, tile: usize, c: [[u8; 5]; 4]) -> Face {
    let d = [dir[0] as isize, dir[1] as isize, dir[2] as isize];
    let (t1, t2) = if dir[0] != 0 {
        (1, 2)
    } else if dir[1] != 0 {
        (0, 2)
    } else {
        (0, 1)
    };
    let mut corners = [Corner { at: [0; 3], uv: [0; 2] }; 4];
    let mut ring = [[0; 3]; 4];
    let mut low_ring = [[0; 3]; 4];
    // Начало рисунка, его правый край и верхний
    let mut mark = [c[0]; 3];
    let mut k = 0;
    while k < 4 {
        match (c[k][3], c[k][4]) {
            (0, 0) => mark[0] = c[k],
            (1, 0) => mark[1] = c[k],
            (0, 1) => mark[2] = c[k],
            _ => {}
        }
        corners[k] = Corner { at: [c[k][0], c[k][1], c[k][2]], uv: [c[k][3], c[k][4]] };
        let (mut s, mut t, mut both) = (d, d, d);
        let (a, b) = (c[k][t1] as isize * 2 - 1, c[k][t2] as isize * 2 - 1);
        s[t1] += a;
        t[t2] += b;
        both[t1] += a;
        both[t2] += b;
        ring[k] = [step(s), step(t), step(both)];
        let (x, z) = (c[k][0] as isize * 2 - 1, c[k][2] as isize * 2 - 1);
        low_ring[k] = [step([x, 0, 0]), step([0, 0, z]), step([x, 0, z])];
        k += 1;
    }
    let (r, u) = (toward(mark[0], mark[1]), toward(mark[0], mark[2]));
    let beside = [-r, r, u, -u, u - r, u + r, -u - r, r - u];
    Face { dir, shade, tile, corners, step: step(d), ring, low_ring, beside }
}

pub static FACES: [Face; 6] = [
    face([-1, 0, 0], 0.72, 1, [[0, 1, 0, 0, 1], [0, 0, 0, 0, 0], [0, 1, 1, 1, 1], [0, 0, 1, 1, 0]]),
    face([1, 0, 0], 0.72, 1, [[1, 1, 1, 0, 1], [1, 0, 1, 0, 0], [1, 1, 0, 1, 1], [1, 0, 0, 1, 0]]),
    face([0, -1, 0], 0.5, 2, [[1, 0, 1, 1, 0], [0, 0, 1, 0, 0], [1, 0, 0, 1, 1], [0, 0, 0, 0, 1]]),
    face([0, 1, 0], 1.0, 0, [[0, 1, 1, 1, 1], [1, 1, 1, 0, 1], [0, 1, 0, 1, 0], [1, 1, 0, 0, 0]]),
    face([0, 0, -1], 0.86, 1, [[1, 0, 0, 0, 0], [0, 0, 0, 1, 0], [1, 1, 0, 0, 1], [0, 1, 0, 1, 1]]),
    face([0, 0, 1], 0.86, 1, [[0, 0, 1, 0, 0], [1, 0, 1, 1, 0], [0, 1, 1, 0, 1], [1, 1, 1, 1, 1]]),
];

/// Яркость угла по затенению: 0 — темнее всего, 3 — открыт
pub const fn ao_light(ao: u8) -> f64 {
    [0.42, 0.6, 0.8, 1.0][ao as usize & 3]
}

/// В каком порядке идут углы, чтобы два треугольника (0, 1, 2) и (2, 1, 3) разрезали грань по нужной диагонали
pub const fn order(split: bool) -> [usize; 4] {
    if split { [1, 3, 0, 2] } else { [0, 1, 2, 3] }
}

/// Целая грань куба
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CubeFace {
    pub cell: [u8; 3],
    pub side: u8,
    pub tile: u16,
    /// Рисунок повёрнут на столько четвертей оборота
    pub turns: u8,
    /// Резать по диагонали 0–3: тёмный угол оказывается вне её, и затенение не растекается полосой
    pub split: bool,
    pub ao: [u8; 4],
    /// Свет неба у вершин в долях 1/12 уровня (среднее из одной — четырёх клеток выходит без остатка)
    pub sky: [u8; 4],
    /// Свет блоков у вершин, 255 — уровень 14
    pub block: [u8; 4],
    /// Высота воды над основанием грани в шестнадцатых блока; 0 — грань не под водой
    pub wet: u8,
    /// Какие углы листвы качаются
    pub sway: u8,
}

/// Плитки вокруг грани: к другой земле и другому камню она переходит плавно
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Near {
    /// Плитка самой грани, без нарисованной кромки
    pub own: u16,
    /// Слева, справа, сверху, снизу по рисунку, затем углы: верхние левый и правый, нижние левый и правый
    pub tiles: [u16; 8],
}

impl Near {
    /// Переходить не к чему: соседа нет, он закрыт или сделан руками
    pub const ALONE: u16 = 1023;
}

/// Вершина целой грани: место и рисунок (0…1 от нижнего левого угла плитки)
pub fn cube_corner(q: &CubeFace, k: usize) -> ([f32; 3], [f32; 2]) {
    let c = FACES[q.side as usize].corners[k];
    let (mut u, mut v) = (c.uv[0], c.uv[1]);
    for _ in 0..q.turns {
        (u, v) = (1 - v, u);
    }
    let inset = |t: u8| if t == 1 { 0.99 } else { 0.01 };
    (std::array::from_fn(|a| f32::from(q.cell[a] + c.at[a])), [inset(u), inset(v)])
}

/// Свободный квадрат: веера листвы, трава, модели, лава, вода
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Quad {
    pub pos: [[f32; 3]; 4],
    /// Место в плитке 0…1, v — снизу вверх
    pub uv: [[f32; 2]; 4],
    pub tile: u16,
    /// Сторона, чью яркость берёт грань; 6 — без затемнения (трава, цветы, подстилка)
    pub side: u8,
    pub split: bool,
    pub ao: [u8; 4],
    pub sky: [u8; 4],
    pub block: [u8; 4],
    /// Растения — вес покачивания и высота пламени, вода — глубина и берег
    pub aux: [[f32; 2]; 4],
}

impl Quad {
    /// Без затемнения по стороне
    pub const PLAIN: u8 = 6;

    pub fn color(&self, k: usize) -> f64 {
        FACES.get(self.side as usize).map_or(1.0, |f| f.shade * ao_light(self.ao[k]))
    }
}

/// Куда складываются грани
pub trait Sink {
    /// Дальше идут грани секции `s` (по 16 слоёв)
    fn section(&mut self, s: usize);
    fn solid(&mut self, q: &CubeFace);
    /// Сплошная грань, которая плавно переходит в соседние
    fn blend(&mut self, q: &CubeFace, _near: &Near) {
        self.solid(q);
    }
    /// Листва, стекло: с вырезом
    fn cutout(&mut self, q: &CubeFace);
    /// Всё с вырезом, что не укладывается в целый куб
    fn detail(&mut self, q: &Quad);
    /// Полупрозрачное: вода и лёд
    fn water(&mut self, q: &Quad);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Рисунок коры идёт вдоль бревна, торцы — на двух гранях поперёк
    #[test]
    fn bark_runs_along_a_lying_log() {
        for axis in [0usize, 2] {
            for (side, face) in FACES.iter().enumerate() {
                let (part, turns) = face.lie(face.tile, axis as u8 + 1);
                if face.dir[axis] != 0 {
                    assert_eq!((part, turns), (1, 0), "торец");
                    continue;
                }
                assert_eq!(part, 0);
                let q = CubeFace { side: side as u8, turns, ..CubeFace::default() };
                let c = [0, 1, 2, 3].map(|k| cube_corner(&q, k));
                for (a, b) in [(0, 1), (0, 2), (1, 3), (2, 3)] {
                    let along = c[a].0[axis] != c[b].0[axis];
                    let up = c[a].1[1] != c[b].1[1];
                    assert_eq!(along, up, "ось {axis}, грань {side}");
                }
            }
        }
        assert_eq!(FACES[3].lie(0, 0), (0, 0));
    }
}
