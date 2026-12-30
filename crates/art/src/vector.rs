//! Значки из линий, как в SVG: контур по записи пути, круги и прямоугольники. Рисуются белым нужного размера, цвет
//! даёт заливка интерфейса.

use crate::shelf::Picture;

/// Один штрих значка
#[derive(Clone, Copy, Debug)]
pub enum Stroke {
    /// Путь SVG и толщина линии; 0 — закрасить
    Path(&'static str, f32),
    /// То же с круглыми концами и углами
    Round(&'static str, f32),
    /// Середина, радиус, толщина линии; 0 — закрасить
    Circle(f32, f32, f32, f32),
    /// x, y, ширина, высота, скругление, толщина линии
    Rect([f32; 4], f32, f32),
}

type Point = [f32; 2];

struct Line {
    points: Vec<Point>,
    closed: bool,
}

/// Число из записи пути: «.6.4» — это два числа
fn number(rest: &mut &str) -> Option<f32> {
    *rest = rest.trim_start_matches([' ', ',']);
    let bytes = rest.as_bytes();
    let (mut n, mut dot) = (0, false);
    while let Some(&b) = bytes.get(n) {
        match b {
            b'-' | b'+' if n == 0 => {}
            b'.' if !dot => dot = true,
            b'0'..=b'9' => {}
            _ => break,
        }
        n += 1;
    }
    let (head, tail) = rest.split_at(n);
    let v = head.parse().ok()?;
    *rest = tail;
    Some(v)
}

/// Путь SVG ломаными линиями. Понимает M, L, H, V, C, A и Z, строчные — от прошлой точки
fn lines(path: &str) -> Vec<Line> {
    const STEPS: usize = 12;
    let mut out: Vec<Line> = Vec::new();
    let mut at = [0.0f32; 2];
    let mut start = at;
    let mut rest = path;
    let mut what = 'M';
    loop {
        rest = rest.trim_start_matches([' ', ',']);
        let Some(c) = rest.chars().next() else { break };
        if c.is_ascii_alphabetic() {
            what = c;
            rest = &rest[1..];
        }
        let from = if what.is_ascii_lowercase() { at } else { [0.0; 2] };
        let mut read = || number(&mut rest).unwrap_or_default();
        let mut to = |k: usize| from[k] + read();
        match what.to_ascii_uppercase() {
            'M' => {
                at = [to(0), to(1)];
                start = at;
                out.push(Line { points: vec![at], closed: false });
                what = if what == 'M' { 'L' } else { 'l' };
                continue;
            }
            'Z' => {
                if let Some(l) = out.last_mut() {
                    l.closed = true;
                }
                at = start;
                continue;
            }
            _ => {}
        }
        // После Z рисуют дальше от начала прошлого контура
        if out.last().is_none_or(|l| l.closed) {
            out.push(Line { points: vec![at], closed: false });
        }
        let more: Vec<Point> = match what.to_ascii_uppercase() {
            'L' => vec![[to(0), to(1)]],
            'H' => vec![[to(0), at[1]]],
            'V' => vec![[at[0], to(1)]],
            'C' => {
                let [a, b, c] = [0; 3].map(|_| [to(0), to(1)]);
                let bend = |t: f32| {
                    let u = 1.0 - t;
                    [0, 1].map(|k| u * u * u * at[k] + 3.0 * u * u * t * a[k] + 3.0 * u * t * t * b[k] + t * t * t * c[k])
                };
                (1..=STEPS).map(|i| bend(i as f32 / STEPS as f32)).collect()
            }
            'A' => {
                let r = read();
                let _ = (read(), read());
                let (large, sweep) = (read() > 0.5, read() > 0.5);
                let end = [from[0] + read(), from[1] + read()];
                arc(at, end, r, large, sweep, STEPS * 2)
            }
            _ => break,
        };
        at = *more.last().unwrap_or(&at);
        if let Some(l) = out.last_mut() {
            l.points.extend(more);
        }
    }
    out
}

/// Дуга окружности из точки в точку
fn arc(a: Point, b: Point, r: f32, large: bool, sweep: bool, steps: usize) -> Vec<Point> {
    let mid = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
    let half = [(b[0] - a[0]) / 2.0, (b[1] - a[1]) / 2.0];
    let d = half[0].hypot(half[1]).max(1e-6);
    let r = r.max(d);
    let k = (r * r - d * d).max(0.0).sqrt() / d * if large == sweep { -1.0 } else { 1.0 };
    let c = [mid[0] - half[1] * k, mid[1] + half[0] * k];
    let angle = |p: Point| (p[1] - c[1]).atan2(p[0] - c[0]);
    let (from, mut turn) = (angle(a), angle(b) - angle(a));
    let full = std::f32::consts::TAU;
    if sweep && turn < 0.0 {
        turn += full;
    } else if !sweep && turn > 0.0 {
        turn -= full;
    }
    let at = |i: usize| from + turn * i as f32 / steps as f32;
    (1..steps).map(|i| [c[0] + r * at(i).cos(), c[1] + r * at(i).sin()]).chain([b]).collect()
}

fn outline([x, y, w, h]: [f32; 4], r: f32) -> Line {
    let corners = [
        ([x + w - r, y], [x + w, y + r]),
        ([x + w, y + h - r], [x + w - r, y + h]),
        ([x + r, y + h], [x, y + h - r]),
        ([x, y + r], [x + r, y]),
    ];
    let points = corners.iter().flat_map(|&(a, b)| std::iter::once(a).chain(arc(a, b, r, false, true, 8))).collect();
    Line { points, closed: true }
}

/// Отрезок линии, подготовленный к пробам
struct Edge {
    from: Point,
    along: Point,
    long: f32,
    half: f32,
    round: bool,
    /// Острый угол со следующим отрезком: вершина, куда идёт следующий, в какую сторону поворот
    corner: Option<(Point, Point, f32)>,
    /// Дальше этого прямоугольника краски нет
    reach: [f32; 4],
}

impl Edge {
    fn hit(&self, p: Point) -> bool {
        let (d, long, half) = (self.along, self.long, self.half);
        let v = [p[0] - self.from[0], p[1] - self.from[1]];
        let (along, across) = (v[0] * d[0] + v[1] * d[1], v[1] * d[0] - v[0] * d[1]);
        if (0.0..=long).contains(&along) && across.abs() <= half {
            return true;
        }
        if self.round {
            return v[0].hypot(v[1]) <= half || (v[0] - d[0] * long).hypot(v[1] - d[1] * long) <= half;
        }
        self.corner.is_some_and(|(at, e, side)| {
            let q = [p[0] - at[0], p[1] - at[1]];
            let off = |d: Point| (q[1] * d[0] - q[0] * d[1]) * side;
            let past = q[0] * d[0] + q[1] * d[1] >= 0.0 && q[0] * e[0] + q[1] * e[1] <= 0.0;
            past && (0.0..=half).contains(&off(d)) && (0.0..=half).contains(&off(e))
        })
    }
}

/// Линия толщиной `w` по отрезкам: концы ровные, углы острые, если не просят круглых
fn edges(l: &Line, w: f32, round: bool) -> Vec<Edge> {
    let n = l.points.len();
    let count = if l.closed { n } else { n - 1 };
    let half = w / 2.0;
    // Длиннее четырёх толщин острый угол срезается, как в SVG
    let spare = if round { half } else { 4.0 * half } + 1e-3;
    let mut out: Vec<Edge> = (0..count)
        .filter_map(|i| {
            let (a, b) = (l.points[i % n], l.points[(i + 1) % n]);
            let d = [b[0] - a[0], b[1] - a[1]];
            let long = d[0].hypot(d[1]);
            let low = [0, 1].map(|k| a[k].min(b[k]) - spare);
            let high = [0, 1].map(|k| a[k].max(b[k]) + spare);
            let reach = [low[0], low[1], high[0], high[1]];
            (long > 1e-5).then(|| Edge { from: a, along: [d[0] / long, d[1] / long], long, half, round, corner: None, reach })
        })
        .collect();
    let bends: Vec<(Point, Point)> = out.iter().map(|e| (e.from, e.along)).collect();
    for (i, edge) in out.iter_mut().enumerate() {
        let next = if i + 1 < bends.len() { i + 1 } else { 0 };
        if round || (next == 0 && !l.closed) {
            continue;
        }
        let ((at, e), d) = (bends[next], edge.along);
        let cos = d[0] * e[0] + d[1] * e[1];
        if ((1.0 - cos) / 2.0).sqrt() <= 0.968 {
            edge.corner = Some((at, e, if d[0] * e[1] - d[1] * e[0] > 0.0 { -1.0 } else { 1.0 }));
        }
    }
    out
}

/// Где контур пересекает строку `y` и в какую сторону идёт
fn cuts(lines: &[Line], y: f32) -> Vec<(f32, i32)> {
    let sides = lines.iter().flat_map(|l| l.points.iter().zip(l.points.iter().cycle().skip(1)));
    sides
        .filter(|(a, b)| (a[1] > y) != (b[1] > y))
        .map(|(a, b)| ((b[0] - a[0]) * (y - a[1]) / (b[1] - a[1]) + a[0], if b[1] > a[1] { 1 } else { -1 }))
        .collect()
}

/// Значок белым на картинке `w` × `h`. `from` — левый верхний угол рисунка, `view` — его сторона, единицы
pub fn draw(strokes: &[Stroke], [from, view]: [f32; 2], w: u32, h: u32) -> Picture {
    const TRIES: usize = 4;
    let (mut drawn, mut filled) = (Vec::new(), Vec::new());
    for s in strokes {
        let (list, width, round) = match *s {
            Stroke::Path(p, width) => (lines(p), width, false),
            Stroke::Round(p, width) => (lines(p), width, true),
            Stroke::Circle(x, y, r, width) => (vec![outline([x - r, y - r, 2.0 * r, 2.0 * r], r)], width, true),
            Stroke::Rect(area, r, width) => (vec![outline(area, r)], width, false),
        };
        if width > 0.0 {
            drawn.extend(list.iter().flat_map(|l| edges(l, width, round)));
        } else {
            filled.push(list);
        }
    }
    let mut out = Picture::new(w, h);
    // Меньшая сторона вмещает значок целиком, он — посередине
    let k = view / w.min(h).max(1) as f32;
    let shift = [w, h].map(|side| (side as f32 * k - view) / 2.0 - from);
    let tries = |v: u32, a: usize| -> [f32; TRIES] {
        std::array::from_fn(|n| (v as f32 + (n as f32 + 0.5) / TRIES as f32) * k - shift[a])
    };
    // К точке ближе всего несколько отрезков из сотни: остальные не спрашиваем
    let (mut row, mut near): (Vec<&Edge>, Vec<&Edge>) = (Vec::new(), Vec::new());
    for y in 0..h {
        let ys = tries(y, 1);
        row.clear();
        row.extend(drawn.iter().filter(|e: &&Edge| e.reach[1] <= ys[TRIES - 1] && e.reach[3] >= ys[0]));
        let sides = ys.map(|y| filled.iter().map(|list| cuts(list, y)).collect::<Vec<_>>());
        for x in 0..w {
            let xs = tries(x, 0);
            near.clear();
            near.extend(row.iter().filter(|e| e.reach[0] <= xs[TRIES - 1] && e.reach[2] >= xs[0]));
            let mut hits = 0;
            for (y, sides) in ys.into_iter().zip(&sides) {
                for x in xs {
                    let within = |cuts: &Vec<(f32, i32)>| cuts.iter().filter(|c| x < c.0).map(|c| c.1).sum::<i32>() != 0;
                    hits += usize::from(near.iter().any(|e| e.hit([x, y])) || sides.iter().any(within));
                }
            }
            out.set(x, y, [255, 255, 255, (hits * 255 / (TRIES * TRIES)) as u8]);
        }
    }
    out
}

/// Цветной значок: слои друг на друге, у каждого свой цвет
pub fn paint(layers: &[(&[Stroke], u32)], view: [f32; 2], w: u32, h: u32) -> Picture {
    let mut out = Picture::new(w, h);
    for &(strokes, color) in layers {
        let mask = draw(strokes, view, w, h);
        for (to, m) in out.pixels.as_chunks_mut::<4>().0.iter_mut().zip(mask.pixels.as_chunks::<4>().0) {
            let (a, was) = (f32::from(m[3]) / 255.0, f32::from(to[3]) / 255.0);
            let all = a + was * (1.0 - a);
            if a == 0.0 {
                continue;
            }
            for (k, v) in to[..3].iter_mut().enumerate() {
                let c = (color >> (16 - 8 * k) & 255) as f32;
                *v = ((c * a + f32::from(*v) * was * (1.0 - a)) / all).round() as u8;
            }
            to[3] = (all * 255.0).round() as u8;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_are_read_and_drawn() {
        // Квадрат, закрашенный и контуром
        let full = draw(&[Stroke::Path("M2 2h4v4H2z", 0.0)], [0.0, 8.0], 8, 8);
        let count = |p: &Picture| p.pixels.as_chunks::<4>().0.iter().map(|c| u32::from(c[3])).sum::<u32>() / 255;
        assert_eq!(count(&full), 16);
        // Углы острые: рамка толщиной 2 вокруг квадрата 4 × 4 — 36 − 4
        let ring = draw(&[Stroke::Path("M2 2h4v4H2z", 2.0)], [0.0, 8.0], 8, 8);
        assert_eq!(count(&ring), 32);
        // Круг радиуса 10 дугами и четырьмя кривыми
        let disc = draw(&[Stroke::Path("M22 12a10 10 0 0 1-20 0a10 10 0 0 1 20 0z", 0.0)], [0.0, 24.0], 48, 48);
        assert!((count(&disc) as f32 / 4.0 - 314.0).abs() < 4.0, "{}", count(&disc));
        // Слитные числа: «.6.4 1 1» — это 0,6 0,4 1 1
        let mut rest = ".6.4 1-2";
        let all: Vec<f32> = std::iter::from_fn(|| number(&mut rest)).collect();
        assert_eq!(all, [0.6, 0.4, 1.0, -2.0]);
    }
}
