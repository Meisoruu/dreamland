//! Упаковка граней для видеокарты. Целая грань — 16 байт, свободный квадрат — 48; раньше на любую уходило 164.
//!
//! Раскладку повторяет шейдер (`crates/render/src/shaders/chunk.wgsl`), поэтому меняются они только вместе.
//! Целая грань, четыре слова:
//!   0 — x 4, z 4, y 7, сторона 3, плитка 10, поворот 2, диагональ 1 бит;
//!   1 — свет неба у углов, по 8 бит (доли 1/12 уровня);
//!   2 — свет блоков у углов, по 8 бит (255 — уровень 14);
//!   3 — затенение углов 4 × 2, высота воды 8, качаются углы 4 бита.
//! Старший бит слова 0 — грань переходит в соседние: следом на той же странице место, которое ничего не рисует,
//! и в его словах 1–3 восемь плиток вокруг, по 10 бит.
//! Свободный квадрат, двенадцать слов, углы уже в порядке треугольников:
//!   0–3 — x и z каждого угла, по 16 бит (со сдвигом на блок: веера листвы выступают за чанк); 4, 5 — высоты углов;
//!   6, 7 — свет неба и свет блоков, как выше;
//!   8 — по байту на угол: вес покачивания или высота пламени, у воды — глубина;
//!   9 — плитка 10, сторона 3, затенение 4 × 2, пламя 1 бит, стороны рисунка 8 × 1 бит (0 — первое число, 1 — второе);
//!   10, 11 — рисунок: два числа по u и два по v, у воды 10 — близость берега у углов.

use super::quads::{CubeFace, Near, Quad, Sink, order};
use super::view::SECTIONS;

pub type CubeBits = [u32; 4];
pub type QuadBits = [u32; 12];

/// Делений на блок у свободных квадратов: в стороны и вверх
pub const FINE: [f32; 3] = [2048.0, 512.0, 2048.0];
/// Место, которое занимает грань, но ничего не рисует
const NOTHING: u32 = u32::MAX;
/// Граней в странице: видеокарта получает и рисует их только целыми страницами
pub const PAGE: usize = 64;

fn bytes(v: [u8; 4]) -> u32 {
    u32::from_le_bytes(v)
}

fn unit(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0).round() as u8
}

fn wide(v: f32) -> u32 {
    (v.clamp(0.0, 1.0) * 65535.0).round() as u32
}

fn shades(ao: [u8; 4]) -> u32 {
    ao.iter().enumerate().fold(0, |s, (k, &a)| s | u32::from(a) << (k * 2))
}

pub fn cube(q: &CubeFace) -> CubeBits {
    let [x, y, z] = q.cell.map(u32::from);
    debug_assert!(x < 16 && z < 16 && y < 128 && q.side < 6 && q.tile < 1024 && q.turns < 4);
    [
        x | z << 4
            | y << 8
            | u32::from(q.side) << 15
            | u32::from(q.tile) << 18
            | u32::from(q.turns) << 28
            | u32::from(q.split) << 30,
        bytes(q.sky),
        bytes(q.block),
        shades(q.ao) | u32::from(q.wet) << 8 | u32::from(q.sway) << 16,
    ]
}

/// Грань с плавным переходом: она сама и плитки вокруг
pub fn blend(q: &CubeFace, near: &Near) -> [CubeBits; 2] {
    let mut face = cube(&CubeFace { tile: near.own, turns: 0, ..*q });
    face[0] |= 1 << 31;
    let word = |k: usize| near.tiles.iter().skip(k).take(3).rev().fold(0, |w, &t| w << 10 | u32::from(t));
    [face, [NOTHING, word(0), word(3), word(6)]]
}

/// Два разных числа среди четырёх и какое из них у какого угла
fn pair(v: [f32; 4]) -> ([u32; 2], u32) {
    let a = wide(v[0]);
    let b = v.map(wide).into_iter().find(|&b| b != a).unwrap_or(a);
    let pick = v.iter().enumerate().fold(0, |s, (k, &t)| s | u32::from(wide(t) != a) << k);
    debug_assert!(v.iter().all(|&t| wide(t).abs_diff(a).min(wide(t).abs_diff(b)) <= 1), "у рисунка больше двух краёв: {v:?}");
    ([a, b], pick)
}

pub fn free(q: &Quad, water: bool) -> QuadBits {
    debug_assert!(q.side <= Quad::PLAIN && q.tile < 1024);
    let turn = order(q.split);
    let mut w = [0; 12];
    for (k, &c) in turn.iter().enumerate() {
        let [x, y, z] = std::array::from_fn(|a| {
            let n = ((q.pos[c][a] + 1.0) * FINE[a]).round();
            debug_assert!((0.0..=65535.0).contains(&n), "угол далеко от чанка: {:?}", q.pos[c]);
            n as u32
        });
        w[k] = x | z << 16;
        w[4 + k / 2] |= y << (k % 2 * 16);
    }
    let aux = turn.map(|c| q.aux[c]);
    let flame = !water && aux.iter().any(|a| a[1] > 0.0);
    w[6] = bytes(turn.map(|c| q.sky[c]));
    w[7] = bytes(turn.map(|c| q.block[c]));
    w[8] = bytes(aux.map(|a| unit(a[usize::from(flame)])));
    w[9] = u32::from(q.tile) | u32::from(q.side) << 10 | shades(turn.map(|c| q.ao[c])) << 13 | u32::from(flame) << 21;
    if water {
        w[10] = bytes(aux.map(|a| unit(a[1])));
    } else {
        let (u, up) = pair(turn.map(|c| q.uv[c][0]));
        let (v, vp) = pair(turn.map(|c| q.uv[c][1]));
        w[9] |= up << 22 | vp << 26;
        w[10] = u[0] | u[1] << 16;
        w[11] = v[0] | v[1] << 16;
    }
    w
}

/// Грани одного вида. Секция `s` — это `rows[s]..rows[s + 1]`, после последней — пустые места до целой страницы
#[derive(Clone, Debug, Default)]
pub struct Stream<T> {
    pub quads: Vec<T>,
    pub rows: [u32; SECTIONS + 1],
}

impl<T> Stream<T> {
    fn section(&mut self, s: usize) {
        self.rows[s..].fill(self.quads.len() as u32);
    }
}

/// Готовый к отправке чанк
#[derive(Clone, Debug, Default)]
pub struct Packed {
    pub solid: Stream<CubeBits>,
    pub cutout: Stream<CubeBits>,
    pub detail: Stream<QuadBits>,
    pub water: Stream<QuadBits>,
    /// Ровная вода: высота и сколько граней на ней. По ней выбирают, что отражать
    pub planes: Vec<(f32, u32)>,
    /// Сколько секций начато: выше граней нет
    begun: usize,
}

impl Packed {
    /// Вызвать после сборки: закрыть последнюю начатую секцию и дополнить страницы
    pub fn finish(&mut self) {
        self.close(self.begun);
        fn pad<T: Copy>(quads: &mut Vec<T>, nothing: T) {
            quads.resize(quads.len().next_multiple_of(PAGE), nothing);
        }
        pad(&mut self.solid.quads, [NOTHING; 4]);
        pad(&mut self.cutout.quads, [NOTHING; 4]);
        pad(&mut self.detail.quads, [NOTHING; 12]);
        pad(&mut self.water.quads, [NOTHING; 12]);
    }

    fn close(&mut self, s: usize) {
        self.solid.section(s);
        self.cutout.section(s);
        self.detail.section(s);
        self.water.section(s);
    }
}

impl Sink for Packed {
    fn section(&mut self, s: usize) {
        self.close(s);
        self.begun = s + 1;
    }
    fn solid(&mut self, q: &CubeFace) {
        self.solid.quads.push(cube(q));
    }
    fn blend(&mut self, q: &CubeFace, near: &Near) {
        let quads = &mut self.solid.quads;
        if quads.len() % PAGE == PAGE - 1 {
            quads.push([NOTHING; 4]); // грань и плитки вокруг неё — на одной странице
        }
        quads.extend(blend(q, near));
    }
    fn cutout(&mut self, q: &CubeFace) {
        self.cutout.quads.push(cube(q));
    }
    fn detail(&mut self, q: &Quad) {
        self.detail.quads.push(free(q, false));
    }
    fn water(&mut self, q: &Quad) {
        let y = q.pos[0][1];
        if y.fract() != 0.0 && q.pos.iter().all(|p| p[1] == y) {
            match self.planes.iter_mut().find(|p| p.0 == y) {
                Some(p) => p.1 += 1,
                None => self.planes.push((y, 1)),
            }
        }
        self.water.quads.push(free(q, true));
    }
}
