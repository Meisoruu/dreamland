//! Глазами врагов: что видно, где светло, где можно стоять, как пройти.

use dreamland_core::blocks::shapes::{Aabb, Blocks, intersects, model_hit};
use dreamland_core::blocks::{CACTUS, CAMPFIRE_LIT, ICE, Id, tables};
use dreamland_core::config::{HEIGHT, LIGHT_CAMPFIRE, WORLD_LIMIT};
use dreamland_core::hash::{FastMap, FastSet};
use dreamland_core::math::{Point, floor, hypot2, round, sign};
use dreamland_core::mobs::enemies::{Species, rules as R};

/// Без лишних обращений к списку созданных чанков: путь смотрит тысячи клеток
fn read(w: &(impl Blocks + ?Sized), x: i32, y: i32, z: i32) -> Id {
    w.loaded(x, y, z).unwrap_or_else(|| w.get(x, y, z))
}

/// Видно ли из точки a на высоте ha точку b на высоте hb. Проходит каждую клетку, которую задевает луч
pub fn visible(w: &(impl Blocks + ?Sized), a: Point, b: Point, ha: f64, hb: f64) -> bool {
    let t = tables();
    let from = Point::new(a.x, a.y + ha, a.z);
    let dir = Point::new(b.x - a.x, b.y + hb - a.y - ha, b.z - a.z);
    let mut cell = [floor(from.x), floor(from.y), floor(from.z)];
    let mut next = [0, 1, 2].map(|i| {
        let (p, d) = (from.axis(i), dir.axis(i));
        if d == 0.0 { f64::INFINITY } else { (p.floor() + if d > 0.0 { 1.0 } else { 0.0 } - p) / d }
    });
    loop {
        let [x, y, z] = cell;
        let id = read(w, x, y, z);
        if t.solid[id as usize] != 0 && (t.models[id as usize].is_empty() || model_hit(id, x, y, z, from, dir, 1.0).is_some()) {
            return false;
        }
        let [u, v, k] = next;
        if u.min(v).min(k) >= 1.0 {
            return true;
        }
        let i = if u <= v && u <= k {
            0
        } else if v <= k {
            1
        } else {
            2
        };
        cell[i] += sign(dir.axis(i)) as i32;
        next[i] += (1.0 / dir.axis(i)).abs();
    }
}

/// Сколько света съедает блок
fn dims(id: Id) -> i32 {
    let t = tables();
    if t.leaf_kind[id as usize] != 0 { 2 } else { i32::from(t.liquid[id as usize] != 0 || id == ICE) }
}

/// Свет неба прямо сверху: 14 — под открытым небом
pub fn sky_column(w: &(impl Blocks + ?Sized), x: f64, y: f64, z: f64) -> i32 {
    let mut light = 14;
    for i in (floor(y)..HEIGHT as i32).rev() {
        let b = read(w, floor(x), i, floor(z));
        if tables().opaque[b as usize] != 0 {
            return 0;
        }
        light -= dims(b);
        if light <= 0 {
            return 0;
        }
    }
    light
}

/// Освещено ли место сильнее порога. Идёт от места назад к источникам и бросает, как только ни один уже не достанет
pub fn lit(w: &(impl Blocks + ?Sized), p: Point, sky: f64, fires: &[Point]) -> bool {
    let t = tables();
    let threshold = R::DARKNESS;
    let campfire = f64::from(LIGHT_CAMPFIRE);
    let fire = fires.iter().any(|f| f.distance(p) < campfire - threshold + 2.0);
    let most = (if fire { campfire } else { 12.0_f64 }.max(sky) - threshold).ceil();
    if most <= 0.0 {
        return false;
    }
    let mut waves: Vec<Vec<[i32; 3]>> = vec![Vec::new(); most as usize];
    let mut seen = FastSet::default();
    waves[0].push([floor(p.x), floor(p.y), floor(p.z)]);
    for loss in 0..waves.len() {
        let lost = loss as f64;
        for [x, y, z] in std::mem::take(&mut waves[loss]) {
            if !(0..HEIGHT as i32).contains(&y) || !seen.insert((x, y, z)) {
                continue;
            }
            let b = read(w, x, y, z);
            if f64::from(t.emit[b as usize]) - lost > threshold {
                return true;
            }
            if t.opaque[b as usize] != 0 {
                continue;
            }
            let column = || f64::from(sky_column(w, f64::from(x), f64::from(y), f64::from(z)));
            if sky - lost > threshold && column() - 14.0 + sky - lost > threshold {
                return true;
            }
            if let Some(next) = waves.get_mut(loss + 1 + dims(b) as usize) {
                next.extend([[x + 1, y, z], [x - 1, y, z], [x, y, z + 1], [x, y, z - 1], [x, y + 1, z], [x, y - 1, z]]);
            }
        }
    }
    false
}

/// Поместится ли тело ногами в (x, y, z). safe — и не в воде
pub fn free(w: &(impl Blocks + ?Sized), c: &Species, x: f64, y: f64, z: f64, safe: bool) -> bool {
    if y < 0.0 || y + c.h > HEIGHT as f64 || x.abs().max(z.abs()) + c.r > f64::from(WORLD_LIMIT) {
        return false;
    }
    let t = tables();
    let body: Aabb = [x - c.r, y, z - c.r, x + c.r, y + c.h, z + c.r];
    for i in floor(x - c.r)..=floor(x + c.r) {
        for j in floor(z - c.r)..=floor(z + c.r) {
            for k in floor(y - 0.49999)..=floor(y + c.h - 0.00001) {
                let b = read(w, i, k, j);
                // Забор и закрытая калитка на полблока выше себя
                if k < floor(y) && !t.home[b as usize].as_ref().is_some_and(|h| h.barrier) {
                    continue;
                }
                // Поиск пути идёт по целым клеткам: невысокий снег проходим.
                if dreamland_core::blocks::land::snow_depth(b).is_some() {
                    continue;
                }
                if b == CAMPFIRE_LIT || (safe && t.liquid[b as usize] != 0) {
                    return false;
                }
                if t.solid[b as usize] != 0 && (t.models[b as usize].is_empty() || intersects(b, i, k, j, Some(&body))) {
                    return false;
                }
            }
        }
    }
    true
}

/// Можно ли стоять на полу высоты y
pub fn stand(w: &(impl Blocks + ?Sized), c: &Species, x: f64, y: f64, z: f64) -> bool {
    let t = tables();
    let b = read(w, floor(x), floor(y) - 1, floor(z));
    t.solid[b as usize] != 0
        && !t.home[b as usize].as_ref().is_some_and(|h| h.barrier || h.open)
        && t.low[b as usize] == 0.0
        && b != CACTUS
        && b != CAMPFIRE_LIT
        && free(w, c, x, y, z, true)
}

/// Ближайшее по высоте место, где можно стоять: игрок бывает в прыжке или на краю уступа
pub fn settle(w: &(impl Blocks + ?Sized), c: &Species, p: Point) -> Option<Point> {
    let y = (p.y + 0.01).floor();
    [0.0, -1.0, 1.0, -2.0, 2.0, -3.0].into_iter().find(|dy| stand(w, c, p.x, y + dy, p.z)).map(|dy| Point::new(p.x, y + dy, p.z))
}

/// Можно ли пройти от a до b по прямой, под любым углом, на одной высоте и всем телом
pub fn clear(w: &(impl Blocks + ?Sized), c: &Species, a: Point, b: Point) -> bool {
    let y = round(a.y);
    if (a.y - y).abs() > 0.1 || (b.y - y).abs() > 0.1 {
        return false;
    }
    let (dx, dz) = (b.x - a.x, b.z - a.z);
    let n = (hypot2(dx, dz) / 0.24).ceil();
    (1..=n as i32).map(f64::from).all(|i| stand(w, c, a.x + dx * i / n, y, a.z + dz * i / n))
}

/// Очередь по возрастанию оценки
#[derive(Default)]
struct Heap(Vec<(f64, usize)>);

impl Heap {
    fn push(&mut self, n: (f64, usize)) {
        let h = &mut self.0;
        let mut i = h.len();
        h.push(n);
        while i > 0 {
            let j = (i - 1) / 2;
            if h[j].0 <= n.0 {
                break;
            }
            h[i] = h[j];
            i = j;
        }
        h[i] = n;
    }

    fn pop(&mut self) -> Option<usize> {
        let h = &mut self.0;
        let n = h.pop()?;
        let Some(&top) = h.first() else { return Some(n.1) };
        let mut i = 0;
        loop {
            let mut j = i * 2 + 1;
            if j >= h.len() {
                break;
            }
            if h.get(j + 1).is_some_and(|b| b.0 < h[j].0) {
                j += 1;
            }
            if h[j].0 >= n.0 {
                break;
            }
            h[i] = h[j];
            i = j;
        }
        h[i] = n;
        Some(top.1)
    }
}

type Spot = (i32, i32, i32);

fn center((x, y, z): Spot) -> Point {
    Point::new(f64::from(x) + 0.5, f64::from(y), f64::from(z) + 0.5)
}

struct Node {
    at: Spot,
    /// Пройдено и сколько ещё по прямой
    g: f64,
    h: f64,
    parent: Option<usize>,
}

pub struct Path {
    pub points: Vec<Point>,
    /// Дошёл ли поиск до цели
    pub reached: bool,
}

const SIDES: [(i32, i32); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];
const CORNERS: [(usize, usize); 4] = [(0, 2), (0, 3), (1, 2), (1, 3)];

/// Путь по восьми сторонам. Клетки нужны только для поиска: готовый путь спрямляется, и существо идёт под любым углом
pub fn path(w: &(impl Blocks + ?Sized), c: &Species, from: Point, goal: Point) -> Path {
    let wide = c.r > 0.5;
    let near = if wide { 1.7 } else { 1.05 };
    let cost = |s: Spot| {
        let p = center(s);
        let (x, z) = ((p.x - goal.x).abs(), (p.z - goal.z).abs());
        x.max(z) + 0.414 * x.min(z) + (p.y - goal.y).abs()
    };
    let start = (floor(from.x), round(from.y) as i32, floor(from.z));
    let mut nodes = vec![Node { at: start, g: 0.0, h: cost(start), parent: None }];
    let (mut open, mut best) = (Heap::default(), FastMap::<Spot, f64>::default());
    let (mut done, mut spots) = (FastSet::default(), FastMap::<Spot, bool>::default());
    open.push((nodes[0].h, 0));
    let mut ok = |s: Spot| {
        *spots.entry(s).or_insert_with(|| {
            let p = center(s);
            stand(w, c, p.x, p.y, p.z)
        })
    };
    let fits = |(x, y, z): Spot| {
        let p = center((x, y, z));
        free(w, c, p.x, p.y, p.z, false)
    };
    let (mut end, mut steps) = (0, 0);
    while steps < R::NODES {
        let Some(n) = open.pop() else { break };
        let (at, g, h) = (nodes[n].at, nodes[n].g, nodes[n].h);
        if !done.insert(at) {
            continue;
        }
        steps += 1;
        if h < nodes[end].h {
            end = n;
        }
        if h < near {
            break;
        }
        let mut add = |to: Spot, price: f64| {
            let g = g + price;
            if best.get(&to).is_some_and(|&b| b <= g) {
                return;
            }
            best.insert(to, g);
            let h = cost(to);
            nodes.push(Node { at: to, g, h, parent: Some(n) });
            open.push((g + h * 1.1, nodes.len() - 1));
        };
        let (x, y, z) = at;
        let flat = SIDES.map(|(dx, dz)| ok((x + dx, y, z + dz)));
        for (&(dx, dz), &flat) in SIDES.iter().zip(&flat) {
            if flat {
                add((x + dx, y, z + dz), 1.0);
                if !wide {
                    continue;
                }
            }
            // Широкое тело не помещается вплотную к уступу, ему нужен разбег в две клетки
            let reach = if wide { 2 } else { 1 };
            let (x2, z2) = (x + dx * reach, z + dz * reach);
            let Some(dy) = (-R::DROP..=1).rev().find(|&dy| dy != 0 && ok((x2, y + dy, z2))) else { continue };
            if fits(if dy > 0 { (x, y + 1, z) } else { (x2, y, z2) }) {
                add((x2, y + dy, z2), f64::from(reach) + f64::from(dy.abs()) * 0.4);
            }
        }
        // Наискосок — только если свободны обе соседние клетки: углы не срезаются
        for (a, b) in CORNERS {
            let to = (x + SIDES[a].0, y, z + SIDES[b].1);
            if flat[a] && flat[b] && ok(to) {
                add(to, 1.414);
            }
        }
    }
    let reached = nodes[end].h < near;
    let mut cells = Vec::new();
    while let Some(parent) = nodes[end].parent {
        cells.push(center(nodes[end].at));
        end = parent;
    }
    cells.reverse();
    let (mut points, mut here, mut i) = (Vec::new(), from, 0);
    while i < cells.len() {
        let far = (i + 1..cells.len().min(i + 13)).take_while(|&k| clear(w, c, here, cells[k])).last();
        let next = far.unwrap_or(i);
        here = cells[next];
        points.push(here);
        i = next + 1;
    }
    if reached && clear(w, c, here, goal) {
        points.push(goal);
    }
    Path { points, reached }
}

/// Тело, которое ходит и падает
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Body {
    pub at: Point,
    pub vy: f64,
    pub ground: bool,
}

/// Сдвинуть тело за dt со скоростью (vx, vz) и притяжением: в стены не входит, с уступов глубже DROP не шагает
pub fn advance(w: &(impl Blocks + ?Sized), c: &Species, m: &mut Body, dt: f64, vx: f64, vz: f64) {
    let t = tables();
    let water = t.liquid[read(w, floor(m.at.x), floor(m.at.y + 0.2), floor(m.at.z)) as usize] != 0;
    let (vx, vz) = if water { (vx * 0.5, vz * 0.5) } else { (vx, vz) };
    m.vy = if water { (m.vy + dt * 16.0).min(3.0) } else { (m.vy - dt * R::GRAVITY * 0.5).max(-18.0) };
    let count = (dt * vx.abs().max(vz.abs()).max(m.vy.abs()) / 0.15).max(1.0).ceil();
    let step = dt / count;
    let supported = |x: f64, y: f64, z: f64| {
        for d in 1..=R::DROP + 1 {
            let b = read(w, floor(x), floor(y + 0.01) - d, floor(z));
            if b == CACTUS || b == CAMPFIRE_LIT || t.liquid[b as usize] != 0 {
                return false;
            }
            if t.solid[b as usize] != 0 {
                return true;
            }
        }
        false
    };
    for _ in 0..count as u32 {
        for (axis, v) in [(0, vx), (2, vz)] {
            let mut to = m.at;
            *to.axis_mut(axis) += v * step;
            if free(w, c, to.x, m.at.y, to.z, false) && (water || !m.ground || supported(to.x, m.at.y, to.z)) {
                m.at = to;
            }
        }
        let Point { x, y, z } = m.at;
        if m.vy == 0.0 && m.ground {
            if !free(w, c, x, y - 0.001, z, false) {
                continue;
            }
            m.ground = false;
        }
        let to = y + m.vy * step;
        if free(w, c, x, to, z, false) {
            m.at.y = to;
            m.ground = false;
            continue;
        }
        m.ground = m.vy <= 0.0;
        if m.ground {
            let snapped = round(y);
            m.at.y = if free(w, c, x, snapped, z, false) && !free(w, c, x, snapped - 0.001, z, false) {
                snapped
            } else {
                let (mut bottom, mut top) = (to, y);
                for _ in 0..9 {
                    let mid = (bottom + top) / 2.0;
                    if free(w, c, x, mid, z, false) {
                        top = mid;
                    } else {
                        bottom = mid;
                    }
                }
                top
            };
        }
        m.vy = 0.0;
    }
    if !water && !m.ground {
        m.vy -= dt * R::GRAVITY * 0.5;
    }
}
