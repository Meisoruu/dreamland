//! Интерфейс: рисует прямоугольники, буквы и значки и тут же отвечает на мышь. Меры — точки CSS, как в прежней игре;
//! на экран они ложатся с масштабом Windows. Каждый кадр экран собирается заново, между кадрами помнится немногое:
//! что зажато, где прокрутка, где курсор ввода.

use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::rc::Rc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};

use dreamland_art::icons::icon;
use dreamland_art::paper::{DOTS, HOLLOW, INNER, MASK, Paper, Quad, SHARP, Spot};
use dreamland_art::shelf::Picture;
use dreamland_core::items::Item;

use crate::field::{Edit, Field};
use crate::text::{Laid, Piece, Style, Text};

/// x, y, ширина, высота
pub type Area = [f32; 4];
pub type Color = [u8; 4];

/// Страниц картинок больше — начинаем заново
const PAGES: u32 = 12;

pub const fn rgb(c: u32) -> Color {
    [(c >> 16) as u8, (c >> 8) as u8, c as u8, 255]
}

pub const fn rgba(c: u32, alpha: f32) -> Color {
    [(c >> 16) as u8, (c >> 8) as u8, c as u8, (alpha * 255.0 + 0.5) as u8]
}

/// Прямоугольник CSS: заливка или перелив, рамка, скругление
#[derive(Clone, Copy, Debug)]
pub struct Look {
    pub from: Color,
    pub to: Color,
    /// Градусы: 180 — сверху вниз
    pub angle: f32,
    pub border: f32,
    pub edge: Color,
    pub radius: f32,
}

pub const FLAT: Look = Look { from: [0; 4], to: [0; 4], angle: 180.0, border: 0.0, edge: [0; 4], radius: 0.0 };

impl Look {
    pub const fn fill(c: Color) -> Self {
        Self { from: c, to: c, ..FLAT }
    }

    pub const fn shade(from: Color, to: Color) -> Self {
        Self { from, to, ..FLAT }
    }

    pub const fn edge(self, border: f32, edge: Color) -> Self {
        Self { border, edge, ..self }
    }

    pub const fn round(self, radius: f32) -> Self {
        Self { radius, ..self }
    }

    pub const fn turn(self, angle: f32) -> Self {
        Self { angle, ..self }
    }
}

/// Тень букв: сдвиг, цвет, размытие
pub type Shadow = (f32, f32, Color, f32);

#[derive(Clone, Copy, Debug)]
pub struct Font {
    pub size: f32,
    pub weight: u16,
    pub color: Color,
    pub shadows: &'static [Shadow],
    pub line: f32,
    pub spacing: f32,
    pub italic: bool,
    pub mono: bool,
}

pub const fn font(size: f32, weight: u16, color: Color, shadows: &'static [Shadow]) -> Font {
    Font { size, weight, color, shadows, line: 0.0, spacing: 0.0, italic: false, mono: false }
}

/// Куда прижат текст
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum To {
    Left,
    Middle,
    Right,
}

/// Кнопки и клавиши этого кадра
#[derive(Clone, Debug, Default)]
pub struct Events {
    pub at: Option<[f32; 2]>,
    /// Левая, правая, средняя: нажата, отпущена
    pub down: [bool; 3],
    pub up: [bool; 3],
    pub held: [bool; 3],
    pub double: bool,
    pub wheel: f32,
    pub shift: bool,
    pub ctrl: bool,
    pub keys: Vec<Key>,
}

/// Клавиши полей и списков
#[derive(Clone, Debug, PartialEq)]
pub enum Key {
    Text(String),
    Edit(Edit),
    Up,
    Down,
    PageUp,
    PageDown,
    Enter,
    Escape,
    Tab,
    All,
    Copy,
    Cut,
    Paste(String),
}

/// Имя кнопки или поля
pub type Id = u64;

/// Как ходит выбор; каждое следующее — вдобавок к прежнему
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Default)]
pub enum Roam {
    /// Только клавишей Tab
    #[default]
    Tab,
    /// И стрелками
    Arrows,
    /// И виден всегда, а не только после клавиш
    Seen,
    /// И идёт за мышью
    Mouse,
}

/// Вид полосы прокрутки
#[derive(Clone, Copy, PartialEq, Debug)]
enum Bar {
    Thin,
    /// Широкая и со стрелками
    Wide,
    /// Скруглённая, как на новых экранах; крупнее во столько раз
    Soft(f32),
}

/// Куда можно перевести выбор
#[derive(Clone, Copy, Debug)]
struct Stop {
    id: Id,
    area: Area,
    /// Прокрутки, в которых лежит, начиная с внутренней, и их видимые части
    inside: [Option<(Id, Area)>; 2],
}

/// Что было выбрано и куда прокручено: экран открывается снова таким, каким его оставили
#[derive(Clone, Debug, Default)]
pub struct Kept {
    pub focus: Option<Id>,
    shown: bool,
    scrolls: HashMap<Id, f32>,
}

pub fn id(name: impl Hash) -> Id {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    name.hash(&mut h);
    h.finish()
}

/// Что мышь делает с областью
#[derive(Clone, Copy, Debug, Default)]
pub struct Touch {
    pub hover: bool,
    /// Зажата на ней
    pub held: bool,
    pub click: bool,
    pub right: bool,
    pub middle: bool,
    pub double: bool,
    /// Выбрана клавишей Tab или щелчком
    pub focus: bool,
}

pub struct Ui {
    pub paper: Paper,
    text: Text,
    /// Точек экрана в одной точке CSS
    pub scale: f32,
    /// Окно, точки CSS
    pub size: [f32; 2],
    /// С от запуска
    pub now: f64,
    pub dt: f64,
    /// Который кадр
    pub frame: u64,
    /// Панель выезжает справа: насколько она ещё за краем (0…1) и видна. `None` — стоит посреди окна
    pub aside: Option<(f32, f32)>,
    /// Где панель в этом кадре
    pub panel: Area,
    pub events: Events,
    clip: Vec<[f32; 4]>,
    alpha: Vec<f32>,
    /// Пусто — значок ещё рисуют
    icons: HashMap<(Item, u32), Option<Spot>>,
    painters: Option<Painters>,
    /// Рисовать значки сразу, в этом же кадре: игре по записке нужны одинаковые снимки
    pub at_once: bool,
    pictures: HashMap<(u64, u32, u32), Option<Spot>>,
    /// Что сейчас зажато и что выбрано
    pub held: Option<Id>,
    pub focus: Option<Id>,
    /// Куда переводить выбор: по порядку на экране
    order: Vec<Stop>,
    roam: Roam,
    /// Выбор перевели клавишей: показать, если он за краем прокрутки
    chase: bool,
    handed: Option<Id>,
    /// Мышь сдвинули в этом кадре; только появилась в окне — ещё не сдвинули
    pub moved: bool,
    mouse: Option<[f32; 2]>,
    /// Прокрутки, внутри которых рисуют, их видимые части и сколько тогда было обрезок
    inside: Vec<(Id, Area, usize)>,
    /// Надписи кадра и где они — нужны только игре по записке
    pub said: Option<Vec<(String, Area)>>,
    scrolls: HashMap<Id, f32>,
    /// Тянут ползунок прокрутки: где взяли
    grip: f32,
    /// Нижние слои не слышат мышь
    deaf: bool,
    /// Скопировать в буфер обмена
    pub copied: Option<String>,
    /// Над полем ввода или кнопкой
    pub cursor: Cursor,
    /// Поле ввода: с какого места показан текст
    slide: f32,
    blink: f64,
    pub focus_shown: bool,
    /// Высота панелей и списков, какой она вышла в прошлом кадре
    heights: HashMap<Id, f32>,
    /// Раскрытый список: чей он, где, строки, выбранная и подсвеченная
    list: Option<List>,
    picked: Option<(Id, usize)>,
}

struct List {
    id: Id,
    area: Area,
    rows: Vec<String>,
    at: usize,
    lit: usize,
    font: Font,
    fill: Color,
    round: f32,
    /// Хозяин списка ещё на экране
    alive: bool,
    fresh: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Cursor {
    #[default]
    Arrow,
    Hand,
    Beam,
}

/// Значки предметов рисуют два потока в стороне: в раскрытом инвентаре их десятки сразу, и кадр ждал бы до десятой
/// доли секунды
struct Painters {
    ask: Sender<(Item, u32)>,
    done: Receiver<((Item, u32), Picture)>,
}

impl Painters {
    fn new() -> Self {
        let ((ask, asked), (send, done)) = (channel::<(Item, u32)>(), channel());
        let asked = Arc::new(Mutex::new(asked));
        for n in 0..2 {
            let (asked, send) = (asked.clone(), send.clone());
            let work = move || {
                loop {
                    // Спрашивать больше некому — поток кончается
                    let Ok(key) = asked.lock().unwrap_or_else(|e| e.into_inner()).recv() else { return };
                    if send.send((key, icon(key.0, key.1 as usize))).is_err() {
                        return;
                    }
                }
            };
            std::thread::Builder::new().name(format!("значки {n}")).spawn(work).expect("поток не запустился");
        }
        Self { ask, done }
    }
}

impl Default for Ui {
    fn default() -> Self {
        Self::new()
    }
}

impl Ui {
    pub fn new() -> Self {
        Self {
            paper: Paper::default(),
            text: Text::new(),
            scale: 1.0,
            size: [1280.0, 800.0],
            now: 0.0,
            dt: 0.0,
            frame: 0,
            aside: None,
            panel: [0.0; 4],
            events: Events::default(),
            clip: Vec::new(),
            alpha: Vec::new(),
            icons: HashMap::new(),
            painters: None,
            at_once: false,
            pictures: HashMap::new(),
            held: None,
            focus: None,
            order: Vec::new(),
            roam: Roam::Tab,
            chase: false,
            handed: None,
            moved: false,
            mouse: None,
            inside: Vec::new(),
            said: None,
            scrolls: HashMap::new(),
            grip: 0.0,
            deaf: false,
            copied: None,
            cursor: Cursor::Arrow,
            slide: 0.0,
            blink: 0.0,
            focus_shown: false,
            heights: HashMap::new(),
            list: None,
            picked: None,
        }
    }

    /// Начало кадра. Размер окна — в точках экрана, мышь в `events` — в точках CSS
    pub fn begin(&mut self, (width, height): (u32, u32), scale: f32, now: f64, events: Events) {
        if scale != self.scale || self.paper.atlas.pages() > PAGES {
            self.paper.atlas.clear();
            self.text.forget();
            self.icons.clear();
            self.pictures.clear();
        }
        for (key, p) in self.painters.iter().flat_map(|p| p.done.try_iter()) {
            self.icons.insert(key, self.paper.atlas.picture(&p));
        }
        self.paper.clear();
        self.text.tick();
        self.scale = scale;
        self.size = [width as f32 / scale, height as f32 / scale];
        self.dt = (now - self.now).clamp(0.0, 0.1);
        self.now = now;
        self.frame += 1;
        self.moved = self.mouse.zip(events.at).is_some_and(|(a, b)| a != b);
        self.mouse = events.at;
        self.roam = Roam::Tab;
        self.inside.clear();
        self.events = events;
        self.clip = vec![[0.0, 0.0, width as f32, height as f32]];
        self.alpha = vec![1.0];
        self.order.clear();
        self.deaf = self.list.is_some();
        self.cursor = Cursor::Arrow;
        if self.events.keys.contains(&Key::Tab) {
            self.focus_shown = true;
        }
        if self.events.down[0] {
            self.focus_shown = false;
        }
    }

    /// Конец кадра: раскрытый список поверх всего, клавиши переводят выбор, отпущенная кнопка забывается
    pub fn end(&mut self) {
        self.show_list();
        if self.list.is_some() {
            // Пока список раскрыт, выбор не гуляет
        } else if let Some(next) = self.next_stop() {
            self.choose(next);
        } else if self.focus.is_some_and(|f| !self.order.iter().any(|s| s.id == f)) {
            self.focus = None;
        }
        if let Some(id) = self.handed.take() {
            self.focus = Some(id);
        }
        if std::mem::take(&mut self.chase) {
            self.show_focus();
        }
        if !self.events.held[0] {
            self.held = None;
        }
    }

    // --- Выбор ---

    /// Как ходит выбор в этом кадре
    pub fn roam(&mut self, how: Roam) {
        self.roam = how;
    }

    /// Выбор идёт за мышью: отдельной подсветки под ней не нужно
    pub fn follows(&self) -> bool {
        self.roam == Roam::Mouse
    }

    /// Перевести выбор клавишей: он виден
    pub fn pick(&mut self, id: Id) {
        (self.focus, self.focus_shown) = (Some(id), true);
        self.blink = self.now;
    }

    /// Отдать выбор тому, что в этом кадре ещё закрыто окошком
    pub fn hand(&mut self, id: Id) {
        self.handed = Some(id);
    }

    /// То же, что [`Ui::pick`], а прокрутка сама идёт за выбором
    pub fn choose(&mut self, id: Id) {
        self.pick(id);
        self.chase = true;
    }

    /// Мышь и клавиши сейчас не слышны
    pub fn deaf(&self) -> bool {
        self.deaf
    }

    pub fn keep(&self) -> Kept {
        Kept { focus: self.focus, shown: self.focus_shown, scrolls: self.scrolls.clone() }
    }

    pub fn recall(&mut self, kept: &Kept) {
        (self.focus, self.focus_shown) = (kept.focus, kept.shown);
        self.scrolls.extend(&kept.scrolls);
    }

    /// Куда ведёт клавиша этого кадра
    fn next_stop(&self) -> Option<Id> {
        let (keys, n) = (&self.events.keys, self.order.len());
        let at = self.focus.and_then(|f| self.order.iter().position(|s| s.id == f));
        if n > 0 && keys.contains(&Key::Tab) {
            let next = match (at, self.events.shift) {
                (None, false) => 0,
                (None, true) => n - 1,
                (Some(i), false) => (i + 1) % n,
                (Some(i), true) => (i + n - 1) % n,
            };
            return Some(self.order[next].id);
        }
        let way = keys.iter().filter(|_| self.roam >= Roam::Arrows).find_map(|k| match k {
            Key::Up => Some((1, -1.0)),
            Key::Down => Some((1, 1.0)),
            Key::Edit(Edit::Left) => Some((0, -1.0)),
            Key::Edit(Edit::Right) => Some((0, 1.0)),
            _ => None,
        })?;
        match at {
            Some(at) => nearest(&self.order, at, way).map(|i| self.order[i].id),
            None => self.order.first().map(|s| s.id),
        }
    }

    /// Где стоит кнопка
    #[cfg(test)]
    pub fn place(&self, id: Id) -> Option<Area> {
        self.order.iter().find(|s| s.id == id).map(|s| s.area)
    }

    /// Подвинуть прокрутку, чтобы выбранное было видно целиком
    fn show_focus(&mut self) {
        let Some(s) = self.focus.and_then(|f| self.order.iter().find(|s| s.id == f)) else { return };
        let [_, mut top, _, tall] = s.area;
        for (scroll, [_, y, _, h]) in s.inside.into_iter().flatten() {
            let room = ((h - tall) / 2.0).clamp(0.0, 12.0);
            let by = if top - room < y { top - room - y } else { (top + tall + room - y - h).max(0.0) };
            *self.scrolls.entry(scroll).or_default() += by;
            top -= by;
        }
    }

    // --- Списки, ползунки, примерка ---

    /// Нарисовать невидимо и глухо: узнать высоту
    pub fn dry(&mut self, body: impl FnOnce(&mut Self)) {
        let deaf = std::mem::replace(&mut self.deaf, true);
        self.fade(0.0);
        body(self);
        self.unfade();
        self.deaf = deaf;
    }

    pub fn height(&self, id: Id) -> Option<f32> {
        self.heights.get(&id).copied()
    }

    pub fn keep_height(&mut self, id: Id, h: f32) {
        self.heights.insert(id, h);
    }

    /// Экран закрыт: прокрутка и выбор начнутся сначала
    pub fn fresh(&mut self) {
        self.heights.clear();
        self.scrolls.clear();
        (self.list, self.picked, self.focus, self.held) = (None, None, None, None);
    }

    /// Выбор и списки забыты, а прокрутка и высоты — ещё нет: экран уезжает
    pub fn calm(&mut self) {
        (self.list, self.picked, self.focus, self.held) = (None, None, None, None);
    }

    /// Экран уехал
    pub fn forget_sizes(&mut self) {
        self.heights.clear();
        self.scrolls.clear();
    }

    /// Нарисовать, не слушая мышь и клавиши
    pub fn mute<R>(&mut self, body: impl FnOnce(&mut Self) -> R) -> R {
        let deaf = std::mem::replace(&mut self.deaf, true);
        let out = body(self);
        self.deaf = deaf;
        out
    }

    /// Раскрыт какой-то список: Esc закрывает его, а не экран
    pub fn list_shown(&self) -> bool {
        self.list.is_some()
    }

    pub fn list_open(&self, id: Id) -> bool {
        self.list.as_ref().is_some_and(|l| l.id == id)
    }

    /// Список выбора: щелчок и Enter раскрывают. Там, где стрелки не переводят выбор, они меняют значение на месте.
    /// Возвращает новый номер
    pub fn list(&mut self, id: Id, area: Area, rows: &[&str], at: usize, f: &Font, fill: Color) -> Option<usize> {
        self.list_round(id, area, rows, at, f, fill, 0.0)
    }

    /// То же со скруглением раскрытого списка
    #[expect(clippy::too_many_arguments)]
    pub fn list_round(
        &mut self,
        id: Id,
        area: Area,
        rows: &[&str],
        at: usize,
        f: &Font,
        fill: Color,
        round: f32,
    ) -> Option<usize> {
        if let Some(l) = self.list.as_mut().filter(|l| l.id == id) {
            (l.alive, l.area) = (true, area);
        }
        let was_open = self.list.is_some();
        let t = self.touch(id, area, true);
        if let Some((who, n)) = self.picked
            && who == id
        {
            self.picked = None;
            return Some(n);
        }
        let key = t.click && !self.events.up[0];
        if ((t.hover && self.events.down[0]) || key) && !was_open {
            let rows = rows.iter().map(|&r| r.to_owned()).collect();
            // Раскрыли клавишей — отпускать кнопку мыши некому, а сама клавиша своё дело сделала
            self.list = Some(List { id, area, rows, at, lit: at, font: *f, fill, round, alive: true, fresh: !key });
            if key {
                self.events.keys.clear();
            }
            return None;
        }
        if self.focus == Some(id) && !self.deaf && self.roam < Roam::Arrows {
            let keys = &self.events.keys;
            let to = if keys.contains(&Key::Down) { (at + 1).min(rows.len() - 1) } else { at };
            let to = if keys.contains(&Key::Up) { to.saturating_sub(1) } else { to };
            return (to != at).then_some(to);
        }
        None
    }

    fn show_list(&mut self) {
        let Some(mut l) = self.list.take() else { return };
        if !std::mem::take(&mut l.alive) {
            return;
        }
        self.deaf = false;
        let row = (l.font.size * 1.33).round() + 6.0;
        let tall = row * l.rows.len() as f32 + 2.0;
        let [x, y, w, h] = l.area;
        let below = y + h + tall <= self.size[1] - 4.0;
        let top = if below { y + h } else { (y - tall).max(4.0) };
        let area = [x, top, w, tall];
        self.shadow(area, [0.0, 4.0], 10.0, rgba(0, 0.45), l.round);
        self.rect(area, &Look::fill(l.fill).edge(1.0, rgb(0xff_da6d)).round(l.round));
        let mut done = None;
        for (i, text) in l.rows.iter().enumerate() {
            let line = [x + 1.0, top + 1.0 + i as f32 * row, w - 2.0, row];
            if self.over(line) {
                l.lit = i;
                if !l.fresh && (self.events.up[0] || self.events.down[0]) {
                    done = Some(i);
                }
            }
            if i == l.lit {
                self.rect(line, &Look::fill(rgba(0xef_c77b, 0.3)).round((l.round - 1.0).max(0.0)));
            }
            self.label([x + 14.0, line[1], w - 28.0, row], text, &l.font, To::Left);
        }
        let mut close = !l.fresh && self.events.down[0];
        for k in std::mem::take(&mut self.events.keys) {
            match k {
                Key::Down => l.lit = (l.lit + 1).min(l.rows.len() - 1),
                Key::Up => l.lit = l.lit.saturating_sub(1),
                Key::Enter => done = Some(l.lit),
                Key::Escape | Key::Tab => close = true,
                _ => {}
            }
        }
        if let Some(n) = done {
            if n != l.at {
                self.picked = Some((l.id, n));
            }
        } else if !close {
            // Отпустили кнопку там же, где нажали, — список остаётся раскрытым
            l.fresh = l.fresh && !self.events.up[0];
            self.list = Some(l);
        }
        if self.list.is_none() {
            self.handed = self.focus; // выбор возвращается к полю, а не пропадает
        }
    }

    /// Ползунок: новое значение, пока его тянут
    pub fn slider(&mut self, id: Id, area: Area, (lo, hi, step): (f64, f64, f64), at: f64, color: Color) -> Option<f64> {
        let t = self.touch(id, area, true);
        let [x, y, w, h] = area;
        let run = w - 24.0;
        let mut to = at;
        if let (true, Some([mx, _])) = (self.held == Some(id), self.events.at) {
            to = lo + f64::from((mx - x - 12.0) / run) * (hi - lo);
        }
        if self.focus == Some(id) && !self.deaf {
            let arrows = self.roam >= Roam::Arrows; // тогда вверх и вниз — к соседям
            self.events.keys.retain(|k| {
                match k {
                    Key::Edit(Edit::Left) => to -= step,
                    Key::Edit(Edit::Right) => to += step,
                    Key::Down if !arrows => to -= step,
                    Key::Up if !arrows => to += step,
                    Key::Edit(Edit::Home) => to = lo,
                    Key::Edit(Edit::End) => to = hi,
                    _ => return true,
                }
                false
            });
        }
        let steps = ((to - lo) / step).round();
        let to = ((lo + steps * step) * 1e9).round() / 1e9;
        let to = to.clamp(lo, hi);
        let part = ((to - lo) / (hi - lo)) as f32;
        let middle = y + h / 2.0;
        let knob = x + 12.0 + run * part;
        self.fill([x + 4.0, y + 4.0, w - 8.0, 2.0], rgba(0, 0.28));
        let look = Look::fill(rgb(0x3b_3b3b)).edge(1.0, rgb(0x85_8585)).round(4.0);
        self.rect([x + 3.0, middle - 4.0, w - 6.0, 8.0], &look);
        self.rect([x + 3.0, middle - 4.0, knob - x - 3.0, 8.0], &Look { from: color, to: color, ..look });
        if t.focus {
            self.circle([knob - 11.0, middle - 11.0, 22.0, 22.0], &Look::fill(rgba(0xff_ffff, 0.35)).round(11.0));
        }
        self.circle([knob - 8.0, middle - 8.0, 16.0, 16.0], &Look::fill(color).round(8.0));
        (to != at).then_some(to)
    }

    /// Где стоит прокрутка сейчас
    pub fn scroll_place(&self, id: Id) -> f32 {
        self.scrolls.get(&id).copied().unwrap_or(0.0).round()
    }

    // --- Рисование ---

    /// На экран: края — по целым точкам, соседние прямоугольники смыкаются
    fn snap(&self, [x, y, w, h]: Area) -> Area {
        let s = self.scale;
        let (l, t) = ((x * s).round(), (y * s).round());
        [l, t, ((x + w) * s).round() - l, ((y + h) * s).round() - t]
    }

    fn line(&self, w: f32) -> f32 {
        if w > 0.0 { (w * self.scale).round().max(1.0) } else { 0.0 }
    }

    /// Толщина рамки, как в CSS: целое число точек экрана, лишнее отброшено
    pub fn border(&self, w: f32) -> f32 {
        if w > 0.0 { (w * self.scale + 0.001).floor().max(1.0) / self.scale } else { 0.0 }
    }

    fn seen(&self) -> ([f32; 4], f32) {
        (self.clip.last().copied().unwrap_or_default(), self.alpha.iter().product())
    }

    fn push(&mut self, q: Quad) {
        let (clip, alpha) = self.seen();
        let [x, y, w, h] = q.area;
        let more = if q.flags & INNER == 0 { q.shape[2] } else { 0.0 };
        let out =
            q.turn == 0.0 && (x - more >= clip[2] || y - more >= clip[3] || x + w + more <= clip[0] || y + h + more <= clip[1]);
        if !out && w > 0.0 && h > 0.0 && alpha > 0.0 {
            self.paper.quads.push(Quad { clip, alpha: alpha * q.alpha, ..q });
        }
    }

    pub fn rect(&mut self, area: Area, look: &Look) {
        let q = Quad {
            area: self.snap(area),
            shape: [look.radius * self.scale, self.border(look.border) * self.scale, 0.0, look.angle.to_radians()],
            alpha: 1.0,
            from: look.from,
            to: look.to,
            edge: look.edge,
            ..Quad::default()
        };
        self.push(q);
    }

    pub fn fill(&mut self, area: Area, color: Color) {
        self.rect(area, &Look::fill(color));
    }

    /// Рамка внутрь: `inset 0 0 0 w`
    pub fn inset(&mut self, area: Area, w: f32, color: Color, radius: f32) {
        let q = Quad {
            area: self.snap(area),
            shape: [radius * self.scale, self.line(w), 0.0, 0.0],
            alpha: 1.0,
            flags: HOLLOW,
            edge: color,
            ..Quad::default()
        };
        self.push(q);
    }

    /// Рамка наружу: `0 0 0 w`
    pub fn outline(&mut self, [x, y, w, h]: Area, width: f32, color: Color, radius: f32) {
        let r = if radius > 0.0 { radius + width } else { 0.0 };
        self.inset([x - width, y - width, w + 2.0 * width, h + 2.0 * width], width, color, r);
    }

    /// Тень под прямоугольником: `dx dy blur color`
    pub fn shadow(&mut self, [x, y, w, h]: Area, [dx, dy]: [f32; 2], blur: f32, color: Color, radius: f32) {
        let q = Quad {
            area: self.snap([x + dx, y + dy, w, h]),
            shape: [radius * self.scale, 0.0, blur * self.scale, 0.0],
            alpha: 1.0,
            from: color,
            to: color,
            ..Quad::default()
        };
        self.push(q);
    }

    /// Размытая тень внутрь
    pub fn vignette(&mut self, area: Area, blur: f32, color: Color, radius: f32) {
        let q = Quad {
            area: self.snap(area),
            shape: [radius * self.scale, 0.0, blur * self.scale, 0.0],
            alpha: 1.0,
            flags: INNER,
            from: color,
            to: color,
            ..Quad::default()
        };
        self.push(q);
    }

    /// Блик сверху-слева и тень снизу-справа: `inset lx ly`, `inset -dx -dy`
    pub fn bevel(&mut self, [x, y, w, h]: Area, light: ([f32; 2], Color), dark: ([f32; 2], Color)) {
        let ([dx, dy], c) = dark;
        self.fill([x, y + h - dy, w, dy], c);
        self.fill([x + w - dx, y, dx, h - dy], c);
        let ([lx, ly], c) = light;
        self.fill([x, y, w, ly], c);
        self.fill([x, y + ly, lx, h - ly], c);
    }

    /// Дальше рисуем только внутри области
    pub fn clip(&mut self, area: Area) {
        let [x, y, w, h] = self.snap(area);
        let c = self.seen().0;
        self.clip.push([x.max(c[0]), y.max(c[1]), (x + w).min(c[2]), (y + h).min(c[3])]);
    }

    pub fn unclip(&mut self) {
        if self.clip.len() > 1 {
            self.clip.pop();
        }
        let depth = self.clip.len();
        self.inside.retain(|i| i.2 < depth);
    }

    /// Всё до `unclip` лежит в этой прокрутке: выбор клавишами её подвинет
    pub fn within(&mut self, id: Id, area: Area) {
        let depth = self.clip.len();
        self.inside.retain(|i| i.2 < depth);
        self.inside.push((id, area, depth));
    }

    pub fn fade(&mut self, alpha: f32) {
        self.alpha.push(alpha.clamp(0.0, 1.0));
    }

    pub fn unfade(&mut self) {
        if self.alpha.len() > 1 {
            self.alpha.pop();
        }
    }

    // --- Картинки ---

    fn picture_quad(&self, spot: Spot, area: Area, turn: f32) -> Quad {
        let [w, h] = spot.size.map(|v| v as f32);
        Quad {
            area,
            picture: [spot.at[0] as f32, spot.at[1] as f32, w, h],
            alpha: 1.0,
            turn,
            page: spot.page + 1,
            ..Quad::default()
        }
    }

    /// Значок предмета — нарисован сразу нужного размера. `turn` — поворот, градусы
    pub fn icon_turned(&mut self, item: Item, area: Area, turn: f32) {
        let at = self.snap(area);
        let side = at[2].min(at[3]).max(1.0) as u32;
        let spot = *self.icons.entry((item, side)).or_insert_with(|| {
            if self.at_once {
                return self.paper.atlas.picture(&icon(item, side as usize));
            }
            let _ = self.painters.get_or_insert_with(Painters::new).ask.send((item, side));
            None
        });
        if let Some(spot) = spot {
            let q = self.picture_quad(spot, at, turn.to_radians());
            self.push(q);
        }
    }

    pub fn icon(&mut self, item: Item, area: Area) {
        self.icon_turned(item, area, 0.0);
    }

    /// Картинка по имени: рисуется один раз. Размер — точки экрана
    pub fn stored(&mut self, name: impl Hash, [w, h]: [u32; 2], make: impl FnOnce(u32, u32) -> Picture) -> Option<Spot> {
        let key = (id(name), w, h);
        if let Some(&s) = self.pictures.get(&key) {
            return s;
        }
        let spot = self.paper.atlas.picture(&make(w, h));
        self.pictures.insert(key, spot);
        spot
    }

    /// Поменять картинку на том же месте
    pub fn restore(&mut self, spot: Spot, p: &Picture) {
        self.paper.atlas.write(spot, &p.pixels);
    }

    /// Готовая картинка на весь прямоугольник; `sharp` — увеличивать точками
    pub fn picture(&mut self, spot: Spot, area: Area, sharp: bool) {
        let mut q = self.picture_quad(spot, self.snap(area), 0.0);
        q.flags = if sharp { SHARP } else { 0 };
        self.push(q);
    }

    /// Кусок большой картинки, без выравнивания по точкам; видно только `seen`
    pub fn tile(&mut self, spot: Spot, area: Area, [x, y, w, h]: Area) {
        let s = self.scale;
        let c = self.seen().0;
        self.clip.push([(x * s).max(c[0]), (y * s).max(c[1]), ((x + w) * s).min(c[2]), ((y + h) * s).min(c[3])]);
        let q = self.picture_quad(spot, area.map(|v| v * s), 0.0);
        self.push(q);
        self.unclip();
    }

    /// Повёрнутая картинка, градусы; с `tint` — её силуэт одним цветом
    pub fn turned(&mut self, spot: Spot, [x, y, w, h]: Area, turn: f32, tint: Option<Color>) {
        let s = self.scale;
        let area = if turn == 0.0 { self.snap([x, y, w, h]) } else { [x * s, y * s, w * s, h * s] };
        let mut q = self.picture_quad(spot, area, turn.to_radians());
        if let Some(c) = tint {
            (q.flags, q.from, q.to) = (MASK, c, c);
        }
        self.push(q);
    }

    /// Круглое окошко в картинку: `part` — что в нём видно, в её точках; повёрнуто на `turn` градусов
    pub fn porthole(&mut self, spot: Spot, part: Area, [x, y, w, h]: Area, turn: f32, under: Color) {
        let s = self.scale;
        let mut q = self.picture_quad(spot, [x * s, y * s, w * s, h * s], turn.to_radians());
        q.picture = [q.picture[0] + part[0], q.picture[1] + part[1], part[2], part[3]];
        (q.flags, q.shape[0], q.from, q.to) = (DOTS, w * s / 2.0, under, under);
        self.push(q);
    }

    /// Прямоугольник или круг ровно там, где сказано, без выравнивания по точкам
    pub fn circle(&mut self, [x, y, w, h]: Area, look: &Look) {
        let s = self.scale;
        let q = Quad {
            area: [x * s, y * s, w * s, h * s],
            shape: [look.radius * s, look.border * s, 0.0, look.angle.to_radians()],
            alpha: 1.0,
            from: look.from,
            to: look.to,
            edge: look.edge,
            ..Quad::default()
        };
        self.push(q);
    }

    /// Фигура по точкам (доли прямоугольника), закрашенная переливом сверху вниз
    pub fn shape(&mut self, name: &'static str, points: &[[f32; 2]], area: Area, look: &Look) {
        let at = self.snap(area);
        let size = [at[2].max(1.0) as u32, at[3].max(1.0) as u32];
        let Some(spot) = self.stored(name, size, |w, h| polygon(points, w, h)) else { return };
        let mut q = self.picture_quad(spot, at, 0.0);
        q.flags = MASK;
        (q.from, q.to, q.shape[3]) = (look.from, look.to, look.angle.to_radians());
        self.push(q);
    }

    /// Полоса во всё окно с переливом сверху вниз
    pub fn fill_between(&mut self, top: f32, bottom: f32, from: Color, to: Color) {
        self.rect([0.0, top, self.size[0], bottom - top], &Look::shade(from, to));
    }

    /// Ступенчатая гряда во всё окно: точки — доли окна, ниже `from` перелив идёт до низа
    pub fn steps(&mut self, points: &[[f32; 2]], from: f32, look: &Look) {
        let [w, h] = self.size;
        let shade = |v: f32| {
            let k = v.clamp(0.0, 1.0);
            [0, 1, 2, 3].map(|i| (f32::from(look.from[i]) + (f32::from(look.to[i]) - f32::from(look.from[i])) * k) as u8)
        };
        // Столбик между каждой парой соседних точек одной высоты
        for p in points.windows(2) {
            let ([x, y], [x2, y2]) = (p[0], p[1]);
            if y == y2 && x2 > x && y < 1.0 {
                let look = Look::shade(shade(y), shade(1.0));
                self.rect([x * w, y.max(from) * h, (x2 - x) * w, (1.0 - y.max(from)) * h], &look);
            }
        }
    }

    // --- Текст ---

    fn lay(&mut self, pieces: &[Piece], f: &Font, wrap: Option<f32>) -> Rc<Laid> {
        let s = self.scale;
        let style = Style { size: f.size * s, line: f.line, spacing: f.spacing, mono: f.mono, wrap: wrap.map(|w| w * s) };
        self.text.lay(pieces, &style)
    }

    pub fn measure(&mut self, text: &str, f: &Font, wrap: Option<f32>) -> [f32; 2] {
        let l = self.lay(&[piece(text, f)], f, wrap);
        [l.width / self.scale, l.height / self.scale]
    }

    pub fn measure_rich(&mut self, pieces: &[Piece], f: &Font, wrap: Option<f32>) -> [f32; 2] {
        let l = self.lay(pieces, f, wrap);
        [l.width / self.scale, l.height / self.scale]
    }

    pub fn rich(&mut self, [x, y]: [f32; 2], pieces: &[Piece], f: &Font, wrap: Option<f32>) -> [f32; 2] {
        let laid = self.lay(pieces, f, wrap);
        let s = self.scale;
        let seen = self.seen();
        for &(dx, dy, color, blur) in f.shadows.iter().rev() {
            let [px, py] = [(x + dx) * s, (y + dy) * s];
            if blur > 0.0 {
                let radius = (blur * s).round().max(1.0) as u32;
                if let Some((spot, more)) = self.text.blurred(&laid, radius, &mut self.paper.atlas) {
                    let [w, h] = spot.size.map(|v| v as f32);
                    let mut q = self.picture_quad(spot, [px.round() - more, py.round() - more, w, h], 0.0);
                    (q.flags, q.from, q.to) = (MASK, color, color);
                    self.push(q);
                }
            } else {
                self.text.draw(&laid, [px, py], |_| color, seen, &mut self.paper.atlas, &mut self.paper.quads);
            }
        }
        let paint = |n: usize| pieces.get(n).map_or(f.color, |p| p.color);
        self.text.draw(&laid, [x * s, y * s], paint, seen, &mut self.paper.atlas, &mut self.paper.quads);
        let size = [laid.width / s, laid.height / s];
        if let Some(said) = &mut self.said {
            said.push((pieces.iter().map(|p| p.text).collect(), [x, y, size[0], size[1]]));
        }
        size
    }

    pub fn text(&mut self, at: [f32; 2], text: &str, f: &Font) -> [f32; 2] {
        self.rich(at, &[piece(text, f)], f, None)
    }

    /// Абзац с переносом строк; возвращает высоту
    pub fn block(&mut self, at: [f32; 2], text: &str, f: &Font, width: f32) -> f32 {
        self.rich(at, &[piece(text, f)], f, Some(width))[1]
    }

    /// Абзац, где каждая строка стоит по середине
    pub fn paragraph(&mut self, [x, y, w, _]: Area, text: &str, f: &Font) {
        let mut at = y;
        for line in self.lines(text, f, w) {
            let size = self.measure(&line, f, None);
            self.text([x + (w - size[0]) / 2.0, at], &line, f);
            at += size[1];
        }
    }

    /// Как текст разойдётся по строкам
    fn lines(&mut self, text: &str, f: &Font, width: f32) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for part in text.split('\n') {
            let mut line = String::new();
            for word in part.split(' ') {
                let longer = if line.is_empty() { word.to_owned() } else { format!("{line} {word}") };
                if !line.is_empty() && self.measure(&longer, f, None)[0] > width + 0.5 {
                    out.push(std::mem::replace(&mut line, word.to_owned()));
                } else {
                    line = longer;
                }
            }
            out.push(line);
        }
        out
    }

    /// Строка внутри прямоугольника, по середине высоты. Не влезает — обрезана многоточием
    pub fn label(&mut self, [x, y, w, h]: Area, text: &str, f: &Font, to: To) {
        let short = self.shorten(text, f, w);
        let text = short.as_deref().unwrap_or(text);
        let size = self.measure(text, f, None);
        self.text([x + place(to, w, size[0]), y + (h - size[1]) / 2.0], text, f);
    }

    /// Обрезанная многоточием строка; `None` — влезает и так
    pub fn shorten(&mut self, text: &str, f: &Font, w: f32) -> Option<String> {
        if self.measure(text, f, None)[0] <= w + 0.5 {
            return None;
        }
        let mut end = text.len();
        loop {
            end = text[..end].char_indices().next_back().map_or(0, |c| c.0);
            let short = format!("{}…", text[..end].trim_end());
            if end == 0 || self.measure(&short, f, None)[0] <= w {
                return Some(short);
            }
        }
    }

    // --- Мышь и клавиши ---

    /// Всё, что нарисовано до этого, больше не слышит мышь и клавиши: сверху открылось окно
    pub fn above(&mut self) {
        self.order.clear();
        self.deaf = self.list.is_some();
    }

    /// Дальше мышь не слышна, пока не откроется окно сверху
    pub fn deafen(&mut self) {
        self.deaf = true;
    }

    /// Левую кнопку нажали в этом кадре
    pub fn pressed(&self) -> bool {
        !self.deaf && self.events.down[0]
    }

    pub fn over(&self, area: Area) -> bool {
        let Some([x, y]) = self.events.at.filter(|_| !self.deaf) else { return false };
        let s = self.scale;
        let c = self.seen().0;
        let inside = |[ax, ay, aw, ah]: Area| x >= ax && y >= ay && x < ax + aw && y < ay + ah;
        inside(area) && x * s >= c[0] && y * s >= c[1] && x * s < c[2] && y * s < c[3]
    }

    /// Кнопка без вида: только что с ней делают. `tab` — можно выбрать клавишей Tab
    pub fn touch(&mut self, id: Id, area: Area, tab: bool) -> Touch {
        let over = self.over(area);
        if tab && !self.deaf {
            let mut inside = self.inside.iter().rev().filter(|i| self.clip.len() > i.2).map(|i| (i.0, i.1));
            self.order.push(Stop { id, area, inside: [inside.next(), inside.next()] });
        }
        if over && tab && self.moved && self.roam == Roam::Mouse && self.held.is_none() {
            self.focus = Some(id);
        }
        let e = &self.events;
        if over && e.down[0] {
            self.held = Some(id);
            if tab {
                self.focus = Some(id);
            }
        }
        let held = self.held == Some(id);
        let focus = tab && self.focus == Some(id);
        let key = focus && !self.deaf && e.keys.iter().any(|k| *k == Key::Enter || *k == Key::Text(" ".into()));
        Touch {
            hover: over && (held || self.held.is_none()),
            held: held && over,
            click: (over && held && e.up[0]) || key,
            right: over && e.down[1],
            middle: over && e.down[2],
            double: over && e.down[0] && e.double,
            focus: focus && (self.focus_shown || self.roam >= Roam::Seen),
        }
    }

    /// Начать прокручиваемую область: возвращает, на сколько содержимое сдвинуто вверх. `tall` — его высота.
    /// Полоса справа узкая
    pub fn scroll(&mut self, id: Id, area: Area, tall: f32) -> f32 {
        self.scroll_by(id, area, tall, Bar::Thin)
    }

    /// То же, но полоса скруглённая — на новых экранах
    pub fn scroll_soft(&mut self, id: Id, area: Area, tall: f32, k: f32) -> f32 {
        self.scroll_by(id, area, tall, Bar::Soft(k))
    }

    /// То же, но полоса широкая и со стрелками — в окне рюкзака
    pub fn scroll_wide(&mut self, id: Id, area: Area, tall: f32) -> f32 {
        self.scroll_by(id, area, tall, Bar::Wide)
    }

    fn scroll_by(&mut self, id: Id, area: Area, tall: f32, style: Bar) -> f32 {
        let [x, y, w, h] = area;
        let wide = style == Bar::Wide;
        let most = (tall - h).max(0.0);
        let mut at = self.scrolls.get(&id).copied().unwrap_or(0.0);
        if self.over(area) && self.events.wheel != 0.0 {
            at -= self.events.wheel * 100.0;
            self.events.wheel = 0.0;
        }
        if most > 0.0 {
            let bar = match style {
                Bar::Thin => [x + w - 13.0, y, 10.0, h],
                Bar::Wide => [x + w - 17.0, y, 17.0, h],
                Bar::Soft(k) => [x + w - 16.0 * k, y, 10.0 * k, h],
            };
            let end = if wide { 17.0 } else { 0.0 }; // кнопка со стрелкой
            let way = h - 2.0 * end;
            let size = (way * h / tall).max(24.0);
            let top = |at: f32| y + end + (way - size) * at / most;
            let grip = crate::ui::id((id, "полоса"));
            let over = self.over(bar);
            let my = self.events.at.map_or(0.0, |a| a[1]);
            let arrow = if my < y + end {
                -1.0
            } else if my >= y + h - end {
                1.0
            } else {
                0.0
            };
            if over && self.events.down[0] && arrow != 0.0 {
                at += arrow * 40.0;
            } else if over && self.events.down[0] {
                self.held = Some(grip);
                let on = my >= top(at) && my < top(at) + size;
                self.grip = if on { my - top(at) } else { size / 2.0 };
            }
            if self.held == Some(grip)
                && let Some([_, my]) = self.events.at
            {
                at = (my - self.grip - y - end) / (way - size) * most;
            }
            at = at.clamp(0.0, most);
            let lit = over || self.held == Some(grip);
            let look = Look::fill(rgba(0xbc_aa76, if lit { 0.95 } else { 0.7 })).round(3.0);
            if let Bar::Soft(k) = style {
                let look = Look::fill(rgb(if lit { 0xb8_b071 } else { 0x96_8f5a })).round(5.0 * k);
                self.rect(bar, &Look::fill(rgba(0x30_4433, 0.8)).round(5.0 * k));
                self.rect([bar[0], top(at), bar[2], size], &look);
            } else if wide {
                let gold = Look::fill(rgb(0xbc_aa76));
                self.fill(bar, rgb(0x24_352f));
                self.fill([bar[0] + 2.0, top(at), 13.0, size], rgb(0xbc_aa76));
                self.shape("вверх", &[[0.5, 0.0], [1.0, 1.0], [0.0, 1.0]], [bar[0] + 5.0, y + 7.0, 7.0, 4.0], &gold);
                self.shape("вниз", &[[0.0, 0.0], [1.0, 0.0], [0.5, 1.0]], [bar[0] + 5.0, y + h - 11.0, 7.0, 4.0], &gold);
            } else {
                self.fill(bar, rgba(0x24_352f, 0.6));
                self.rect([x + w - 11.0, top(at) + 2.0, 6.0, size - 4.0], &look);
            }
        }
        let at = at.clamp(0.0, most);
        self.scrolls.insert(id, at);
        self.within(id, area);
        at.round()
    }

    pub fn scroll_to(&mut self, id: Id, at: f32) {
        self.scrolls.insert(id, at);
    }

    /// Поле ввода: текст, курсор и выделение. Рамку рисует вызвавший. Возвращает `true`, когда текст изменился
    pub fn edit(&mut self, id: Id, area: Area, field: &mut Field, f: &Font, hint: &str) -> bool {
        let t = self.touch(id, area, true);
        if t.hover {
            self.cursor = Cursor::Beam;
        }
        let [x, y, w, h] = area;
        let focus = self.focus == Some(id) && !self.deaf;
        let was = field.text().to_owned();
        let place = field.cursor();
        if focus {
            self.type_into(field);
        }
        let laid = self.lay(&[piece(field.text(), f)], f, None);
        let edge = |at: usize| {
            laid.stops.iter().rfind(|s| s.0 <= at).map_or(0.0, |s| s.2) // край последней буквы до этого места
        };
        if let (Some([mx, _]), true) = (self.events.at, self.held == Some(id) && !self.deaf) {
            let want = (mx - x + self.slide * f32::from(u8::from(focus))) * self.scale;
            let mut best = (0, want.abs());
            for s in &laid.stops {
                if (s.2 - want).abs() < best.1 {
                    best = (s.0, (s.2 - want).abs());
                }
            }
            field.go(best.0, !self.events.down[0] || self.events.shift);
            if t.double {
                field.select_all();
            }
        }
        if place != field.cursor() || was != field.text() {
            self.blink = self.now;
        }
        let mut slide = 0.0;
        if focus {
            let at = edge(field.cursor()) / self.scale;
            self.slide = self.slide.clamp((at - w + 2.0).max(0.0), at.max(0.0));
            self.slide = self.slide.min((laid.width / self.scale - w + 2.0).max(0.0));
            slide = self.slide;
        }
        self.clip(area);
        let line = laid.height / self.scale;
        let top = y + (h - line) / 2.0;
        let range = field.selection();
        if focus && !range.is_empty() {
            let (a, b) = (edge(range.start) / self.scale, edge(range.end) / self.scale);
            self.fill([x - slide + a, top, b - a, line], rgb(0x05_3aa6));
        }
        if field.text().is_empty() && !hint.is_empty() {
            self.text([x, top], hint, &Font { color: rgb(0x75_7575), shadows: &[], ..*f });
        }
        self.text([x - slide, top], field.text(), f);
        if focus && range.is_empty() && ((self.now - self.blink) / 0.53) as i64 % 2 == 0 {
            let at = edge(field.cursor()) / self.scale;
            self.fill([x - slide + at, top + 1.0, 1.0_f32.max(1.0 / self.scale), line - 2.0], f.color);
        }
        self.unclip();
        was != field.text()
    }

    fn type_into(&mut self, field: &mut Field) {
        let (shift, ctrl) = (self.events.shift, self.events.ctrl);
        for k in std::mem::take(&mut self.events.keys) {
            match k {
                Key::Text(s) => field.insert(&s),
                Key::Edit(e) => field.edit(e, shift, ctrl),
                Key::All => field.select_all(),
                Key::Paste(s) => field.insert(&s),
                Key::Copy if !field.selection().is_empty() => self.copied = Some(field.selected().to_owned()),
                Key::Cut if !field.selection().is_empty() => self.copied = Some(field.cut()),
                k => self.events.keys.push(k),
            }
        }
    }
}

pub fn piece<'a>(text: &'a str, f: &Font) -> Piece<'a> {
    Piece { text, weight: f.weight, color: f.color, italic: f.italic }
}

/// Сосед в сторону стрелки: по оси 0 — вбок, 1 — вверх или вниз. Вверх и вниз выбор ходит по кругу, вбок — в своём ряду
fn nearest(stops: &[Stop], at: usize, (axis, sign): (usize, f32)) -> Option<usize> {
    let me = stops[at].area;
    let middle = |a: &Area, i: usize| a[i] + a[i + 2] / 2.0;
    let ahead = |a: &Area| (middle(a, axis) - middle(&me, axis)) * sign;
    let across = 1 - axis;
    // Сколько не хватает, чтобы стоять друг напротив друга
    let gap = |a: &Area| {
        let (from, to) = (a[across].max(me[across]), (a[across] + a[across + 2]).min(me[across] + me[across + 2]));
        (from - to).max(0.0)
    };
    let aside = |a: &Area| (middle(a, across) - middle(&me, across)).abs();
    let far = |a: &Area| a[axis + 2].min(me[axis + 2]) / 2.0;
    let others = || stops.iter().map(|s| s.area).enumerate().filter(|(i, a)| *i != at && (axis == 1 || gap(a) == 0.0));
    let score = |a: &Area| ahead(a) + 3.0 * gap(a) + 0.01 * aside(a);
    let best = others().filter(|(_, a)| ahead(a) > far(a)).min_by(|a, b| score(&a.1).total_cmp(&score(&b.1)));
    let round = || others().filter(|(_, a)| axis == 1 && ahead(a) < -far(a)).min_by(|a, b| score(&a.1).total_cmp(&score(&b.1)));
    best.or_else(round).map(|b| b.0)
}

fn place(to: To, w: f32, size: f32) -> f32 {
    match to {
        To::Left => 0.0,
        To::Middle => (w - size) / 2.0,
        To::Right => w - size,
    }
}

/// Многоугольник белым, края сглажены: 4 × 4 пробы на точку
fn polygon(points: &[[f32; 2]], w: u32, h: u32) -> Picture {
    let mut out = Picture::new(w, h);
    let inside = |x: f32, y: f32| {
        let mut odd = false;
        for (i, a) in points.iter().enumerate() {
            let b = points[(i + 1) % points.len()];
            if (a[1] > y) != (b[1] > y) && x < (b[0] - a[0]) * (y - a[1]) / (b[1] - a[1]) + a[0] {
                odd = !odd;
            }
        }
        odd
    };
    for y in 0..h {
        for x in 0..w {
            let hits = (0..16).filter(|k| {
                let at = |v: u32, k: u32, side: u32| (v as f32 + (k as f32 + 0.5) / 4.0) / side as f32;
                inside(at(x, k % 4, w), at(y, k / 4, h))
            });
            out.set(x, y, [255, 255, 255, (hits.count() * 255 / 16) as u8]);
        }
    }
    out
}
