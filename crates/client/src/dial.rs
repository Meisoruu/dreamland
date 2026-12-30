//! Мини-карта на экране: круг в золотом ободе, стрелка игрока, стороны света, метки существ, игроков и мест смерти;
//! на табличках — биом, время и место. Что нарисовать внутри, считает [`crate::minimap`].

use std::f32::consts::TAU;

use dreamland_art::shelf::Picture;
use dreamland_art::vector::{self, Stroke};
use dreamland_core::math::{Point, floor};
use dreamland_core::mobs::enemies::State as FoeState;
use dreamland_core::world::biomes::BIOMES;

use crate::minimap::{Minimap, clock_text, project};
use crate::session::Session;
use crate::ui::{Area, Color, Font, Look, Shadow, To, Ui, font, rgb, rgba};

/// Блоков: дальше и выше существ на карте нет
const MOB_RANGE: f64 = 40.0;
const MOB_HIGH: f64 = 10.0;
const DARK: Color = rgb(0x14_231e);
const DROP: &[Shadow] = &[(1.0, 1.0, DARK, 0.0)];
/// Обводка букв
const AROUND: &[Shadow] = &[
    (1.6, 0.0, DARK, 0.0),
    (1.39, 0.8, DARK, 0.0),
    (0.8, 1.39, DARK, 0.0),
    (0.0, 1.6, DARK, 0.0),
    (-0.8, 1.39, DARK, 0.0),
    (-1.39, 0.8, DARK, 0.0),
    (-1.6, 0.0, DARK, 0.0),
    (-1.39, -0.8, DARK, 0.0),
    (-0.8, -1.39, DARK, 0.0),
    (0.0, -1.6, DARK, 0.0),
    (0.8, -1.39, DARK, 0.0),
    (1.39, -0.8, DARK, 0.0),
];
/// Череп места смерти: 16 × 16
pub const SKULL: &str =
    "M8 1C4.4 1 2 3.4 2 6.6c0 2 .9 3.4 2.3 4.3V13c0 .6.4 1 1 1h5.4c.6 0 1-.4 1-1v-2.1C13.1 10 14 8.6 14 6.6 14 3.4 11.6 1 8 1Z";
const ARROW: &str = "M0 -8.5L6.2 6.8L0 3.4L-6.2 6.8Z";
const ARROW_LIT: &str = "M0 -8.5L6.2 6.8L0 3.4Z";
/// Золото обода по кругу от верхнего левого края
const GOLD: [(f32, u32); 7] = [
    (0.0, 0xff_f0bd),
    (0.12, 0xe2_b562),
    (0.3, 0x9a_7238),
    (0.48, 0x6d_4f29),
    (0.64, 0xa4_7a3d),
    (0.84, 0xdc_ae5d),
    (1.0, 0xff_f0bd),
];

/// Цвет поверх цвета, прозрачность не умножена
fn over(under: [f32; 4], color: [f32; 3], a: f32) -> [f32; 4] {
    let all = a + under[3] * (1.0 - a);
    if all <= 0.0 {
        return [0.0; 4];
    }
    let mix = |k: usize| (color[k] * a + under[k] * under[3] * (1.0 - a)) / all;
    [mix(0), mix(1), mix(2), all]
}

fn picture(w: u32, h: u32, at: impl Fn(f32, f32) -> [f32; 4]) -> Picture {
    let mut out = Picture::new(w, h);
    for (x, y) in (0..h).flat_map(|y| (0..w).map(move |x| (x, y))) {
        let c = at(x as f32 + 0.5 - w as f32 / 2.0, y as f32 + 0.5 - h as f32 / 2.0);
        out.set(x, y, [c[0], c[1], c[2], c[3] * 255.0].map(|v| v.round() as u8));
    }
    out
}

fn parts(c: u32) -> [f32; 3] {
    [16, 8, 0].map(|s| (c >> s & 255) as f32)
}

/// Затемнение к краю под метками
fn rim(w: u32, h: u32) -> Picture {
    picture(w, h, |x, y| {
        let r = x.hypot(y) / (w as f32 / 2.0);
        let k = if r > 1.0 { 0.0 } else { ((r - 0.68) / 0.32).clamp(0.0, 1.0) };
        [8.0, 16.0, 13.0, k * 0.62]
    })
}

/// Обод: золото, тёмная кромка изнутри и тень внутрь. `side` — сторона картинки в точках интерфейса
fn ring(w: u32, h: u32, side: f32, thick: f32) -> Picture {
    let k = w as f32 / side;
    let big = (side / 2.0 - 2.0) * k;
    let small = big - thick * k;
    picture(w, h, |x, y| {
        let r = x.hypot(y);
        let within = |edge: f32| (edge - r + 0.5).clamp(0.0, 1.0);
        let dark = parts(0x14_231e);
        // Тень внутрь на 2 вниз с размытием 7
        let far = (x.hypot(y - 2.0 * k) - small) / (3.5 * k);
        let shade = 0.75 / (1.0 + (-1.7 * far).exp());
        let mut c = over([0.0; 4], [5.0, 12.0, 10.0], within(small) * shade);
        c = over(c, dark, within(small + 1.5 * k) * (1.0 - within(small)));
        let t = ((x.atan2(-y) / TAU) + 0.125).rem_euclid(1.0);
        let n = GOLD.iter().rposition(|g| g.0 <= t).unwrap_or(0).min(GOLD.len() - 2);
        let ((a, from), (b, to)) = (GOLD[n], GOLD[n + 1]);
        let (from, to, m) = (parts(from), parts(to), (t - a) / (b - a));
        over(c, std::array::from_fn(|i| from[i] + (to[i] - from[i]) * m), within(big) * (1.0 - within(small)))
    })
}

fn plaque(ui: &mut Ui, area: Area, radius: f32) {
    let [x, y, w, h] = area;
    ui.rect([x, y + 2.0, w, h], &Look::fill(rgba(0x09_1210, 0.5)).round(radius));
    ui.rect(area, &Look::shade(rgb(0x35_574c), rgb(0x1f_3630)).turn(180.0).edge(2.0, DARK).round(radius));
    ui.outline([x + 3.0, y + 3.0, w - 6.0, h - 6.0], 1.0, rgba(0xef_c77b, 0.5), radius - 3.0);
}

#[derive(Debug, Default)]
pub struct Dial {
    map: Minimap,
    /// Какой по счёту рисунок уже отдан интерфейсу
    given: u32,
    biome: Option<([i32; 2], &'static str)>,
}

impl Dial {
    /// `mode` — «north» или «rotate»; `zoom` — номер масштаба
    pub fn draw(&mut self, ui: &mut Ui, s: &Session, mode: &str, zoom: usize) {
        let Point { x, y, z } = s.player.pos;
        self.map.update(&s.world, [x, y, z], zoom, ui.dt);
        let small = ui.size[0] <= 760.0 || ui.size[1] <= 520.0;
        let (side, thick, words) = if small { (116.0, 5.0, 12.0) } else { (176.0, 7.0, 14.0) };
        let left = ui.size[0] - 16.0 - side;
        let u = side / 176.0;
        let covered = self.map.covered;

        // Круг карты, под ним — тень
        let title = Font { line: 1.2, ..font(words, 700, rgb(0xff_df9a), DROP) };
        let cell = [floor(x), floor(z)];
        let biome = match self.biome {
            Some((at, name)) if at == cell => name,
            _ => BIOMES[s.world.generator.column(cell[0], cell[1]).biome as usize].name,
        };
        self.biome = Some((cell, biome));
        let name = if covered { "Подземелье" } else { biome };
        let (least, sides) = if small { (84.0, 8.0) } else { (112.0, 12.0) };
        // Не влезает в ширину круга — вторая строка
        let long = ui.measure(name, &title, None)[0] > side - 2.0 * sides - 4.5;
        let halves = name.split_once(' ').filter(|_| long);
        let lines = if halves.is_some() { 2.0 } else { 1.0 };
        let high = title.size * 1.2 * lines + if small { 5.0 } else { 7.0 } + 4.0;
        let top = 10.0 + high - 7.0;
        let r = side / 2.0;
        let round = |k: f32| [left + r - k, top + r - k, 2.0 * k, 2.0 * k];
        ui.shadow([left, top, side, side], [0.0, 5.0], 14.0, rgba(0x05_0c0a, 0.5), r);
        let turn = if mode == "rotate" { s.player.yaw } else { 0.0 };
        let range = f64::from(self.map.range(zoom));
        let n = self.map.size;
        if n > 0 {
            let map = &self.map;
            let paper = || Picture { width: n as u32, height: n as u32, pixels: map.pixels.clone() };
            if let Some(spot) = ui.stored("карта", [n as u32; 2], |_, _| paper()) {
                if self.given != map.drawn {
                    self.given = map.drawn;
                    ui.restore(spot, &paper());
                }
                let from = [x - f64::from(map.corner[0]) - range, z - f64::from(map.corner[1]) - range];
                let part = [from[0] as f32, from[1] as f32, 2.0 * range as f32, 2.0 * range as f32];
                // Неизведанное — тёмный лесной камень
                let under = rgb(if covered { 0x10_1614 } else { 0x1c_2f29 });
                ui.porthole(spot, part, round(r), turn.to_degrees() as f32, under);
            }
        }
        // Ночью карта темнеет вместе с миром, но остаётся читаемой
        let phase = s.time / s.day_length;
        let light = (0.5 + (phase * std::f64::consts::TAU).sin() * 2.5).clamp(0.0, 1.0);
        let night = if covered { 0.0 } else { (1.0 - light) * 0.42 };
        if night > 0.01 {
            ui.circle(round(r), &Look::fill(rgba(0x0d_1634, night as f32)).round(r));
        }
        let scale = ui.scale;
        let px = |v: f32| (v * scale).round().max(1.0) as u32;
        let (inner, outer) = (px(side), px(side + 4.0));
        if let Some(spot) = ui.stored("карта, край", [inner; 2], rim) {
            ui.turned(spot, round(r), 0.0, None);
        }

        // Метки
        let place = |p: Point| project(p.x - x, p.z - z, range, turn);
        let mut dot = |p: Point, color: u32, size: f32, far: bool| {
            let ([mx, my], edge) = place(p);
            if edge && !far {
                return;
            }
            let size = size * u * if edge { 0.75 } else { 1.0 } + 0.8 * u;
            let area = [left + r + mx as f32 * r - size, top + r + my as f32 * r - size, 2.0 * size, 2.0 * size];
            ui.circle(area, &Look::fill(rgb(color)).edge(0.8 * u, rgb(0x10_1b17)).round(size));
        };
        let near = |p: Point| (p.x - x).hypot(p.z - z) < MOB_RANGE && (p.y - y).abs() < MOB_HIGH;
        for b in s.herd.list.values().filter(|b| near(b.at)) {
            dot(b.at, 0xf5_f1e2, 2.4, false);
        }
        for f in s.foes.list.values().filter(|f| f.hp > 0 && f.state != FoeState::Bones && near(f.at)) {
            dot(f.at, 0xe8_483c, 3.0, false);
        }
        for p in s.remotes.list.values() {
            dot(p.pos, 0x59_c8ff, 3.6, true);
        }
        // Далёкое место смерти — у обода, в той стороне, куда идти
        for g in &s.graves {
            let ([mx, my], edge) = place(g.at);
            let (k, far) = if edge { (0.95 * u, 0.93) } else { (1.1 * u, 1.0) };
            let at = [mx, my].map(|v| v as f32 * r * far);
            let area = [left + r + at[0] - 10.0 * k, top + r + at[1] - 9.5 * k, 20.0 * k, 20.0 * k];
            let layers: [(&[Stroke], u32); 3] = [
                (&[Stroke::Round(SKULL, 3.6)], 0x3a_160c),
                (&[Stroke::Path(SKULL, 0.0)], 0xff_b14a),
                (&[Stroke::Circle(5.7, 7.0, 1.6, 0.0), Stroke::Circle(10.3, 7.0, 1.6, 0.0)], 0x3a_160c),
            ];
            if let Some(spot) =
                ui.stored("череп на карте", [px(20.0 * k); 2], |w, h| vector::paint(&layers, [-2.0, 20.0], w, h))
            {
                ui.turned(spot, area, 0.0, None);
            }
        }

        // Стороны света у обода
        let (sin, cos) = (turn.sin() as f32, turn.cos() as f32);
        for (name, dx, dz) in [("С", 0.0, -1.0), ("В", 1.0, 0.0), ("Ю", 0.0, 1.0), ("З", -1.0, 0.0)] {
            let far = r - 23.0 * u;
            let at = [left + r + (dx * cos - dz * sin) * far, top + r + (dx * sin + dz * cos) * far - 0.85 * u];
            let color = if name == "С" { 0xff_cf70 } else { 0xf6_ecd2 };
            ui.label([at[0] - 20.0, at[1] - 20.0, 40.0, 40.0], name, &font(13.0 * u, 800, rgb(color), AROUND), To::Middle);
        }
        let layers: [(&[Stroke], u32); 3] = [
            (&[Stroke::Path(ARROW, 3.0)], 0x14_231e),
            (&[Stroke::Path(ARROW, 0.0)], 0xff_f6dc),
            (&[Stroke::Path(ARROW_LIT, 0.0)], 0xef_c05f),
        ];
        let arrow = 24.0 * u;
        if let Some(spot) =
            ui.stored("стрелка на карте", [px(arrow); 2], |w, h| vector::paint(&layers, [-12.0, 24.0], w, h))
        {
            ui.turned(spot, round(arrow / 2.0), (turn - s.player.yaw).to_degrees() as f32, None);
        }
        // Табличка с названием — над тёмной кромкой, но под ободом
        ui.circle(round(r + 2.0), &Look::fill(rgba(0, 0.0)).edge(2.5, DARK).round(r + 2.0));
        let board = |ui: &mut Ui, y: f32, h: f32, least: f32, radius: f32, pad: [f32; 2], up: f32, text: &str, f: &Font| {
            let [tw, th] = ui.measure(text, f, None);
            let w = (tw + pad[0] + pad[1] + 4.0).max(least);
            let area = [left + r - w / 2.0, y, w, h];
            plaque(ui, area, radius);
            let free = w - 4.0 - pad[0] - pad[1] - tw;
            ui.text([area[0] + 2.0 + pad[0] + free / 2.0, y + (h - th) / 2.0 - up], text, f);
            area
        };
        if let Some((first, second)) = halves {
            let wide = [first, second].map(|t| ui.measure(t, &title, None)[0]);
            plaque(ui, [left, 10.0, side, high], 8.0);
            let y = 10.0 + if small { 4.0 } else { 5.0 };
            ui.text([left + (side - wide[0]) / 2.0, y], first, &title);
            ui.text([left + (side - wide[1]) / 2.0, y + title.size * 1.2], second, &title);
        } else {
            board(ui, 10.0, high, least, 8.0, [sides; 2], 0.5, name, &title);
        }
        if let Some(spot) = ui.stored("карта, обод", [outer; 2], |w, h| ring(w, h, side + 4.0, thick)) {
            ui.turned(spot, round(r + 2.0), 0.0, None);
        }

        let mut at = top + side - if small { 8.0 } else { 10.0 };
        let f = Font { color: rgb(0xff_f4d8), ..title };
        let high = f.size * 1.2 + 9.0;
        let area = board(ui, at, high, 0.0, 8.0, [25.0, 10.0], 0.5, &clock_text(s.time, s.day_length), &f);
        at += high + 3.0;
        let f = Font { line: 1.3, size: if small { 11.0 } else { 12.0 }, ..f };
        let text = format!("{}  {}  ↕{}", cell[0], cell[1], floor(y - f64::from(s.world.generator.offset)));
        board(ui, at, f.size * 1.3 + 8.0, 0.0, 6.0, [9.0; 2], 0.0, &text, &f);
        // Солнце или месяц
        let lamp = [area[0] + 10.0, area[1] + (area[3] - 11.0) / 2.0, 11.0, 11.0];
        if phase < 0.5 {
            ui.circle([lamp[0] - 2.0, lamp[1] - 2.0, 15.0, 15.0], &Look::fill(rgba(0xff_d35c, 0.32)).round(7.5));
            ui.circle(lamp, &Look::fill(rgb(0xff_d35c)).round(5.5));
        } else if let Some(spot) = ui.stored("месяц", [px(11.0); 2], |w, h| {
            let r = w as f32 / 2.0;
            let k = r / 5.5;
            picture(w, h, |x, y| {
                let within = |d: f32| (r - d + 0.5).clamp(0.0, 1.0);
                [223.0, 233.0, 255.0, within(x.hypot(y)) * (1.0 - within((x - 4.0 * k).hypot(y + 2.0 * k)))]
            })
        }) {
            ui.turned(spot, lamp, 0.0, None);
        }
    }
}
