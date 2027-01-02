//! Какашки: когда пора корове, овце и медведю и как летит брошенная. Летит она дугой и шлёпается о стену, пол или игрока.
//! Грань и точка удара — точные, до коробок полублоков и заборов: по ним клиенты рисуют след.

use dreamland_core::blocks::shapes::{Aabb, Blocks};
use dreamland_core::blocks::tables;
use dreamland_core::config::PLAYER_HALF_W;
use dreamland_core::math::{Point, floor};

/// Корова, овца и медведь: первый раз — через столько секунд после встречи с игроком, дальше — через столько, от и до
pub const FIRST: (f64, f64) = (10.0, 60.0);
pub const AGAIN: (f64, f64) = (90.0, 210.0);

/// Сразу в воздухе — не больше
pub const MAX: usize = 80;
const GRAVITY: f64 = 16.0;
/// Дольше не летает, с
const LIFE: f64 = 6.0;
/// Столько не задевает того, кто бросил: вылетает она у него из глаз. Потом может упасть и на него
const OWN: f64 = 0.3;
/// Голова — верхние полблока тела
const HEAD: f64 = 0.5;
/// Радиус самой какашки
const R: f64 = 0.12;
const STEP: f64 = 1.0 / 120.0;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Lump {
    /// Кто бросил
    pub by: i32,
    pub at: Point,
    pub speed: Point,
    pub t: f64,
    /// Снежок: летит так же, но следов не оставляет
    pub snow: bool,
}

/// Игрок, в которого можно попасть: ноги и рост
#[derive(Clone, Copy, Debug)]
pub struct Body {
    pub id: i32,
    pub at: Point,
    pub high: f64,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Hit {
    /// Грань блока: −X, +X, −Y, +Y, −Z, +Z
    Wall {
        at: Point,
        face: usize,
    },
    Player {
        id: i32,
        head: bool,
        at: Point,
    },
    /// Утонула или улетела
    Lost,
}

fn along(a: Point, b: Point, k: f64) -> Point {
    Point::new(a.x + (b.x - a.x) * k, a.y + (b.y - a.y) * k, a.z + (b.z - a.z) * k)
}

/// Где отрезок входит в коробку: доля пути и грань. Начался внутри — не входит
fn enter(a: Point, b: Point, bx: &Aabb) -> Option<(f64, usize)> {
    let (mut near, mut far, mut face) = (f64::NEG_INFINITY, 1.0_f64, 0);
    for k in 0..3 {
        let (from, d) = (a.axis(k), b.axis(k) - a.axis(k));
        if d.abs() < 1e-12 {
            if from < bx[k] || from >= bx[k + 3] {
                return None;
            }
            continue;
        }
        let (p, q) = ((bx[k] - from) / d, (bx[k + 3] - from) / d);
        if p.min(q) > near {
            (near, face) = (p.min(q), k * 2 + usize::from(d < 0.0));
        }
        far = far.min(p.max(q));
    }
    (near >= -1e-9 && near <= far).then_some((near.max(0.0), face))
}

/// Первый твёрдый блок на отрезке
fn wall(w: &(impl Blocks + ?Sized), a: Point, b: Point) -> Option<(f64, usize)> {
    let t = tables();
    let span = |k: usize| floor(a.axis(k).min(b.axis(k)))..=floor(a.axis(k).max(b.axis(k)));
    let mut best: Option<(f64, usize)> = None;
    for (x, y, z) in span(0).flat_map(|x| span(1).flat_map(move |y| span(2).map(move |z| (x, y, z)))) {
        let id = w.get(x, y, z) as usize;
        if t.solid[id] == 0 {
            continue;
        }
        let c = [x, y, z].map(f64::from);
        let mut check = |b16: &Aabb| {
            let bx: Aabb = std::array::from_fn(|i| c[i % 3] + b16[i] / 16.0);
            if let Some(hit) = enter(a, b, &bx).filter(|h| best.is_none_or(|b| h.0 < b.0)) {
                best = Some(hit);
            }
        };
        if t.models[id].is_empty() {
            check(&[0.0, 0.0, 0.0, 16.0, 16.0, 16.0]);
        } else {
            t.models[id].iter().for_each(|m| check(&m.bounds));
        }
    }
    best
}

/// Где отрезок задевает игрока
fn touch(body: &Body, a: Point, b: Point) -> Option<f64> {
    let (p, r) = (body.at, PLAYER_HALF_W + R);
    let bx = [p.x - r, p.y - R, p.z - r, p.x + r, p.y + body.high + R, p.z + r];
    if (0..3).all(|k| a.axis(k) > bx[k] && a.axis(k) < bx[k + 3]) {
        return Some(0.0);
    }
    enter(a, b, &bx).map(|h| h.0)
}

/// Кусочек полёта. None — летит дальше
pub fn fly(w: &(impl Blocks + ?Sized), lump: &mut Lump, bodies: &[Body], dt: f64) -> Option<Hit> {
    let n = (dt / STEP).ceil().max(1.0);
    let s = dt / n;
    for _ in 0..n as usize {
        lump.t += s;
        lump.speed.y -= GRAVITY * s;
        let (from, v) = (lump.at, lump.speed);
        let to = Point::new(from.x + v.x * s, from.y + v.y * s, from.z + v.z * s);
        let wall = wall(w, from, to);
        let far = wall.map_or(1.0, |h| h.0);
        let body = bodies
            .iter()
            .filter(|b| b.id != lump.by || lump.t > OWN)
            .filter_map(|b| touch(b, from, to).filter(|&k| k <= far).map(|k| (k, b)))
            .min_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((k, b)) = body {
            let at = along(from, to, k);
            return Some(Hit::Player { id: b.id, head: at.y >= b.at.y + b.high - HEAD, at });
        }
        if let Some((k, face)) = wall {
            return Some(Hit::Wall { at: along(from, to, k), face });
        }
        lump.at = to;
        if lump.t > LIFE || to.y < -5.0 || tables().liquid[w.at(to.x, to.y, to.z) as usize] != 0 {
            return Some(Hit::Lost);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use dreamland_core::blocks::{AIR, Id, STONE, WATER};

    const SPEED: f64 = 15.0;

    /// Пол на высоте 10, стена с x = 5; за z = 20 — вода
    struct Yard;

    impl Blocks for Yard {
        fn get(&self, x: i32, y: i32, z: i32) -> Id {
            match (x, y, z) {
                (_, ..10, 20..) => WATER,
                (_, ..10, _) | (5.., ..14, _) => STONE,
                _ => AIR,
            }
        }
    }

    fn run(at: [f64; 3], speed: [f64; 3], bodies: &[Body]) -> Hit {
        let p = |[x, y, z]: [f64; 3]| Point::new(x, y, z);
        let mut lump = Lump { by: 1, at: p(at), speed: p(speed), t: 0.0, snow: false };
        (0..400).find_map(|_| fly(&Yard, &mut lump, bodies, 0.05)).expect("долетела")
    }

    #[test]
    fn hits_the_right_face() {
        let Hit::Wall { at, face } = run([0.0, 11.6, 0.5], [SPEED, 0.0, 0.0], &[]) else { panic!() };
        assert_eq!(face, 0, "стена смотрит на −X");
        assert!((at.x - 5.0).abs() < 1e-9 && at.y > 10.0 && at.y < 11.6, "{at:?}");
        let Hit::Wall { at, face } = run([0.0, 11.6, 0.5], [0.0, -SPEED, 0.0], &[]) else { panic!() };
        assert_eq!((face, (at.y - 10.0).abs() < 1e-9), (3, true), "пол смотрит вверх");
        assert_eq!(run([0.0, 11.6, 19.0], [0.0, 0.0, SPEED], &[]), Hit::Lost, "в воде следа нет");
    }

    #[test]
    fn hits_players_in_the_head_and_body() {
        let other = Body { id: 2, at: Point::new(3.0, 10.0, 0.0), high: 1.8 };
        let hit = |up: f64| run([0.0, 11.62, 0.0], [SPEED, up, 0.0], &[other]);
        assert!(matches!(hit(1.0), Hit::Player { id: 2, head: true, .. }), "{:?}", hit(1.0));
        assert!(matches!(hit(-3.5), Hit::Player { id: 2, head: false, .. }), "{:?}", hit(-3.5));
        assert!(matches!(hit(9.0), Hit::Wall { .. }), "перелетела");
    }

    #[test]
    fn falls_back_on_the_thrower() {
        let me = Body { id: 1, at: Point::new(0.0, 10.0, 0.0), high: 1.8 };
        assert!(matches!(run([0.0, 11.62, 0.0], [0.0, SPEED, 0.0], &[me]), Hit::Player { id: 1, head: true, .. }));
        assert!(matches!(run([0.0, 11.62, 0.0], [SPEED, 0.0, 0.0], &[me]), Hit::Wall { .. }), "себя при броске не задевает");
    }
}
