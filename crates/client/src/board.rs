//! Экраны по концептам автора: тёмно-зелёная панель, плашки со значками, заголовки из точек. Меры — точки экрана
//! 1920 × 1080, `k` — во сколько раз окно крупнее концепта.

use dreamland_art::front::{Sign, label_width, sign};

use crate::field::Field;
use crate::forms::{self, ARROW};
use crate::front::{dots, words};
use crate::ui::{Area, Color, Font, Id, Key, Look, Roam, Shadow, To, Ui, font, id, rgb, rgba};

pub const CREAM: Color = rgb(0xff_f1cd);
/// Подписи и пояснения
pub const SAND: Color = rgb(0xc6_c8a0);
pub const TROUBLE: Color = rgb(0xff_c0a9);
pub const GOLD: Color = rgb(0xf3_d98a);
const DROP: &[Shadow] = &[(0.0, 2.0, rgba(0, 0.55), 0.0)];
/// Экраны появляются и пропадают за столько секунд
pub const TURN: f64 = 0.15;

/// Краски плашки: рамка сверху и по бокам, перелив сверху вниз
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Face {
    pub top: Color,
    pub edge: Color,
    pub from: Color,
    pub to: Color,
}

const fn face(top: u32, edge: u32, from: u32, to: u32) -> Face {
    Face { top: rgb(top), edge: rgb(edge), from: rgb(from), to: rgb(to) }
}

pub const PLAIN: Face = face(0x93_a886, 0x78_8f6c, 0x0d_2e1f, 0x0b_2619);
/// Выбранное действие
pub const CHOSEN: Face = face(0xff_f5a0, 0xe8_d385, 0x4c_602e, 0x22_3e21);
/// Под мышью, но не выбрано
pub const HOVER: Face = face(0xd2_dcb4, 0xae_bd90, 0x1b_4430, 0x12_3324);
/// Главная кнопка экрана
pub const BRIGHT: Face = face(0xff_fcb5, 0xec_e181, 0x78_8226, 0x3f_4f19);
/// Удалить, выйти, закрыть
pub const DANGER: Face = face(0xff_cfa0, 0xe0_8f6a, 0x7a_3a2c, 0x4a_241d);
/// Поля и списки
pub const FIELD: Face = face(0x98_ae8c, 0x84_9d7b, 0x12_301f, 0x0c_261b);

/// Во сколько раз панель посреди окна крупнее, чем на концепте
pub fn zoom([w, h]: [f32; 2]) -> f32 {
    let grow = (w / 1920.0).min(h / 1080.0);
    if grow >= 1.0 { grow } else { (0.75 * h / 648.0).min(0.9 * w / 582.0).clamp(0.6, 1.0) }
}

/// Плашка: тень вниз, тёмная кромка, перелив и рамка, сверху она светлее
pub fn slab(ui: &mut Ui, area: Area, face: &Face, k: f32) {
    let [x, y, w, h] = area;
    let r = 8.0 * k;
    ui.shadow([x, y + k, w, h], [0.0, 3.0 * k], 6.0 * k, rgba(0, 0.42), r);
    ui.outline(area, 1.0, rgba(0x04_110a, 0.85), r);
    ui.rect(area, &Look::shade(face.from, face.to).edge(2.0, face.edge).round(r));
    let b = ui.border(2.0);
    ui.fill([x + r, y, w - 2.0 * r, b], face.top);
}

/// Большая панель
pub fn back(ui: &mut Ui, area: Area, k: f32, solid: f32) {
    let [x, y, w, _] = area;
    let r = 9.0 * k;
    ui.shadow(area, [0.0, 10.0 * k], 26.0 * k, rgba(0, 0.5), r);
    ui.outline(area, 2.0, rgba(0x04_100a, 0.85), r);
    ui.rect(area, &Look::shade(rgba(0x10_2c1d, solid), rgba(0x08_2016, solid)).edge(2.0, rgb(0x84_9669)).round(r));
    let b = ui.border(2.0);
    ui.fill([x + r, y, w - 2.0 * r, b], rgb(0xb2_c097));
}

/// Клетка значка: целое число точек экрана, если от этого он почти не меняется
fn cell(ui: &Ui, want: f32) -> f32 {
    let real = want * ui.scale;
    let whole = real.round().max(1.0);
    if (whole / real - 1.0).abs() <= 0.13 { whole / ui.scale } else { want }
}

/// Размер значка: клетка — две точки концепта
pub fn sign_size(ui: &Ui, what: Sign, k: f32) -> [f32; 2] {
    let c = cell(ui, 2.0 * k);
    what.size().map(|v| v * c)
}

/// Значок с тенью
pub fn draw_sign(ui: &mut Ui, what: Sign, area: Area, color: Color) {
    let Some(spot) = ui.stored(what, dots(ui, area), |w, h| sign(what, w, h)) else { return };
    let [x, y, w, h] = area;
    ui.turned(spot, [x, y + 2.0, w, h], 0.0, Some(rgba(0, 0.5)));
    ui.turned(spot, area, 0.0, Some(color));
}

/// Между словами заголовка — столько клеток
const GAP: f32 = 4.0;

/// Ширина заголовка в клетках, с полем в клетку по краям
pub fn title_width(text: &str) -> f32 {
    let words = text.split(' ');
    words.map(|w| label_width(w) - 2.0 + GAP).sum::<f32>() - GAP + 2.0
}

/// Заголовок из точек с серединой в `[x, y]`
pub fn title(ui: &mut Ui, text: &'static str, [x, y]: [f32; 2], want: f32) {
    let c = cell(ui, want);
    let (w, h) = (title_width(text) * c, 9.0 * c);
    let area = [x - w / 2.0, y - h / 2.0, w, h];
    let mut left = area[0];
    for word in text.split(' ') {
        let wide = label_width(word) * c;
        words(ui, word, [left, area[1], wide, h]);
        left += wide + (GAP - 2.0) * c;
    }
    if let Some(said) = &mut ui.said {
        said.push((text.to_owned(), area)); // нарисовано точками, а не буквами
    }
}

/// Кнопка: плашка, а на ней посередине значок и надпись
#[derive(Clone, Copy, Debug)]
pub struct Plank<'a> {
    pub text: &'a str,
    pub sign: Option<Sign>,
    pub size: f32,
    pub on: bool,
    pub face: Face,
    pub lit: Face,
}

pub fn plank(text: &str) -> Plank<'_> {
    Plank { text, sign: None, size: 28.0, on: true, face: PLAIN, lit: CHOSEN }
}

impl Plank<'_> {
    pub fn sign(self, sign: Sign) -> Self {
        Self { sign: Some(sign), ..self }
    }

    pub fn size(self, size: f32) -> Self {
        Self { size, ..self }
    }

    pub fn on(self, on: bool) -> Self {
        Self { on, ..self }
    }

    /// Нарисовать; `true` — нажали. Выключенная остаётся на месте и выбор не теряет
    pub fn show(&self, ui: &mut Ui, name: Id, area: Area, k: f32) -> bool {
        let t = ui.touch(name, area, true);
        let face = match (self.on, t.focus, t.hover) {
            (true, true, _) => self.lit,
            (true, false, true) if !ui.follows() => HOVER,
            _ => self.face,
        };
        slab(ui, area, &face, k);
        // Главная кнопка яркая и без выбора: он виден по второй обводке
        if t.focus && self.on && self.lit == BRIGHT {
            ui.outline(area, 2.0, forms::GOLD, 8.0 * k);
        }
        let [x, y, w, h] = area;
        let y = y + if t.held && self.on { 2.0 * k } else { 0.0 };
        if !self.on {
            ui.fade(0.5);
        }
        let icon = self.sign.map(|s| (s, sign_size(ui, s, k * (self.size / 28.0).max(0.7))));
        let side = icon.map_or(0.0, |i| i.1[0] + if self.text.is_empty() { 0.0 } else { 1.25 * self.size * k });
        let room = w - 24.0 * k - side;
        let mut f = font((self.size * k).max(12.0), 700, CREAM, DROP);
        let mut wide = ui.measure(self.text, &f, None)[0];
        while wide > room && f.size > 11.0 {
            f.size -= 1.0;
            wide = ui.measure(self.text, &f, None)[0];
        }
        let wide = wide.min(room);
        let left = x + (w - side - wide) / 2.0;
        if let Some((s, [sw, sh])) = icon {
            draw_sign(ui, s, [left, y + (h - sh) / 2.0, sw, sh], if s == Sign::Play { GOLD } else { CREAM });
        }
        ui.label([left + side, y, wide + 1.0, h], self.text, &f, To::Left);
        if !self.on {
            ui.unfade();
        }
        t.click && self.on
    }
}

/// Содержимое панели посреди окна, столбиком
pub struct Sheet<'a> {
    pub ui: &'a mut Ui,
    pub k: f32,
    /// Отступы: 1 — как на концепте, меньше — окно низкое
    air: f32,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    /// Сколько заняли строки и сколько отступы, меры концепта
    solid: f32,
    loose: f32,
}

impl Sheet<'_> {
    /// Место для строки
    pub fn place(&mut self, h: f32) -> Area {
        let at = [self.x, self.y, self.w, h * self.k];
        self.y += h * self.k;
        self.solid += h;
        at
    }

    pub fn space(&mut self, h: f32) {
        self.y += h * self.k * self.air;
        self.loose += h;
    }

    /// Крупный заголовок; длинный — мельче
    pub fn title(&mut self, text: &'static str, cell: f32) {
        let cell = cell.min(self.w / self.k / title_width(text));
        let [x, y, w, h] = self.place(9.0 * cell);
        title(self.ui, text, [x + w / 2.0, y + h / 2.0], cell * self.k);
    }

    /// Абзац с переносом строк
    pub fn text(&mut self, text: &str, size: f32, color: Color, to: To) {
        if text.is_empty() {
            return;
        }
        let f = Font { line: 1.32, ..font((size * self.k).max(12.0), 600, color, &[]) };
        let h = self.ui.measure(text, &f, Some(self.w))[1];
        let at = self.place(h / self.k);
        if to == To::Middle {
            self.ui.paragraph(at, text, &f);
        } else {
            self.ui.block([at[0], at[1]], text, &f, self.w);
        }
    }

    /// Строка, лишнее — многоточием
    pub fn line(&mut self, text: &str, size: f32, color: Color, to: To) {
        let at = self.place((size * 1.32).round());
        self.ui.label(at, text, &font((size * self.k).max(12.0), 600, color, &[]), to);
    }

    pub fn rule(&mut self, color: Color) {
        let [x, y, w, _] = self.place(2.0);
        let b = self.ui.border(2.0 * self.k.max(0.5));
        self.ui.fill([x, y, w, b], color);
    }

    pub fn plank(&mut self, name: &str, h: f32, p: &Plank) -> bool {
        let area = self.place(h);
        p.show(self.ui, id(name), area, self.k)
    }

    /// Кнопки в ряд; номер нажатой
    pub fn planks(&mut self, h: f32, list: &[(&str, Plank)]) -> Option<usize> {
        let [x, y, w, h] = self.place(h);
        let gap = 14.0 * self.k;
        let side = (w - gap * (list.len() - 1) as f32) / list.len() as f32;
        let mut hit = None;
        for (n, (name, p)) in list.iter().enumerate() {
            if p.show(self.ui, id(name), [x + n as f32 * (side + gap), y, side, h], self.k) {
                hit = Some(n);
            }
        }
        hit
    }

    /// Поле ввода с подписью сверху. `true` — нажали Enter
    pub fn field(&mut self, name: &str, label: &str, field: &mut Field, hint: &str) -> bool {
        self.line(label, 19.0, SAND, To::Left);
        self.space(4.0);
        let area = self.place(52.0);
        self.field_in(name, area, field, hint)
    }

    pub fn field_in(&mut self, name: &str, area: Area, field: &mut Field, hint: &str) -> bool {
        let (me, k) = (id(name), self.k);
        let focus = self.ui.focus == Some(me);
        slab(
            self.ui,
            area,
            &Face {
                top: if focus { CHOSEN.top } else { FIELD.top },
                edge: if focus { CHOSEN.edge } else { FIELD.edge },
                ..FIELD
            },
            k,
        );
        let [x, y, w, h] = area;
        let pad = 18.0 * k;
        let f = font((23.0 * k).max(13.0), 600, CREAM, &[]);
        self.ui.edit(me, [x + pad, y + 2.0, w - 2.0 * pad, h - 4.0], field, &f, hint);
        focus && self.ui.events.keys.contains(&Key::Enter)
    }

    /// Выпадающий список в прямоугольнике: новый номер
    pub fn select_in(&mut self, name: &str, area: Area, options: &[&str], at: usize) -> Option<usize> {
        let (me, k) = (id(name), self.k);
        let ui = &mut *self.ui;
        let lit = ui.list_open(me) || ui.focus == Some(me);
        let hover = ui.over(area) && !ui.follows();
        slab(
            ui,
            area,
            if lit {
                &CHOSEN
            } else if hover {
                &HOVER
            } else {
                &FIELD
            },
            k,
        );
        let [x, y, w, h] = area;
        let f = font((23.0 * k).max(13.0), 600, CREAM, &[]);
        ui.label([x + 24.0 * k, y, w - 72.0 * k, h], options.get(at).copied().unwrap_or_default(), &f, To::Left);
        let side = [18.0 * k, 11.0 * k];
        ui.shape("стрелка", &ARROW, [x + w - 24.0 * k - side[0], y + (h - side[1]) / 2.0, side[0], side[1]], &Look::fill(CREAM));
        ui.list_round(me, area, options, at, &f, rgb(0x0e_2a1d), 6.0 * k)
    }

    /// Прокручиваемое окошко
    pub fn listing(&mut self, name: &str, h: f32, mut body: impl FnMut(&mut Sheet)) {
        let key = id((name, "список"));
        let area = self.place(h);
        let full = self.ui.height(key).unwrap_or(0.0);
        let more = full > area[3] + 0.5;
        let shift = self.ui.scroll_soft(key, area, full, self.k);
        self.ui.clip(area);
        let w = area[2] - if more { 24.0 * self.k } else { 0.0 };
        let y = area[1] - shift;
        let mut s = Sheet { x: area[0], y, w, k: self.k, air: 1.0, solid: 0.0, loose: 0.0, ui: &mut *self.ui };
        body(&mut s);
        let real = s.y - y;
        self.ui.unclip();
        self.ui.keep_height(key, real);
    }

    /// Список с подписью сверху
    pub fn select(&mut self, name: &str, label: &str, options: &[&str], at: usize) -> Option<usize> {
        self.line(label, 19.0, SAND, To::Left);
        self.space(4.0);
        let area = self.place(52.0);
        self.select_in(name, area, options, at)
    }
}

/// Поля панели по бокам и сверху, меры концепта
const PAD: [f32; 2] = [38.0, 33.0];
/// Сквозь панель немного видно мир
pub const GLASS: f32 = 0.95;
/// Панель поверх другой панели: её надписи просвечивать не должны
pub const WALL: f32 = 0.99;

/// Панель посреди окна, высота — по содержимому. В низком окне сначала сжимаются отступы, потом буквы, а что не влезло
/// и так — прокручивается. `solid` — насколько панель плотная: [`GLASS`] или [`WALL`]
pub fn sheet<R>(ui: &mut Ui, name: &str, wide: f32, solid: f32, how: Roam, mut body: impl FnMut(&mut Sheet) -> R) -> R {
    let keys = [id((name, "лист: строки")), id((name, "лист: отступы"))];
    let view = id((name, "лист"));
    let [sw, sh] = ui.size;
    ui.roam(how);
    if ui.height(keys[0]).is_none() {
        // Первый раз — примерить невидимо
        let k = zoom(ui.size);
        ui.dry(|ui| {
            for _ in 0..2 {
                let w = (wide - 2.0 * PAD[0]) * k;
                let mut s = Sheet { x: 0.0, y: 0.0, w, k, air: 1.0, solid: 0.0, loose: 0.0, ui: &mut *ui };
                body(&mut s);
                let (solid, loose) = (s.solid, s.loose);
                ui.keep_height(keys[0], solid);
                ui.keep_height(keys[1], loose);
            }
        });
    }
    let [rows, loose] = keys.map(|key| ui.height(key).unwrap_or(0.0));
    let loose = loose + 2.0 * PAD[1];
    let room = sh - 16.0;
    let mut k = zoom(ui.size);
    let air = ((room / k - rows) / loose).clamp(0.35, 1.0);
    let need = rows + loose * air;
    if need * k > room {
        k = (room / need).max(0.6);
    }
    let (w, full) = ((wide * k).min(sw * 0.96), need * k);
    let h = full.min(room);
    let [x, y] = [(sw - w) / 2.0, (sh - h) / 2.0].map(|v| (v * ui.scale).round() / ui.scale);
    let area = [x, y, w, h];
    ui.panel = area;
    back(ui, area, k, solid);
    let more = full > h + 0.5;
    let inside = [x + 2.0, y + 2.0, w - 4.0, h - 4.0];
    let shift = if more { ui.scroll_soft(view, inside, full - 4.0, k) } else { 0.0 };
    ui.clip(inside);
    let pad = PAD.map(|v| v * k);
    let mut s =
        Sheet { x: x + pad[0], y: y + pad[1] * air - shift, w: w - 2.0 * pad[0], k, air, solid: 0.0, loose: 0.0, ui: &mut *ui };
    let out = body(&mut s);
    let (solid, loose) = (s.solid, s.loose);
    ui.unclip();
    ui.keep_height(keys[0], solid);
    ui.keep_height(keys[1], loose);
    out
}
