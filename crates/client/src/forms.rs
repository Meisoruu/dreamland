//! Панели меню: заголовки, кнопки, поля, списки и ползунки столбиком. Вид — из макета автора (Dreamland.html).

use crate::field::Field;
use crate::ui::{Area, Color, Font, Key, Look, Shadow, To, Ui, font, id, rgb, rgba};

pub const CREAM: [u8; 4] = rgb(0xff_f1cd);
pub const SAND: [u8; 4] = CREAM;
pub const GOLD: [u8; 4] = rgb(0xff_da6d);
pub const TITLE: [u8; 4] = rgb(0xff_da76);
/// Рамка кнопок, полей и панелей
pub const LINE: [u8; 4] = rgb(0x82_976a);
/// Фон полей
const FIELD: [u8; 4] = rgba(0x11_2d23, 0.95);
const PRESSED: &[Shadow] = &[(1.0, 2.0, rgb(0x10_180b), 0.0)];
const ROUND: f32 = 5.0;
const GAP: f32 = 14.0;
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
    Button { height: 46.0, size: 17.0, weight: 700, on: true, danger: false, flat: false, mono: false, color: CREAM };

/// Пластина с рамкой, бликом сверху и тенью снизу; `drop` — ещё и приподнята над фоном
pub fn plate(ui: &mut Ui, area: Area, (from, to): (Color, Color), bright: bool, drop: bool) {
    let [x, y, w, h] = area;
    if drop {
        ui.shadow(area, [0.0, 9.0], 14.0, rgba(0, 0.333), ROUND);
        ui.rect([x, y + 6.0, w, h], &Look::fill(rgba(0x0a_181a, 0.733)).round(ROUND));
        ui.outline(area, 2.0, rgb(0x12_1e17), ROUND);
    }
    ui.rect(area, &Look::shade(from, to).edge(2.0, if bright { GOLD } else { LINE }).round(ROUND));
    ui.fill([x + 4.0, y + 2.0, w - 8.0, 2.0], rgba(0xff_ffff, 0.094));
    ui.rect([x + 2.0, y + h - 6.0, w - 4.0, 4.0], &Look::fill(rgba(0, 0.333)).round(2.0));
}

/// Кнопка в прямоугольнике. Текст внутри рисует вызвавший или [`Ui::label`]
pub fn frame(ui: &mut Ui, name: u64, area: Area, b: &Button) -> (bool, bool) {
    let t = if b.on { ui.touch(name, area, true) } else { crate::ui::Touch::default() };
    let [x, y, w, h] = area;
    let y = if t.held { y + 2.0 } else { y };
    let bright = t.hover || t.focus;
    let tone = |c: Color| if b.on { c } else { dull(c) };
    let (from, to) = match (b.danger || b.flat, bright) {
        (true, false) => (rgb(0x8a_3a32), rgb(0x66_2b27)),
        (true, true) => (rgb(0xa9_5643), rgb(0x77_3d34)),
        (false, true) => crate::front::LIT,
        (false, false) => (FIELD, FIELD),
    };
    plate(ui, [x, y, w, h], (tone(from), tone(to)), bright, h >= 44.0);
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

    /// Заголовок панели с чертой под ним
    pub fn h2(&mut self, text: &str) {
        let f = font(27.0, 700, CREAM, &[]);
        let h = self.ui.block([self.x, self.y], text, &f, self.w);
        self.ui.fill([self.x, self.y + h + 12.0, self.w, 2.0], rgb(0x74_895a));
        self.y += h + 14.0 + 20.0;
    }

    pub fn h3(&mut self, text: &str) {
        let f = font(18.0, 700, TITLE, &[]);
        let h = self.ui.measure(text, &f, None)[1];
        let at = self.place(h);
        self.ui.text([at[0], at[1]], text, &f);
        self.y -= 4.0;
    }

    pub fn paragraph(&mut self, text: &str, f: &Font) {
        if text.is_empty() {
            return;
        }
        let h = self.ui.block([self.x, self.y], text, f, self.w);
        self.y += h + self.gap;
    }

    pub fn note(&mut self, text: &str) {
        self.paragraph(text, &Font { line: 1.4, ..font(15.0, 400, SAND, &[]) });
    }

    pub fn strong(&mut self, text: &str) {
        self.paragraph(text, &Font { line: 1.4, ..font(15.0, 400, TITLE, &[]) });
    }

    pub fn error(&mut self, text: &str) {
        self.paragraph(text, &font(15.0, 400, rgb(0xff_c0a9), &[]));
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

    /// Подпись поля слева и её значение справа
    fn label(&mut self, text: &str, value: &str) {
        let f = font(16.0, 700, CREAM, &[]);
        let size = self.ui.text([self.x, self.y], text, &f);
        if !value.is_empty() {
            let room = self.w - size[0] - 10.0;
            let mut v = Font { color: TITLE, ..f };
            while v.size > 11.0 && self.ui.measure(value, &v, None)[0] > room {
                v.size -= 1.0;
            }
            self.ui.label([self.x + size[0] + 10.0, self.y, room, size[1]], value, &v, To::Right);
        }
        self.y += size[1] + 6.0;
    }

    fn sunk(&mut self, area: Area, focus: bool) {
        plate(self.ui, area, (FIELD, FIELD), focus, false);
    }

    /// Поле ввода с подписью. `true` — нажали Enter
    pub fn input(&mut self, name: &str, label: &str, field: &mut Field, hint: &str) -> bool {
        self.label(label, "");
        let area = self.place(40.0);
        let me = id(name);
        let focus = self.ui.focus == Some(me);
        self.sunk(area, focus);
        let [x, y, w, h] = area;
        self.ui.edit(me, [x + 14.0, y + 2.0, w - 28.0, h - 4.0], field, &font(16.0, 700, CREAM, &[]), hint);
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
        let f = font(16.0, 700, CREAM, &[]);
        self.ui.label([x + 14.0, y, w - 44.0, h], options.get(at).copied().unwrap_or_default(), &f, To::Left);
        self.ui.shape("стрелка", &ARROW, [x + w - 17.0, y + 17.0, 10.0, 6.0], &Look::fill(f.color));
        self.ui.list(me, area, options, at, &f, rgb(0x11_2d23))
    }

    /// Ползунок: новое значение
    pub fn slider(&mut self, name: &str, label: &str, bold: &str, (lo, hi, step): (f64, f64, f64), at: f64) -> Option<f64> {
        self.label(label, bold);
        let area = self.place(32.0);
        self.ui.slider(id(name), area, (lo, hi, step), at, rgb(0xff_ce68))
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
        let mut inner = Form { x, y, w: self.w - 2.0 * px - 4.0, gap: 4.0, ui: &mut *self.ui, tall: self.tall };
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
        let mut inner = Form { x: self.x, y: self.y - shift, w, gap, ui: &mut *self.ui, tall: self.tall };
        body(&mut inner);
        let real = inner.y - gap - (self.y - shift);
        self.ui.unclip();
        self.ui.keep_height(key, real.max(0.0));
        self.y += tall + self.gap;
    }
}

/// Уголок закрытого списка
pub const ARROW: [[f32; 2]; 6] = [[0.0, 0.2], [0.14, 0.0], [0.5, 0.62], [0.86, 0.0], [1.0, 0.2], [0.5, 1.0]];
pub const INFO: Look = Look::fill(rgba(0x12_231f, 0.55)).edge(2.0, rgba(0x74_895a, 0.6)).round(5.0);

/// Панель справа (или посреди окна, см. [`Ui::aside`]): высота — по содержимому, лишнее прокручивается
pub fn panel<R>(ui: &mut Ui, name: &str, wide: bool, mut body: impl FnMut(&mut Form) -> R) -> R {
    let [sw, sh] = ui.size;
    let w = (sw * 0.9).min(if wide { 600.0 } else { 435.0 });
    let pad = (sw * 0.03).clamp(20.0, 36.0) + 2.0;
    let key = id((name, "панель"));
    if ui.height(key).is_none() {
        // Первый раз: примерить невидимо, чтобы не прыгало
        ui.dry(|ui| {
            for _ in 0..2 {
                let mut f = Form { x: 0.0, y: 0.0, w: w - 2.0 * pad, gap: GAP, tall: sh, ui: &mut *ui };
                body(&mut f);
                let tall = f.y - GAP;
                ui.keep_height(key, tall);
            }
        });
    }
    let full = ui.height(key).unwrap_or(0.0) + 2.0 * pad;
    let h = full.min(sh * 0.9);
    let y = (sh - h) / 2.0;
    let (x, seen) = match ui.aside {
        Some((away, seen)) => (sw * 0.95 - w + (w + sw * 0.06) * away, seen),
        None => ((sw - w) / 2.0, 1.0),
    };
    let x = (x * ui.scale).round() / ui.scale;
    let area = [x, y, w, h];
    ui.panel = area;
    ui.fade(seen);
    ui.shadow(area, [0.0, 9.0], 14.0, rgba(0, 0.333), 8.0);
    ui.rect([x, y + 6.0, w, h], &Look::fill(rgba(0x0a_181a, 0.733)).round(8.0));
    ui.outline(area, 2.0, rgb(0x12_1e17), 8.0);
    ui.rect(area, &Look::shade(rgba(0x20_3e30, 0.98), rgba(0x0d_241d, 0.98)).turn(145.0).edge(2.0, LINE).round(8.0));
    let inside = [x + 2.0, y + 2.0, w - 4.0, h - 4.0];
    ui.fill([x + 7.0, y + 2.0, w - 14.0, 2.0], rgba(0xff_ffff, 0.094));
    // Сначала примеряем прокрутку: внутренние списки забирают колесо раньше, им — прошлый сдвиг
    let more = full > h + 0.5;
    let shift = if more { ui.scroll_place(key) } else { 0.0 };
    if more {
        ui.within(key, inside);
    }
    ui.clip(inside);
    let inner = w - 2.0 * pad - if more { BAR } else { 0.0 };
    let mut f = Form { x: x + pad, y: y + pad - shift, w: inner, gap: GAP, tall: sh, ui: &mut *ui };
    let out = body(&mut f);
    let tall = f.y - GAP - (y + pad - shift);
    ui.unclip();
    ui.keep_height(key, tall);
    if more {
        ui.scroll(key, inside, full - 4.0);
    }
    ui.unfade();
    out
}
