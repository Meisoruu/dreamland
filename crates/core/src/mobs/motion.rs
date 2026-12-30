//! Плавное движение существ между снимками сервера. Снимки приходят неровно, поэтому каждый подписан временем
//! сервера, а игра показывает мир с небольшой постоянной задержкой: скорость на экране — та же, что на сервере.

use std::collections::VecDeque;

use super::enemies::rules::GRAVITY;
use crate::blocks::shapes::{Aabb, Blocks, for_each_box};
use crate::blocks::tables;
use crate::math::{Point, clamp, exp, floor, hypot};

/// Снимок опоздал — столько секунд существо идёт дальше с той же скоростью
const AHEAD: f64 = 0.12;
/// Дольше без движения — стояло, а не «сервер двигает его через снимок»
const REST: f64 = 0.6;
/// Глубже пол под погибшим не ищем: раньше, чем он туда упадёт, тело исчезнет
const DEEP: i32 = 48;

/// Время показа: чуть позади сервера, ровно на столько, чтобы следующий снимок обычно успевал прийти
#[derive(Clone, Debug)]
pub struct Playback {
    /// Время окна игры, с
    now: f64,
    /// Какой момент сервера показываем
    pub at: Option<f64>,
    /// Время сервера − время окна у самых быстрых снимков
    base: f64,
    last: Option<f64>,
    /// Обычный промежуток между снимками и насколько они обычно опаздывают
    gap: f64,
    late: f64,
}

impl Default for Playback {
    fn default() -> Self {
        Self { now: 0.0, at: None, base: 0.0, last: None, gap: 0.06, late: 0.01 }
    }
}

impl Playback {
    pub fn delay(&self) -> f64 {
        clamp(self.gap * 1.1 + self.late * 2.0, 0.05, 0.35)
    }

    /// Снимок с отметкой времени t
    pub fn receive(&mut self, t: f64) {
        let d = t - self.now;
        match self.last {
            Some(last) if t >= last && (d - self.base).abs() <= 1.0 => {
                let gap = t - last;
                if gap > 0.005 && gap < 0.4 {
                    self.gap += (gap - self.gap) * 0.1;
                }
                self.base = (self.base - gap * 0.02).max(d);
                self.late += ((self.base - d).min(0.15) - self.late) * 0.1;
            }
            // Первый снимок или другой мир
            _ => {
                self.base = d;
                self.at = Some(t - self.delay());
            }
        }
        self.last = Some(t);
    }

    pub fn step(&mut self, dt: f64) {
        self.now += dt;
        let delay = self.delay();
        let Some(at) = &mut self.at else { return };
        let err = self.now + self.base - delay - *at;
        // Расхождение убираем незаметно: чуть быстрее или медленнее; большое — сразу
        *at += if err.abs() > 0.4 { err } else { dt * (1.0 + clamp(err * 1.5, -0.12, 0.12)) };
    }
}

#[derive(Clone, Copy, Debug)]
struct Spot {
    t: f64,
    p: Point,
    rest: bool,
}

/// Путь одного существа
#[derive(Clone, Debug, Default)]
pub struct Track {
    list: VecDeque<Spot>,
    /// Поправка, чтобы новый снимок не сдвинул уже показанное рывком; гаснет
    off: Point,
    /// Далёких сервер двигает раз в 0,4 с: их показываем ещё чуть позже, зато ровно
    lag: f64,
    want: f64,
}

impl Track {
    /// at — момент, который сейчас на экране
    pub fn push(&mut self, t: f64, p: Point, at: f64) {
        let at = at - self.lag;
        if let Some(last) = self.list.back()
            && hypot(&[p.x - last.p.x, p.y - last.p.y, p.z - last.p.z]) > 6.0
        {
            // Перенесли
            self.list.clear();
            self.off = Point::default();
        }
        let Some(&last) = self.list.back() else {
            self.list.push_back(Spot { t, p, rest: false });
            return;
        };
        let shown = self.sample(at);
        if last.p == p {
            // Стоит. Далёких сервер двигает не каждый снимок: ждём REST, прежде чем считать, что остановилось
            if t - last.t <= REST && !last.rest {
                return;
            }
            self.add(Spot { t, p, rest: true });
        } else {
            let step = t - last.t;
            if !last.rest {
                self.want = if step > 0.2 { step } else { 0.0 };
            }
            self.add(Spot { t, p, rest: false });
        }
        let now = self.sample(at);
        self.off.x += shown.x - now.x;
        self.off.y += shown.y - now.y;
        self.off.z += shown.z - now.z;
    }

    fn add(&mut self, s: Spot) {
        let n = self.list.len();
        if s.rest && self.list[n - 1].rest && n > 1 && self.list[n - 2].rest {
            self.list[n - 1].t = s.t;
        } else {
            self.list.push_back(s);
        }
        if self.list.len() > 12 {
            self.list.pop_front();
        }
    }

    fn sample(&mut self, at: f64) -> Point {
        while self.list.len() > 2 && self.list[1].t <= at {
            self.list.pop_front();
        }
        let Some(&a) = self.list.front() else { return Point::default() };
        let b = self.list.get(1).copied().unwrap_or(a);
        let span = b.t - a.t;
        let k = if span > 0.0 { clamp((at - a.t) / span, 0.0, 1.0 + AHEAD / span) } else { 1.0 };
        // Дальше последнего снимка — только вперёд по земле: вниз продолжать нельзя, провалится под пол
        let mix = |a: f64, b: f64, k: f64| a + (b - a) * k;
        Point::new(mix(a.p.x, b.p.x, k), mix(a.p.y, b.p.y, k.min(1.0)), mix(a.p.z, b.p.z, k))
    }

    /// Где существо в момент at
    pub fn read(&mut self, at: f64, dt: f64) -> Point {
        self.lag += clamp(self.want - self.lag, -dt * 0.3, dt * 0.3);
        let p = self.sample(at - self.lag);
        let f = exp(-dt * 12.0);
        self.off.x *= f;
        self.off.y *= f;
        self.off.z *= f;
        Point::new(p.x + self.off.x, p.y + self.off.y, p.z + self.off.z)
    }
}

/// Тело погибшего: остаётся там, где его убили. Убитое в воздухе падает прямо вниз
#[derive(Clone, Copy, Debug, Default)]
pub struct Corpse {
    speed: f64,
}

impl Corpse {
    /// `r` — половина ширины тела
    pub fn settle(&mut self, w: &(impl Blocks + ?Sized), p: &mut Point, r: f64, dt: f64) {
        if tables().liquid[w.at(p.x, p.y + 0.2, p.z) as usize] != 0 {
            self.speed = 0.0; // в воде держится там же
            return;
        }
        // Убит, пока поднимался на ступеньку: тело не остаётся внутри неё
        let mut top = p.y;
        for y in [floor(p.y), floor(p.y) - 1] {
            touched(w, p, 0.0, y, |b| top = if b[1] <= p.y && b[4] > top { b[4] } else { top });
        }
        if top > p.y {
            (p.y, self.speed) = ((p.y + 4.0 * dt).min(top), 0.0);
            return;
        }
        let mut under = f64::NEG_INFINITY;
        for y in (floor(p.y) - DEEP..=floor(p.y)).rev() {
            touched(w, p, r, y, |b| under = if b[4] <= p.y + 1e-6 { under.max(b[4]) } else { under });
            if under > f64::NEG_INFINITY {
                break;
            }
        }
        self.speed += GRAVITY * dt;
        p.y = (p.y - self.speed * dt).max(under);
        if p.y == under {
            self.speed = 0.0;
        }
    }
}

/// Коробки слоя `y`, над которыми есть хоть часть тела
fn touched(w: &(impl Blocks + ?Sized), p: &Point, r: f64, y: i32, mut f: impl FnMut(Aabb)) {
    for z in floor(p.z - r)..=floor(p.z + r) {
        for x in floor(p.x - r)..=floor(p.x + r) {
            for_each_box(w.get(x, y, z), x, y, z, |b| {
                if b[0] <= p.x + r && b[3] >= p.x - r && b[2] <= p.z + r && b[5] >= p.z - r {
                    f(b);
                }
            });
        }
    }
}
