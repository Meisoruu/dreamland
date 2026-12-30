//! Меню: все экраны до мира и поверх него. Сам ничего не запускает — отдаёт просьбы ([`Order`]), их выполняет `shell`.

use std::path::PathBuf;

use chrono::{DateTime, Datelike, Local, TimeZone, Timelike};
use dreamland_core::config::VERSION;
use dreamland_core::mobs::enemies::Difficulty;
use dreamland_core::protocol::from_server::Online;
use dreamland_core::protocol::{Address, clean_nick, is_lan_host, parse_address};
use dreamland_server::net::lan;
use dreamland_server::worlds::{self, WorldInfo};

use crate::binds::{Binds, GROUPS, Press, action, is_modifier, key_label, refusal};
use crate::field::Field;
use crate::forms::{self, BUTTON, Button, CREAM, Form, INFO, panel};
use crate::settings::{APIS, CLOUDS, FPS, GRAPHICS, MINIMAP, Memory};
use crate::ui::{Key, Look, Shadow, To, Ui, font, id, rgb, rgba};

const BLACK: &[Shadow] = &[(1.0, 1.0, rgb(0), 0.0)];
const PRESSED: &[Shadow] = &[(0.0, 2.0, rgba(0x13_231d, 0.9), 0.0)];
const LEVELS: [&str; 4] = ["Мирная", "Лёгкая", "Нормальная", "Сложная"];
/// Мир сервера: был до списка миров и всегда есть среди миров для сервера
const HOST_WORLD: &str = "server";

const FOREST: [[f32; 2]; 36] = steps([
    (0., 73.),
    (8., 73.),
    (8., 69.),
    (16., 69.),
    (16., 65.),
    (21., 65.),
    (21., 57.),
    (26., 57.),
    (26., 63.),
    (32., 63.),
    (32., 67.),
    (41., 67.),
    (41., 63.),
    (48., 63.),
    (48., 57.),
    (53., 57.),
    (53., 50.),
    (58., 50.),
    (58., 56.),
    (64., 56.),
    (64., 64.),
    (71., 64.),
    (71., 69.),
    (78., 69.),
    (78., 65.),
    (84., 65.),
    (84., 70.),
    (92., 70.),
    (92., 67.),
    (100., 67.),
    (100., 100.),
    (75., 100.),
    (50., 100.),
    (25., 100.),
    (10., 100.),
    (0., 100.),
]);
const NEAR_FOREST: [[f32; 2]; 36] = steps([
    (0., 83.),
    (7., 83.),
    (7., 76.),
    (13., 76.),
    (13., 82.),
    (21., 82.),
    (21., 73.),
    (27., 73.),
    (27., 81.),
    (35., 81.),
    (35., 76.),
    (43., 76.),
    (43., 83.),
    (51., 83.),
    (51., 74.),
    (58., 74.),
    (58., 82.),
    (68., 82.),
    (68., 77.),
    (76., 77.),
    (76., 83.),
    (85., 83.),
    (85., 75.),
    (91., 75.),
    (91., 81.),
    (100., 81.),
    (100., 100.),
    (90., 100.),
    (80., 100.),
    (70., 100.),
    (60., 100.),
    (50., 100.),
    (40., 100.),
    (30., 100.),
    (20., 100.),
    (0., 100.),
]);

const fn steps(list: [(f32, f32); 36]) -> [[f32; 2]; 36] {
    let mut out = [[0.0; 2]; 36];
    let mut i = 0;
    while i < 36 {
        out[i] = [list[i].0 / 100.0, list[i].1 / 100.0];
        i += 1;
    }
    out
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Page {
    #[default]
    Main,
    Worlds,
    NewWorld,
    Create,
    Hosting,
    Connect,
    Settings,
    Controls,
    Bench,
    Status,
    Pause,
}

/// Просьба к игре
#[derive(Clone, PartialEq, Debug)]
pub enum Order {
    /// Одиночная игра; `fresh` — мир только что создан
    Play {
        world: String,
        name: String,
        fresh: bool,
    },
    Host {
        world: String,
        port: u16,
    },
    EnterHost,
    StopHost,
    Connect(Address),
    /// Прервать подключение или запуск мира
    Cancel,
    Retry,
    Bench,
    CopyLog,
    Quit,
    // Из паузы
    Resume,
    Leave,
    OpenLan,
    Kick(String),
    Difficulty(Difficulty),
}

/// Свой сервер работает
#[derive(Clone, Debug, Default)]
pub struct Hosting {
    pub port: u16,
    pub addresses: Vec<lan::Address>,
    pub warnings: Vec<String>,
}

/// Экран «Загрузка…» или ошибка
#[derive(Clone, Debug, Default)]
pub struct Status {
    pub text: String,
    pub progress: Option<f64>,
    pub back: Page,
    /// Подпись кнопки повтора
    pub retry: Option<&'static str>,
    pub log: bool,
}

/// Что меню знает об идущей игре
pub struct Game<'a> {
    pub local: bool,
    pub host: bool,
    pub single: bool,
    /// Можно открыть для сети
    pub can_open: bool,
    /// Кого можно выгнать: все, кроме себя
    pub players: Vec<&'a Online>,
    pub difficulty: Difficulty,
    /// Какое качество выбрало «Авто»
    pub graphics: String,
}

pub struct Desk<'a> {
    pub memory: &'a mut Memory,
    pub binds: &'a mut Binds,
    pub game: Option<Game<'a>>,
    pub hosting: Option<&'a Hosting>,
    /// Игры, найденные в сети; None — ещё ищем
    pub found: Option<&'a [lan::Found]>,
    /// Видеокарты этого компьютера: название, номера производителя и устройства
    pub cards: &'a [(String, (u32, u32))],
}

/// Проверка FPS: числа для экрана
#[derive(Clone, Debug, Default)]
pub struct Result {
    pub fps: f64,
    pub rows: Vec<(String, String)>,
    pub verdict: String,
}

/// Ждём клавишу для действия
struct Wait {
    id: &'static str,
    slot: usize,
    note: String,
    /// Зажатый Shift или кнопка мыши: берём, когда отпустят
    held: Option<String>,
    /// Клавиша занята: какая, и вернуть ли потом запасную
    taken: Option<(String, bool)>,
}

pub struct Menu {
    pub page: Page,
    root: PathBuf,
    pub nick: Field,
    nick_focus: bool,
    worlds: Vec<WorldInfo>,
    selected: Option<String>,
    /// «Удалить» нажато один раз
    armed: bool,
    error: String,
    renaming: Option<String>,
    for_server: bool,
    name: Field,
    seed: Field,
    level: usize,
    creative: bool,
    port: Field,
    host_world: String,
    address: Field,
    pub status: Status,
    pub result: Result,
    /// Настройки открыты из паузы
    from_pause: bool,
    wait: Option<Wait>,
    clear_area: Option<[f32; 4]>,
    /// Ответ на «Скопировать лог» и до какого времени он виден
    copied: Option<(bool, f64)>,
    pub lan_note: String,
    /// Настройки изменились — записать
    pub changed: bool,
    pub host_message: String,
    shown: Page,
    orders: Vec<Order>,
}

fn part_of_day(at: DateTime<Local>) -> String {
    format!("{:02}:{:02}", at.hour(), at.minute())
}

/// «сегодня в 14:05», «5 декабря», «5 декабря 2025 г.»
fn ago(ms: f64, now: DateTime<Local>) -> Option<String> {
    const MONTHS: [&str; 12] =
        ["января", "февраля", "марта", "апреля", "мая", "июня", "июля", "августа", "сентября", "октября", "ноября", "декабря"];
    let at = Local.timestamp_millis_opt(ms as i64).single().filter(|_| ms > 0.0)?;
    let (d, month) = (at.day(), MONTHS[at.month0() as usize]);
    Some(if at.date_naive() == now.date_naive() {
        format!("сегодня в {}", part_of_day(at))
    } else if at.year() == now.year() {
        format!("{d} {month}")
    } else {
        format!("{d} {month} {} г.", at.year())
    })
}

fn size_text(b: u64) -> String {
    if b >= 1 << 20 {
        format!("{:.1} МБ", b as f64 / 1_048_576.0)
    } else {
        format!("{} КБ", ((b as f64 / 1024.0).round() as u64).max(1))
    }
}

/// Сведения о мире одной строкой
fn about(w: &WorldInfo) -> String {
    let mode = w.creative.map(|c| if c { "творчество" } else { "выживание" }.to_owned());
    let day = (w.day > 0).then(|| format!("день {}", w.day + 1));
    let played = ago(w.last_played, Local::now()).map(|t| format!("играли {t}"));
    [mode, day, played, Some(size_text(w.size))].into_iter().flatten().collect::<Vec<_>>().join(" · ")
}

impl Menu {
    pub fn new(root: PathBuf, nick: &str, port: u16) -> Self {
        Self {
            page: Page::Main,
            root,
            nick: Field::new(nick, 16),
            nick_focus: false,
            worlds: Vec::new(),
            selected: None,
            armed: false,
            error: String::new(),
            renaming: None,
            for_server: false,
            name: Field::new("", worlds::NAME_MAX),
            seed: Field::new("", 40),
            level: 2,
            creative: false,
            port: Field::new(&port.to_string(), 5),
            host_world: HOST_WORLD.into(),
            address: Field::new("", 80),
            status: Status::default(),
            result: Result::default(),
            from_pause: false,
            wait: None,
            clear_area: None,
            copied: None,
            lan_note: String::new(),
            changed: false,
            host_message: String::new(),
            shown: Page::Main,
            orders: Vec::new(),
        }
    }

    /// Ник для входа: пустой заменяется случайным
    pub fn take_nick(&mut self, random: u32) -> String {
        let mut nick = clean_nick(self.nick.text());
        if nick.is_empty() {
            nick = format!("Игрок{}", 100 + random % 900);
        }
        self.nick.set(&nick);
        nick
    }

    pub fn show(&mut self, page: Page) {
        self.wait = None;
        self.page = page;
    }

    pub fn say(&mut self, status: Status) {
        self.status = status;
        self.show(Page::Status);
    }

    pub fn copied(&mut self, ok: bool, now: f64) {
        self.copied = Some((ok, now + 2.5));
    }

    fn copy_label(&self, now: f64) -> &'static str {
        match self.copied {
            Some((ok, until)) if now < until => {
                if ok {
                    "Лог скопирован"
                } else {
                    "Не удалось скопировать"
                }
            }
            _ => "Скопировать лог",
        }
    }

    pub fn show_worlds(&mut self, keep: Option<String>) {
        self.error.clear();
        self.armed = false;
        self.worlds = worlds::list(&self.root);
        let keep = keep.or(self.selected.take());
        let known = keep.filter(|k| self.worlds.iter().any(|w| w.id == *k));
        self.selected = known.or_else(|| self.worlds.first().map(|w| w.id.clone()));
        self.show(Page::Worlds);
    }

    fn show_new(&mut self, rename: Option<String>, server: bool) {
        self.for_server = server;
        let old = rename.as_ref().and_then(|id| self.worlds.iter().find(|w| w.id == *id)).map(|w| w.name.clone());
        self.renaming = rename;
        self.name.set(&old.unwrap_or_else(|| format!("Мир {}", self.worlds.len() + 1)));
        self.name.select_all();
        self.seed.set("");
        (self.level, self.creative) = (2, false);
        self.error.clear();
        self.show(Page::NewWorld);
    }

    fn submit_new(&mut self) {
        let name = worlds::clean_name(self.name.text());
        if name.is_empty() {
            self.error = "Введите название.".into();
            return;
        }
        if let Some(id) = self.renaming.clone() {
            match worlds::rename(&self.root, &id, &name) {
                Ok(_) => self.show_worlds(Some(id)),
                Err(e) => self.error = e.to_string(),
            }
            return;
        }
        match worlds::create(&self.root, &name, self.creative, Difficulty::ALL[self.level], self.seed.text()) {
            Ok(w) if self.for_server => {
                self.worlds = worlds::list(&self.root);
                self.host_world = w.id;
                self.show(Page::Create);
            }
            Ok(w) => {
                self.selected = Some(w.id.clone());
                self.orders.push(Order::Play { world: w.id, name: w.name, fresh: true });
            }
            Err(e) => self.error = format!("Мир не создан: {e}"),
        }
    }

    fn delete(&mut self) {
        if !std::mem::replace(&mut self.armed, true) {
            return;
        }
        let Some(id) = self.selected.take() else { return };
        match worlds::delete(&self.root, &id) {
            Ok(()) => self.show_worlds(None),
            Err(e) => {
                self.selected = Some(id);
                self.armed = false;
                self.error = e.to_string();
            }
        }
    }

    fn play_selected(&mut self) {
        if let Some(w) = self.worlds.iter().find(|w| self.selected.as_ref() == Some(&w.id)) {
            self.orders.push(Order::Play { world: w.id.clone(), name: w.name.clone(), fresh: false });
        }
    }

    fn connect(&mut self, text: &str) {
        match parse_address(text) {
            Err(e) => self.error = e.into(),
            Ok(a) if !is_lan_host(&a.host) => {
                self.error = "Нужен адрес компьютера с сервером в локальной сети или в Radmin VPN (начинается с 26).".into();
            }
            Ok(a) => {
                self.error.clear();
                self.orders.push(Order::Connect(a));
            }
        }
    }

    fn start_host(&mut self, desk: &mut Desk) {
        match self.port.text().parse::<u16>() {
            Ok(port) if port >= 1024 => {
                desk.memory.settings.port = port;
                self.changed = true;
                self.error.clear();
                self.orders.push(Order::Host { world: self.host_world.clone(), port });
            }
            _ => self.error = "Порт — число от 1024 до 65535. Обычно 25565.".into(),
        }
    }

    pub fn show_connect(&mut self) {
        self.error.clear();
        self.show(Page::Connect);
    }

    /// Настройки прямо из игры; «Назад» ведёт на паузу
    pub fn from_game(&mut self) {
        self.from_pause = true;
        self.show(Page::Settings);
    }

    /// Назад: Esc и кнопка
    fn back(&mut self) {
        match self.page {
            Page::Main | Page::Pause | Page::Hosting => {}
            Page::NewWorld if self.for_server => self.show(Page::Create),
            Page::NewWorld => self.show_worlds(None),
            Page::Controls => self.show(Page::Settings),
            Page::Settings if self.from_pause => self.show(Page::Pause),
            Page::Status => {
                self.orders.push(Order::Cancel);
                match self.status.back {
                    Page::Connect => self.show_connect(),
                    page => self.show(page),
                }
            }
            _ => self.show(Page::Main),
        }
    }

    /// Меню ждёт клавишу для действия: она не должна дойти ни до полей, ни до игры
    pub fn wants_key(&self) -> bool {
        self.wait.is_some()
    }

    /// Окно потеряло клавиатуру — назначение отменяется
    pub fn forget_key(&mut self) {
        self.wait = None;
    }

    /// Мышь над кнопкой «Убрать клавишу»: этот щелчок — не новая клавиша
    pub fn over_clear(&self, at: Option<[f32; 2]>) -> bool {
        let (Some([x, y]), Some([l, t, w, h])) = (at, self.clear_area) else { return self.taken() };
        self.taken() || (x >= l && y >= t && x < l + w && y < t + h)
    }

    /// Показан вопрос «Поменять местами?» — мышь работает как обычно
    fn taken(&self) -> bool {
        self.wait.as_ref().is_some_and(|w| w.taken.is_some())
    }

    /// Нажали или отпустили, пока ждём клавишу
    pub fn key(&mut self, press: &Press, down: bool, binds: &mut Binds) {
        let Some(w) = &mut self.wait else { return };
        if w.taken.is_some() {
            if down && press.code == "Escape" {
                self.wait = None;
            }
            return;
        }
        let key = press.combo();
        let take = if !down {
            // Shift назначается, когда его отпустили; с мышью так же, чтобы окно не закрылось под курсором
            if w.held.as_ref().is_some_and(|h| h.rsplit('+').next() == Some(crate::binds::plain(press.code))) {
                w.held.take()
            } else {
                None
            }
        } else if press.code == "Escape" {
            self.wait = None;
            return;
        } else if is_modifier(press.code) {
            w.held = Some(crate::binds::plain(press.code).to_owned());
            None
        } else if press.code.starts_with("Mouse") {
            w.held = Some(key);
            None
        } else {
            Some(key)
        };
        let Some(key) = take else { return };
        if let Some(why) = refusal(w.id, &key) {
            w.note = format!("{why} Esc — отмена.");
            return;
        }
        let (id, slot) = (w.id, w.slot);
        self.offer(id, slot, key, false, binds);
    }

    fn offer(&mut self, id: &'static str, slot: usize, key: String, rest: bool, binds: &mut Binds) {
        if binds.owner(id, &key).is_some() {
            self.wait = Some(Wait { id, slot, note: String::new(), held: None, taken: Some((key, rest)) });
        } else {
            self.assign(id, slot, &key, rest, binds);
        }
    }

    fn assign(&mut self, id: &'static str, slot: usize, key: &str, rest: bool, binds: &mut Binds) {
        binds.assign(id, slot, key);
        if rest {
            match action(id).keys[1] {
                None => binds.clear(id, 1),
                Some(extra) if binds.owner(id, extra).is_none() => binds.assign(id, 1, extra),
                Some(_) => {}
            }
        }
        self.wait = None;
        self.changed = true;
    }

    /// Вернуть действию обычные клавиши
    fn restore(&mut self, id: &'static str, binds: &mut Binds) {
        match action(id).keys[0] {
            Some(main) => self.offer(id, 0, main.into(), true, binds),
            None => {
                binds.clear(id, 1);
                binds.clear(id, 0);
                self.changed = true;
            }
        }
    }

    /// Нарисовать и выслушать. Меню закрывает всё окно, кроме паузы
    pub fn draw(&mut self, ui: &mut Ui, desk: &mut Desk) -> Vec<Order> {
        if self.page != self.shown {
            self.shown = self.page;
            ui.fresh();
            if self.page == Page::NewWorld {
                ui.focus = Some(id("название"));
            }
            if self.page == Page::Connect {
                ui.focus = Some(id("адрес"));
            }
        }
        if self.page == Page::Pause {
            let [w, h] = ui.size;
            ui.fill([0.0, 0.0, w, h], rgba(0, 0.55));
        } else {
            background(ui);
        }
        match self.page {
            Page::Main => self.main(ui, desk),
            Page::Worlds => self.worlds(ui),
            Page::NewWorld => self.new_world(ui),
            Page::Create => self.create(ui, desk),
            Page::Hosting => self.hosting(ui, desk),
            Page::Connect => self.connect_page(ui, desk),
            Page::Settings => self.settings(ui, desk),
            Page::Controls => self.controls(ui, desk),
            Page::Bench => self.bench(ui, desk),
            Page::Status => self.status_page(ui),
            Page::Pause => self.pause(ui, desk),
        }
        if self.wait.is_some() {
            self.key_dialog(ui, desk.binds);
        } else if desk.game.is_some() && ui.events.keys.contains(&Key::Escape) && !ui.list_shown() {
            // Esc закрывает только то, что открыли из игры
            if self.page == Page::Pause {
                self.orders.push(Order::Resume);
            } else {
                self.back();
            }
        }
        std::mem::take(&mut self.orders)
    }

    fn main(&mut self, ui: &mut Ui, desk: &mut Desk) {
        let size = (ui.size[0] * 0.1).clamp(38.0, 60.0);
        let mut page = None;
        panel(ui, "главное", false, false, |f| {
            f.title("dreamland", size);
            f.input("ник", "Ник", &mut self.nick, "Игрок");
            if f.button("Одиночная игра") {
                page = Some(Page::Worlds);
            }
            if f.button("Создать сервер") {
                page = Some(if desk.hosting.is_some() { Page::Hosting } else { Page::Create });
            }
            if f.button("Подключиться") {
                page = Some(Page::Connect);
            }
            if f.button("Настройки") {
                page = Some(Page::Settings);
            }
            if f.button("Проверить FPS") {
                self.orders.push(Order::Bench);
            }
            if f.button("Выйти из игры") {
                self.orders.push(Order::Quit);
            }
            let small = font(11.0, 400, rgba(0xdf_dfc4, 0.82), &[]);
            f.space(4.0);
            let at = f.place(15.0);
            f.ui.label(at, &format!("версия {VERSION}"), &small, To::Middle);
        });
        let focus = ui.focus == Some(id("ник"));
        if self.nick_focus && !focus {
            let nick = clean_nick(self.nick.text());
            self.nick.set(&nick);
            if desk.memory.settings.nick != nick {
                desk.memory.settings.nick = nick;
                self.changed = true;
            }
        }
        self.nick_focus = focus;
        match page {
            Some(Page::Worlds) => self.show_worlds(None),
            Some(Page::Create) => {
                self.error.clear();
                self.worlds = worlds::list(&self.root);
                self.show(Page::Create);
            }
            Some(Page::Connect) => self.show_connect(),
            Some(page) => {
                self.from_pause = false;
                self.show(page);
            }
            None => {}
        }
    }

    fn worlds(&mut self, ui: &mut Ui) {
        let mut hit = None;
        let mut play = false;
        let mut act = None;
        panel(ui, "миры", true, false, |f| {
            f.h2("Миры");
            if self.worlds.is_empty() {
                f.space(26.0); // пустой список занимает свои отступы
                f.note("Миров пока нет — создайте первый.");
            } else {
                let most = f.tall * 0.46;
                f.space(6.0);
                f.listing("миры", most, (6.0, 0.0), |f| {
                    for w in &self.worlds {
                        let area = f.place(58.0);
                        let chosen = self.selected.as_ref() == Some(&w.id);
                        let t = f.ui.touch(id(("мир", &w.id)), area, true);
                        world_row(f, area, chosen, t.hover || t.focus, &w.name, &about(w));
                        if t.click {
                            hit = Some(w.id.clone());
                        }
                        if t.double {
                            (hit, play) = (Some(w.id.clone()), true);
                        }
                    }
                });
                f.space(10.0);
            }
            f.error(&self.error);
            let on = self.selected.is_some();
            play |= f.button_as("играть", "Играть", &Button { on, ..BUTTON });
            if f.button("Создать мир") {
                act = Some(0);
            }
            let delete = if self.armed { "Точно удалить?" } else { "Удалить" };
            let row = [
                ("переименовать", "Переименовать", Button { on, ..BUTTON }),
                ("удалить", delete, Button { on, danger: self.armed, ..BUTTON }),
            ];
            if let Some(n) = f.row(&row) {
                act = Some(n + 1);
            }
            if f.button("Назад") {
                act = Some(3);
            }
        });
        if let Some(id) = hit {
            self.selected = Some(id);
            self.armed = false;
        }
        match act {
            Some(0) => self.show_new(None, false),
            Some(1) => self.show_new(self.selected.clone(), false),
            Some(2) => self.delete(),
            Some(_) => self.back(),
            None if play => self.play_selected(),
            None => {}
        }
    }

    fn new_world(&mut self, ui: &mut Ui) {
        let (mut go, mut back) = (false, false);
        let rename = self.renaming.is_some();
        panel(ui, "новый мир", false, false, |f| {
            f.h2(if rename { "Переименовать мир" } else { "Новый мир" });
            go |= f.input("название", "Название", &mut self.name, "Новый мир");
            if !rename {
                if let Some(n) = f.select("сложность", "Сложность мира", "", &LEVELS, self.level) {
                    self.level = n;
                }
                f.tight();
                let modes = ["Выживание — блоки добываются", "Творчество — все блоки сразу"];
                if let Some(n) = f.select("режим", "Режим", "", &modes, usize::from(self.creative)) {
                    self.creative = n == 1;
                }
                f.tight();
                go |= f.input("зерно", "Зерно мира (необязательно)", &mut self.seed, "случайное");
            }
            f.error(&self.error);
            let name = if rename {
                "Сохранить"
            } else if self.for_server {
                "Создать для сервера"
            } else {
                "Создать и играть"
            };
            go |= f.button_as("создать", name, &BUTTON);
            back |= f.button("Назад");
        });
        if back {
            self.back();
        } else if go {
            self.submit_new();
        }
    }

    fn create(&mut self, ui: &mut Ui, desk: &mut Desk) {
        let mut list: Vec<(String, String)> = self.worlds.iter().map(|w| (w.id.clone(), w.name.clone())).collect();
        if !list.iter().any(|w| w.0 == HOST_WORLD) {
            list.push((HOST_WORLD.into(), "Мир сервера".into()));
        }
        let names: Vec<&str> = list.iter().map(|w| w.1.as_str()).collect();
        let at = list.iter().position(|w| w.0 == self.host_world).or(list.iter().position(|w| w.0 == HOST_WORLD)).unwrap_or(0);
        self.host_world = list[at].0.clone();
        let (mut go, mut new, mut back) = (false, false, false);
        panel(ui, "сервер", false, false, |f| {
            f.h2("Создать сервер");
            f.note("Вы играете и одновременно держите сервер у себя. Друзья подключаются по адресу в вашей локальной сети.");
            if let Some(n) = f.select("мир", "Мир", "", &names, at) {
                self.host_world = list[n].0.clone();
            }
            go |= f.input("порт", "Порт (обычно 25565)", &mut self.port, "");
            f.error(&self.error);
            new |= f.button("Новый мир для сервера");
            go |= f.button("Запустить сервер");
            back |= f.button("Назад");
        });
        if back {
            self.back();
        } else if new {
            self.show_new(None, true);
        } else if go {
            self.start_host(desk);
        }
    }

    fn hosting(&mut self, ui: &mut Ui, desk: &mut Desk) {
        let Some(h) = desk.hosting else {
            self.show(Page::Main);
            return;
        };
        let lan = h.addresses.iter().find(|a| a.kind == "локальная сеть");
        let phone = lan
            .map_or("нет адреса в локальной сети".into(), |a| format!("http://{}:{}", a.address, h.port));
        let copy = self.copy_label(ui.now);
        panel(ui, "сервер работает", true, false, |f| {
            f.h2(&format!("Сервер работает на порту {}", h.port));
            f.strong(&h.warnings.join(" "));
            f.boxed("адреса", [12.0, 10.0], &INFO, |f| {
                f.h3("Адреса этого компьютера");
                f.space(2.0);
                let mono = crate::ui::Font { mono: true, ..font(15.0, 700, CREAM, &[]) };
                let small = font(12.0, 400, rgb(0xc8_c8c8), &[]);
                let mut line = |address: String, note: String| {
                    let [x, y, ..] = f.place(22.0);
                    let size = f.ui.text([x, y + 1.0], &address, &mono);
                    f.ui.text([x + size[0] + 10.0, y + 4.0], &note, &small);
                };
                for a in &h.addresses {
                    line(format!("{}:{}", a.address, h.port), format!("{} · {}", a.kind, a.adapter));
                }
                if h.addresses.is_empty() {
                    line(format!("127.0.0.1:{}", h.port), "нет сетевых адаптеров".into());
                }
            });
            f.boxed("телефон", [12.0, 10.0], &INFO, |f| {
                f.h3("С телефона в той же Wi‑Fi");
                f.space(2.0);
                f.note(&format!("Откройте в браузере телефона: {phone}"));
            });
            f.error(&self.host_message);
            if !self.host_message.is_empty() && f.button_as("лог", copy, &BUTTON) {
                self.orders.push(Order::CopyLog);
            }
            if f.button("Играть") {
                self.orders.push(Order::EnterHost);
            }
            if f.button("Остановить сервер") {
                self.orders.push(Order::StopHost);
            }
        });
    }

    fn connect_page(&mut self, ui: &mut Ui, desk: &mut Desk) {
        let (mut go, mut back) = (None, false);
        let mut forget = None;
        let recent: Vec<String> = desk
            .memory
            .recent
            .iter()
            .map(|r| r.0.clone())
            .filter(|a| parse_address(a).is_ok_and(|a| is_lan_host(&a.host)))
            .collect();
        let found = desk.found;
        panel(ui, "подключиться", false, false, |f| {
            f.h2("Подключиться");
            if f.input("адрес", "Адрес сервера (IP:порт)", &mut self.address, "например 192.168.1.5:25565")
            {
                go = Some(self.address.text().to_owned());
            }
            f.error(&self.error);
            if f.button("Подключиться") {
                go = Some(self.address.text().to_owned());
            }
            f.h3("Игры в вашей сети");
            for g in found.unwrap_or_default() {
                let area = f.place(54.0);
                let on = g.same;
                let place = format!("{}:{}", g.address, g.port);
                let mut info = format!("{place} · игроков {} из {}", g.players, g.max);
                if !on {
                    info += &format!(" · нужна версия {}", g.version);
                    f.ui.fade(0.48);
                }
                let (hit, held) = forms::frame(f.ui, id(("игра", &g.id)), area, &Button { on, ..BUTTON });
                let y = area[1] + if held { 2.0 } else { 0.0 };
                let w = area[2] - 28.0;
                f.ui.label([area[0] + 14.0, y + 9.0, w, 20.0], &g.name, &font(15.0, 700, BUTTON.color, PRESSED), To::Left);
                f.ui.label([area[0] + 14.0, y + 29.0, w, 16.0], &info, &font(12.0, 400, BUTTON.color, PRESSED), To::Left);
                if !on {
                    f.ui.unfade();
                }
                if hit {
                    go = Some(place);
                }
            }
            match found {
                None => f.note("Ищем…"),
                Some([]) => f.note("Пока никого. Хозяин мира нажимает Esc → «Открыть для сети», и мир появится здесь."),
                Some(_) => {}
            }
            if !recent.is_empty() {
                f.h3("Недавние серверы");
                for a in &recent {
                    let [x, y, w, _] = f.place(38.0);
                    let look = Button { height: 38.0, size: 15.0, mono: true, ..BUTTON };
                    if forms::button(f.ui, id(("недавний", a)), [x, y, w - 42.0, 38.0], a, &look) {
                        go = Some(a.clone());
                    }
                    let cross = Button { size: 20.0, ..BUTTON };
                    if forms::button(f.ui, id(("убрать", a)), [x + w - 38.0, y, 38.0, 38.0], "×", &cross) {
                        forget = Some(a.clone());
                    }
                    f.y -= 6.0;
                }
                f.y += 6.0;
            }
            f.note("Нужна та же локальная сеть, что у хозяина мира, или общая сеть Radmin VPN: тогда вводите его адрес 26.… вместе с портом.");
            back |= f.button("Назад");
        });
        if let Some(a) = forget {
            desk.memory.forget(&a);
            self.changed = true;
        }
        if back {
            self.back();
        } else if let Some(a) = go {
            self.address.set(&a);
            self.connect(&a);
        }
    }

    fn settings(&mut self, ui: &mut Ui, desk: &mut Desk) {
        let s = &mut desk.memory.settings;
        let was = s.clone();
        let mut act = 0;
        let single = desk.game.as_ref().is_some_and(|g| g.single);
        let now = desk.game.as_ref().filter(|_| s.graphics == "auto").map_or(String::new(), |g| format!("сейчас {}", g.graphics));
        let percent = |v: f64| format!("{}%", (v * 100.0).round());
        let find = |list: &[&str], v: &str| list.iter().position(|x| *x == v).unwrap_or(0);
        panel(ui, "настройки", false, false, |f| {
            f.h2("Настройки");
            let far = format!("{} чанков ({} блоков)", s.radius, s.radius * 16);
            if let Some(v) = f.slider("дальность", "Дальность прорисовки: ", &far, (3.0, 12.0, 1.0), s.radius.into())
            {
                s.radius = v as i32;
            }
            if let Some(v) = f.slider("мышь", "Чувствительность мыши: ", &percent(s.sensitivity), (0.2, 3.0, 0.05), s.sensitivity)
            {
                s.sensitivity = v;
            }
            let rows = ["Авто (по замеру)", "Низкая", "Средняя", "Высокая"];
            if let Some(n) = f.select("графика", "Графика ", &now, &rows, find(&GRAPHICS, s.graphics)) {
                s.graphics = GRAPHICS[n];
            }
            let size = format!("{}%", s.scale);
            if let Some(v) = f.slider("размер", "Чёткость мира: ", &size, (50.0, 100.0, 5.0), s.scale.into()) {
                s.scale = v as i32;
            }
            const SKY: [&str; 3] = ["live", "simple", "off"];
            let rows = ["Живые (огибают постройки и игроков)", "Простые (меньше нагрузка)", "Выключены"];
            if let Some(n) = f.select("облака", "Облака", "", &rows, find(&SKY, s.clouds)) {
                s.clouds = CLOUDS[2 - n];
            }
            let rows = ["Север сверху", "Поворачивается с вами", "Выключена"];
            if let Some(n) = f.select("карта", "Мини-карта", "", &rows, find(&MINIMAP, s.minimap)) {
                s.minimap = MINIMAP[n];
            }
            if let Some(v) = f.slider("окружение", "Окружение", "", (0.0, 1.0, 0.05), s.ambient) {
                s.ambient = v;
            }
            const RAIN: [f64; 3] = [1.0, 0.4, 0.0];
            let at = RAIN.iter().position(|r| *r == s.rain).unwrap_or(0);
            if let Some(n) = f.select("осадки", "Осадки", "", &["Обычные", "Экономные", "Без частиц"], at)
            {
                s.rain = RAIN[n];
            }
            let loud = if s.volume > 0.0 { percent(s.volume) } else { "без звука".into() };
            if let Some(v) = f.slider("громкость", "Громкость: ", &loud, (0.0, 1.0, 0.05), s.volume) {
                s.volume = v;
            }
            if single && f.check("фокус", "Пауза при потере фокуса окна", s.pause_on_focus) {
                s.pause_on_focus = !s.pause_on_focus;
            }
            let speed = format!("{}%", s.speed_effect);
            if let Some(v) = f.slider("скорость", "Эффект скорости: ", &speed, (0.0, 100.0, 1.0), s.speed_effect.into())
            {
                s.speed_effect = v as i32;
            }
            let rows = ["30", "60", "75", "120", "144", "Без ограничения"];
            if let Some(n) = f.select("fps", "Лимит FPS", "", &rows, FPS.iter().position(|v| *v == s.fps).unwrap_or(1)) {
                s.fps = FPS[n];
            }
            let mut rows = vec!["Авто (отдельная, если есть)"];
            rows.extend(desk.cards.iter().map(|c| c.0.as_str()));
            let at = desk.cards.iter().position(|c| Some(c.1) == s.card).map_or(0, |i| i + 1);
            if let Some(n) = f.select("видеокарта", "Видеокарта ", "после перезапуска игры", &rows, at)
            {
                s.card = n.checked_sub(1).map(|i| desk.cards[i].1);
            }
            // В Linux выбирать не из чего: там только Vulkan
            let rows = ["Авто", "Vulkan", "DirectX 12"];
            if cfg!(windows)
                && let Some(n) = f.select("интерфейс", "Рисовать через ", "после перезапуска игры", &rows, find(&APIS, s.api))
            {
                s.api = APIS[n];
            }
            f.note("Если игра тормозит, уменьшите дальность прорисовки.");
            if f.button("Управление") {
                act = 1;
            }
            if f.button("Готово") {
                act = 2;
            }
        });
        self.changed |= *s != was;
        match act {
            1 => self.show(Page::Controls),
            2 => self.back(),
            _ => {}
        }
    }

    fn controls(&mut self, ui: &mut Ui, desk: &mut Desk) {
        let binds = &mut *desk.binds;
        let (mut ask, mut undo, mut act) = (None, None, 0);
        panel(ui, "управление", true, false, |f| {
            f.h2("Управление");
            f.note("Щёлкните по действию и нажмите новую клавишу или кнопку мыши. Справа — запасная клавиша.");
            f.note("F11 — полный экран");
            let most = (f.tall * 0.52).min(460.0);
            f.listing("клавиши", most, (3.0, 6.0), |f| {
                for (i, g) in GROUPS.iter().enumerate() {
                    if i > 0 {
                        f.space(9.0);
                    }
                    let head = font(15.0, 800, forms::TITLE, BLACK);
                    let at = f.place(20.0);
                    f.ui.text([at[0], at[1]], g.title, &head);
                    f.space(3.0);
                    for a in g.actions {
                        bind_row(f, binds, a.id, a.title, &mut ask, &mut undo);
                    }
                }
            });
            if f.button("Сбросить по умолчанию") {
                act = 1;
            }
            if f.button("Готово") {
                act = 2;
            }
        });
        if let Some((id, slot)) = ask {
            let note = "Подойдёт и кнопка мыши, и колесо. Esc — отмена.".into();
            self.wait = Some(Wait { id, slot, note, held: None, taken: None });
            ui.events.keys.clear();
        } else if let Some(id) = undo {
            self.restore(id, binds);
        } else if act == 1 {
            binds.reset();
            self.changed = true;
        } else if act == 2 {
            self.back();
        }
    }

    /// «Нажмите клавишу» и «Клавиша занята»
    fn key_dialog(&mut self, ui: &mut Ui, binds: &mut Binds) {
        let Some(w) = &self.wait else { return };
        ui.above();
        let [sw, sh] = ui.size;
        ui.fill([0.0, 0.0, sw, sh], rgba(0x08_1210, 0.72));
        let (title, text, note) = match &w.taken {
            None => (action(w.id).title.to_owned(), "Нажмите клавишу".to_owned(), w.note.clone()),
            Some((key, _)) => {
                let Some(other) = binds.owner(w.id, key) else { return };
                let mine = binds.keys(w.id)[w.slot].clone();
                let left = binds.keys(other.id).iter().flatten().map(|k| if k == key { mine.clone() } else { Some(k.clone()) });
                let left: Vec<String> = left.flatten().map(|k| format!("«{}»", key_label(&k, false))).collect();
                let rest = if left.is_empty() {
                    format!("«{}» останется без клавиши.", other.title)
                } else {
                    format!("«{}» будет на {}.", other.title, left.join(" и "))
                };
                let text = format!("«{}» — это «{}». Поменять местами?", key_label(key, false), other.title);
                ("Клавиша занята".to_owned(), text, rest)
            }
        };
        let clear = w.taken.is_none() && binds.keys(w.id)[w.slot].is_some();
        let taken = w.taken.is_some();
        let mut act = 0;
        let mut place = None;
        let name = if taken { "занята" } else { "клавиша" };
        panel(ui, name, false, false, |f| {
            let middle = |f: &mut Form, text: &str, font: crate::ui::Font| {
                let h = f.ui.measure(text, &font, Some(f.w))[1];
                let at = f.place(h);
                // Каждая строка — по середине
                f.ui.paragraph(at, text, &font);
            };
            middle(f, &title, font(15.0, 800, CREAM, BLACK));
            middle(f, &text, font(21.0, 800, forms::TITLE, &[]));
            middle(f, &note, crate::ui::Font { line: 1.4, ..font(13.0, 400, forms::SAND, BLACK) });
            if clear {
                place = Some([f.x, f.y, f.w, BUTTON.height]);
                if f.button("Убрать клавишу") {
                    act = 1;
                }
            }
            if taken {
                act = f.row(&[("поменять", "Поменять местами", BUTTON), ("отмена", "Отмена", BUTTON)]).map_or(act, |n| n + 2);
            }
        });
        let (id, slot) = (w.id, w.slot);
        self.clear_area = place;
        match act {
            1 => {
                binds.clear(id, slot);
                self.changed = true;
                self.wait = None;
            }
            2 => {
                if let Some((key, rest)) = self.wait.take().and_then(|w| w.taken) {
                    self.assign(id, slot, &key, rest, binds);
                }
            }
            3 => self.wait = None,
            _ => {}
        }
    }

    fn bench(&mut self, ui: &mut Ui, desk: &mut Desk) {
        let copy = self.copy_label(ui.now);
        let fps = desk.memory.settings.fps;
        let mut back = false;
        panel(ui, "проверка", false, false, |f| {
            f.h2("Проверка FPS");
            let at = f.place(52.0);
            f.ui.label(at, &format!("{}", self.result.fps.round()), &font(52.0, 700, CREAM, &[]), To::Middle);
            f.y -= 10.0;
            let at = f.place(21.0);
            f.ui.label(at, "кадров в секунду в среднем", &font(16.0, 400, CREAM, &[]), To::Middle);
            let line = font(16.0, 400, CREAM, &[]);
            for (name, value) in &self.result.rows {
                let at = f.place(21.0);
                f.ui.label(at, name, &line, To::Left);
                f.ui.label(at, value, &line, To::Right);
                f.y -= 4.0;
            }
            f.y += 4.0;
            f.strong(&self.result.verdict);
            if fps > 0 {
                f.note(&format!("Проверка шла без лимита. В игре сейчас стоит лимит {fps} FPS."));
            }
            if f.button_as("лог", copy, &BUTTON) {
                self.orders.push(Order::CopyLog);
            }
            if f.button("Проверить ещё раз") {
                self.orders.push(Order::Bench);
            }
            back |= f.button("Назад");
        });
        if back {
            self.back();
        }
    }

    fn status_page(&mut self, ui: &mut Ui) {
        let copy = self.copy_label(ui.now);
        let mut back = false;
        let s = &self.status;
        let orders = &mut self.orders;
        panel(ui, "состояние", false, false, |f| {
            const DEEP: &[Shadow] = &[(2.0, 2.0, rgb(0), 0.0)];
            let big = crate::ui::Font { line: 1.4, ..font(18.0, 400, CREAM, DEEP) };
            let h = f.ui.measure(&s.text, &big, Some(f.w))[1];
            let at = f.place(h);
            f.ui.paragraph(at, &s.text, &big);
            f.space(6.0);
            if let Some(p) = s.progress {
                let [x, y, w, _] = f.place(14.0);
                f.ui.rect([x, y, w, 14.0], &Look::fill(rgb(0x22_2222)).edge(2.0, rgb(0)));
                f.ui.fill([x + 2.0, y + 2.0, (w - 4.0) * p.clamp(0.0, 1.0) as f32, 10.0], rgb(0x6e_c04a));
            }
            if let Some(name) = s.retry
                && f.button_as("повтор", name, &BUTTON)
            {
                orders.push(Order::Retry);
            }
            if s.log && f.button_as("лог", copy, &BUTTON) {
                orders.push(Order::CopyLog);
            }
            back |= f.button_as("назад", if s.retry.is_some() { "В меню" } else { "Назад" }, &BUTTON);
        });
        if back {
            self.back();
        }
    }

    fn pause(&mut self, ui: &mut Ui, desk: &mut Desk) {
        let Some(g) = &desk.game else { return };
        let mut settings = false;
        let orders = &mut self.orders;
        panel(ui, "пауза", false, true, |f| {
            f.h2("Пауза");
            if f.button("Продолжить") {
                orders.push(Order::Resume);
            }
            settings |= f.button("Настройки");
            if g.host || g.local {
                let at = g.difficulty as usize;
                if let Some(n) = f.select("сложность мира", "Сложность мира", "", &LEVELS, at) {
                    orders.push(Order::Difficulty(Difficulty::ALL[n]));
                }
            }
            if g.can_open && f.button("Открыть для сети") {
                orders.push(Order::OpenLan);
            }
            f.note(&self.lan_note);
            if !g.local && !g.players.is_empty() {
                let look = Look::fill(rgba(0x17_2a23, 0.92)).edge(2.0, rgb(0x14_231e));
                f.boxed("игроки", [8.0, 8.0], &look, |f| {
                    let line = font(14.0, 400, CREAM, BLACK);
                    for p in &g.players {
                        let h = if g.host { 37.0 } else { 26.0 };
                        let [x, y, w, _] = f.place(h);
                        f.ui.fill([x, y, w, 1.0], rgba(0xea_deb9, 0.15));
                        let room = if g.host { w - 110.0 } else { w };
                        f.ui.label([x, y + 4.0, room, h - 7.0], &format!("{} · {} мс", p.nick, p.ping), &line, To::Left);
                        let kick = Button { height: 30.0, size: 13.0, flat: true, ..BUTTON };
                        if g.host
                            && forms::button(f.ui, id(("выгнать", p.id)), [x + w - 86.0, y + 4.0, 86.0, 30.0], "Выгнать", &kick)
                        {
                            orders.push(Order::Kick(p.nick.clone()));
                        }
                    }
                });
            }
            if f.button("Выйти в меню") {
                orders.push(Order::Leave);
            }
        });
        if settings {
            self.from_game();
        }
    }
}

fn world_row(f: &mut Form, area: [f32; 4], chosen: bool, bright: bool, name: &str, about: &str) {
    let b = Button { on: true, ..BUTTON };
    let ui = &mut *f.ui;
    let [x, y, w, h] = area;
    if chosen {
        ui.outline(area, 2.0, forms::GOLD, 0.0);
        ui.rect(area, &Look::fill(rgba(0xef_c77b, 0.2)).edge(2.0, rgb(0x17_2b25)));
        ui.bevel([x + 2.0, y + 2.0, w - 4.0, h - 4.0], ([2.0, 2.0], rgba(0xee_e0aa, 0.36)), ([2.0, 3.0], rgba(0x1a_2d22, 0.65)));
    } else {
        ui.fill([x, y + 2.0, w, h], rgba(0x0a_1714, 0.45));
        if bright {
            ui.outline(area, 2.0, forms::GOLD, 0.0);
        }
        let (from, to) = if bright { (0x82_965d, 0x5a_754c) } else { (0x66_875d, 0x46_6447) };
        ui.rect(area, &Look::shade(rgb(from), rgb(to)).edge(2.0, rgb(0x17_2b25)));
        ui.bevel([x + 2.0, y + 2.0, w - 4.0, h - 4.0], ([2.0, 2.0], rgba(0xee_e0aa, 0.36)), ([2.0, 3.0], rgba(0x1a_2d22, 0.65)));
    }
    ui.label([x + 14.0, y + 9.0, w - 28.0, 22.0], name, &font(16.0, 700, b.color, PRESSED), To::Left);
    ui.fade(0.75);
    ui.label([x + 14.0, y + 33.0, w - 28.0, 16.0], about, &font(12.0, 700, b.color, PRESSED), To::Left);
    ui.unfade();
}

type Ask = Option<(&'static str, usize)>;

fn bind_row(f: &mut Form, binds: &Binds, name: &'static str, title: &str, ask: &mut Ask, undo: &mut Option<&'static str>) {
    let line = crate::ui::Font { line: 1.25, ..font(14.0, 400, forms::SAND, &[]) };
    let room = f.w - 8.0 - 132.0 - 104.0 - 30.0 - 18.0;
    let tall = f.ui.measure(title, &line, Some(room))[1].max(32.0);
    let area = f.place(tall + 4.0);
    let [x, y, w, h] = area;
    let ui = &mut *f.ui;
    let whole = ui.touch(id(("строка", name)), area, false);
    if ui.over(area) {
        ui.fill(area, rgba(0xef_c77b, 0.14));
    }
    let th = ui.measure(title, &line, Some(room))[1];
    ui.block([x + 4.0, y + (h - th) / 2.0], title, &line, room);
    let changed = binds.changed(name);
    let top = y + (h - 32.0) / 2.0;
    let left = x + w - 4.0 - 30.0 - 6.0 - 104.0 - 6.0 - 132.0;
    let mut hit = whole.click.then_some(0);
    for (slot, at, side, size) in [(0, left, 132.0, 14.0), (1, left + 138.0, 104.0, 13.0)] {
        let area = [at, top, side, 32.0];
        let key = binds.keys(name)[slot].as_ref();
        let label = match key {
            Some(k) => key_label(k, false),
            None if slot == 1 => "—".into(),
            None => binds.label(name, false),
        };
        let me = id(("клавиша", name, slot));
        if slot == 1 {
            ui.fade(0.85);
        }
        if key.is_none() {
            let t = ui.touch(me, area, true);
            ui.rect(area, &Look::fill(rgba(0x12_231f, 0.6)).edge(2.0, rgb(0x17_2b25)));
            ui.inset([at + 2.0, top + 2.0, side - 4.0, 28.0], 1.0, rgba(0xee_e0aa, 0.22), 0.0);
            if t.hover || t.focus {
                ui.outline(area, 2.0, forms::GOLD, 0.0);
            }
            ui.label([at + 6.0, top, side - 12.0, 32.0], &label, &font(size, 600, rgb(0xcf_d3b9), PRESSED), To::Middle);
            if t.click {
                hit = Some(slot);
            }
        } else {
            let color = if changed { rgb(0xff_df8f) } else { BUTTON.color };
            if forms::button(ui, me, area, &label, &Button { height: 32.0, size, color, ..BUTTON }) {
                hit = Some(slot);
            }
            if changed {
                ui.inset([at + 2.0, top + 2.0, side - 4.0, 28.0], 2.0, forms::GOLD, 0.0);
            }
        }
        if slot == 1 {
            ui.unfade();
        }
    }
    if changed && forms::button(ui, id(("вернуть", name)), [x + w - 34.0, top, 30.0, 32.0], "↺", &Button { size: 17.0, ..BUTTON })
    {
        *undo = Some(name);
        return;
    }
    if let Some(slot) = hit {
        *ask = Some((name, slot));
    }
}

/// Тихий закат над ступенчатым лесом
fn background(ui: &mut Ui) {
    let [w, h] = ui.size;
    // Небо: три перелива и резкая граница у земли
    for (a, b, from, to) in [
        (0.0, 0.42, 0x79_999a, 0xb4_a895),
        (0.42, 0.59, 0xb4_a895, 0xd7_a46e),
        (0.59, 0.6, 0xd7_a46e, 0x6f_8865),
        (0.6, 1.0, 0x6f_8865, 0x38_5347),
    ] {
        ui.fill_between(h * a, h * b, rgb(from), rgb(to));
    }
    let (x, y) = (w * 0.76, h * 0.25);
    ui.circle([x - 38.5, y - 38.5, 77.0, 77.0], &Look::fill(rgba(0xff_e0a2, 0.2)).round(38.5));
    ui.circle([x - 22.5, y - 22.5, 45.0, 45.0], &Look::fill(rgba(0xff_e0a2, 0.94)).round(22.5));
    ui.fill_between(0.0, h * 0.42, rgba(0x11_2124, 0.08), rgba(0x13_211f, 0.1));
    ui.fill_between(h * 0.42, h, rgba(0x13_211f, 0.1), rgba(0x0c_1816, 0.72));
    ui.steps(&FOREST, 0.5, &Look::fill(rgba(0x46_634f, 0.82)));
    ui.steps(&NEAR_FOREST, 0.73, &Look::shade(rgba(0x30_4a3b, 0.78), rgba(0x20_3a32, 0.78)));
}
