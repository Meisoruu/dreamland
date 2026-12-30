//! Панели меню: заголовки, кнопки, поля, списки и ползунки столбиком. Вид — из прежнего `style.css`.

use crate::field::Field;
use crate::ui::{Area, Color, Font, Key, Look, Shadow, To, Ui, font, id, rgb, rgba};

pub const CREAM: [u8; 4] = rgb(0xff_f4d8);
pub const SAND: [u8; 4] = rgb(0xf4_ecd5);
pub const GOLD: [u8; 4] = rgb(0xef_c77b);
pub const TITLE: [u8; 4] = rgb(0xff_e2a2);
const FRAME: [u8; 4] = rgb(0x17_2b25);
const BLACK: &[Shadow] = &[(1.0, 1.0, rgb(0), 0.0)];
const CARVED: &[Shadow] = &[(0.0, 3.0, rgb(0x69_452d), 0.0), (0.0, 6.0, rgb(0x18_2a25), 0.0)];
const PRESSED: &[Shadow] = &[(0.0, 2.0, rgba(0x13_231d, 0.9), 0.0)];
const GAP: f32 = 10.0;
/// Полоса прокрутки забирает место у содержимого
const BAR: f32 = 17.0;

/// Вид кнопки
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Button {
    pub height: f32,
    pub size: f32,
    pub weight: u16,
    pub on: bool,
    pub danger: bool,
    /// Плоская тёмная: «выгнать»
    pub flat: bool,
    pub mono: bool,
    pub color: [u8; 4],
}

pub const BUTTON: Button =
    Button { height: 46.0, size: 17.0, weight: 700, on: true, danger: false, flat: false, mono: false, color: rgb(0xff_f5dc) };

/// Кнопка в прямоугольнике. Текст внутри рисует вызвавший или [`Ui::label`]
pub fn frame(ui: &mut Ui, name: u64, area: Area, b: &Button) -> (bool, bool) {
    let t = if b.on { ui.touch(name, area, true) } else { crate::ui::Touch::default() };
    let [x, y, w, h] = area;
    let y = if t.held { y + 2.0 } else { y };
    let area = [x, y, w, h];
    let bright = t.hover || t.focus;
    let drop = if bright { (3.0, 0.55) } else { (2.0, 0.45) };
    let tone = |c: Color| if b.on { c } else { dull(c) };
    if !b.flat {
        ui.fill([x, y + h, w, drop.0], tone(rgba(0x0a_1714, drop.1)));
    }
    if bright {
        ui.outline(area, 2.0, GOLD, 0.0);
    }
    let (from, to) = match (b.danger, bright) {
        (true, false) => (0xa9_5643, 0x77_3d34),
        (true, true) => (0xa9_5643, 0x77_3d34),
        (false, true) => (0x82_965d, 0x5a_754c),
        (false, false) => (0x66_875d, 0x46_6447),
    };
    let look = if b.flat && !bright { Look::fill(rgb(0x8a_3a32)) } else { Look::shade(tone(rgb(from)), tone(rgb(to))) };
    ui.rect(area, &look.edge(2.0, tone(FRAME)));
    if !b.flat || bright {
        let (light, dark) = if bright { (rgba(0xff_f0be, 0.58), 0.55) } else { (rgba(0xee_e0aa, 0.36), 0.65) };
        ui.bevel([x + 2.0, y + 2.0, w - 4.0, h - 4.0], ([2.0, 2.0], tone(light)), ([2.0, 3.0], tone(rgba(0x1a_2d22, dark))));
    }
    (t.click, t.held)
}

/// Выключенное: краски почти нет
fn dull(c: Color) -> Color {
    const KEEP: f32 = 0.55;
    let [r, g, b] = [0, 1, 2].map(|k| f32::from(c[k]));
    let gray = (0.2126 * r + 0.7152 * g + 0.0722 * b) * (1.0 - KEEP);
    let [r, g, b] = [r, g, b].map(|v| (gray + v * KEEP).round() as u8);
    [r, g, b, c[3]]
}

pub fn button(ui: &mut Ui, name: u64, area: Area, text: &str, b: &Button) -> bool {
    if !b.on {
        ui.fade(0.48);
    }
    let (click, held) = frame(ui, name, area, b);
    let [x, y, w, h] = area;
    let f = Font { mono: b.mono, ..font(b.size, b.weight, if b.on { b.color } else { dull(b.color) }, PRESSED) };
    ui.label([x + 6.0, if held { y + 2.0 } else { y }, w - 12.0, h], text, &f, To::Middle);
    if !b.on {
        ui.unfade();
    }
    click
}

/// Столбик внутри панели
pub struct Form<'a> {
    pub ui: &'a mut Ui,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    /// Высота окна, на которую равняются списки
    pub tall: f32,
    /// Чёрные поля паузы
    pub dark: bool,
    gap: f32,
}

impl Form<'_> {
    /// Место для следующей строки
    pub fn place(&mut self, h: f32) -> Area {
        let at = [self.x, self.y, self.w, h];
        self.y += h + self.gap;
        at
    }

    pub fn space(&mut self, h: f32) {
        self.y += h;
    }

    pub fn title(&mut self, text: &str, size: f32) {
        let f = Font { spacing: 0.04, ..font(size, 900, TITLE, CARVED) };
        let h = self.ui.measure(text, &f, None)[1];
        let area = self.place(h);
        self.ui.label(area, text, &f, To::Middle);
        self.y += 14.0;
    }

    pub fn h2(&mut self, text: &str) {
        let size = (self.ui.size[0] * 0.06).clamp(24.0, 30.0);
        self.title(text, size);
    }

    pub fn h3(&mut self, text: &str) {
        let f = font(15.0, 800, CREAM, BLACK);
        let h = self.ui.measure(text, &f, None)[1];
        let at = self.place(h);
        self.ui.text([at[0], at[1]], text, &f);
        self.y -= 4.0; // отступ заголовка 6
    }

    pub fn paragraph(&mut self, text: &str, f: &Font) {
        if text.is_empty() {
            return;
        }
        let h = self.ui.block([self.x, self.y], text, f, self.w);
        self.y += h + self.gap;
    }

    pub fn note(&mut self, text: &str) {
        self.paragraph(text, &Font { line: 1.4, ..font(13.0, 400, SAND, BLACK) });
    }

    pub fn strong(&mut self, text: &str) {
        self.paragraph(text, &Font { line: 1.4, ..font(13.0, 400, rgb(0xff_e3a4), BLACK) });
    }

    pub fn error(&mut self, text: &str) {
        self.paragraph(text, &font(14.0, 400, rgb(0xff_c0a9), BLACK));
    }

    pub fn button(&mut self, text: &str) -> bool {
        self.button_as(text, text, &BUTTON)
    }

    pub fn button_as(&mut self, name: &str, text: &str, b: &Button) -> bool {
        let area = self.place(b.height);
        button(self.ui, id(name), area, text, b)
    }

    /// Кнопки в ряд; возвращает номер нажатой
    pub fn row(&mut self, list: &[(&str, &str, Button)]) -> Option<usize> {
        let [x, y, w, h] = self.place(46.0);
        let n = list.len() as f32;
        let side = (w - 8.0 * (n - 1.0)) / n;
        let hits = list
            .iter()
            .enumerate()
            .filter(|(i, (name, text, b))| button(self.ui, id(name), [x + *i as f32 * (side + 8.0), y, side, h], text, b));
        hits.map(|h| h.0).last()
    }

    /// Следующее поле — вплотную, без промежутка
    pub fn tight(&mut self) {
        self.y -= self.gap;
    }

    /// Подпись поля: обычная часть и жирная
    fn label(&mut self, text: &str, bold: &str) {
        let color = if self.dark { CREAM } else { SAND };
        let f = font(14.0, 400, color, BLACK);
        let b = font(14.0, 700, color, BLACK);
        let size = self.ui.text([self.x, self.y], text, &f);
        if !bold.is_empty() {
            self.ui.text([self.x + size[0], self.y], bold, &b);
        }
        self.y += size[1] + 6.0;
    }

    fn sunk(&mut self, area: Area, focus: bool) {
        let [x, y, w, _] = area;
        let (fill, edge) = match (self.dark, focus) {
            (true, false) => (rgb(0), rgb(0xa0_a0a0)),
            (true, true) => (rgb(0), rgb(0xff_ffff)),
            (false, false) => (rgb(0x1b_302c), rgb(0x84_977d)),
            (false, true) => (rgb(0x1b_302c), GOLD),
        };
        if focus && !self.dark {
            self.ui.outline(area, 2.0, rgba(0xef_c77b, 0.25), 0.0);
        }
        self.ui.rect(area, &Look::fill(fill).edge(2.0, edge));
        if !self.dark && !focus {
            self.ui.fill([x + 2.0, y + 2.0, w - 4.0, 2.0], rgba(0, 0.28));
        }
    }

    /// Поле ввода с подписью. `true` — нажали Enter
    pub fn input(&mut self, name: &str, label: &str, field: &mut Field, hint: &str) -> bool {
        self.label(label, "");
        let area = self.place(40.0);
        let me = id(name);
        let focus = self.ui.focus == Some(me);
        self.sunk(area, focus);
        let [x, y, w, h] = area;
        let color = rgb(0xff_f7e6);
        self.ui.edit(me, [x + 12.0, y + 2.0, w - 24.0, h - 4.0], field, &font(16.0, 400, color, &[]), hint);
        focus && self.ui.events.keys.contains(&Key::Enter)
    }

    /// Выбор из списка: новый номер
    pub fn select(&mut self, name: &str, label: &str, bold: &str, options: &[&str], at: usize) -> Option<usize> {
        self.label(label, bold);
        let area = self.place(40.0);
        let me = id(name);
        let open = self.ui.list_open(me);
        let focus = open || self.ui.focus == Some(me);
        self.sunk(area, focus);
        let [x, y, w, h] = area;
        let f = font(16.0, 400, if self.dark { rgb(0xff_ffff) } else { rgb(0xff_f7e6) }, &[]);
        self.ui.label([x + 14.0, y, w - 44.0, h], options.get(at).copied().unwrap_or_default(), &f, To::Left);
        self.ui.shape("стрелка", &ARROW, [x + w - 17.0, y + 17.0, 10.0, 6.0], &Look::fill(f.color));
        self.ui.list(me, area, options, at, &f, if self.dark { rgb(0x20_2020) } else { rgb(0x1b_302c) })
    }

    /// Ползунок: новое значение
    pub fn slider(&mut self, name: &str, label: &str, bold: &str, (lo, hi, step): (f64, f64, f64), at: f64) -> Option<f64> {
        self.label(label, bold);
        let area = self.place(32.0);
        self.ui.slider(id(name), area, (lo, hi, step), at, GOLD)
    }

    pub fn check(&mut self, name: &str, label: &str, on: bool) -> bool {
        self.label(label, "");
        let [x, y, ..] = self.place(24.0);
        let area = [x, y, 24.0, 24.0];
        let t = self.ui.touch(id(name), area, true);
        self.sunk(area, t.hover || t.focus);
        if on {
            const TICK: [[f32; 2]; 6] = [[0.0, 0.55], [0.16, 0.38], [0.38, 0.62], [0.84, 0.08], [1.0, 0.24], [0.38, 0.95]];
            self.ui.shape("галочка", &TICK, [x + 5.0, y + 5.0, 14.0, 14.0], &Look::fill(GOLD));
        }
        t.click
    }

    /// Рамка вокруг строк: сведения сервера, игроки
    pub fn boxed<R>(&mut self, name: &str, pad: [f32; 2], look: &Look, mut body: impl FnMut(&mut Form) -> R) -> R {
        let key = id((name, "рамка"));
        let [px, py] = pad;
        let known = self.ui.height(key);
        let h = known.unwrap_or(0.0);
        let area = [self.x, self.y, self.w, h];
        self.ui.rect(area, look);
        let (x, y) = (self.x + px + 2.0, self.y + py + 2.0);
        let mut inner = Form { x, y, w: self.w - 2.0 * px - 4.0, gap: 4.0, ui: &mut *self.ui, tall: self.tall, dark: self.dark };
        let out = body(&mut inner);
        let real = inner.y - inner.gap + py + 2.0 - self.y;
        self.ui.keep_height(key, real);
        self.y += real + self.gap;
        out
    }

    /// Прокручиваемый список не выше `most`
    pub fn listing(&mut self, name: &str, most: f32, (gap, pad): (f32, f32), mut body: impl FnMut(&mut Form)) {
        let key = id((name, "список"));
        let full = self.ui.height(key).unwrap_or(0.0);
        let tall = full.min(most);
        let area = [self.x, self.y, self.w, tall];
        let shift = self.ui.scroll(key, area, full);
        self.ui.clip(area);
        let w = self.w - pad - if full > most { BAR } else { 0.0 };
        let mut inner = Form { x: self.x, y: self.y - shift, w, gap, ui: &mut *self.ui, tall: self.tall, dark: self.dark };
        body(&mut inner);
        let real = inner.y - gap - (self.y - shift);
        self.ui.unclip();
        self.ui.keep_height(key, real.max(0.0));
        self.y += tall + self.gap;
    }
}

/// Уголок закрытого списка
pub const ARROW: [[f32; 2]; 6] = [[0.0, 0.2], [0.14, 0.0], [0.5, 0.62], [0.86, 0.0], [1.0, 0.2], [0.5, 1.0]];
pub const INFO: Look = Look::fill(rgba(0x12_231f, 0.55)).edge(2.0, rgba(0x0c_1c18, 0.9));

/// Панель посреди окна: высота — по содержимому, лишнее прокручивается
pub fn panel<R>(ui: &mut Ui, name: &str, wide: bool, dark: bool, mut body: impl FnMut(&mut Form) -> R) -> R {
    let [sw, sh] = ui.size;
    let w = (sw - 32.0).min(if wide { 600.0 } else { 420.0 });
    let pad = (sw * 0.035).clamp(18.0, 30.0) + 3.0;
    let key = id((name, "панель"));
    if ui.height(key).is_none() {
        // Первый раз: примерить невидимо, чтобы не прыгало
        ui.dry(|ui| {
            for _ in 0..2 {
                let mut f = Form { x: 0.0, y: 0.0, w: w - 2.0 * pad, gap: GAP, tall: sh, dark, ui: &mut *ui };
                body(&mut f);
                let tall = f.y - GAP;
                ui.keep_height(key, tall);
            }
        });
    }
    let full = ui.height(key).unwrap_or(0.0) + 2.0 * pad;
    let h = full.min(sh - 48.0);
    let (x, y) = ((sw - w) / 2.0, (sh - h) / 2.0);
    let area = [x, y, w, h];
    ui.shadow(area, [0.0, 18.0], 42.0, rgba(0x0a_1615, 0.38), 0.0);
    ui.fill([x, y + 6.0, w, h], rgba(0x0c_1915, 0.65));
    let look = Look::shade(rgba(0x34_4e42, 0.97), rgba(0x1b_2d29, 0.98)).turn(155.0).edge(3.0, FRAME);
    ui.rect(area, &look);
    let inside = [x + 3.0, y + 3.0, w - 6.0, h - 6.0];
    ui.inset(inside, 2.0, rgba(0xef_c77b, 0.34), 0.0);
    // Сначала примеряем прокрутку: внутренние списки забирают колесо раньше, им — прошлый сдвиг
    let more = full > h + 0.5;
    let shift = if more { ui.scroll_place(key) } else { 0.0 };
    ui.clip(inside);
    let inner = w - 2.0 * pad - if more { BAR } else { 0.0 };
    let mut f = Form { x: x + pad, y: y + pad - shift, w: inner, gap: GAP, tall: sh, dark, ui: &mut *ui };
    let out = body(&mut f);
    let tall = f.y - GAP - (y + pad - shift);
    ui.unclip();
    ui.keep_height(key, tall);
    if more {
        ui.scroll(key, inside, full - 6.0);
    }
    out
}
