//! Сетка облаков вокруг камеры: плотность в клетках считается 10 раз в секунду времени мира, понемногу за кадр игры;
//! между двумя такими снимками облака плавно переливает шейдер. Постройку убрали — облака вернутся за секунды.

use std::collections::{BTreeMap, HashSet};

use super::clouds::{CloudField, Frame, OBST_CELL, OBST_FULL, Pusher, Sky};
use crate::config::CHUNK;
use crate::math::{clamp, exp, round};

/// Времени мира между снимками, с
pub const KEYFRAME: f64 = 0.1;
/// Карта построек сглаживается: 95% — за 3,6 с
const OBST_TAU: f64 = 1.2;
const PER_CHUNK: i32 = CHUNK as i32 / OBST_CELL;

#[derive(Clone, Copy, Debug)]
struct Obstacle {
    target: f64,
    value: f64,
}

/// Откуда смотрят и что мешает облакам
#[derive(Clone, Copy, Debug)]
pub struct View<'a> {
    pub sky: &'a Sky,
    pub cam_x: f64,
    pub cam_z: f64,
    pub pushers: &'a [Pusher],
    /// Учитывать постройки
    pub obstacles: bool,
}

pub struct CloudGrid {
    pub cell: f64,
    pub n: usize,
    obst: BTreeMap<(i32, i32), Obstacle>,
    eased: Option<f64>,
    /// Снимки «был» и «будет» — в сетке второго — и тот, что считается
    a: Vec<f32>,
    b: Vec<f32>,
    c: Vec<f32>,
    raw: Vec<f32>,
    tmp: Vec<f32>,
    /// Размытая карта построек для считаемого снимка
    blocked: Vec<f32>,
    /// Для текстуры: «был» и «будет» каждой клетки
    pub rg: Vec<u8>,
    ta: f64,
    tb: f64,
    tc: f64,
    /// Угол сетки
    pub origin: [f64; 2],
    next: [f64; 2],
    row: Option<usize>,
    ready: bool,
    frame: Frame,
    pushers: Vec<Pusher>,
    walls: bool,
}

/// Плотность построек в точке мира; за сеткой — 0
fn wall_at(blocked: &[f32], n: usize, cell: f64, origin: [f64; 2], x: f64, z: f64) -> f64 {
    let (fx, fz) = ((x - origin[0]) / cell - 0.5, (z - origin[1]) / cell - 0.5);
    let (i, j) = (fx.floor(), fz.floor());
    let last = n as f64 - 1.0;
    if i < 0.0 || j < 0.0 || i >= last || j >= last {
        return 0.0;
    }
    let (u, v, k) = (fx - i, fz - j, j as usize * n + i as usize);
    let at = |k: usize| f64::from(blocked[k]);
    (at(k) * (1.0 - u) + at(k + 1) * u) * (1.0 - v) + (at(k + n) * (1.0 - u) + at(k + n + 1) * u) * v
}

impl CloudGrid {
    /// cell — размер клетки, блоков; n — клеток по стороне
    pub fn new(cell: i32, n: usize) -> Self {
        let zero = || vec![0.0; n * n];
        Self {
            cell: f64::from(cell),
            n,
            obst: BTreeMap::new(),
            eased: None,
            a: zero(),
            b: zero(),
            c: zero(),
            raw: zero(),
            tmp: zero(),
            blocked: zero(),
            rg: vec![0; n * n * 2],
            ta: 0.0,
            tb: 0.0,
            tc: 0.0,
            origin: [0.0; 2],
            next: [0.0; 2],
            row: None,
            ready: false,
            frame: Frame::default(),
            pushers: Vec::new(),
            walls: false,
        }
    }

    /// Другая сетка (настройки графики); карта построек остаётся
    pub fn resize(&mut self, cell: i32, n: usize) {
        let (obst, eased) = (std::mem::take(&mut self.obst), self.eased);
        *self = Self { obst, eased, ..Self::new(cell, n) };
    }

    /// Все постройки чанка: [клетка x, клетка z, сколько блоков]. То, что уже стоит, — сразу, без перехода
    pub fn set_chunk(&mut self, cx: i32, cz: i32, list: &[[i32; 3]]) {
        let mut seen = HashSet::new();
        for &[x, z, n] in list {
            seen.insert((x, z));
            let v = f64::from(n).min(OBST_FULL);
            self.obst.entry((x, z)).or_insert(Obstacle { target: v, value: v }).target = v;
        }
        for x in cx * PER_CHUNK..(cx + 1) * PER_CHUNK {
            for z in cz * PER_CHUNK..(cz + 1) * PER_CHUNK {
                if let Some(o) = self.obst.get_mut(&(x, z)).filter(|_| !seen.contains(&(x, z))) {
                    o.target = 0.0;
                }
            }
        }
    }

    /// Изменения построек — с плавным переходом
    pub fn update(&mut self, list: &[[i32; 3]]) {
        for &[x, z, n] in list {
            let v = f64::from(n).min(OBST_FULL);
            if let Some(o) = self.obst.get_mut(&(x, z)) {
                o.target = v;
            } else if v > 0.0 {
                self.obst.insert((x, z), Obstacle { target: v, value: 0.0 });
            }
        }
    }

    fn ease(&mut self, t: f64) {
        let dt = self.eased.map_or(0.0, |e| clamp(t - e, 0.0, 5.0));
        self.eased = Some(t);
        let k = 1.0 - exp(-dt / OBST_TAU);
        self.obst.retain(|_, o| {
            o.value += (o.target - o.value) * k;
            o.target != 0.0 || o.value >= 0.05
        });
    }

    fn build_walls(&mut self) {
        let n = self.n;
        self.blocked.fill(0.0);
        for (&(x, z), o) in &self.obst {
            if o.value < 0.05 {
                continue;
            }
            let middle = |v: i32| f64::from(v * OBST_CELL + OBST_CELL / 2);
            let i = ((middle(x) - self.next[0]) / self.cell).floor();
            let j = ((middle(z) - self.next[1]) / self.cell).floor();
            if i < 0.0 || j < 0.0 || i >= n as f64 || j >= n as f64 {
                continue;
            }
            let v = &mut self.blocked[j as usize * n + i as usize];
            *v = (f64::from(*v) + o.value / OBST_FULL) as f32;
        }
        self.blocked.iter_mut().for_each(|v| *v = v.min(1.0));
        self.raw.copy_from_slice(&self.blocked);
        // Мягкий край на клетку вокруг: сначала по строкам, потом по столбцам
        let soft = |list: &[f32], k: usize, step: usize, i: usize| {
            let at = |k: usize| f64::from(list[k]);
            let before = if i > 0 { at(k - step) } else { 0.0 };
            let after = if i < n - 1 { at(k + step) } else { 0.0 };
            ((at(k) * 2.0 + before + after) / 4.0) as f32
        };
        for k in 0..n * n {
            self.tmp[k] = soft(&self.blocked, k, 1, k % n);
        }
        for k in 0..n * n {
            self.blocked[k] = soft(&self.tmp, k, n, k / n);
        }
        // Сама постройка остаётся полной, не размазывается
        for (v, &raw) in self.blocked.iter_mut().zip(&self.raw) {
            *v = raw.max(*v * 2.0).min(1.0);
        }
    }

    fn start(&mut self, field: &CloudField, t: f64, view: &View<'_>) {
        let half = (self.n >> 1) as f64;
        // Сетка сдвигается целыми клетками: иначе облака плыли бы вместе с камерой
        self.next = [view.cam_x, view.cam_z].map(|v| ((v / self.cell).floor() - half) * self.cell);
        self.tc = t;
        self.frame = field.frame(view.sky, t);
        self.pushers.clear();
        self.pushers.extend_from_slice(view.pushers);
        self.walls = view.obstacles;
        if self.walls {
            self.ease(t);
            self.build_walls();
        }
        self.row = Some(0);
    }

    /// Считать строки, пока more() не скажет, что время вышло. true — снимок готов
    fn rows(&mut self, field: &CloudField, more: &mut dyn FnMut() -> bool) -> bool {
        let (n, cell, origin) = (self.n, self.cell, self.next);
        let blocked = &self.blocked;
        let wall = |x: f64, z: f64| wall_at(blocked, n, cell, origin, x, z);
        let walls = self.walls && !self.obst.is_empty();
        for j in self.row.unwrap_or(n)..n {
            let z = origin[1] + (j as f64 + 0.5) * cell;
            for (i, out) in self.c[j * n..(j + 1) * n].iter_mut().enumerate() {
                let x = origin[0] + (i as f64 + 0.5) * cell;
                let d = field.density(x, z, &self.frame, walls.then_some(wall), &self.pushers);
                *out = if d < 0.08 { 0.0 } else { ((d - 0.08) / 0.92) as f32 }; // тонкие плёнки не рисуем
            }
            self.row = Some(j + 1);
            if !more() {
                return false;
            }
        }
        true
    }

    /// Снимок готов: «был» ← «будет» (сдвинутый в новую сетку), «будет» ← готовый
    fn rotate(&mut self) {
        let n = self.n as i32;
        let shift = |k: usize| round((self.next[k] - self.origin[k]) / self.cell) as i32;
        let (di, dj) = (shift(0), shift(1));
        for j in 0..n {
            for i in 0..n {
                let (si, sj, k) = (i + di, j + dj, (j * n + i) as usize);
                let inside = (0..n).contains(&si) && (0..n).contains(&sj);
                self.a[k] = if inside { self.b[(sj * n + si) as usize] } else { self.c[k] };
            }
        }
        self.b.copy_from_slice(&self.c);
        self.origin = self.next;
        (self.ta, self.tb) = (self.tb, self.tc);
        let byte = |v: f32| round(f64::from(v) * 255.0) as u8;
        for (k, out) in self.rg.as_chunks_mut::<2>().0.iter_mut().enumerate() {
            out.copy_from_slice(&[byte(self.a[k]), byte(self.b[k])]);
        }
    }

    /// Каждый кадр игры. t — время мира; more(догоняем) — можно ли считать дальше в этом кадре.
    /// true — пара снимков обновилась, текстуру пора переписать
    pub fn step(&mut self, field: &CloudField, t: f64, view: &View<'_>, more: &mut dyn FnMut(bool) -> bool) -> bool {
        if !self.ready {
            // При входе в мир — два снимка сразу
            self.start(field, t, view);
            self.rows(field, &mut || true);
            self.origin = self.next;
            self.b.copy_from_slice(&self.c);
            self.tb = t;
            self.start(field, t + KEYFRAME, view);
            self.rows(field, &mut || true);
            self.rotate();
            self.ready = true;
            self.row = None;
            return true;
        }
        if self.row.is_none() {
            // Время мира прыгнуло — догоняем, а не ползём через пропуск
            let from = if t > self.tb + 1.0 { t } else { self.tb };
            self.start(field, from + KEYFRAME, view);
        }
        let late = t >= self.tb;
        if !self.rows(field, &mut || more(late)) || t < self.tb {
            return false;
        }
        self.rotate();
        self.row = None;
        true
    }

    /// Доля перехода от «был» к «будет» в момент t
    pub fn alpha(&self, t: f64) -> f64 {
        let span = self.tb - self.ta;
        if span > 0.0 { clamp((t - self.ta) / span, 0.0, 1.0) } else { 1.0 }
    }

    /// Снимки «был» и «будет»
    pub fn layers(&self) -> (&[f32], &[f32]) {
        (&self.a, &self.b)
    }
}
