//! Экран игры поверх мира: прицел, панель, сердца, жажда, чат, подсказки. Размеры и цвета — из прежнего `style.css`.

use dreamland_art::paper::Quad;
use dreamland_art::shelf::Picture;
use dreamland_art::vector::{self, Stroke};
use dreamland_core::items::{Item, Stack};
use dreamland_core::math::{Point, round};
use dreamland_core::survival::{SURVIVAL, thirst_icons};
use glam::{DVec3, DVec4};

use crate::binds::Binds;
use crate::chat::{FADE_AFTER, Voice};
use crate::dial::{Dial, SKULL};
use crate::session::{BAR, Flash, Hold, MAX_HP, Session, Stage};
use crate::ui::{Area, Font, Look, Shadow, To, Ui, font, id, piece, rgb, rgba};
use crate::wake;

const INK: &[Shadow] = &[(1.0, 1.0, rgb(0x14_231e), 0.0)];
const BLACK: &[Shadow] = &[(1.0, 1.0, rgb(0), 0.0)];
const GLOW: &[Shadow] = &[(1.0, 1.0, rgb(0), 0.0), (0.0, 0.0, rgb(0), 4.0)];
const DEEP: &[Shadow] = &[(0.0, 2.0, rgb(0), 4.0)];
pub const COUNT: &[Shadow] =
    &[(1.0, 1.0, rgb(0x13_211d), 0.0), (-1.0, 0.0, rgb(0x13_211d), 0.0), (0.0, -1.0, rgb(0x13_211d), 0.0)];
const CHAT: &[Shadow] = &[(1.0, 1.0, rgb(0x10_201a), 0.0)];
const CREAM: [u8; 4] = rgb(0xff_f4d8);
const GOLD: [u8; 4] = rgb(0xef_c77b);

const HEART: [[f32; 2]; 8] = [[0.5, 1.0], [0.0, 0.45], [0.0, 0.2], [0.2, 0.0], [0.5, 0.2], [0.8, 0.0], [1.0, 0.2], [1.0, 0.45]];
/// Капля 7 × 7: седьмые доли
pub const DROP: [[f32; 2]; 20] = {
    const fn at(x: f32, y: f32) -> [f32; 2] {
        [x / 7.0, y / 7.0]
    }
    [
        at(3.0, 0.0),
        at(4.0, 0.0),
        at(4.0, 1.0),
        at(5.0, 1.0),
        at(5.0, 3.0),
        at(6.0, 3.0),
        at(6.0, 4.0),
        at(7.0, 4.0),
        at(7.0, 6.0),
        at(6.0, 6.0),
        at(6.0, 7.0),
        at(1.0, 7.0),
        at(1.0, 6.0),
        at(0.0, 6.0),
        at(0.0, 4.0),
        at(1.0, 4.0),
        at(1.0, 3.0),
        at(2.0, 3.0),
        at(2.0, 1.0),
        at(3.0, 1.0),
    ]
};
const MEAL: [[f32; 2]; 19] = [
    [0.22, 0.15],
    [0.65, 0.15],
    [0.65, 0.0],
    [0.87, 0.0],
    [0.87, 0.15],
    [1.0, 0.15],
    [1.0, 0.6],
    [0.84, 0.6],
    [0.84, 0.76],
    [0.58, 0.76],
    [0.58, 0.9],
    [0.35, 0.9],
    [0.35, 1.0],
    [0.1, 1.0],
    [0.1, 0.8],
    [0.0, 0.8],
    [0.0, 0.59],
    [0.19, 0.59],
    [0.19, 0.4],
];

/// Над панелью: 10 снизу и 58 на саму панель
const BARS: f32 = 68.0;
/// Имя предмета гаснет столько, с
const NAME: f64 = 1.6;
/// Ник виден не дальше, блоков; на какой высоте и насколько ниже в приседе
const NAME_RANGE: f64 = 64.0;
const NAME_Y: f64 = 2.1;
const NAME_CROUCH: f64 = 0.3;
/// Подсказка вверху меняется раз в столько секунд
const INFO_EVERY: f64 = 0.25;

/// Что сделали мышью на экране игры
#[derive(Clone, PartialEq, Debug)]
pub enum Act {
    /// Нажали на ячейку панели
    Slot(usize),
    Send,
    WakeUp,
}

#[derive(Debug, Default)]
pub struct Hud {
    info: String,
    info_at: f64,
    /// Прозрачности, которые в CSS менялись плавно: ночь у кровати
    night: f64,
    sleep: f64,
    sleep_text: String,
    /// После пробуждения панели проступают
    woke: Option<f64>,
    waking: bool,
    /// Сколько уже подносит ко рту и сколько прятал
    hold: Option<(Hold, f64)>,
    pub fps: u32,
    /// Мини-карта: «off», «north» или «rotate» и масштаб
    pub map: (&'static str, usize),
    dial: Dial,
    /// Окно вместо отладки F3
    pub debug: Option<String>,
}

fn toward(v: &mut f64, to: f64, step: f64) {
    *v += (to - *v).clamp(-step, step);
}

/// Кривая `ease-out`, `ease-in-out` … из CSS: точки управления Безье
pub fn ease(t: f64, [x1, y1, x2, y2]: [f64; 4]) -> f64 {
    let at = |a: f64, b: f64, s: f64| 3.0 * a * s * (1.0 - s) * (1.0 - s) + 3.0 * b * s * s * (1.0 - s) + s * s * s;
    let (mut lo, mut hi) = (0.0, 1.0);
    for _ in 0..24 {
        let m = (lo + hi) / 2.0;
        if at(x1, x2, m) < t {
            lo = m;
        } else {
            hi = m;
        }
    }
    at(y1, y2, (lo + hi) / 2.0)
}
pub const EASE: [f64; 4] = [0.25, 0.1, 0.25, 1.0];
pub const EASE_IN: [f64; 4] = [0.42, 0.0, 1.0, 1.0];
pub const EASE_OUT: [f64; 4] = [0.0, 0.0, 0.58, 1.0];
pub const EASE_IN_OUT: [f64; 4] = [0.42, 0.0, 0.58, 1.0];

/// Предмет в ячейке: значок, сколько штук и износ
pub fn stack(ui: &mut Ui, [x, y, w, h]: Area, pad: f32, st: &Stack, count: &Font) {
    ui.icon(st.item, [x + pad, y + pad, w - 2.0 * pad, h - 2.0 * pad]);
    amount(ui, [x, y, w, h], st, count);
}

pub fn amount(ui: &mut Ui, [x, y, w, h]: Area, st: &Stack, count: &Font) {
    if st.n > 1 {
        let text = st.n.to_string();
        let size = ui.measure(&text, count, None);
        ui.text([x + w - 3.0 - size[0], y + h - 1.0 - size[1]], &text, count);
    }
    let uses = st.item.info().tool.map_or(0, |t| t.uses);
    if uses > 0 && st.d > 0 {
        let left = 1.0 - st.d as f32 / uses as f32;
        let bar = [x + w * 0.12, y + h - 6.0, w * 0.76, 3.0];
        ui.fill(bar, rgb(0));
        let color = rgb(if left > 0.5 {
            0x66_cc33
        } else if left > 0.2 {
            0xdd_cc33
        } else {
            0xee_4433
        });
        ui.fill([bar[0], bar[1], bar[2] * (left * 100.0).round() / 100.0, 3.0], color);
    }
}

/// Тёмная плашка с золотой ниткой внутри рамки
fn plate(ui: &mut Ui, area: Area, thread: f32) {
    ui.rect(area, &Look::fill(rgba(0x14_221d, 0.68)).edge(2.0, rgba(0x0d_1b17, 0.8)));
    let [x, y, w, h] = area;
    ui.inset([x + 2.0, y + 2.0, w - 4.0, h - 4.0], 1.0, rgba(0xef_c77b, thread), 0.0);
    ui.fill([x, y + h, w, 2.0], rgba(0, 0.34));
}

/// Фигура с тенью; `split` — левая половина одним цветом, правая другим
fn token(ui: &mut Ui, name: &'static str, points: &[[f32; 2]], area: Area, left: u32, right: u32) {
    let [x, y, w, h] = area;
    ui.shape(name, points, [x + 1.0, y + 1.0, w, h], &Look::fill(rgb(0)));
    if left == right {
        ui.shape(name, points, area, &Look::fill(rgb(left)));
        return;
    }
    for (color, part) in [(left, [x, y, w / 2.0, h]), (right, [x + w / 2.0, y, w / 2.0, h])] {
        ui.clip(part);
        ui.shape(name, points, area, &Look::fill(rgb(color)));
        ui.unclip();
    }
}

/// Прицел с двойной тенью — одной картинкой
fn crosshair(w: u32, h: u32) -> Picture {
    let mut out = Picture::new(w, h);
    let unit = f64::from(w) / 20.0;
    let line = |x: f64, y: f64| {
        let within = |a: f64, lo: f64, hi: f64| a >= (lo * unit).round() && a < (hi * unit).round();
        (within(x, 9.0, 11.0) && within(y, 1.0, 19.0)) || (within(x, 1.0, 19.0) && within(y, 9.0, 11.0))
    };
    let step = unit.round();
    for y in 0..h {
        for x in 0..w {
            let (fx, fy) = (f64::from(x) + 0.5, f64::from(y) + 0.5);
            let c = if line(fx, fy) {
                [255; 4]
            } else if line(fx - step, fy - step) {
                rgb(0x14_231e)
            } else if line(fx + step, fy + step) {
                rgba(0xff_f5dc, 0.55)
            } else {
                [0; 4]
            };
            out.set(x, y, c);
        }
    }
    out
}

/// Картинка по расстоянию от середины: перелив по кругу или овалу
fn glow(w: u32, h: u32, [cx, cy]: [f32; 2], reach: [f32; 2], stops: &[(f32, [f32; 4])]) -> Picture {
    let mut out = Picture::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let dx = ((x as f32 + 0.5) / w as f32 - cx) / reach[0];
            let dy = ((y as f32 + 0.5) / h as f32 - cy) / reach[1];
            let t = (dx * dx + dy * dy).sqrt();
            let next = stops.iter().position(|s| s.0 >= t).unwrap_or(stops.len());
            let c = match next {
                0 => stops[0].1,
                n if n == stops.len() => stops[n - 1].1,
                n => {
                    let ((a, from), (b, to)) = (stops[n - 1], stops[n]);
                    let k = if b > a { (t - a) / (b - a) } else { 1.0 };
                    // CSS мешает цвета вместе с прозрачностью
                    let alpha = from[3] + (to[3] - from[3]) * k;
                    let mix = |i: usize| (from[i] * from[3] + (to[i] * to[3] - from[i] * from[3]) * k) / alpha.max(1e-6);
                    [mix(0), mix(1), mix(2), alpha]
                }
            };
            out.set(x, y, [c[0], c[1], c[2], c[3] * 255.0].map(|v| v.round().clamp(0.0, 255.0) as u8));
        }
    }
    out
}

fn hue(c: u32, alpha: f32) -> [f32; 4] {
    [(c >> 16) as f32, (c >> 8 & 255) as f32, (c & 255) as f32, alpha]
}

/// Половина диагонали: `farthest-corner` у овала
const CORNER: f32 = std::f32::consts::SQRT_2 / 2.0;

/// Осветить картинку предмета светом вокруг игрока
fn lit(item: Item, side: u32, light: [f32; 3]) -> Picture {
    let mut p = dreamland_art::icons::icon(item, side as usize);
    for px in p.pixels.as_chunks_mut::<4>().0 {
        for (v, l) in px.iter_mut().zip(light) {
            *v = (f32::from(*v) * l).min(255.0) as u8;
        }
    }
    p
}

impl Hud {
    pub fn new() -> Self {
        Self::default()
    }

    /// Весь экран игры. `covered` — открыт инвентарь: панели под ним не видны; `calm` — мышь занята меню
    pub fn draw(&mut self, ui: &mut Ui, s: &mut Session, binds: &Binds, covered: bool, paused: bool) -> Vec<Act> {
        let mut acts = Vec::new();
        if s.stage != Stage::Playing {
            return acts;
        }
        let dt = ui.dt;
        self.edges(ui, s);
        let night = s.bed.is_some();
        let waking = s.wake.as_ref().is_some_and(|w| w.t < wake::HUD_BACK);
        if self.waking && !waking {
            self.woke = Some(0.0);
        }
        self.waking = waking;
        if let Some(t) = &mut self.woke {
            *t += dt;
        }
        let back = self.woke.map_or(1.0, |t| ease((t / 0.5).min(1.0), EASE_OUT)) as f32;
        if !waking {
            ui.fade(back);
            if !night && !s.dead() && self.map.0 != "off" {
                self.dial.draw(ui, s, self.map.0, self.map.1);
            }
            if !covered && !night {
                self.names(ui, s);
                graves(ui, s);
                if s.crosshair {
                    crosshair_at(ui);
                }
                self.line(ui, s);
                self.held(ui, s, dt);
                hearts(ui, s);
                self.air(ui, s);
                if s.thirsty {
                    thirst(ui, s);
                }
            }
            if !covered && !night && s.season.on {
                hunger(ui, s);
            }
            if !covered && !night {
                self.chat(ui, s, &mut acts);
            }
            if !night {
                name(ui, s);
                if !covered {
                    hotbar(ui, s, binds, paused, &mut acts);
                }
            }
            ui.unfade();
        }
        if let Some(b) = &s.boil {
            boil(ui, b.t, b.time);
        }
        if s.input.tab && !paused {
            tablist(ui, s);
        }
        self.bed(ui, s, &mut acts);
        if let Some(w) = &s.wake {
            lids(ui, w.sight());
        }
        if let Some(text) = s.lost_text() {
            net_status(ui, &text);
        }
        if let Some(text) = &self.debug {
            debug(ui, text);
        }
        acts
    }

    /// Вспышка урона, отравление, огонь
    fn edges(&self, ui: &mut Ui, s: &Session) {
        let [w, h] = ui.size;
        let all = [0.0, 0.0, w, h];
        if s.poison > 0.0 {
            let k = 0.75 - 0.25 * (ui.now / 1.8 * std::f64::consts::TAU).cos();
            let stops = [(0.5, hue(0x46_be3c, 0.0)), (1.0, hue(0x46_be3c, 0.45))];
            if let Some(p) = ui.stored("отрава", [160, 100], |w, h| glow(w, h, [0.5, 0.5], [CORNER; 2], &stops)) {
                ui.fade(k as f32);
                ui.picture(p, all, false);
                ui.unfade();
            }
        }
        if s.on_fire {
            let stops = [(0.38, hue(0xd2_3409, 0.0)), (1.0, hue(0xd2_3409, 0.18))];
            // `ellipse at bottom`: середина внизу, достаёт до дальнего угла
            let reach = [CORNER, CORNER * 2.0];
            if let Some(p) = ui.stored("огонь", [160, 100], |w, h| glow(w, h, [0.5, 1.0], reach, &stops)) {
                ui.picture(p, all, false);
            }
            ui.rect([0.0, h * 0.66, w, h * 0.34], &Look::shade(rgba(0xff_4b0f, 0.0), rgba(0xff_4b0f, 0.56)));
        }
        if let Some((kind, t)) = s.flash.filter(|f| f.1 < 0.4) {
            let k = 1.0 - ease(t / 0.4, EASE_OUT);
            let c = match kind {
                Flash::Blood => 0xc8_0000,
                Flash::Poison => 0x3c_aa28,
                Flash::Fire => 0xff_6923,
            };
            ui.fill(all, rgba(c, 0.35 * k as f32));
        }
    }

    /// Ники над головами
    fn names(&self, ui: &mut Ui, s: &Session) {
        let [w, h] = ui.size;
        let view = s.view_matrix();
        let k = 1.0 / (s.fov.to_radians() / 2.0).tan();
        let f = font(14.0, 600, rgb(0xff_ffff), BLACK);
        let mut list: Vec<_> = s
            .remotes
            .list
            .values()
            .filter_map(|r| {
                let at = r.root.translation + DVec3::Y * (NAME_Y - NAME_CROUCH * r.figure.crouch - r.lie);
                let v = view * DVec4::new(at.x, at.y, at.z, 1.0);
                let far = v.truncate().length();
                if far > NAME_RANGE || v.z >= -0.1 {
                    return None;
                }
                let (x, y) = (v.x * k / (f64::from(w) / f64::from(h)) / -v.z, v.y * k / -v.z);
                (x.abs() < 1.2 && y.abs() < 1.2).then_some((far, [x, y], &r.nick, r.figure.crouch >= 0.5))
            })
            .collect();
        list.sort_by(|a, b| b.0.total_cmp(&a.0));
        for (_, [x, y], nick, crouch) in list {
            let size = ui.measure(nick, &f, None);
            let (bw, bh) = (size[0] + 16.0, size[1] + 4.0);
            let at = [(x as f32 + 1.0) / 2.0 * w - bw / 2.0, (1.0 - y as f32) / 2.0 * h - bh];
            ui.fade(if crouch { 0.4 } else { 1.0 });
            ui.fill([at[0], at[1], bw, bh], rgba(0, 0.45));
            ui.text([at[0] + 8.0, at[1] + 2.0], nick, &f);
            ui.unfade();
        }
    }

    /// Место, время и пинг — слева вверху
    fn line(&mut self, ui: &mut Ui, s: &Session) {
        if self.info.is_empty() || ui.now - self.info_at >= INFO_EVERY {
            self.info_at = ui.now;
            self.info = s.info(Some(self.fps));
        }
        let f = font(13.0, 600, CREAM, INK);
        let most = (ui.size[0] - 24.0).min(720.0);
        let size = ui.measure(&self.info, &f, Some(most));
        ui.fill([10.0, 8.0, size[0] + 19.0, size[1] + 10.0], rgba(0x17_2a23, 0.72));
        ui.fill([10.0, 8.0, 3.0, size[1] + 10.0], GOLD);
        ui.block([21.0, 13.0], &self.info, &f, most);
    }

    /// Пьёт, ест или машет ведром: картинка предмета у правого края
    fn held(&mut self, ui: &mut Ui, s: &Session, dt: f64) {
        let same = |a: &Hold, b: &Hold| match (a, b) {
            (Hold::Drink(a), Hold::Drink(b)) | (Hold::Snack(a), Hold::Snack(b)) => a == b,
            (Hold::Swing(a, t), Hold::Swing(b, u)) => a == b && u >= t,
            _ => false,
        };
        self.hold = s.holding.map(|h| match self.hold {
            Some((was, t)) if same(&was, &h) => (h, t + dt),
            _ => (h, 0.0),
        });
        let Some((hold, t)) = self.hold else { return };
        let [w, h] = ui.size;
        let side = (w.min(h) * 0.2).clamp(84.0, 168.0);
        let turn = |a: [f64; 3], b: [f64; 3], k: f64| [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * k);
        // Сдвиг в точках и поворот; у поворота — своя середина
        let down = [0.0, f64::from(side) * 1.15, 0.0];
        let (w64, h64) = (f64::from(w), f64::from(h));
        let (item, [dx, dy, a]) = match hold {
            Hold::Drink(item) => {
                let full = SURVIVAL.drink.hold_time;
                let up = [f64::from(side) * -0.4, f64::from(side) * -0.06, -24.0];
                let rise = turn(down, up, ease((t / 0.3).min(1.0), EASE_OUT));
                let tilt = ease((t / full).min(1.0), EASE_IN) * -40.0;
                let k = ((t - 0.2).max(0.0) / 0.2) % 2.0;
                let gulp = ease(if k > 1.0 { 2.0 - k } else { k }, EASE_IN_OUT) * -0.06 * f64::from(side);
                (item, [rise[0], rise[1] + gulp, rise[2] + tilt])
            }
            Hold::Snack(item) => {
                let k = (t / 0.39) % 2.0;
                let k = ease(if k > 1.0 { 2.0 - k } else { k }, EASE_IN_OUT);
                (item, turn([-0.01 * w64, -0.18 * h64, -14.0], [-0.09 * w64, -0.12 * h64, -32.0], k))
            }
            Hold::Swing(item, t) => {
                let k = (t / 0.44).min(1.0);
                let (low, high) = ([0.0, f64::from(side) * 1.2, 0.0], [-0.04 * w64, -0.18 * h64, -42.0]);
                let part = if k < 0.5 { ease(k * 2.0, EASE) } else { 1.0 - ease(k * 2.0 - 1.0, EASE) };
                (item, turn(low, high, part))
            }
        };
        let light = s.hand_light.color.map(|v| (v.clamp(0.0, 1.0) as f32 * 16.0).round() / 16.0);
        let name = (item, light.map(f32::to_bits));
        let px = (side * ui.scale).round() as u32;
        let Some(spot) = ui.stored(("рука", name), [px, px], |w, _| lit(item, w, light)) else { return };
        let area = [w - 0.16 * w - side + dx as f32, h - side + dy as f32, side, side];
        ui.turned(spot, [area[0], area[1] + 4.0, side, side], a as f32, Some(rgba(0, 0.35)));
        ui.turned(spot, area, a as f32, None);
    }

    fn air(&self, ui: &mut Ui, s: &Session) {
        let n = s.breath.bubbles(&SURVIVAL.air);
        if n == 0 || n == SURVIVAL.air.bubbles {
            return;
        }
        let icon = icon_size(ui);
        let [w, h] = ui.size;
        let border = (icon * 0.08).max(1.0);
        let side = icon * 0.82 + 2.0 * border;
        let bottom = BARS + if s.season.on { 62.0 } else { icon + 4.0 };
        let px = (side * ui.scale).round() as u32;
        let stops = [
            (0.0, hue(0xff_ffff, 1.0)),
            (0.09, hue(0xff_ffff, 1.0)),
            (0.11, hue(0xb8_f1ff, 1.0)),
            (0.26, hue(0xb8_f1ff, 1.0)),
            (0.58, hue(0x48_a9d1, 1.0)),
            (1.0, hue(0x25_7499, 1.0)),
        ];
        let far = (0.66f32 * 0.66 + 0.72 * 0.72).sqrt();
        let Some(ball) = ui.stored("пузырёк", [px, px], |w, h| {
            let mut p = glow(w, h, [0.34, 0.28], [far; 2], &stops);
            let r = w as f32 / 2.0;
            for y in 0..h {
                for x in 0..w {
                    let d = (x as f32 + 0.5 - r).hypot(y as f32 + 0.5 - r);
                    let edge = (d - (r - border * r / (side / 2.0)) + 0.5).clamp(0.0, 1.0);
                    let mut c = p.at(x, y);
                    for (v, e) in c.iter_mut().zip([199.0, 243.0, 255.0]) {
                        *v = (f32::from(*v) + (e - f32::from(*v)) * edge) as u8;
                    }
                    c[3] = ((r - d + 0.5).clamp(0.0, 1.0) * 255.0) as u8;
                    p.set(x, y, c);
                }
            }
            p
        }) else {
            return;
        };
        for i in 0..n {
            let at = [w / 2.0 + 6.0 + i as f32 * (side + 2.0), h - bottom - side, side, side];
            ui.turned(ball, [at[0] + 1.0, at[1] + 1.0, side, side], 0.0, Some(rgb(0)));
            ui.picture(ball, at, false);
        }
    }

    fn chat(&mut self, ui: &mut Ui, s: &mut Session, acts: &mut Vec<Act>) {
        let width = (ui.size[0] - 140.0).min(440.0);
        let (left, top) = (10.0, 32.0);
        let most = ui.size[1] * 0.4;
        let f = Font { line: 1.35, ..font(14.0, 400, rgb(0xf9_f3df), CHAT) };
        let now = s.chat.now;
        let open = s.chat.is_open();
        let me = s.nick.clone();
        // Строки: высота каждой, снизу вверх — сколько помещается
        let mut lines = Vec::new();
        for l in &s.chat.lines {
            let old = l.at + FADE_AFTER;
            let alpha = if open { 1.0 } else { 1.0 - ease(((now - old) / 0.6).clamp(0.0, 1.0), EASE) };
            let who = l.nick.as_ref().map(|n| format!("{n}: "));
            let name = who.as_deref().map(|n| {
                let mine = l.voice == Voice::Mine || l.nick.as_deref() == Some(&me);
                crate::text::Piece { text: n, weight: 700, color: rgb(if mine { 0xb7_df91 } else { 0xff_da8d }), italic: false }
            });
            let system = l.voice == Voice::System;
            let words = Font { color: if system { rgb(0xd7_e7d6) } else { f.color }, italic: system, ..f };
            let parts: Vec<_> = name.into_iter().chain([piece(&l.text, &words)]).collect();
            let tall = ui.measure_rich(&parts, &f, Some(width - 18.0))[1] + 8.0;
            lines.push((alpha, tall, who.clone(), words, l.text.clone(), parts.first().map(|p| p.color)));
        }
        let total: f32 = lines.iter().map(|l| l.1 + 3.0).sum::<f32>() - 3.0;
        let tall = total.max(0.0).min(most);
        let area = [left, top, width, tall];
        let shift = if open && total > most {
            let up = ui.scroll(id("чат"), area, total);
            total - most - up
        } else {
            if !open {
                ui.scroll_to(id("чат"), f32::MAX);
            }
            0.0
        };
        ui.clip(area);
        let mut y = top + tall - total + shift;
        for (alpha, h, who, words, text, color) in lines {
            if alpha > 0.0 && y + h > top && y < top + tall {
                ui.fade(alpha as f32);
                ui.fill([left, y, width, h], rgba(0x15_2721, 0.82));
                ui.fill([left, y, 2.0, h], rgba(0xef_c77b, 0.75));
                let name = who.as_deref().map(|n| crate::text::Piece {
                    text: n,
                    weight: 700,
                    color: color.unwrap_or(f.color),
                    italic: false,
                });
                let parts: Vec<_> = name.into_iter().chain([piece(&text, &words)]).collect();
                ui.rich([left + 10.0, y + 4.0], &parts, &f, Some(width - 18.0));
                ui.unfade();
            }
            y += h + 3.0;
        }
        ui.unclip();
        let Some(field) = &mut s.chat.input else { return };
        let y = top + if total > 0.0 { tall + 6.0 } else { 0.0 };
        let name = "Отправить";
        let bf = font(14.0, 700, rgb(0xff_ffff), &[]);
        let bw = ui.measure(name, &bf, None)[0] + 28.0;
        let area = [left, y, width - bw - 6.0, 42.0];
        ui.rect(area, &Look::fill(rgba(0x15_2721, 0.96)).edge(2.0, GOLD));
        let me = id("строка чата");
        ui.focus = Some(me); // открытый чат всегда слушает клавиши
        let f = font(16.0, 400, rgb(0xff_ffff), &[]);
        ui.edit(me, [area[0] + 12.0, y + 2.0, area[2] - 24.0, 38.0], field, &f, "Сообщение (до 100 символов)…");
        let button = [left + width - bw, y, bw, 38.0];
        ui.rect(button, &Look::shade(rgb(0x66_875d), rgb(0x46_6447)).edge(2.0, rgb(0x17_2b25)));
        ui.label(button, name, &bf, To::Middle);
        if ui.touch(id(name), button, false).click {
            acts.push(Act::Send);
        }
    }

    /// Ночь в кровати
    fn bed(&mut self, ui: &mut Ui, s: &Session, acts: &mut Vec<Act>) {
        let mine = s.bed.is_some();
        let text = s.sleep_text();
        toward(&mut self.sleep, f64::from(u8::from(text.is_some())), ui.dt / 0.5);
        toward(&mut self.night, f64::from(u8::from(mine)), ui.dt / 0.9);
        if let Some(t) = text {
            self.sleep_text = t;
        }
        if self.sleep <= 0.0 {
            return;
        }
        let [w, h] = ui.size;
        ui.fade(self.sleep as f32);
        ui.fill([0.0, 0.0, w, h], rgba(0x09_0e22, 0.78 * self.night as f32));
        let f = font(16.0, 700, rgb(0xff_f4d5), DEEP);
        let size = ui.measure(&self.sleep_text, &f, None);
        let bf = font(13.333, 400, rgb(0xff_f1cd), DEEP);
        let name = "Встать";
        let label = ui.measure(name, &bf, None);
        let (bw, bh) = (label[0] + 76.0, label[1] + 24.0);
        let top = if mine { (h - size[1] - 20.0 - bh) / 2.0 } else { h * 0.12 };
        ui.text([(w - size[0]) / 2.0, top], &self.sleep_text, &f);
        if mine {
            ui.above();
            let area = [(w - bw) / 2.0, top + size[1] + 20.0, bw, bh];
            ui.rect(area, &Look::fill(rgb(0x36_5243)).edge(2.0, rgb(0xbc_995f)));
            ui.label(area, name, &bf, To::Middle);
            if ui.touch(id(name), area, false).click {
                acts.push(Act::WakeUp);
            }
        }
        ui.unfade();
    }
}

/// Расстояние словами
fn metres(d: f64) -> String {
    if d < 1000.0 { format!("{} м", round(d)) } else { format!("{:.1} км", d / 1000.0).replace('.', ",") }
}

/// Таблички над вещами погибшего: видны и сквозь стены, вблизи бледнеют, чтобы не мешать собирать
fn graves(ui: &mut Ui, s: &Session) {
    const UP: f64 = 1.5;
    const NEAR: f64 = 3.0;
    const DARK: &[Shadow] = &[(1.0, 1.0, rgb(0x1f_0f09), 0.0)];
    let f = font(13.0, 700, rgb(0xff_e2b0), DARK);
    for g in &s.graves {
        let Some([x, y]) = s.on_screen(Point::new(g.at.x, g.at.y + UP, g.at.z), ui.size) else { continue };
        let far = g.at.distance(s.camera.at);
        let text = format!("Ваши вещи · {}", metres(far));
        let [tw, th] = ui.measure(&text, &f, None);
        let (bw, bh) = (tw + 43.0, th.max(16.0) + 11.0);
        let at = [x - bw / 2.0, y - bh];
        ui.fade(if far < NEAR { 0.35 } else { 1.0 });
        let look = Look::shade(rgba(0x46_2618, 0.92), rgba(0x28_140d, 0.92)).turn(180.0).edge(2.0, rgb(0x1f_0f09)).round(8.0);
        ui.rect([at[0], at[1], bw, bh], &look);
        ui.outline([at[0] + 2.0, at[1] + 2.0, bw - 4.0, bh - 4.0], 1.0, rgba(0xff_b14a, 0.55), 6.0);
        let layers: [(&[Stroke], u32); 2] = [
            (&[Stroke::Path(SKULL, 0.0)], 0xff_b14a),
            (&[Stroke::Circle(5.7, 7.0, 1.5, 0.0), Stroke::Circle(10.3, 7.0, 1.5, 0.0)], 0x3a_160c),
        ];
        let side = (16.0 * ui.scale).round() as u32;
        if let Some(spot) =
            ui.stored("череп на табличке", [side; 2], |w, h| vector::paint(&layers, [0.0, 16.0], w, h))
        {
            ui.turned(spot, [at[0] + 9.0, at[1] + 5.0 + (bh - 27.0) / 2.0, 16.0, 16.0], 0.0, None);
        }
        ui.text([at[0] + 31.0, at[1] + 5.0 + (bh - 11.0 - th) / 2.0], &text, &f);
        ui.unfade();
    }
}

pub fn icon_size(ui: &Ui) -> f32 {
    ((ui.size[0] - 64.0) / 22.0).clamp(11.0, 16.0)
}

fn crosshair_at(ui: &mut Ui) {
    let side = (20.0 * ui.scale).round() as u32;
    let Some(spot) = ui.stored("прицел", [side, side], crosshair) else { return };
    let [w, h] = ui.size;
    let s = ui.scale;
    let at = [((w / 2.0 - 10.0) * s).round(), ((h / 2.0 - 10.0) * s).round()];
    let size = spot.size.map(|v| v as f32);
    ui.paper.quads.push(Quad {
        area: [at[0], at[1], size[0], size[1]],
        picture: [spot.at[0] as f32, spot.at[1] as f32, size[0], size[1]],
        clip: [0.0, 0.0, w * s, h * s],
        alpha: 1.0,
        page: spot.page + 1,
        ..Quad::default()
    });
}

fn hearts(ui: &mut Ui, s: &Session) {
    let icon = icon_size(ui);
    let n = MAX_HP / 2;
    let (w, h) = (n as f32 * (icon + 2.0) - 2.0 + 18.0, icon * 0.875 + 12.0);
    let x = if s.thirsty { ui.size[0] / 2.0 - 6.0 - w } else { (ui.size[0] - w) / 2.0 };
    let y = ui.size[1] - BARS - h;
    // Тень падает от всей рамки, не только от сердец
    ui.rect([x + 1.0, y + 1.0, w, h], &Look::fill(rgba(0, 0.68)).edge(2.0, rgba(0, 0.94)));
    plate(ui, [x, y, w, h], 0.2);
    for i in 0..n {
        let at = [x + 9.0 + i as f32 * (icon + 2.0), y + 6.0, icon, icon * 0.875];
        let v = s.hp - i * 2;
        let (full, empty) = (0xe1_5b54, 0x49_2b2a);
        token(ui, "сердце", &HEART, at, if v >= 1 { full } else { empty }, if v >= 2 { full } else { empty });
    }
}

fn thirst(ui: &mut Ui, s: &Session) {
    let icon = icon_size(ui);
    let side = icon * 0.875;
    let row = thirst_icons(s.thirst, &SURVIVAL);
    let (w, h) = (row.len() as f32 * (side + 2.0) - 2.0 + 18.0, side + 12.0);
    let (x, y) = (ui.size[0] / 2.0 + 6.0, ui.size[1] - BARS - h);
    plate(ui, [x, y, w, h], 0.2);
    let (water, empty) = (if s.poison > 0.0 { 0x4b_b06c } else { 0x63_b8e1 }, 0x29_3a3b);
    for (i, v) in row.iter().rev().enumerate() {
        let at = [x + 9.0 + i as f32 * (side + 2.0), y + 6.0, side, side];
        token(ui, "капля", &DROP, at, if *v == 2 { water } else { empty }, if *v >= 1 { water } else { empty });
    }
    if s.poison > 0.0 {
        let bob = (1.0 - (ui.now / 1.2 * std::f64::consts::TAU).cos()) as f32;
        let at = [x + w + 5.0 - 2.0, y + h - 2.0 + 1.0 - icon - bob];
        let k = icon / 16.0;
        for (dark, d) in [(true, 1.0), (false, 0.0)] {
            for (cx, cy, r, fill, edge) in [
                (6.0, 10.0, 5.0, 0x5c_c94a, 1.0),
                (12.2, 4.4, 2.9, 0x5c_c94a, 1.0),
                (4.4, 8.4, 1.4, 0xe0_ffd2, 0.0),
                (11.4, 3.6, 0.9, 0xe0_ffd2, 0.0),
            ] {
                let r = (r + edge / 2.0) * k;
                let area = [at[0] + cx * k - r + d, at[1] + cy * k - r + d, 2.0 * r, 2.0 * r];
                let look = if dark { Look::fill(rgb(0)) } else { Look::fill(rgb(fill)).edge(edge * k, rgb(0x1d_4f17)) };
                ui.circle(area, &look.round(r));
            }
        }
    }
}

fn hunger(ui: &mut Ui, s: &Session) {
    let icon = icon_size(ui);
    let (w, h) = (10.0 * (icon + 2.0) - 2.0 + 16.0, icon + 10.0);
    let (x, y) = ((ui.size[0] - w) / 2.0, ui.size[1] - BARS - 32.0 - h);
    ui.rect([x, y, w, h], &Look::fill(rgba(0x20_2719, 0.796)).edge(2.0, rgb(0x20_1b15)));
    let starving = s.season.food <= 5;
    for i in 0..10 {
        let k = (ui.now / 0.43) % 2.0;
        let k = ease(if k > 1.0 { 2.0 - k } else { k }, EASE) as f32;
        let up = if starving && i % 2 == 0 { 2.0 * k } else { 0.0 };
        let at = [x + 8.0 + i as f32 * (icon + 2.0), y + 5.0 - up, icon, icon];
        ui.shape("еда", &MEAL, at, &Look::fill(rgb(0x51_3526)));
        let fill = (s.season.food - i * 2).clamp(0, 2) as f32 / 2.0;
        if fill > 0.0 {
            // Перелив ступенями: верх, мясо, корка, кость
            for (from, to, a, b) in [
                (0.0, 0.2, 0xff_e093, 0xff_e093),
                (0.2, 0.54, 0xe6_9e3d, 0xe6_9e3d),
                (0.54, 0.7, 0xb9_652c, 0xb9_652c),
                (0.7, 1.0, 0xff_f1c7, 0xff_f1c7),
            ] {
                ui.clip([at[0], at[1] + icon * from, icon * fill, icon * (to - from)]);
                ui.shape("еда", &MEAL, at, &Look::shade(rgb(a), rgb(b)));
                ui.unclip();
            }
        }
    }
}

/// Имя предмета над панелью
fn name(ui: &mut Ui, s: &Session) {
    let Some((text, at)) = &s.notice else { return };
    let t = (s.now - at) / NAME;
    if t >= 1.0 {
        return;
    }
    // Плавность CSS действует внутри каждого отрезка: до 60 % — видно, дальше гаснет
    let k = if t < 0.6 { 1.0 } else { 1.0 - ease((t - 0.6) / 0.4, EASE_OUT) };
    let f = font(15.0, 700, CREAM, INK);
    let size = ui.measure(text, &f, None);
    let (w, h) = (size[0] + 24.0, size[1] + 14.0);
    let bottom = if s.season.on { BARS + 84.0 } else { 92.0 };
    let (x, y) = ((ui.size[0] - w) / 2.0, ui.size[1] - bottom - h);
    ui.fade(k as f32);
    ui.rect([x, y, w, h], &Look::fill(rgba(0x17_2a23, 0.84)).edge(2.0, rgba(0x0d_1c17, 0.8)));
    ui.inset([x + 2.0, y + 2.0, w - 4.0, h - 4.0], 1.0, rgba(0xef_c77b, 0.24), 0.0);
    ui.text([x + 12.0, y + 7.0], text, &f);
    ui.unfade();
}

/// Девять ячеек внизу. Возвращает, где они
pub fn hotbar(ui: &mut Ui, s: &Session, binds: &Binds, paused: bool, acts: &mut Vec<Act>) {
    let slot = ((ui.size[0] - 44.0) / 10.0).min(44.0);
    let (w, h) = (BAR as f32 * (slot + 2.0) - 2.0 + 12.0, slot + 12.0);
    let (x, y) = ((ui.size[0] - w) / 2.0, ui.size[1] - 10.0 - h);
    let look = Look::shade(rgba(0x26_3830, 0.9), rgba(0x13_211d, 0.94)).edge(2.0, rgb(0x14_231e));
    ui.fill([x, y + h, w, 3.0], rgba(0x09_1210, 0.5));
    ui.rect([x, y, w, h], &look);
    ui.inset([x + 2.0, y + 2.0, w - 4.0, h - 4.0], 1.0, rgba(0xe1_cb97, 0.36), 0.0);
    for i in 0..BAR {
        let at = [x + 6.0 + i as f32 * (slot + 2.0), y + 6.0, slot, slot];
        let touch = ui.touch(id(("ячейка", i)), at, false);
        if touch.held && ui.events.down[0] && !paused {
            acts.push(Act::Slot(i));
        }
        cell(ui, at, i == s.selected, touch.hover);
        if let Some(st) = &s.inv.slots[i] {
            stack(ui, at, 6.0, st, &font(12.0, 800, rgb(0xff_ffff), COUNT));
        }
        let key = binds.label(&format!("slot{}", i + 1), true);
        ui.fade(0.6);
        ui.text([at[0] + 5.0, at[1]], &key, &font(9.0, 700, rgb(0xff_ffff), COUNT));
        ui.unfade();
    }
}

/// Ячейка панели
fn cell(ui: &mut Ui, at: Area, chosen: bool, hover: bool) {
    let [x, y, w, h] = at;
    if chosen {
        ui.outline(at, 1.0, rgb(0x14_231e), 0.0);
        ui.rect(at, &Look::fill(rgba(0xef_c77b, 0.28)).edge(2.0, rgb(0xff_e2a2)));
        ui.inset([x + 2.0, y + 2.0, w - 4.0, h - 4.0], 1.0, rgb(0x26_3e32), 0.0);
        return;
    }
    let fill = if hover { rgba(0xde_daae, 0.22) } else { rgba(0xb1_c097, 0.12) };
    ui.rect(at, &Look::fill(fill).edge(2.0, rgba(0x0c_1815, 0.72)));
    let c = rgba(0xe9_e2b8, 0.18);
    ui.fill([x + 2.0, y + 2.0, w - 4.0, 1.0], c);
    ui.fill([x + 2.0, y + 3.0, 1.0, h - 5.0], c);
}

fn boil(ui: &mut Ui, t: f64, time: f64) {
    let left = (time - t).ceil();
    let text = if left > 0.0 {
        format!("Кипячение… {left} с")
    } else {
        "Кипячение… почти готово".into()
    };
    let f = font(13.0, 700, rgb(0xff_ffff), GLOW);
    let [w, h] = ui.size;
    let size = ui.measure(&text, &f, None);
    let y = h / 2.0 + 30.0;
    ui.text([(w - size[0]) / 2.0, y], &text, &f);
    let bar = [w / 2.0 - 85.0, y + size[1] + 4.0, 170.0, 10.0];
    ui.rect(bar, &Look::fill(rgba(0, 0.55)).edge(2.0, rgb(0x1e_1e1e)));
    let part = (t / time).clamp(0.0, 1.0) as f32;
    let look = Look::shade(rgb(0xe9_8d32), rgb(0xf6_d35b)).turn(90.0);
    ui.rect([bar[0] + 2.0, bar[1] + 2.0, 166.0 * part, 6.0], &look);
}

/// Кто в игре — пока зажат Tab
fn tablist(ui: &mut Ui, s: &Session) {
    let inner = (ui.size[0] - 32.0).min(420.0);
    let w = inner + 28.0;
    let head = font(16.0, 800, CREAM, BLACK);
    let f = font(14.0, 400, CREAM, BLACK);
    let title = format!("Игроки: {}{}", s.players.len(), if s.host { " · /kick Ник — выгнать" } else { "" });
    let top = ui.measure(&title, &head, None)[1];
    let row = ui.measure("Ы", &f, None)[1] + 7.0;
    let h = 24.0 + top + 6.0 + row * s.players.len() as f32;
    let (x, y) = ((ui.size[0] - w) / 2.0, 48.0);
    ui.shadow([x, y, w, h], [0.0, 5.0], 18.0, rgba(0, 0.25), 0.0);
    ui.rect([x, y, w, h], &Look::fill(rgba(0x17_2a23, 0.92)).edge(2.0, rgb(0x14_231e)));
    ui.inset([x + 2.0, y + 2.0, w - 4.0, h - 4.0], 1.0, rgba(0xef_c77b, 0.23), 0.0);
    ui.text([x + 14.0, y + 12.0], &title, &head);
    let mut at = y + 12.0 + top + 6.0;
    for p in &s.players {
        ui.fill([x + 14.0, at, inner, 1.0], rgba(0xea_deb9, 0.15));
        let mine = if p.id == s.id { " (вы)" } else { "" };
        ui.label([x + 14.0, at + 4.0, inner * 0.7, row - 7.0], &format!("{}{mine}", p.nick), &f, To::Left);
        let meta = format!("{}{} мс", if p.host { "★ хост · " } else { "" }, p.ping);
        let grey = Font { color: rgb(0xdf_d6bd), ..f };
        ui.label([x + 14.0, at + 4.0, inner, row - 7.0], &meta, &grey, To::Right);
        at += row;
    }
}

pub fn net_status(ui: &mut Ui, text: &str) {
    let f = font(16.0, 700, rgb(0xff_f3d5), &[]);
    let size = ui.measure(text, &f, Some(ui.size[0] - 64.0));
    let (w, h) = (size[0] + 32.0, size[1] + 20.0);
    let x = (ui.size[0] - w) / 2.0;
    ui.fill([x, 10.0 + h, w, 3.0], rgba(0, 0.35));
    ui.rect([x, 10.0, w, h], &Look::fill(rgba(0x68_3a2b, 0.94)).edge(2.0, rgb(0x2b_211a)));
    ui.block([x + 16.0, 20.0], text, &f, ui.size[0] - 64.0);
}

/// F3
fn debug(ui: &mut Ui, text: &str) {
    let f = Font { line: 1.35, mono: true, ..font(11.0, 700, rgb(0xf1_f0dc), &[]) };
    let width = (ui.size[0] - 20.0).min(520.0) - 18.0;
    let size = ui.measure(text, &f, Some(width));
    let area = [10.0, 30.0, size[0].min(width) + 18.0, size[1] + 14.0];
    ui.rect(area, &Look::fill(rgba(0x13_221e, 0.78)).edge(1.0, rgba(0xef_c77b, 0.36)));
    ui.block([19.0, 37.0], text, &f, width);
}

/// Пробуждение: свет и веки
fn lids(ui: &mut Ui, sight: wake::Sight) {
    let [w, h] = ui.size;
    let stops = [(0.38, hue(0xff_ffff, 1.0)), (0.75, hue(0xff_f6dc, 1.0)), (1.0, hue(0xff_e9b8, 1.0))];
    let reach = [CORNER, 0.58 * std::f32::consts::SQRT_2];
    if sight.glare > 0.0
        && let Some(p) = ui.stored("свет", [160, 100], |w, h| glow(w, h, [0.5, 0.42], reach, &stops))
    {
        ui.fade((sight.glare * 0.88) as f32);
        ui.picture(p, [0.0, 0.0, w, h], false);
        ui.unfade();
    }
    if sight.lids >= 1.0 {
        return;
    }
    // Веко — полоса 58 % высоты, край скруглён и размыт на 14 точек
    let own = h * 0.58;
    let tall = own + 40.0;
    let Some(lid) = ui.stored(("веко", h as u32), [256, 256], |w, side| {
        let mut p = Picture::new(w, side);
        for y in 0..side {
            for x in 0..w {
                let (u, v) = ((x as f32 + 0.5) / w as f32 * 2.0 - 1.0, (y as f32 + 0.5) / side as f32 * tall);
                let edge = own * (0.74 + 0.26 * (1.0 - u * u).max(0.0).sqrt());
                let a = ((edge - v) / 56.0 + 0.5).clamp(0.0, 1.0);
                p.set(x, y, [5, 3, 4, (a * a * (3.0 - 2.0 * a) * 255.0) as u8]);
            }
        }
        p
    }) else {
        return;
    };
    let shift = sight.lids as f32 * 1.05 * own;
    let at = -0.04 * h - shift;
    ui.turned(lid, [-0.15 * w, at, 1.3 * w, tall], 0.0, None);
    ui.turned(lid, [-0.15 * w, h - at - tall, 1.3 * w, tall], 180.0, None);
}
