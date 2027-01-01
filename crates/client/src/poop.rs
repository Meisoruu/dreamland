//! Какашки в полёте, следы от них на блоках и на экране.
//!
//! След — квадрат картинки вокруг точки удара. Он лежит на всех гранях этой плоскости, а во внутреннем углу — у стены и
//! пола — перегибается: часть картинки, которой не хватило места, продолжается на соседней поверхности.

use dreamland_core::blocks::shapes::Blocks;
use dreamland_core::blocks::{full, tables};
use dreamland_core::math::{Point, floor, smoothstep};
use glam::{DAffine3, DVec3};

/// След держится столько секунд, в конце тает
pub const SPLAT_TIME: f64 = 10.0;
const FADE: f64 = 0.7;
/// Половина стороны следа, блоков: 48 точек картинки, 32 на блок
const HALF: f64 = 0.75;
/// За столько расплывается
const SPREAD: f64 = 0.09;
/// Следов сразу
pub const SPLATS: usize = 64;
/// След на экране и качка держатся столько секунд
pub const SMEAR_TIME: f64 = 2.0;
/// Над гранью, чтобы не спорить с ней
const ABOVE: f64 = 0.002;

#[derive(Clone, Copy, Debug)]
pub struct Lump {
    pub at: Point,
    pub speed: Point,
    pub t: f64,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Splat {
    pub at: Point,
    /// Грань: −X, +X, −Y, +Y, −Z, +Z
    pub face: usize,
    pub t: f64,
}

impl Splat {
    pub fn alpha(&self) -> f64 {
        ((SPLAT_TIME - self.t) / FADE).clamp(0.0, 1.0)
    }

    /// Половина стороны сейчас
    pub fn half(&self) -> f64 {
        HALF * (0.5 + 0.5 * (self.t / SPREAD).min(1.0))
    }
}

/// Кусок следа на одной грани
#[derive(Clone, Copy, Debug)]
pub struct Patch {
    /// Куда положить квадрат `mobs::floor()`
    pub place: DAffine3,
    pub uv: [f32; 4],
    pub face: usize,
    /// Середина, чуть перед гранью: тут смотрим свет
    pub mid: Point,
}

/// Сила качки: быстро нарастает, в конце плавно стихает
pub fn sway(t: f64) -> f64 {
    (t / 0.12).clamp(0.0, 1.0) * (1.0 - smoothstep(SMEAR_TIME - 0.7, SMEAR_TIME, t))
}

/// Насколько плотен след на экране
pub fn smear(t: f64) -> f64 {
    (1.0 - 0.3 * smoothstep(0.4, 1.0, t)) * (1.0 - smoothstep(SMEAR_TIME - 0.45, SMEAR_TIME, t))
}

fn others(a: usize) -> [usize; 2] {
    [(a + 1) % 3, (a + 2) % 3]
}

fn out(face: usize) -> f64 {
    if face % 2 == 1 { 1.0 } else { -1.0 }
}

/// Коробки твёрдого блока в мире
fn boxes(w: &(impl Blocks + ?Sized), cell: [i32; 3], mut f: impl FnMut([f64; 6])) {
    let t = tables();
    let id = w.get(cell[0], cell[1], cell[2]) as usize;
    if t.solid[id] == 0 {
        return;
    }
    let c = cell.map(f64::from);
    if t.models[id].is_empty() {
        return f(std::array::from_fn(|i| c[i % 3] + if i < 3 { 0.0 } else { 1.0 }));
    }
    for m in &t.models[id] {
        f(std::array::from_fn(|i| c[i % 3] + m.bounds[i] / 16.0));
    }
}

/// Открытые куски граней `face` на плоскости `plane` внутри прямоугольника по двум другим осям
fn faces(w: &(impl Blocks + ?Sized), face: usize, plane: f64, area: [[f64; 2]; 2], mut f: impl FnMut([[f64; 2]; 2])) {
    let (a, n) = (face / 2, out(face));
    let [b, o] = others(a);
    let (behind, front) = (floor(plane - n * 1e-4), floor(plane + n * 1e-4));
    let cells = |[lo, hi]: [f64; 2]| floor(lo + 1e-6)..=floor(hi - 1e-6);
    for i in cells(area[0]) {
        for k in cells(area[1]) {
            let mut cell = [0; 3];
            (cell[a], cell[b], cell[o]) = (front, i, k);
            if front != behind && full(w.get(cell[0], cell[1], cell[2])) {
                continue; // грань закрыта соседом; стекло и лёд тоже закрывают, хоть сквозь них и видно
            }
            cell[a] = behind;
            boxes(w, cell, |bx| {
                if (bx[a + if n > 0.0 { 3 } else { 0 }] - plane).abs() > 1e-3 {
                    return;
                }
                let cut = |s: [f64; 2], k: usize| [s[0].max(bx[k]), s[1].min(bx[k + 3])];
                let rect = [cut(area[0], b), cut(area[1], o)];
                if rect.iter().all(|s| s[1] - s[0] > 1e-4) {
                    f(rect);
                }
            });
        }
    }
}

/// Сколько от точки до стены вдоль оси `axis`; None — дальше `far` или точка уже внутри блока
fn wall(w: &(impl Blocks + ?Sized), from: [f64; 3], axis: usize, d: f64, far: f64) -> Option<f64> {
    let mut best = f64::INFINITY;
    let (a, b) = (from[axis], from[axis] + d * far);
    for i in floor(a.min(b))..=floor(a.max(b)) {
        let mut cell = from.map(floor);
        cell[axis] = i;
        boxes(w, cell, |bx| {
            let beside = others(axis).iter().all(|&k| from[k] > bx[k] && from[k] < bx[k + 3]);
            let side = (bx[axis + if d > 0.0 { 0 } else { 3 }] - a) * d;
            if beside && (bx[axis + if d > 0.0 { 3 } else { 0 }] - a) * d > 1e-9 {
                best = best.min(side);
            }
        });
    }
    (best > -1e-6 && best < far).then_some(best.max(0.0))
}

/// Из чего складывается след: куски на всех гранях, которых он касается
pub fn patches(w: &(impl Blocks + ?Sized), s: &Splat, half: f64) -> Vec<Patch> {
    let p = [s.at.x, s.at.y, s.at.z];
    let (a, n) = (s.face / 2, out(s.face));
    let [b, o] = others(a);
    // Картинка одна, а следы разные: зеркалим по месту удара
    let odd = |v: f64| if (v * 977.0).floor().rem_euclid(2.0) == 0.0 { 1.0 } else { -1.0 };
    let flip = [odd(p[b] + p[a] * 0.37), odd(p[o] + p[a] * 0.73)];
    let mut list = Vec::new();
    // Кусок: угол, куда растут обе координаты картинки, с каких значений и на сколько
    let mut add = |face: usize, mut corner: DVec3, mut dir: [DVec3; 2], mut from: [f64; 2], mut size: [f64; 2]| {
        let normal = DVec3::AXES[face / 2] * out(face);
        let mid = corner + dir[0] * (size[0] / 2.0) + dir[1] * (size[1] / 2.0) + normal * 0.05;
        if dir[1].cross(dir[0]).dot(normal) < 0.0 {
            // Иначе квадрат отвернётся от глаза
            corner += dir[0] * size[0];
            from[0] += size[0];
            (dir[0], size[0]) = (-dir[0], -size[0]);
        }
        let place = DAffine3::from_cols(dir[0] * size[0].abs(), normal, dir[1] * size[1], corner + normal * ABOVE);
        let at = |k: usize| (0.5 + flip[k] * from[k] / (2.0 * half)) as f32;
        let span = |k: usize| (flip[k] * size[k] / (2.0 * half)) as f32;
        list.push(Patch { place, uv: [at(0), at(1), span(0), span(1)], face, mid: Point::new(mid.x, mid.y, mid.z) });
    };
    let area = [b, o].map(|k| [p[k] - half, p[k] + half]);
    faces(w, s.face, p[a], area, |[bs, os]| {
        let mut corner = DVec3::ZERO;
        (corner[a], corner[b], corner[o]) = (p[a], bs[0], os[0]);
        let size = [bs[1] - bs[0], os[1] - os[0]];
        add(s.face, corner, [DVec3::AXES[b], DVec3::AXES[o]], [bs[0] - p[b], os[0] - p[o]], size);
    });
    // Перегибы: вдоль каждой оси в обе стороны, полосами по клеткам
    for (fold, along) in [(0, 1), (1, 0)] {
        let (fa, la) = ([b, o][fold], [b, o][along]);
        for d in [-1.0, 1.0] {
            for i in floor(area[along][0])..=floor(area[along][1] - 1e-9) {
                let strip = [area[along][0].max(f64::from(i)), area[along][1].min(f64::from(i) + 1.0)];
                let mut from = p;
                from[a] += n * 0.02;
                from[la] = f64::midpoint(strip[0], strip[1]);
                let Some(far) = wall(w, from, fa, d, half).filter(|f| half - f > 1e-3) else { continue };
                let (plane, face) = (p[fa] + d * far, fa * 2 + usize::from(d < 0.0));
                let rise = [p[a], p[a] + n * (half - far)];
                let rise = [rise[0].min(rise[1]), rise[0].max(rise[1])];
                // У соседней грани оси идут в своём порядке
                let swap = others(fa)[0] != a;
                faces(w, face, plane, if swap { [strip, rise] } else { [rise, strip] }, |[x, y]| {
                    let (ls, rs) = if swap { (x, y) } else { (y, x) };
                    // Картинка уходит от сгиба: чем выше по стене, тем дальше от точки удара
                    let up = n * d > 0.0;
                    let start = if up { rs[0] } else { rs[1] };
                    let mut corner = DVec3::ZERO;
                    (corner[fa], corner[a], corner[la]) = (plane, start, ls[0]);
                    let (mut dir, mut begin, mut size) = ([DVec3::ZERO; 2], [0.0; 2], [0.0; 2]);
                    dir[fold] = DVec3::AXES[a] * (n * d);
                    dir[along] = DVec3::AXES[la];
                    begin[fold] = d * (far + (start - p[a]) * n);
                    begin[along] = ls[0] - p[la];
                    size[fold] = rs[1] - rs[0];
                    size[along] = ls[1] - ls[0];
                    add(face, corner, dir, begin, size);
                });
            }
        }
    }
    list
}

#[cfg(test)]
mod tests {
    use super::*;
    use dreamland_core::blocks::{AIR, GLASS, ICE, Id, STONE};

    /// Пол на высоте 10, стена с x = 5, вторая — с z = 8 (видна только у далёких следов)
    struct Yard;

    impl Blocks for Yard {
        fn get(&self, x: i32, y: i32, z: i32) -> Id {
            if y < 10 || x >= 5 || z >= 8 { STONE } else { AIR }
        }
    }

    fn splat(x: f64, y: f64, z: f64, face: usize) -> Vec<Patch> {
        patches(&Yard, &Splat { at: Point::new(x, y, z), face, t: 1.0 }, HALF)
    }

    fn square(p: &Patch) -> f64 {
        p.place.matrix3.x_axis.length() * p.place.matrix3.z_axis.length()
    }

    fn whole(list: &[Patch]) -> f64 {
        list.iter().map(square).sum()
    }

    /// Точка картинки в мире: где она лежит, если лежит
    fn spot(list: &[Patch], u: f32, v: f32) -> Vec<DVec3> {
        let inside = |p: &Patch| {
            let (a, b) = ((u - p.uv[0]) / p.uv[2], (v - p.uv[1]) / p.uv[3]);
            let ok = |k: f32| (-1e-4..=1.0001).contains(&k);
            (ok(a) && ok(b)).then(|| p.place.transform_point3(DVec3::new(f64::from(a), 0.0, f64::from(b))))
        };
        list.iter().filter_map(inside).collect()
    }

    #[test]
    fn open_floor_takes_it_all() {
        let list = splat(0.3, 10.0, 0.4, 3);
        assert!(list.iter().all(|p| p.face == 3));
        assert!((whole(&list) - 2.25).abs() < 1e-9, "{}", whole(&list));
    }

    #[test]
    fn folds_between_floor_and_wall() {
        // В пол у самой стены и в стену у самого пола: след на обеих поверхностях, ни кусочка не потеряно
        for (list, other) in [(splat(4.8, 10.0, 0.4, 3), 0), (splat(5.0, 10.25, 0.4, 0), 3)] {
            let here: f64 = list.iter().filter(|p| p.face == other).map(square).sum();
            assert!(here > 0.3, "на соседней поверхности: {here}");
            assert!((whole(&list) - 2.25).abs() < 1e-9, "{}", whole(&list));
            // Картинка непрерывна: соседние точки лежат рядом
            let step = 1.0 / 64.0;
            for (i, j) in (1..63).flat_map(|i| (1..63).map(move |j| (i, j))) {
                let at = |i: i32, j: i32| spot(&list, i as f32 * step, j as f32 * step);
                let (a, b) = (at(i, j), at(i + 1, j));
                assert!(!a.is_empty() && !b.is_empty(), "дыра в {i} {j}");
                let far = a.iter().flat_map(|a| b.iter().map(|b| a.distance(*b))).fold(f64::MAX, f64::min);
                assert!(far < 0.03, "разрыв {far} в {i} {j}");
            }
        }
    }

    /// Блок на полу закрывает пол под собой, даже если он прозрачный: след уходит на его бок
    #[test]
    fn hides_under_glass_and_ice() {
        struct Step(Id);
        impl Blocks for Step {
            fn get(&self, x: i32, y: i32, _: i32) -> Id {
                match (x, y) {
                    (_, ..10) => STONE,
                    (1.., 10) => self.0,
                    _ => AIR,
                }
            }
        }
        for id in [STONE, GLASS, ICE] {
            let s = Splat { at: Point::new(0.6, 10.0, 0.4), face: 3, t: 1.0 };
            let all = whole(&patches(&Step(id), &s, HALF));
            assert!((all - 2.25).abs() < 1e-9, "блок {id}: {all}");
        }
    }

    #[test]
    fn patches_face_the_air() {
        for p in splat(4.9, 10.0, 7.8, 3).iter().chain(&splat(5.0, 10.1, 7.9, 0)) {
            let m = p.place.matrix3;
            assert!(m.determinant() > 0.0, "не вывернут");
            assert!((m.y_axis - DVec3::AXES[p.face / 2] * out(p.face)).length() < 1e-12);
            assert!(p.mid.x < 5.0 && p.mid.y > 10.0 && p.mid.z < 8.0, "свет берём снаружи: {:?}", p.mid);
            assert!(p.uv[0].min(p.uv[0] + p.uv[2]) > -1e-4 && p.uv[1].max(p.uv[1] + p.uv[3]) < 1.0001, "{:?}", p.uv);
        }
    }

    #[test]
    fn lasts_ten_seconds() {
        let s = |t| Splat { at: Point::default(), face: 3, t }.alpha();
        assert_eq!((s(0.0), s(9.2), s(10.0)), (1.0, 1.0, 0.0));
        assert!(sway(0.0) == 0.0 && sway(0.5) == 1.0 && sway(SMEAR_TIME) == 0.0);
        assert!(smear(0.1) > 0.99 && smear(1.5) > 0.55 && smear(SMEAR_TIME) == 0.0);
    }
}
