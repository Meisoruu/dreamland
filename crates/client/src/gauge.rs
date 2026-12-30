//! Таймер над костром: огонёк, сколько осталось и полоска топлива. Время — остаток, который прислал сервер; между
//! его напоминаниями он убывает вместе с часами игры, поэтому на паузе стоит. Всё, что настраивается, — здесь же вверху;
//! сколько горит топливо — в `SURVIVAL.fire`, насколько слабеет огонь — в `survival::fuel`.

use std::f64::consts::TAU;
use std::fmt::Write;

use dreamland_core::math::{Point, exp, smoothstep};
use dreamland_core::protocol::Cell;
use dreamland_core::survival::fuel::{Burn, strength};

use crate::session::Session;
use crate::ui::{Area, Color, Look, Shadow, Ui, font, rgb, rgba};

/// Ближе — таймер появляется, дальше второго — пропадает, блоков от глаз игрока
const NEAR: f64 = 6.0;
pub const FAR: f64 = 7.5;
/// Появляется и пропадает за столько секунд
const COME: f64 = 0.25;
const LEAVE: f64 = 0.45;

/// Цвета по доле топлива и доли, где один сменяет другой. Переход плавный — столько в обе стороны от порога
const YELLOW: u32 = 0xff_d265;
const ORANGE: u32 = 0xff_9a3c;
const RED: u32 = 0xff_5240;
const HALF: f64 = 0.5;
const LOW: f64 = 0.2;
const BLEND: f64 = 0.04;

/// Полоска догоняет топливо: столько раз в секунду
const CATCH_UP: f64 = 5.0;
/// Подбросили — топлива стало больше хотя бы на столько секунд; вспышка длится столько
const FED: f64 = 2.0;
const FLASH: f64 = 0.6;
/// Мельче — задержка связи: часы не дёргаем, с
const SLACK: f64 = 0.3;
/// Мало топлива: пульс раз в столько секунд, на столько бледнеет
const BEAT: f64 = 1.3;
const PALE: f64 = 0.16;

/// Верх пламени и полширины, блоков: таймер выше его и на экране
const FLAME_TOP: f64 = 1.0;
const FLAME_HALF: f64 = 0.45;
/// Просвет между пламенем и таймером
const GAP: f32 = 10.0;
/// У верхнего края экрана таймер прижимается к пламени, но не ближе этого, и держится на столько от края
const TIGHT: f32 = 4.0;
const MARGIN: f32 = 8.0;

const HEIGHT: f32 = 37.0;
/// Уже таймер не бывает, а время от десяти минут его раздвигает
const WIDTH: f32 = 74.0;
const PAD: f32 = 11.0;
const RADIUS: f32 = 10.0;
const ICON: [f32; 2] = [13.0, 17.0];
const BAR: f32 = 4.0;
const BACK: Color = rgba(0x17_110c, 0.74);
const GROOVE: Color = rgba(0xff_e2b0, 0.17);
const DIGITS: f32 = 17.0;
const INK: &[Shadow] = &[(0.0, 1.0, rgba(0x12_0a05, 0.85), 0.0)];

/// Огонёк и светлая сердцевина: доли прямоугольника
const FLAME: [[f32; 2]; 17] = [
    [0.52, 0.0],
    [0.63, 0.13],
    [0.68, 0.27],
    [0.74, 0.37],
    [0.8, 0.28],
    [0.92, 0.45],
    [1.0, 0.64],
    [0.96, 0.8],
    [0.84, 0.93],
    [0.66, 1.0],
    [0.36, 1.0],
    [0.16, 0.93],
    [0.04, 0.8],
    [0.0, 0.63],
    [0.08, 0.45],
    [0.28, 0.27],
    [0.44, 0.13],
];
const CORE: [[f32; 2]; 9] =
    [[0.5, 0.0], [0.7, 0.3], [0.95, 0.55], [1.0, 0.75], [0.8, 1.0], [0.2, 1.0], [0.0, 0.75], [0.08, 0.5], [0.34, 0.28]];

/// Таймер одного костра
#[derive(Clone, Debug)]
pub struct Gauge {
    pub burn: Burn,
    /// Показанная доля догоняет настоящую
    share: f64,
    /// Костёр потух или сломан: таймер пропадает
    out: bool,
    near: bool,
    seen: f64,
    /// Осталось от вспышки, с
    flash: f64,
    beat: f64,
    text: String,
    clock: [u32; 2],
}

impl Gauge {
    pub fn new(burn: Burn) -> Self {
        let mut g = Self {
            burn,
            share: burn.share(),
            out: false,
            near: false,
            seen: 0.0,
            flash: 0.0,
            beat: 0.0,
            text: String::new(),
            clock: burn.clock(),
        };
        g.write();
        g
    }

    /// Сервер сказал, сколько осталось
    pub fn hear(&mut self, burn: Burn) {
        if self.out {
            *self = Self { seen: self.seen, ..Self::new(burn) }; // разожгли заново
            return;
        }
        let more = burn.left - self.burn.left;
        if more >= FED {
            self.flash = FLASH;
        }
        let left = if more.abs() < SLACK { self.burn.left } else { burn.left };
        self.burn = Burn { left, ..burn };
    }

    pub fn put_out(&mut self) {
        self.out = true;
    }

    /// Больше не нужен
    pub fn gone(&self) -> bool {
        self.out && self.seen <= 0.0
    }

    /// С какой силой рисовать огонь
    pub fn strength(&self) -> f64 {
        strength(self.share)
    }

    /// `far` — сколько блоков до костра; `None` — его не видно
    pub fn update(&mut self, dt: f64, far: Option<f64>) {
        if !self.out {
            self.burn.step(dt);
        }
        self.share += (self.burn.share() - self.share) * (1.0 - exp(-dt * CATCH_UP));
        self.flash = (self.flash - dt).max(0.0);
        self.beat = (self.beat + dt) % BEAT;
        self.near = !self.out && far.is_some_and(|d| d < if self.near { FAR } else { NEAR });
        self.seen = (self.seen + if self.near { dt / COME } else { -dt / LEAVE }).clamp(0.0, 1.0);
        self.write();
    }

    /// Надпись меняется раз в секунду
    fn write(&mut self) {
        let now = self.burn.clock();
        if self.text.is_empty() || now != self.clock {
            self.clock = now;
            self.text.clear();
            let _ = write!(self.text, "{}:{:02}", now[0], now[1]); // в строку пишется всегда
        }
    }

    /// Пульс 0…1: появляется, только когда топлива мало
    fn pulse(&self) -> f64 {
        let low = 1.0 - smoothstep(LOW - BLEND, LOW, self.share);
        low * (0.5 - 0.5 * (self.beat / BEAT * TAU).cos())
    }
}

fn mix(a: [f64; 3], b: [f64; 3], k: f64) -> [f64; 3] {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * k)
}

fn parts(c: u32) -> [f64; 3] {
    let [r, g, b, _] = rgb(c);
    [r, g, b].map(f64::from)
}

fn paint(c: [f64; 3], alpha: f64) -> Color {
    let [r, g, b] = c.map(|v| v.round() as u8);
    [r, g, b, (alpha.clamp(0.0, 1.0) * 255.0).round() as u8]
}

/// Цвет по доле топлива, 0…1
fn tone(share: f64) -> [f64; 3] {
    let warm = mix(parts(RED), parts(ORANGE), smoothstep(LOW - BLEND, LOW + BLEND, share));
    mix(warm, parts(YELLOW), smoothstep(HALF - BLEND, HALF + BLEND, share))
}

/// Середина и верх таймера: выше всего, что занимает на экране пламя
fn place(s: &Session, [x, y, z]: Cell, size: [f32; 2]) -> Option<[f32; 2]> {
    let [x, y, z] = [f64::from(x) + 0.5, f64::from(y), f64::from(z) + 0.5];
    let [mid, tip] = s.on_screen(Point::new(x, y + FLAME_TOP, z), size)?;
    let mut top = tip;
    for i in 0..8 {
        let side = |bit: i32| if i & bit == 0 { -FLAME_HALF } else { FLAME_HALF };
        let up = if i & 4 == 0 { 0.0 } else { FLAME_TOP };
        if let Some([_, v]) = s.on_screen(Point::new(x + side(1), y + up, z + side(2)), size) {
            top = top.min(v);
        }
    }
    let high = top - GAP - HEIGHT;
    Some([mid, high.max(MARGIN.min(tip - TIGHT - HEIGHT))])
}

/// Все таймеры, дальние — под ближними. `order` — рабочий список, чтобы не заводить его каждый кадр
pub fn draw(ui: &mut Ui, s: &Session, order: &mut Vec<(f64, Cell)>) {
    order.clear();
    let shown = s.gauges.iter().filter(|(_, g)| g.seen > 0.0);
    order.extend(shown.map(|(&c, _)| (s.camera.at.distance(Point::new(c[0].into(), c[1].into(), c[2].into())), c)));
    order.sort_unstable_by(|a, b| b.0.total_cmp(&a.0));
    for (_, cell) in order.iter() {
        if let Some((g, at)) = s.gauges.get(cell).zip(place(s, *cell, ui.size)) {
            one(ui, g, at);
        }
    }
}

fn one(ui: &mut Ui, g: &Gauge, [mid, high]: [f32; 2]) {
    let (pulse, flash) = (g.pulse(), smoothstep(0.0, 1.0, g.flash / FLASH));
    let color = mix(tone(g.share), [255.0; 3], flash * 0.6);
    let digits = font(DIGITS, 700, paint(mix(color, [255.0; 3], 0.25), 1.0), INK);
    let [tw, th] = ui.measure(&g.text, &digits, None);
    let row = ICON[0] + 6.0 + tw;
    let w = WIDTH.max((row + PAD * 2.0).ceil());
    // Угол — ровно на точке экрана: части таймера не дрожат друг относительно друга
    let scale = ui.scale;
    let snap = |v: f32| (v * scale).round() / scale;
    let area @ [x, y, _, h]: Area = [snap(mid - w / 2.0), snap(high), w, HEIGHT];

    ui.fade((smoothstep(0.0, 1.0, g.seen) * (1.0 - PALE * pulse)) as f32);
    // Тёплое сияние вокруг: чуть заметное, ярче на вспышке и пульсе
    ui.shadow(area, [0.0, 0.0], 14.0, paint(color, 0.16 + 0.5 * flash + 0.2 * pulse), RADIUS);
    let edge = paint(color, 0.55 + 0.45 * flash);
    ui.rect(area, &Look::fill(BACK).edge(1.5, edge).round(RADIUS));

    let left = snap(x + (w - row) / 2.0);
    let icon = [left, y + 6.0, ICON[0], ICON[1]];
    ui.shape("огонёк", &FLAME, icon, &Look::shade(paint(color, 1.0), paint(mix(color, parts(RED), 0.45), 1.0)));
    let core = [left + 3.5, y + 14.0, 6.0, 8.0];
    ui.shape("огонёк внутри", &CORE, core, &Look::fill(paint(mix(color, parts(0xff_f3c9), 0.75), 1.0)));
    ui.text([left + ICON[0] + 6.0, y + 6.0 + ((ICON[1] - th) / 2.0).round()], &g.text, &digits);

    let bar = [x + PAD, y + h - 6.0 - BAR, w - PAD * 2.0, BAR];
    ui.rect(bar, &Look::fill(GROOVE).round(BAR / 2.0));
    // Доля пикселя у полоски видна: конец ползёт, а не прыгает
    let part = bar[2] * g.share as f32;
    if part > 0.0 {
        let look = Look::shade(paint(mix(color, parts(RED), 0.25), 1.0), paint(color, 1.0)).turn(90.0);
        ui.clip([bar[0], bar[1], part, BAR]);
        ui.circle([bar[0], bar[1], part.max(BAR), BAR], &look.round(BAR / 2.0));
        ui.unclip();
    }
    ui.unfade();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(g: &mut Gauge, secs: f64, far: Option<f64>) {
        (0..(secs * 60.0).round() as usize).for_each(|_| g.update(1.0 / 60.0, far));
    }

    #[test]
    fn comes_and_goes_with_the_player() {
        let mut g = Gauge::new(Burn { left: 105.0, full: 105.0 });
        run(&mut g, 1.0, Some(NEAR + 0.5));
        assert_eq!(g.seen, 0.0, "издали не видно");
        g.update(0.05, Some(3.0));
        assert!(g.seen > 0.0 && g.seen < 1.0, "проявляется плавно");
        run(&mut g, 1.0, Some(NEAR + 0.5));
        assert_eq!(g.seen, 1.0, "на границе не мигает");
        run(&mut g, 1.0, None);
        assert_eq!(g.seen, 0.0, "за стеной не видно");
        assert!(!g.gone());
    }

    #[test]
    fn the_server_is_the_clock() {
        let mut g = Gauge::new(Burn { left: 105.0, full: 105.0 });
        assert_eq!(g.text, "1:45");
        run(&mut g, 10.5, None);
        assert_eq!(g.text, "1:35");
        g.hear(Burn { left: 94.6, full: 105.0 });
        assert_eq!((g.text.as_str(), g.flash), ("1:35", 0.0), "задержка связи часы не дёргает");
        g.hear(Burn { left: 80.0, full: 105.0 });
        g.update(0.0, None);
        assert_eq!(g.text, "1:20", "отстали — поправились");
    }

    #[test]
    fn new_fuel_flashes_and_grows() {
        let mut g = Gauge::new(Burn { left: 9.0, full: 90.0 });
        g.hear(Burn { left: 54.0, full: 90.0 });
        assert!(g.flash > 0.0);
        g.update(1.0 / 60.0, Some(2.0));
        assert!(g.share > 0.1 && g.share < 0.2, "полоска растёт, а не прыгает: {}", g.share);
        run(&mut g, 2.0, Some(2.0));
        assert!((g.share - g.burn.share()).abs() < 0.01 && g.flash == 0.0);
    }

    #[test]
    fn a_dead_fire_lets_the_timer_go() {
        let mut g = Gauge::new(Burn { left: 40.0, full: 90.0 });
        run(&mut g, 1.0, Some(2.0));
        g.put_out();
        g.update(0.1, Some(2.0));
        assert!(!g.gone() && g.seen < 1.0);
        let (left, seen) = (g.burn.left, g.seen);
        g.hear(Burn { left: 15.0, full: 15.0 });
        assert_eq!((g.burn.left, g.seen, g.flash), (15.0, seen, 0.0), "разожгли заново: было {left}");
        g.put_out();
        run(&mut g, 1.0, Some(2.0));
        assert!(g.gone());
    }

    #[test]
    fn colors_change_without_jumps() {
        assert_eq!((tone(1.0), tone(0.35), tone(0.1)), (parts(YELLOW), parts(ORANGE), parts(RED)));
        for i in 0..1000 {
            let (a, b) = (tone(f64::from(i) / 1000.0), tone(f64::from(i + 1) / 1000.0));
            assert!(a.iter().zip(b).all(|(a, b)| (a - b).abs() < 4.0), "скачок на {i}");
        }
        let still = Gauge::new(Burn { left: 50.0, full: 90.0 });
        assert_eq!(Gauge { beat: BEAT / 2.0, ..still }.pulse(), 0.0, "топлива хватает — не пульсирует");
    }
}
