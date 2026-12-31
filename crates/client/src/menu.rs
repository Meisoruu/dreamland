//! Меню: все экраны до мира и поверх него. Сам ничего не запускает — отдаёт просьбы ([`Order`]), их выполняет `shell`.

use std::collections::HashMap;
use std::path::PathBuf;

use chrono::{DateTime, Datelike, Local, TimeZone, Timelike};
use dreamland_core::mobs::enemies::Difficulty;
use dreamland_core::protocol::from_server::Online;
use dreamland_core::protocol::{Address, clean_nick, is_lan_host, parse_address};
use dreamland_server::net::lan;
use dreamland_server::worlds::{self, WorldInfo};

use crate::binds::{Binds, GROUPS, Press, action, is_modifier, key_label, refusal};
use crate::board::TURN;
use crate::field::Field;
use crate::forms::{self, BUTTON, Button, CREAM, Form, panel};
use crate::front::{Choice, Front};
use crate::settings::{APIS, CLOUDS, FPS, GRAPHICS, MINIMAP, Memory};
use crate::ui::{Kept, Key, Look, Roam, Shadow, To, Ui, font, id, rgb, rgba};

mod pause;
mod saves;
#[cfg(test)]
mod tests;

const BLACK: &[Shadow] = &[(1.0, 1.0, rgb(0), 0.0)];
const PRESSED: &[Shadow] = &[(1.0, 2.0, rgb(0x10_180b), 0.0)];
const LEVELS: [&str; 4] = ["Мирная", "Лёгкая", "Нормальная", "Сложная"];
/// Панель выезжает и уезжает, с
const SLIDE_IN: f64 = 0.36;
const SLIDE_OUT: f64 = 0.26;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum Page {
    #[default]
    Main,
    Profile,
    Quit,
    Worlds,
    NewWorld,
    Connect,
    Settings,
    Controls,
    Bench,
    Status,
    Pause,
    /// Управление своим сервером
    Host,
    /// Вопрос с отменой
    Ask,
}

/// На чём лежит экран
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Under {
    /// Панель выезжает сбоку от главного меню
    Menu,
    /// Список миров на размытом фоне; главное меню скрыто
    Worlds,
    /// Посреди окна на обычном фоне; главное меню скрыто
    Front,
    /// Поверх мира
    Game,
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
    CloseLan,
    Kick(String),
    Difficulty(Difficulty),
    Copy(String),
}

/// Свой мир открыт для сети
#[derive(Clone, Debug, Default)]
pub struct Lan {
    pub port: u16,
    pub addresses: Vec<lan::Address>,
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
    pub world: &'a str,
    pub creative: bool,
    /// Мир свой, а не друга
    pub mine: bool,
    pub lan: Option<&'a Lan>,
    /// Все, кроме себя
    pub players: Vec<&'a Online>,
    pub difficulty: Difficulty,
    /// Какое качество выбрало «Авто»
    pub graphics: String,
}

pub struct Desk<'a> {
    pub memory: &'a mut Memory,
    pub binds: &'a mut Binds,
    pub game: Option<Game<'a>>,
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
    pub front: Front,
    /// Когда выехала панель и какая ещё уезжает
    opened: f64,
    leaving: Option<(Page, f64)>,
    /// Кадр, в котором меню рисовали последний раз
    seen: u64,
    /// Панель поехала: с какой громкостью подуть ветру
    pub breeze: Option<f64>,
    /// Насколько главное меню спрятано и размыт фон, 0…1
    hidden: f32,
    soft: f32,
    /// Когда затемнился мир под паузой
    dimmed: f64,
    /// Что было выбрано на экранах, с которых ушли глубже
    kept: HashMap<Page, Kept>,
    /// Возвращаемся на прежний экран, а не открываем новый
    returning: bool,
    worlds: Vec<WorldInfo>,
    selected: Option<String>,
    /// Открыто меню «…»: чьё и только ли что
    more: Option<(String, bool)>,
    previews: saves::Previews,
    question: Option<pause::Question>,
    error: String,
    renaming: Option<String>,
    name: Field,
    seed: Field,
    level: usize,
    creative: bool,
    address: Field,
    join_port: Field,
    /// Мир открывается для сети, и чем это кончилось
    opening: bool,
    lan_trouble: String,
    /// Какой адрес скопирован и до какого времени об этом сказано
    copied_address: Option<(String, f64)>,
    pub status: Status,
    pub result: Result,
    /// Настройки открыты из паузы
    from_pause: bool,
    wait: Option<Wait>,
    clear_area: Option<[f32; 4]>,
    /// Ответ на «Скопировать лог» и до какого времени он виден
    copied: Option<(bool, f64)>,
    /// Настройки изменились — записать
    pub changed: bool,
    shown: Page,
    orders: Vec<Order>,
}

fn size_text(b: u64) -> String {
    if b >= 1 << 20 {
        format!("{:.1} МБ", b as f64 / 1_048_576.0)
    } else {
        format!("{} КБ", ((b as f64 / 1024.0).round() as u64).max(1))
    }
}

impl Menu {
    pub fn new(root: PathBuf, nick: &str) -> Self {
        Self {
            page: Page::Main,
            root,
            nick: Field::new(nick, 16),
            front: Front::default(),
            opened: 0.0,
            leaving: None,
            seen: 0,
            breeze: None,
            hidden: 0.0,
            soft: 0.0,
            dimmed: 0.0,
            kept: HashMap::new(),
            returning: false,
            worlds: Vec::new(),
            selected: None,
            more: None,
            previews: saves::Previews::default(),
            question: None,
            error: String::new(),
            renaming: None,
            name: Field::new("", worlds::NAME_MAX),
            seed: Field::new("", 40),
            level: 2,
            creative: false,
            address: Field::new("", 80),
            join_port: Field::new("25565", 5),
            opening: false,
            lan_trouble: String::new(),
            copied_address: None,
            status: Status::default(),
            result: Result::default(),
            from_pause: false,
            wait: None,
            clear_area: None,
            copied: None,
            changed: false,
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

    /// Список миров; выбран `keep`, а без него — самый недавний
    pub fn show_worlds(&mut self, keep: Option<String>) {
        self.error.clear();
        self.more = None;
        self.worlds = worlds::list(&self.root);
        let known = keep.filter(|k| self.worlds.iter().any(|w| w.id == *k));
        self.selected = known.or_else(|| self.worlds.first().map(|w| w.id.clone()));
        self.show(Page::Worlds);
    }

    fn show_new(&mut self, rename: Option<String>) {
        let old = rename.as_ref().and_then(|id| self.worlds.iter().find(|w| w.id == *id)).map(|w| w.name.clone());
        self.renaming = rename;
        self.name.set(&old.unwrap_or_else(|| self.free_name()));
        self.name.select_all();
        self.seed.set("");
        (self.level, self.creative) = (2, false);
        self.error.clear();
        self.show(Page::NewWorld);
    }

    /// «Мир 5»: такого названия в списке ещё нет
    fn free_name(&self) -> String {
        let names = (self.worlds.len() + 1..).map(|n| format!("Мир {n}"));
        names.into_iter().find(|n| self.worlds.iter().all(|w| w.name != *n)).unwrap_or_default()
    }

    fn submit_new(&mut self) {
        let name = worlds::clean_name(self.name.text());
        if name.is_empty() {
            self.error = "Введи название.".into();
            return;
        }
        if let Some(id) = self.renaming.clone() {
            match worlds::rename(&self.root, &id, &name) {
                Ok(_) => {
                    self.show_worlds(Some(id));
                    self.returning = true;
                }
                Err(e) => self.error = e.to_string(),
            }
            return;
        }
        match worlds::create(&self.root, &name, self.creative, Difficulty::ALL[self.level], self.seed.text()) {
            Ok(w) => {
                self.selected = Some(w.id.clone());
                self.orders.push(Order::Play { world: w.id, name: w.name, fresh: true });
            }
            Err(e) => self.error = format!("Мир не создан: {e}"),
        }
    }

    /// Мир удалён — выбран его сосед по списку
    fn delete(&mut self, id: &str) {
        let at = self.worlds.iter().position(|w| w.id == id).unwrap_or(0);
        let near = self.worlds.get(at + 1).or(at.checked_sub(1).and_then(|i| self.worlds.get(i))).map(|w| w.id.clone());
        match worlds::delete(&self.root, id) {
            Ok(()) => self.show_worlds(near),
            Err(e) => {
                self.show_worlds(Some(id.to_owned()));
                self.error = format!("Мир не удалён: {e}");
            }
        }
        self.returning = true;
    }

    /// Мир записался, а с ним и его картинка: список перечитать, если он на экране
    pub fn worlds_changed(&mut self) {
        if self.under(self.page) == Under::Worlds {
            self.worlds = worlds::list(&self.root);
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
                self.error =
                    "Это адрес из интернета. Нужен адрес друга в локальной сети или в Radmin VPN, он начинается с 26.".into();
            }
            Ok(a) => {
                self.error.clear();
                self.orders.push(Order::Connect(a));
            }
        }
    }

    /// Форма подключения; введённое раньше остаётся
    pub fn show_connect(&mut self) {
        self.error.clear();
        self.show(Page::Connect);
    }

    /// Подключиться не вышло: причина — прямо в форме
    pub fn connect_failed(&mut self, why: &str) {
        self.show(Page::Connect);
        self.error = why.to_owned();
    }

    /// Настройки прямо из игры; «Назад» ведёт на паузу
    pub fn from_game(&mut self) {
        self.from_pause = true;
        self.show(Page::Settings);
    }

    /// Назад: Esc и кнопка
    fn back(&mut self) {
        self.returning = true;
        self.error.clear();
        match self.page {
            Page::Main | Page::Pause => {}
            Page::NewWorld => self.show(Page::Worlds),
            Page::Controls => self.show(Page::Settings),
            Page::Host => self.show(Page::Pause),
            Page::Settings if self.from_pause => self.show(Page::Pause),
            Page::Ask => self.show(self.question.as_ref().map_or(Page::Main, |q| q.back)),
            Page::Status => {
                self.orders.push(Order::Cancel);
                match self.status.back {
                    Page::Worlds => self.show_worlds(self.selected.clone()),
                    page => self.show(page),
                }
            }
            _ => self.show(Page::Main),
        }
    }

    /// На чём лежит экран
    fn under(&self, page: Page) -> Under {
        match page {
            Page::Pause | Page::Host => Under::Game,
            Page::Settings | Page::Controls if self.from_pause => Under::Game,
            Page::Worlds | Page::NewWorld => Under::Worlds,
            Page::Connect => Under::Front,
            Page::Ask => self.question.as_ref().map_or(Under::Menu, |q| self.under(q.back)),
            Page::Status => match self.status.back {
                Page::Status => Under::Menu,
                back => self.under(back),
            },
            _ => Under::Menu,
        }
    }

    /// Откуда запускают мир: туда и вернёт «Назад»
    pub fn origin(&self) -> Page {
        match self.page {
            Page::Status => self.status.back,
            page if self.under(page) == Under::Worlds => Page::Worlds,
            _ => Page::Main,
        }
    }

    /// Открыто поверх мира: под экраном видна игра
    pub fn over_game(&self) -> bool {
        self.under(self.page) == Under::Game
    }

    /// Насколько размыт мир под паузой, 0…1
    pub fn haze(&self, now: f64) -> f32 {
        if self.over_game() { ((now - self.dimmed) / TURN).clamp(0.0, 1.0) as f32 } else { 0.0 }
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

    /// Экран сменился. Прежний уходит на глазах только в главное меню, иначе его место сразу занимает новый; выбор и
    /// прокрутка прежнего помнятся, пока на него можно вернуться
    fn turn_page(&mut self, ui: &mut Ui) {
        let again = ui.frame != self.seen + 1;
        self.seen = ui.frame;
        let returning = std::mem::take(&mut self.returning);
        let was = std::mem::replace(&mut self.shown, self.page);
        if was == self.page && !again {
            return;
        }
        self.leaving = None;
        if again {
            self.kept.clear();
            (self.hidden, self.soft) = (0.0, 0.0);
            self.dimmed = ui.now;
        } else if !returning {
            self.kept.insert(was, ui.keep());
        }
        if self.page != Page::Worlds {
            self.more = None;
        }
        let kept = self.kept.remove(&self.page).filter(|_| returning);
        if self.under(self.page) != Under::Worlds {
            self.previews.rest();
        }
        if self.page == Page::Main {
            if was == Page::Main {
                return;
            }
            ui.calm();
            ui.focus = kept.and_then(|k| k.focus);
            self.leaving = Some((was, ui.now));
            if self.under(was) == Under::Menu {
                self.breeze = Some(0.5);
            }
            return;
        }
        ui.fresh();
        self.opened = ui.now;
        if self.under(self.page) == Under::Menu {
            self.breeze = Some(0.85);
        }
        // Под окошком виден тот же кусок списка миров
        let below = self.kept.get(&Page::Worlds).filter(|_| self.under(self.page) == Under::Worlds);
        if let Some(k) = kept.as_ref().or(below) {
            ui.recall(k);
        }
        ui.focus = match self.page {
            Page::NewWorld => Some(id("название")),
            Page::Connect => Some(id("адрес")),
            Page::Profile => Some(id("ник")),
            Page::Ask => Some(id("отмена")),
            // Мир могли переименовать или удалить: выбран тот, что подсвечен
            Page::Worlds => Some(self.first_stop()),
            Page::Pause if kept.is_none() => Some(id("продолжить")),
            Page::Host if kept.is_none() => Some(id("назад")),
            _ => kept.and_then(|k| k.focus),
        };
        if self.page == Page::Worlds {
            self.reveal(ui, self.chosen());
        }
    }

    /// Нарисовать и выслушать. Меню закрывает всё окно, кроме паузы
    pub fn draw(&mut self, ui: &mut Ui, desk: &mut Desk) -> Vec<Order> {
        self.turn_page(ui);
        let page = self.page;
        let under = self.under(page);
        let [w, h] = ui.size;
        if under == Under::Game {
            // Мир под паузой размыт, а поверх него — ровное затемнение
            ui.fill([0.0, 0.0, w, h], rgba(0x04_130e, 0.6 * self.haze(ui.now)));
        } else {
            let step = ui.dt as f32 / TURN as f32;
            let go = |v: f32, on: bool| (v + if on { step } else { -step }).clamp(0.0, 1.0);
            self.hidden = go(self.hidden, matches!(under, Under::Worlds | Under::Front));
            self.soft = go(self.soft, under == Under::Worlds);
            self.front.background(ui, &desk.memory.settings, self.soft);
            if self.hidden < 1.0 {
                ui.fade(1.0 - self.hidden);
                self.main(ui, desk);
                ui.unfade();
            }
        }
        if let Some((old, since)) = self.leaving {
            let slides = self.under(old) == Under::Menu;
            let t = ((ui.now - since) / if slides { SLIDE_OUT } else { TURN }) as f32;
            if t >= 1.0 {
                self.leaving = None;
                ui.forget_sizes();
            } else if slides {
                ui.aside = Some((curve([0.42, 0.0, 1.0, 1.0], t), 1.0 - t));
                ui.mute(|ui| self.show_page(old, ui, desk));
            } else {
                ui.fade(1.0 - t);
                ui.mute(|ui| self.show_page(old, ui, desk));
                ui.unfade();
            }
        }
        if page != Page::Main {
            let t = ui.now - self.opened;
            ui.roam(Roam::Arrows);
            if under == Under::Menu {
                ui.aside = Some((1.0 - curve([0.2, 0.8, 0.2, 1.0], (t / SLIDE_IN) as f32), (t / 0.22).min(1.0) as f32));
                self.show_page(page, ui, desk);
            } else {
                ui.aside = None;
                if under == Under::Worlds && !matches!(page, Page::Worlds | Page::Status) {
                    // Окошко поверх списка миров
                    self.worlds(ui, false);
                    ui.fill([0.0, 0.0, w, h], rgba(0x04_130e, 0.55 * (t / TURN).min(1.0) as f32));
                }
                ui.fade((t / TURN).min(1.0) as f32);
                self.show_page(page, ui, desk);
                ui.unfade();
            }
        }
        ui.aside = None;
        if self.wait.is_some() {
            self.key_dialog(ui, desk.binds);
        } else if self.page == page && page != Page::Main && !ui.list_shown() {
            let escape = ui.events.keys.contains(&Key::Escape);
            // Щелчок мимо боковой панели и настроек закрывает их; новые экраны и загрузку случайный щелчок не прервёт
            let light = matches!(page, Page::Settings | Page::Controls | Page::Profile | Page::Quit | Page::Bench);
            let aside = light && ui.pressed() && !ui.over(ui.panel);
            if escape && page == Page::Pause {
                self.orders.push(Order::Resume);
            } else if escape || aside {
                self.back();
            }
        }
        std::mem::take(&mut self.orders)
    }

    fn show_page(&mut self, page: Page, ui: &mut Ui, desk: &mut Desk) {
        match page {
            Page::Main => {}
            Page::Profile => self.profile(ui, desk),
            Page::Quit => self.quit(ui),
            Page::Worlds => self.worlds(ui, self.page == Page::Worlds),
            Page::NewWorld => self.new_world(ui),
            Page::Connect => self.connect_page(ui, desk),
            Page::Settings => self.settings(ui, desk),
            Page::Controls => self.controls(ui, desk),
            Page::Bench => self.bench(ui, desk),
            Page::Status => self.status_page(ui),
            Page::Pause => self.pause(ui, desk),
            Page::Host => self.host_page(ui, desk),
            Page::Ask => self.ask_page(ui),
        }
    }

    /// Главное меню; под открытой панелью оно видно, но не нажимается
    fn main(&mut self, ui: &mut Ui, desk: &mut Desk) {
        let nick = &desk.memory.settings.nick;
        if self.page != Page::Main {
            let aside = self.under(self.page) == Under::Menu;
            ui.mute(|ui| self.front.menu(ui, nick, aside));
            return;
        }
        if self.nick.text() != nick {
            self.nick.set(nick); // ник поменяли и не сохранили
        }
        let Some(choice) = self.front.menu(ui, nick, false) else { return };
        match choice {
            // Последний мир, в котором играли; миров нет — покажем, где создать
            Choice::Continue => {
                self.worlds = worlds::list(&self.root);
                match self.worlds.first() {
                    Some(w) => self.orders.push(Order::Play { world: w.id.clone(), name: w.name.clone(), fresh: false }),
                    None => self.show_worlds(None),
                }
            }
            Choice::Single => self.show_worlds(None),
            Choice::Network => self.show_connect(),
            Choice::Settings => {
                self.from_pause = false;
                self.show(Page::Settings);
            }
            Choice::Quit => self.show(Page::Quit),
            Choice::Profile => {
                self.nick.select_all();
                self.show(Page::Profile);
            }
        }
    }

    fn profile(&mut self, ui: &mut Ui, desk: &mut Desk) {
        let (mut save, mut back) = (false, false);
        panel(ui, "профиль", false, |f| {
            f.h2("Профиль");
            save |= f.input("ник", "Ник", &mut self.nick, "Игрок");
            save |= f.button("Сохранить");
            back |= f.button("Назад");
        });
        if save {
            let nick = clean_nick(self.nick.text());
            if !nick.is_empty() && desk.memory.settings.nick != nick {
                desk.memory.settings.nick = nick;
                self.changed = true;
            }
        }
        if save || back {
            self.back();
        }
    }

    fn quit(&mut self, ui: &mut Ui) {
        let mut act = 0;
        panel(ui, "выход", false, |f| {
            f.h2("Выход");
            f.note("Выйти из игры?");
            if f.button("Выйти") {
                act = 1;
            }
            if f.button("Назад") {
                act = 2;
            }
        });
        match act {
            1 => self.orders.push(Order::Quit),
            2 => self.back(),
            _ => {}
        }
    }

    fn settings(&mut self, ui: &mut Ui, desk: &mut Desk) {
        let s = &mut desk.memory.settings;
        let was = s.clone();
        let mut act = 0;
        let single = desk.game.as_ref().is_some_and(|g| g.mine);
        let now = desk.game.as_ref().filter(|_| s.graphics == "auto").map_or(String::new(), |g| format!("сейчас {}", g.graphics));
        let in_game = desk.game.is_some();
        let percent = |v: f64| format!("{}%", (v * 100.0).round());
        let find = |list: &[&str], v: &str| list.iter().position(|x| *x == v).unwrap_or(0);
        panel(ui, "настройки", false, |f| {
            f.h2("Настройки");
            if !in_game {
                f.h3("Меню");
                if let Some(n) = f.select("фон", "Фон", "", &["Закат", "Река", "Цветочный берег"], s.backdrop)
                {
                    s.backdrop = n;
                }
                if let Some(v) = f.slider("размытие", "Размытие", &format!("{} px", s.blur), (0.0, 10.0, 0.5), s.blur)
                {
                    s.blur = v;
                }
                if let Some(v) = f.slider("движение", "Движение фона", &format!("{} %", s.drift), (0.0, 5.0, 0.5), s.drift)
                {
                    s.drift = v;
                }
            }
            f.h3("Звук");
            for (name, title, v) in [
                ("громкость", "Общая громкость", &mut s.volume),
                ("музыка", "Музыка", &mut s.music),
                ("блоки", "Блоки", &mut s.blocks),
                ("окружение", "Окружение", &mut s.ambient),
                ("игроки", "Игроки", &mut s.players),
            ] {
                let loud = if *v > 0.0 { percent(*v) } else { "без звука".into() };
                if let Some(to) = f.slider(name, title, &loud, (0.0, 1.0, 0.05), *v) {
                    *v = to;
                }
            }
            f.h3("Игра");
            let far = format!("{} чанков ({} блоков)", s.radius, s.radius * 16);
            if let Some(v) = f.slider("дальность", "Дальность прорисовки", &far, (3.0, 12.0, 1.0), s.radius.into())
            {
                s.radius = v as i32;
            }
            if let Some(v) = f.slider("мышь", "Чувствительность мыши", &percent(s.sensitivity), (0.2, 3.0, 0.05), s.sensitivity)
            {
                s.sensitivity = v;
            }
            let rows = ["Авто (по замеру)", "Низкая", "Средняя", "Высокая"];
            if let Some(n) = f.select("графика", "Графика", &now, &rows, find(&GRAPHICS, s.graphics)) {
                s.graphics = GRAPHICS[n];
            }
            let size = format!("{}%", s.scale);
            if let Some(v) = f.slider("размер", "Чёткость мира", &size, (50.0, 100.0, 5.0), s.scale.into()) {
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
            const RAIN: [f64; 3] = [1.0, 0.4, 0.0];
            let at = RAIN.iter().position(|r| *r == s.rain).unwrap_or(0);
            if let Some(n) = f.select("осадки", "Осадки", "", &["Обычные", "Экономные", "Без частиц"], at)
            {
                s.rain = RAIN[n];
            }
            if single && f.check("фокус", "Пауза при потере фокуса окна", s.pause_on_focus) {
                s.pause_on_focus = !s.pause_on_focus;
            }
            let speed = format!("{}%", s.speed_effect);
            if let Some(v) = f.slider("скорость", "Эффект скорости", &speed, (0.0, 100.0, 1.0), s.speed_effect.into())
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
            if let Some(n) = f.select("видеокарта", "Видеокарта", "после перезапуска игры", &rows, at)
            {
                s.card = n.checked_sub(1).map(|i| desk.cards[i].1);
            }
            // В Linux выбирать не из чего: там только Vulkan
            let rows = ["Авто", "Vulkan", "DirectX 12"];
            if cfg!(windows)
                && let Some(n) = f.select("интерфейс", "Рисовать через", "после перезапуска игры", &rows, find(&APIS, s.api))
            {
                s.api = APIS[n];
            }
            f.note("Если игра тормозит, уменьшите дальность прорисовки.");
            if f.button("Управление") {
                act = 1;
            }
            if !in_game && f.button("Проверить FPS") {
                act = 3;
            }
            if f.button("Назад") {
                act = 2;
            }
        });
        self.changed |= *s != was;
        match act {
            1 => self.show(Page::Controls),
            2 => self.back(),
            3 => self.orders.push(Order::Bench),
            _ => {}
        }
    }

    fn controls(&mut self, ui: &mut Ui, desk: &mut Desk) {
        let binds = &mut *desk.binds;
        let (mut ask, mut undo, mut act) = (None, None, 0);
        panel(ui, "управление", true, |f| {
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
            if f.button("Назад") {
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
        panel(ui, name, false, |f| {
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
        panel(ui, "проверка", false, |f| {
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
        panel(ui, "состояние", false, |f| {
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
            let edge = if t.hover || t.focus { forms::GOLD } else { rgba(0x82_976a, 0.5) };
            ui.rect(area, &Look::fill(rgba(0x0d_241d, 0.6)).edge(2.0, edge).round(5.0));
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
                ui.inset(area, 2.0, forms::GOLD, 5.0);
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

/// Кривая хода из CSS: `cubic-bezier(x1, y1, x2, y2)`
fn curve([x1, y1, x2, y2]: [f32; 4], t: f32) -> f32 {
    let at = |a: f32, b: f32, k: f32| 3.0 * a * k * (1.0 - k).powi(2) + 3.0 * b * k * k * (1.0 - k) + k * k * k;
    let (mut lo, mut hi) = (0.0, 1.0);
    for _ in 0..20 {
        let k = (lo + hi) / 2.0;
        if at(x1, x2, k) < t { lo = k } else { hi = k }
    }
    if t >= 1.0 { 1.0 } else { at(y1, y2, lo) }
}
