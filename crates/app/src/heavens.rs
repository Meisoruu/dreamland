//! Облака над игроком: сетка вокруг камеры, следы игроков в них и время, которое они занимают.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use dreamland_client::session::Session;
use dreamland_core::config::CHUNK;
use dreamland_core::sky::cloud_color;
use dreamland_core::sky::cloud_grid::View;
use dreamland_core::sky::clouds::{CLOUD_THICK, CLOUD_Y, Pusher};
use dreamland_render::Clouds;
use glam::DVec3;

/// Игрок на этих высотах раздвигает облака
const BAND: std::ops::RangeInclusive<f64> = (CLOUD_Y - 4) as f64..=(CLOUD_Y + CLOUD_THICK + 3) as f64;
/// След в облаках: точка каждые столько секунд, живёт столько
const TRAIL_EVERY: f64 = 0.25;
const TRAIL: f64 = 3.0;

/// Клетка и число клеток по стороне: живые облака мельче простых
fn layout(live: bool, radius: i32) -> (i32, usize) {
    let side = radius * CHUNK as i32 * 2;
    let (least, most) = if live { (4, 64) } else { (8, 32) };
    let cell = (side + most - 1) / most;
    let cell = cell.max(least);
    (cell, ((side + cell - 1) / cell + 2).min(most) as usize)
}

/// Время на облака за кадр, мс
#[derive(Default)]
struct Spent {
    mean: f64,
    worst: f64,
    since: f64,
    shown: f64,
}

/// Облака одной игры. Саму сетку держит игра: сервер присылает ей постройки, даже если облака выключены
#[derive(Default)]
pub struct Heavens {
    live: bool,
    /// Клетка и число клеток по стороне; пусто — облака выключены
    layout: Option<(i32, usize)>,
    trails: HashMap<i64, Vec<[f64; 3]>>,
    /// Таблица плотности на видеокарте — последняя
    sent: bool,
    spent: Spent,
}

impl Heavens {
    /// Видеокарта потеряна
    pub fn forget(&mut self) {
        self.sent = false;
    }

    fn pushers(&mut self, s: &Session, t: f64) -> Vec<Pusher> {
        let up = f64::from(s.world.generator.offset);
        let mut out = Vec::new();
        let me = (s.id, s.player.pos);
        for (id, p) in std::iter::once(me).chain(s.remotes.list.iter().map(|(&id, r)| (id, r.pos))) {
            if !BAND.contains(&(p.y - up)) {
                continue;
            }
            out.push(Pusher { x: p.x, z: p.z, r: 3.0, s: 0.9 });
            let trail = self.trails.entry(id).or_default();
            if trail.last().is_none_or(|l| t - l[2] > TRAIL_EVERY || t < l[2]) {
                trail.push([p.x, p.z, t]);
            }
        }
        self.trails.retain(|_, trail| {
            trail.retain(|p| t >= p[2] && t - p[2] <= TRAIL);
            !trail.is_empty()
        });
        for [x, z, at] in self.trails.values().flatten() {
            out.push(Pusher { x: *x, z: *z, r: 2.5, s: 0.6 * (1.0 - (t - at) / TRAIL) });
        }
        out
    }

    /// Досчитать плотность: понемногу за кадр. `mode` — из настроек
    pub fn update(&mut self, s: &mut Session, mode: &str) {
        let start = Instant::now();
        self.live = mode == "live";
        let wanted = (mode != "off").then(|| layout(self.live, s.world.radius));
        if self.layout != wanted {
            self.layout = wanted;
            self.sent = false;
            if let Some((cell, n)) = wanted {
                s.cloud_grid.resize(cell, n);
            }
        }
        if wanted.is_none() {
            return;
        }
        let t = s.clock();
        let sky = s.season.sky(&s.weather);
        let pushers = if self.live { self.pushers(s, t) } else { Vec::new() };
        let eye = s.camera.at;
        let view = View { sky: &sky, cam_x: eye.x, cam_z: eye.z, pushers: &pushers, obstacles: self.live };
        let budget = Duration::from_micros(if self.live { 800 } else { 400 });
        // Прошлая пара снимков уже кончилась — догоняем втрое быстрее
        let mut more = |late| start.elapsed() < if late { budget * 3 } else { budget };
        if s.cloud_grid.step(&s.clouds, t, &view, &mut more) {
            self.sent = false;
        }
        let ms = start.elapsed().as_secs_f64() * 1e3;
        let spent = &mut self.spent;
        spent.mean += (ms - spent.mean) * 0.05;
        spent.worst = spent.worst.max(ms);
        if s.now - spent.since > 1.0 || s.now < spent.since {
            (spent.since, spent.shown, spent.worst) = (s.now, spent.worst, 0.0);
        }
    }

    /// Облака для видеокарты
    pub fn show<'a>(&mut self, s: &'a Session) -> Option<Clouds<'a>> {
        self.layout?;
        let (grid, t) = (&s.cloud_grid, s.clock());
        let [x, z] = grid.origin;
        let cover = s.clouds.weather.cover(&s.season.sky(&s.weather), t);
        Some(Clouds {
            cells: (!std::mem::replace(&mut self.sent, true)).then_some(&grid.rg[..]),
            n: grid.n,
            cell: grid.cell,
            corner: DVec3::new(x, f64::from(s.world.generator.offset), z),
            color: cloud_color(s.time / s.day_length, cover),
            alpha: grid.alpha(t),
        })
    }

    /// Строка отладочного экрана
    pub fn about(&self) -> String {
        let Some((_, n)) = self.layout else { return "облака: выкл".into() };
        let kind = if self.live { "живые" } else { "простые" };
        let spent = &self.spent;
        format!("облака: {kind}, {} клеток · в среднем {:.2} мс, худший {:.2} мс", n * n, spent.mean, spent.shown)
    }
}

#[cfg(test)]
mod tests {
    use super::layout;

    #[test]
    fn grid_covers_what_is_seen() {
        assert_eq!((layout(true, 7), layout(true, 12), layout(true, 3)), ((4, 58), (6, 64), (4, 26)));
        assert_eq!((layout(false, 7), layout(false, 12)), ((8, 30), (12, 32)));
        for (radius, live) in (3..=12).flat_map(|r| [(r, true), (r, false)]) {
            let (cell, n) = layout(live, radius);
            assert!(cell as usize * n >= radius as usize * 32, "{radius} {live}");
        }
    }
}
