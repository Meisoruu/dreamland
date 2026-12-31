//! Главный экран: живой фон, логотип, пять кнопок, ник и версия. Вид и меры — из макета автора (Dreamland.html).

use std::sync::mpsc::{Receiver, channel};

use dreamland_art::front::{LOGO, Sign, haze, label, label_width, logo, photo, shadow, sign};
use dreamland_art::models;
use dreamland_art::paper::Spot;
use dreamland_art::shelf::Picture;
use dreamland_core::config::VERSION;

use crate::forms::{CREAM, plate};
use crate::settings::Settings;
use crate::ui::{Area, Color, Key, Look, Shadow, To, Ui, font, id, rgb, rgba};

/// Фон выступает за окно с каждой стороны, доля окна
const MORE: f32 = 0.08;
/// Снимок режется на куски: страница картинок меньше него
const COLS: u32 = 2;
const ROWS: u32 = 4;
const SPARKS: usize = 26;
/// Меню отходит в сторону за столько секунд
const ASIDE: f32 = 0.32;
const FOOT: &[Shadow] = &[(1.0, 2.0, rgb(0), 0.0)];
const DARK: &[Shadow] = &[(1.0, 2.0, rgb(0x10_180b), 0.0)];

const BUTTONS: [(&str, Sign, Choice); 5] = [
    ("Продолжить", Sign::Continue, Choice::Continue),
    ("Одиночная игра", Sign::Single, Choice::Single),
    ("Сетевая игра", Sign::Network, Choice::Network),
    ("Настройки", Sign::Settings, Choice::Settings),
    ("Выход", Sign::Quit, Choice::Quit),
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Choice {
    Continue,
    Single,
    Network,
    Settings,
    Quit,
    Profile,
}

/// Который снимок и размытие, десятые его точки
type Shot = (usize, u32);

#[derive(Default)]
pub struct Front {
    /// Лицо своего скина; задаётся до первого кадра
    pub face: Option<Picture>,
    /// Подсвеченная кнопка и насколько каждая сдвинута
    index: usize,
    shifts: [f32; 5],
    /// 0 — меню на месте, 1 — отошло: открыта панель
    aside: f32,
    /// Фон идёт за мышью, доли от полного хода
    drift: [f32; 2],
    /// Снимок и он же маленький, сильно размытый — под список миров
    ready: Option<(Shot, Picture, Picture)>,
    job: Option<(Shot, Receiver<Option<(Picture, Picture)>>)>,
    /// Куски снимка на страницах картинок: чьи они
    spots: Vec<Spot>,
    hazy: Option<Spot>,
    placed: Option<(Shot, u32)>,
}

/// Плавно с обоих концов
pub fn ease(k: f32) -> f32 {
    let k = k.clamp(0.0, 1.0);
    k * k * (3.0 - 2.0 * k)
}

/// Дробная часть: места и времена искр
fn chance(n: usize, k: f32) -> f32 {
    ((n as f32 + 1.0) * k).fract()
}

impl Front {
    /// Взять готовый снимок или заказать его в стороне
    fn load(&mut self, want: Shot, at_once: bool) {
        if let Some((shot, wait)) = &self.job {
            match wait.try_recv() {
                Ok(p) => {
                    self.ready = p.map(|p| (*shot, p.0, p.1)).or(self.ready.take());
                    self.job = None;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => self.job = None,
                Err(_) => return,
            }
        }
        if self.ready.as_ref().is_some_and(|r| r.0 == want) {
            return;
        }
        let make = move || photo(want.0, want.1 as f32 / 10.0).map(|p| (haze(&p), p)).map(|(hazy, p)| (p, hazy));
        if at_once {
            self.ready = make().map(|p| (want, p.0, p.1));
            return;
        }
        let (tell, wait) = channel();
        match std::thread::Builder::new().name("фон меню".into()).spawn(move || drop(tell.send(make()))) {
            Ok(_) => self.job = Some((want, wait)),
            Err(e) => log::warn!("Фон меню не загрузился: {e}"),
        }
    }

    /// Разложить снимок по страницам; у каждого куска по точке соседей с краю, поэтому швов нет
    fn place(&mut self, ui: &mut Ui) {
        let Some((shot, p, hazy)) = &self.ready else { return };
        let epoch = ui.paper.atlas.epoch;
        if self.placed == Some((*shot, epoch)) {
            return;
        }
        if self.placed.is_none_or(|s| s.1 != epoch) {
            self.spots.clear();
            self.hazy = None;
        }
        match self.hazy {
            Some(spot) => ui.restore(spot, hazy),
            None => self.hazy = ui.paper.atlas.picture(hazy),
        }
        let (w, h) = (p.width / COLS, p.height / ROWS);
        for n in 0..COLS * ROWS {
            let (left, top) = ((n % COLS * w) as i32 - 1, (n / COLS * h) as i32 - 1);
            let mut part = Picture::new(w + 2, h + 2);
            for y in 0..h + 2 {
                let from = (top + y as i32).clamp(0, p.height as i32 - 1) as u32;
                for x in 0..w + 2 {
                    part.set(x, y, p.at((left + x as i32).clamp(0, p.width as i32 - 1) as u32, from));
                }
            }
            match self.spots.get(n as usize) {
                Some(&spot) => ui.restore(spot, &part),
                None => self.spots.extend(ui.paper.atlas.picture(&part)),
            }
        }
        self.placed = Some((*shot, epoch));
    }

    /// Фон во всё окно; `soft` — насколько он размыт, 0…1
    pub fn background(&mut self, ui: &mut Ui, set: &Settings, soft: f32) {
        let [w, h] = ui.size;
        ui.fill([0.0, 0.0, w, h], rgb(0x17_2d22));
        let to = ui.events.at.map_or([0.0; 2], |[x, y]| [2.0 * x / w - 1.0, 2.0 * y / h - 1.0].map(|v| v.clamp(-1.0, 1.0)));
        let k = 1.0 - 0.925f32.powf(ui.dt as f32 * 60.0);
        for (at, to) in self.drift.iter_mut().zip(to) {
            *at += (to - *at) * k;
        }
        let go = set.drift as f32 / 100.0;
        let [dx, dy] = [self.drift[0] * go * w, self.drift[1] * go * h];

        // Снимок накрывает окно с запасом, как `background-size: cover`
        let (bw, bh) = (w * (1.0 + 2.0 * MORE), h * (1.0 + 2.0 * MORE));
        let size = |p: &Picture| [p.width as f32, p.height as f32];
        let [pw, ph] = self.ready.as_ref().map_or([1920.0, 1080.0], |r| size(&r.1));
        let zoom = (bw / pw).max(bh / ph);
        self.load((set.backdrop, (set.blur as f32 / zoom * 10.0).round() as u32), ui.at_once);
        self.place(ui);
        if let Some(((n, _), _)) = self.placed {
            let side = if n == 0 { 0.9 } else { 0.5 };
            let left = -MORE * w + (bw - pw * zoom) * side + dx;
            let top = -MORE * h + (bh - ph * zoom) / 2.0 + dy;
            let (tw, th) = (pw / COLS as f32 * zoom, ph / ROWS as f32 * zoom);
            for (n, &spot) in self.spots.iter().enumerate() {
                let (col, row) = (n as u32 % COLS, n as u32 / COLS);
                let seen = [left + col as f32 * tw, top + row as f32 * th, tw, th];
                ui.tile(spot, [seen[0] - zoom, seen[1] - zoom, tw + 2.0 * zoom, th + 2.0 * zoom], seen);
            }
            if let Some(spot) = self.hazy.filter(|_| soft > 0.0) {
                ui.fade(soft);
                ui.tile(spot, [left, top, pw * zoom, ph * zoom], [0.0, 0.0, w, h]);
                ui.unfade();
            }
        }
        ui.fade(1.0 - soft);
        sparks(ui);
        ui.unfade();
        ui.rect([0.0, h * 0.7, w, h * 0.3], &Look::shade(rgba(0x06_1724, 0.0), rgba(0x06_1724, 0.408)));
        ui.rect([0.0, 0.0, w * 0.62, h], &Look::shade(rgba(0x07_1713, 0.667), rgba(0x07_1713, 0.0)).turn(90.0));
    }

    /// Логотип, кнопки, ник и версия. `open` — сбоку открыта панель, и меню мышь не слышит
    pub fn menu(&mut self, ui: &mut Ui, nick: &str, open: bool) -> Option<Choice> {
        let step = ui.dt as f32 / ASIDE;
        self.aside = (self.aside + if open { step } else { -step }).clamp(0.0, 1.0);
        let away = ease(self.aside);
        let mut choice = None;
        if open {
            ui.mute(|ui| self.parts(ui, nick, away));
        } else {
            choice = self.parts(ui, nick, away);
        }
        let [w, h] = ui.size;
        ui.fill([0.0, 0.0, w, h], rgba(0x04_130e, 0.396 * away));
        choice
    }

    fn parts(&mut self, ui: &mut Ui, nick: &str, away: f32) -> Option<Choice> {
        let [w, h] = ui.size;
        let tall = w / h <= 1.2;
        let u = if tall { (w * 0.0195).min(h * 0.0128) } else { (w * 0.01).min(h * 0.0178) };
        let (go, dim) = if w <= 820.0 { (0.28, 0.88) } else { (0.02, 0.36) };
        let (wide, logo_h) = (44.0 * u, 44.0 * u * LOGO[1] / LOGO[0]);
        // Кнопки: ширина, высота, промежуток, буквы, отступ от логотипа
        let [bw, bh, gap, em, under] = if tall {
            [0.85 * wide, 6.6 * u, 2.0 * u, 2.5 * u, 5.0 * u]
        } else {
            [0.65 * wide, 4.6 * u, 1.22 * u, 1.9 * u, 3.7 * u]
        };
        let all = logo_h + under + 5.0 * bh + 4.0 * gap;
        let x = w * if tall { 0.07 } else { 0.066 } - go * w * away;
        let y = h * 0.5 - all * if tall { 0.43 } else { 0.52 };
        let mut choice = None;

        ui.fade(1.0 - dim * away);
        draw_logo(ui, [x, y, wide, logo_h]);
        for (n, (name, icon, what)) in BUTTONS.into_iter().enumerate() {
            let k = 1.0 - (-ui.dt as f32 * 22.0).exp();
            self.shifts[n] += (f32::from(u8::from(n == self.index)) - self.shifts[n]) * k;
            let top = y + logo_h + under + n as f32 * (bh + gap);
            let place = [x, top, bw, bh];
            let t = ui.touch(id(("меню", n)), place, true);
            if t.hover || t.focus {
                self.index = n;
            }
            if t.click {
                choice = Some(what);
            }
            let lit = n == self.index;
            let area = [x + 0.32 * em * self.shifts[n], top, bw, bh];
            let shade = if lit { LIT } else { (rgba(0x24_4033, 0.93), rgba(0x10_281f, 0.918)) };
            plate(ui, area, shade, lit, true);
            if lit {
                pointer(ui, area, em);
            }
            let left = area[0] + 2.0 + 0.07 * bw;
            let side = 1.15 * em;
            picture(ui, icon, [left, top + (bh - side) / 2.0, side, side]);
            let room = 0.82 * (bw - 0.14 * bw - 4.0);
            let size = label_width(name);
            let cell = (0.97 * em / 9.0).min(room / size);
            words(ui, name, [left + side + em, top + (bh - 9.0 * cell) / 2.0, size * cell, 9.0 * cell]);
            if let Some(said) = &mut ui.said {
                said.push((name.to_owned(), area)); // игре по записке: надпись нарисована точками, а не буквами
            }
        }
        ui.unfade();
        if away < 1.0 {
            ui.fade(1.0 - away);
            if profile(ui, nick, self.face.as_ref(), h * if tall { 0.03 } else { 0.05 } - 16.0 * away) {
                choice = Some(Choice::Profile);
            }
            ui.unfade();
        }
        let small = crate::ui::Font { mono: true, ..font((w * 0.011).clamp(13.0, 21.0), 700, CREAM, FOOT) };
        let text = format!("Версия {VERSION}");
        let size = ui.measure(&text, &small, None);
        ui.text([w * 0.023, h * 0.97 - size[1]], &text, &small);

        // Стрелки ходят по кнопкам, Enter нажимает подсвеченную
        if away == 0.0 && !ui.deaf() {
            let has = |k| ui.events.keys.contains(&k);
            let (up, down, enter) = (has(Key::Up), has(Key::Down), has(Key::Enter));
            if up || down {
                self.index = (self.index + if up { 4 } else { 1 }) % 5;
                ui.focus = Some(id(("меню", self.index)));
            } else if enter && ui.focus.is_none() {
                choice = Some(BUTTONS[self.index].2);
            }
        }
        choice
    }
}

/// Подсвеченная кнопка
pub const LIT: (Color, Color) = (rgb(0x78_8539), rgb(0x4b_601f));

fn pointer(ui: &mut Ui, [x, y, w, h]: Area, em: f32) {
    const ARROW: [[f32; 2]; 3] = [[0.0, 0.0], [1.0, 0.5], [0.0, 1.0]];
    let at = [x + 2.0 - 0.04 * w - 1.2 * em, y + h / 2.0 - em / 2.0, 0.7 * em, em];
    ui.shape("указатель", &ARROW, [at[0] + 1.0, at[1] + 2.0, at[2], at[3]], &Look::fill(rgba(0, 0.6)));
    ui.shape("указатель", &ARROW, at, &Look::fill(rgb(0xff_db76)));
}

/// Размер картинки в точках экрана; больше страницы — рисуется мельче и растягивается
pub fn dots(ui: &Ui, [_, _, w, h]: Area) -> [u32; 2] {
    let k = ui.scale.min(960.0 / w.max(h).max(1.0));
    [(w * k).round().max(1.0) as u32, (h * k).round().max(1.0) as u32]
}

fn draw_logo(ui: &mut Ui, area: Area) {
    // Размер — ступенями: пока окно тянут за край, логотип не перерисовывается каждый кадр
    let wide = (dots(ui, area)[0].div_ceil(160) * 160).min(960);
    let size = [wide, (wide as f32 * LOGO[1] / LOGO[0]).round() as u32];
    let k = size[0] as f32 / area[2];
    let more = (8.0 * k).ceil() as u32;
    let edge = more as f32 / k;
    let [x, y, w, h] = area;
    let mut made = None;
    let dark = ui.stored("логотип: тень", size, |w, h| shadow(made.insert(logo(w, h)), 3.0 * k, more));
    if let Some(spot) = dark {
        ui.turned(spot, [x - edge, y - edge + 6.0, w + 2.0 * edge, h + 2.0 * edge], 0.0, Some(rgba(0x13_0e08, 0.667)));
    }
    if let Some(spot) = ui.stored("логотип", size, |w, h| made.take().unwrap_or_else(|| logo(w, h))) {
        ui.picture(spot, area, false);
    }
}

/// Значок с тенью
fn picture(ui: &mut Ui, what: Sign, area: Area) {
    let Some(spot) = ui.stored(what, dots(ui, area), |w, h| sign(what, w, h)) else { return };
    let [x, y, w, h] = area;
    ui.turned(spot, [x + 1.0, y + 2.0, w, h], 0.0, Some(rgba(0, 0.467)));
    match what {
        Sign::Single => ui.picture(spot, area, false),
        _ => ui.turned(spot, area, 0.0, Some(CREAM)),
    }
}

/// Надпись из точек с тенью
pub fn words(ui: &mut Ui, text: &'static str, area: Area) {
    let Some(spot) = ui.stored(("надпись", text), dots(ui, area), |w, h| label(text, w, h)) else { return };
    let [x, y, w, h] = area;
    ui.turned(spot, [x + 1.0, y + 2.0, w, h], 0.0, Some(rgba(0, 0.467)));
    ui.turned(spot, area, 0.0, Some(CREAM));
}

/// Кнопка с лицом и ником справа вверху
fn profile(ui: &mut Ui, nick: &str, own: Option<&Picture>, top: f32) -> bool {
    let em = (ui.size[0] * 0.015).clamp(15.0, 26.0);
    let f = font(em, 700, CREAM, DARK);
    let nick = if nick.is_empty() { "Игрок" } else { nick };
    let text = ui.measure(nick, &f, None)[0];
    let (face, pen, gap) = (1.9 * em, 1.15 * em, 0.7 * em);
    let [w, h] = [4.0 + 1.7 * em + face + pen + 2.0 * gap + text, 4.0 + 0.9 * em + face];
    let area = [ui.size[0] * 0.96 - w, top, w, h];
    let t = ui.touch(id("профиль"), area, true);
    let lit = t.hover || t.focus;
    plate(ui, area, if lit { LIT } else { (rgba(0x11_2d23, 0.95), rgba(0x11_2d23, 0.95)) }, lit, true);
    let x = area[0] + 2.0 + 0.85 * em;
    let middle = top + h / 2.0;
    // Без своего скина — тот, в котором игрока видят другие; точки скина все одного размера
    let side = (face * ui.scale / 8.0).round().max(1.0) * 8.0 / ui.scale;
    let make = |_, _| own.cloned().unwrap_or_else(|| models::face(&models::default_skin(models::nick_color(nick))));
    if let Some(spot) = ui.stored("лицо", [8, 8], make) {
        let shift = (face - side) / 2.0;
        ui.picture(spot, [x + shift, middle - side / 2.0, side, side], true);
    }
    ui.label([x + face + gap, top, text + 1.0, h], nick, &f, To::Left);
    picture(ui, Sign::Pencil, [x + face + 2.0 * gap + text, middle - pen / 2.0, pen, pen]);
    t.click
}

/// Светлячки: загораются, поднимаются и гаснут
fn sparks(ui: &mut Ui) {
    let [w, h] = ui.size.map(|v| v * (1.0 + 2.0 * MORE));
    let [left, top] = ui.size.map(|v| -MORE * v);
    for n in 0..SPARKS {
        // 7 с туда и 7 с обратно
        let t = ((ui.now as f32 + chance(n, 0.7548) * 14.0) / 7.0) % 2.0;
        let t = if t > 1.0 { 2.0 - t } else { t };
        let light = if t < 0.5 { ease(t * 2.0) } else { ease(2.0 - t * 2.0) } * 0.85;
        let go = ease((t - 0.5) * 2.0);
        let x = left + chance(n, 0.618_034) * w + 18.0 * go;
        let y = top + (0.42 + chance(n, 0.414_214) * 0.58) * h - 54.0 * go;
        ui.fade(light);
        ui.shadow([x, y, 3.0, 3.0], [0.0; 2], 9.0, rgba(0xff_cb39, 0.6), 0.0);
        ui.circle([x, y, 3.0, 3.0], &Look::fill(rgb(0xff_e788)));
        ui.unfade();
    }
}
