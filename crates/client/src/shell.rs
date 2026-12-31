//! Игра целиком, но без окна и видеокарты: меню, запуск и закрытие мира, подключение, экран игры. Окно передаёт сюда
//! клавиши и мышь, забирает картинку интерфейса и сцену.

use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::thread::{self, JoinHandle};

use dreamland_art::shelf::Picture;
use dreamland_art::{models, preview};
use dreamland_core::base64;
use dreamland_core::protocol::Address;
use dreamland_core::protocol::from_server::{FromServer, Welcome};
use dreamland_server::game::Options;
use dreamland_server::host::{Notice, Open, Server, Setup as ServerSetup};
use dreamland_server::net::lan;
use dreamland_server::safe_file::{self, SafeFile};
use dreamland_server::worlds;

use crate::bench::{self, Check, verdict};
use crate::binds::{Binds, Place, Press, types_text};
use crate::debug;
use crate::field::Edit;
use crate::graphics::Graphics;
use crate::hud::{Act, Hud};
use crate::link::{Link, News};
use crate::menu::{Desk, Game, Lan, Menu, Order, Page, Status};
use crate::pack::{Deed, Pack};
use crate::session::{Ctx, Session, Setup, Stage, Window};
use crate::settings::Memory;
use crate::studio::Studio;
use crate::ui::{Events, Key, Ui, font, rgb, rgba};

#[cfg(test)]
mod tests;

/// Как часто спрашивать сеть об играх, с
const SEARCH_EVERY: f64 = 1.5;
/// Настройки пишутся не сразу: ползунок меняет их каждый кадр
const SAVE_AFTER: f64 = 0.6;
const DOUBLE: f64 = 0.4;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Single,
    Remote,
    Bench,
}

/// Что запустить снова
#[derive(Clone, Debug)]
enum Last {
    World { id: String, name: String },
    Remote(Address),
}

type Started = Result<Server, String>;

struct Entering {
    link: Link,
    kind: Kind,
    label: String,
    wake: bool,
}

/// Плашка внизу: мир не сохраняется, восстановлен из копии
#[derive(Clone, Debug)]
struct Banner {
    text: String,
    log: bool,
}

/// Что сделать окну
#[derive(Clone, PartialEq, Debug)]
pub enum Ask {
    Copy(String),
    /// Скопировать журнал; текст — ошибка на экране или отчёт проверки FPS
    CopyLog(String),
    Quit,
}

/// Счёт кадров за последнюю секунду
#[derive(Clone, Default, Debug)]
pub struct Meter {
    pub fps: u32,
    /// Мс: работа игры в среднем и худшая, самый долгий промежуток между кадрами
    pub work: f64,
    pub work_max: f64,
    pub gap_max: f64,
    pub calls: u32,
    pub triangles: u32,
    /// Облака: какие, сколько клеток и время на них
    pub clouds: String,
    /// Видеокарта, интерфейс и время по проходам
    pub gpu: String,
}

pub struct Shell {
    worlds: PathBuf,
    pub memory: Memory,
    pub binds: Binds,
    pub ui: Ui,
    pub hud: Hud,
    pub pack: Pack,
    pub menu: Menu,
    /// Меню на экране: до мира, пауза, настройки из паузы
    pub open: bool,
    pub session: Option<Session>,
    pub kind: Kind,
    server: Option<Server>,
    /// Название мира, в котором играют
    world: String,
    /// Свой мир открыт для сети
    lan: Option<Lan>,
    /// Через сколько кадров его открыть: сначала покажем, что это началось. 0 — не просили
    opening: u8,
    /// Мир закрывается, как только окно его снимет
    parting: bool,
    /// Сколько раз миры на диске менялись в стороне и сколько из них меню уже видело
    written: Arc<AtomicU32>,
    noticed: u32,
    /// Мир запускается в своём потоке
    starting: Option<(Receiver<Started>, Last, bool)>,
    entering: Option<Entering>,
    closing: Vec<JoinHandle<()>>,
    last: Option<Last>,
    banner: Option<Banner>,
    /// Предупреждения о мире — в чат, когда начнётся игра
    notes: Vec<String>,
    save_trouble: Option<String>,
    failure: String,
    found: Option<Vec<lan::Found>>,
    search: Option<Receiver<Vec<lan::Found>>>,
    search_at: f64,
    /// Название мира, которое спросили у компьютера друга
    naming: Option<Receiver<String>>,
    /// Свой скин, PNG в base64
    skin: Option<String>,
    pub bench: Option<Check>,
    /// Просмотрщик коровы вместо игры
    pub studio: Option<Studio>,
    bench_text: String,
    /// Проверка началась в прошлом запуске через другой интерфейс: его FPS и отчёт
    pub first_half: Option<(String, String)>,
    /// Видеокарты этого компьютера — для настроек
    pub cards: Vec<(String, (u32, u32))>,
    /// Строки о компьютере для отчёта проверки
    pub about: Vec<(String, String)>,
    /// Какое качество рисует окно — для подписи «Авто»
    pub graphics: Graphics,
    begin: fn(),
    host: Ipv4Addr,
    events: Events,
    clicked: (f64, [f32; 2]),
    save_at: Option<f64>,
    pub now: f64,
    /// Который мир по счёту: сменился — модели прежнего не нужны
    pub games: u32,
    /// Отладочный экран (F3) и числа для него
    pub debug: bool,
    caves: debug::Caves,
    pub panel: debug::Panel,
    /// Подпись над овцой, на которой пробуют клип, и до какого момента
    watch: Option<(i32, f64)>,
    pub meter: Meter,
    asks: Vec<Ask>,
    tick: u32,
}

impl Shell {
    /// `data` — папка данных; `begin` зовётся в каждом рабочем потоке мира; `host` — на каком адресе слушать
    pub fn new(data: &Path, nick: Option<String>, begin: fn(), host: Ipv4Addr) -> Self {
        let mut memory = Memory::open(data);
        if let Some(n) = nick.map(|n| dreamland_core::protocol::clean_nick(&n)).filter(|n| !n.is_empty()) {
            memory.settings.nick = n;
        }
        let binds = Binds::new(&memory.settings.binds);
        let worlds = data.join("worlds");
        let menu = Menu::new(worlds.clone(), &memory.settings.nick);
        Self {
            worlds,
            binds,
            ui: Ui::new(),
            hud: Hud::new(),
            pack: Pack::default(),
            menu,
            open: true,
            session: None,
            kind: Kind::Single,
            server: None,
            world: String::new(),
            lan: None,
            opening: 0,
            parting: false,
            written: Arc::default(),
            noticed: 0,
            starting: None,
            entering: None,
            closing: Vec::new(),
            last: None,
            banner: None,
            notes: Vec::new(),
            save_trouble: None,
            failure: String::new(),
            found: None,
            search: None,
            search_at: 0.0,
            naming: None,
            skin: None,
            bench: None,
            studio: None,
            bench_text: String::new(),
            first_half: None,
            cards: Vec::new(),
            about: Vec::new(),
            graphics: Graphics::default(),
            begin,
            host,
            events: Events::default(),
            clicked: (f64::NEG_INFINITY, [0.0; 2]),
            save_at: None,
            now: 0.0,
            games: 0,
            debug: false,
            caves: debug::Caves::default(),
            panel: debug::Panel::default(),
            watch: None,
            meter: Meter::default(),
            asks: Vec::new(),
            memory,
            tick: 0,
        }
    }

    /// Свой скин, PNG в base64
    pub fn wear(&mut self, skin: Option<String>) {
        let own = skin.as_deref().and_then(base64::decode).and_then(|b| models::read_skin(&b));
        self.menu.front.face = own.map(|p| models::face(&p));
        self.skin = skin;
    }

    // --- Клавиши и мышь ---

    /// Курсор спрятан и крутит камеру
    pub fn grab(&self) -> bool {
        !self.open && self.bench.is_none() && self.session.as_ref().is_some_and(Session::live)
    }

    /// Куда-то вводят текст
    fn typing(&self) -> bool {
        self.open || self.session.as_ref().is_some_and(|s| s.chat.is_open() || s.window.is_some())
    }

    /// Открыто окно инвентаря, и клавиши — ему
    fn bagging(&self) -> bool {
        !self.open && self.session.as_ref().is_some_and(|s| s.window.is_some() && !s.chat.is_open())
    }

    /// Мир на экране: рисовать ли сцену
    pub fn playing(&self) -> bool {
        self.session.as_ref().is_some_and(|s| s.stage == Stage::Playing)
    }

    /// Открыто главное меню: мир не идёт и не загружается. Подключение к другу, пока он не ответил, — ещё меню
    pub fn at_menu(&self) -> bool {
        let entering = self.entering.as_ref().is_some_and(|e| e.kind != Kind::Remote);
        self.session.is_none() && self.starting.is_none() && self.bench.is_none() && !entering
    }

    /// Насколько размыт мир под паузой, 0…1
    pub fn haze(&self) -> f32 {
        if self.open { self.menu.haze(self.now) } else { 0.0 }
    }

    pub fn moved(&mut self, x: f32, y: f32) {
        self.events.at = Some([x / self.ui.scale, y / self.ui.scale]);
    }

    pub fn left(&mut self) {
        self.events.at = None;
    }

    pub fn turned(&mut self, dx: f64, dy: f64) {
        if self.grab()
            && let Some(s) = &mut self.session
        {
            s.input.sensitivity = self.memory.settings.sensitivity;
            s.input.turn(dx, dy);
        }
    }

    /// Кнопка мыши: 0 — левая, 1 — средняя, 2 — правая, дальше боковые
    pub fn button(&mut self, n: usize, down: bool, press: Press) {
        if self.menu.wants_key() && self.open {
            let on_clear = n == 0 && self.menu.over_clear(self.events.at);
            if !on_clear {
                self.menu.key(&press, down, &mut self.binds);
                return;
            }
        }
        let k = [0, 2, 1].get(n).copied();
        if let Some(k) = k {
            if down {
                self.events.down[k] = true;
                let at = self.events.at.unwrap_or_default();
                let (when, place) = self.clicked;
                let near = (at[0] - place[0]).hypot(at[1] - place[1]) < 4.0;
                self.events.double |= k == 0 && self.now - when < DOUBLE && near;
                if k == 0 {
                    self.clicked = if self.events.double { (f64::NEG_INFINITY, at) } else { (self.now, at) };
                }
            } else {
                self.events.up[k] = true;
            }
            self.events.held[k] = down;
        }
        if down { self.press(press, false) } else { self.release(press) }
    }

    /// Колесо, щелчков; вверх — больше нуля
    pub fn wheel(&mut self, up: f32, press: impl Fn(&'static str) -> Press<'static>) {
        if up == 0.0 {
            return;
        }
        let p = press(if up > 0.0 { "WheelUp" } else { "WheelDown" });
        if self.open && self.menu.wants_key() {
            self.menu.key(&p, true, &mut self.binds);
        } else if self.typing() && !(self.bagging() && !self.binds.matches(&p, Place::Window).is_empty()) {
            self.events.wheel += up;
        } else {
            self.press(p, false);
        }
    }

    /// Клавиша вместе с набранным текстом. Нажатие, которое открыло чат, буквы в него не добавляет
    pub fn key(&mut self, press: Press, repeat: bool, text: Option<&str>) {
        let typing = self.typing();
        let plain = !press.ctrl || press.alt; // Ctrl+Alt набирает знаки на многих раскладках
        self.press(press, repeat);
        if let Some(t) = text.filter(|t| typing && plain && !t.chars().any(char::is_control)) {
            self.text(t);
        }
    }

    /// Нажали клавишу; `repeat` — держат и она повторяется
    pub fn press(&mut self, press: Press, repeat: bool) {
        if let Some(st) = &mut self.studio {
            return st.press(press.code);
        }
        self.follow_pause(); // «Продолжить» нажали в прошлом кадре — эта клавиша уже для игры
        if self.open && self.menu.wants_key() {
            if !repeat && !press.code.starts_with("Mouse") {
                self.menu.key(&press, true, &mut self.binds);
            }
            return;
        }
        (self.events.shift, self.events.ctrl) = (press.shift, press.ctrl);
        let typing = self.typing();
        let edits = typing && self.edit_key(&press);
        if repeat {
            return;
        }
        // В поле ввода буквы не управляют игрой, даже если зажаты
        let bagging = self.bagging();
        let writes = typing && types_text(press.code) && (!bagging || (press.code != "Mouse0" && self.pack.writing(&self.ui)));
        if !writes {
            self.binds.down(&press);
        }
        if self.open || edits {
            return;
        }
        if self.kind == Kind::Bench && self.session.is_some() {
            if self.binds.is(&press, "pause") {
                self.leave();
            }
            return;
        }
        let Some(s) = &mut self.session else { return };
        if s.chat.is_open() {
            if self.binds.is(&press, "chatSend") {
                s.send_chat();
            } else if self.binds.is(&press, "chatClose") {
                s.chat.close();
            }
            return;
        }
        if self.binds.is(&press, "debug") {
            self.debug = !self.debug;
        }
        self.inspect(&press);
        let Some(s) = &mut self.session else { return };
        if bagging {
            if writes {
                return;
            }
            let acts = self.binds.matches(&press, Place::Window);
            if acts.iter().any(|a| ["invTake", "invHalf"].contains(a)) {
                self.pack.grab(acts.contains(&"invHalf"), press.code.starts_with("Mouse"));
            }
            if !acts.is_empty() {
                return;
            }
        }
        s.press(&press, &Ctx { binds: &self.binds, settings: &mut self.memory.settings });
    }

    /// Отладочные клавиши: пещеры, овцы, враги
    fn inspect(&mut self, press: &Press) {
        let Some(s) = &mut self.session else { return };
        for act in ["caves", "caveKind", "caveFind", "caveGo"] {
            if self.debug && self.binds.is(press, act) {
                self.caves.press(act, s);
            }
        }
        if self.binds.is(press, "mobs") {
            self.panel.toggle(s);
        }
        for (act, face, back) in
            [("sheepFace", true, false), ("sheepFaceOff", true, true), ("sheepAnim", false, false), ("sheepAnimOff", false, true)]
        {
            if self.binds.is(press, act)
                && let Some(id) = debug::cycle(s, &self.binds, face, back)
                && !face
            {
                self.watch = Some((id, s.herd.clock + if back { 2.0 } else { 5.5 }));
            }
        }
    }

    /// Клавиши полей ввода и списков
    fn edit_key(&mut self, p: &Press) -> bool {
        let key = match (p.code, p.ctrl) {
            ("ArrowLeft", _) => Key::Edit(Edit::Left),
            ("ArrowRight", _) => Key::Edit(Edit::Right),
            ("Home", _) => Key::Edit(Edit::Home),
            ("End", _) => Key::Edit(Edit::End),
            ("Backspace", _) => Key::Edit(Edit::Backspace),
            ("Delete", _) => Key::Edit(Edit::Delete),
            ("ArrowUp", _) => Key::Up,
            ("ArrowDown", _) => Key::Down,
            ("PageUp", _) => Key::PageUp,
            ("PageDown", _) => Key::PageDown,
            ("Enter" | "NumpadEnter", _) => Key::Enter,
            ("Tab", _) => Key::Tab,
            ("KeyA", true) => Key::All,
            ("KeyC", true) => Key::Copy,
            ("KeyX", true) => Key::Cut,
            ("Escape", _) => Key::Escape,
            _ => {
                let pause = self.open && self.menu.page == Page::Pause && self.binds.is(p, "pause");
                if pause {
                    self.events.keys.push(Key::Escape);
                }
                return false;
            }
        };
        self.events.keys.push(key);
        false
    }

    pub fn release(&mut self, press: Press) {
        if self.open && self.menu.wants_key() && !press.code.starts_with("Mouse") {
            self.menu.key(&press, false, &mut self.binds);
        }
        (self.events.shift, self.events.ctrl) = (press.shift, press.ctrl);
        self.binds.up(&press);
    }

    /// Набрали текст: русская раскладка и всё остальное уже учтены
    pub fn text(&mut self, text: &str) {
        if self.typing() && !(self.open && self.menu.wants_key()) {
            self.events.keys.push(Key::Text(text.to_owned()));
        }
    }

    pub fn paste(&mut self, text: String) {
        if self.typing() {
            self.events.keys.push(Key::Paste(text));
        }
    }

    /// Окно потеряло клавиатуру: зажатых клавиш больше нет, игра встаёт на паузу
    pub fn blur(&mut self) {
        self.binds.forget();
        self.events.held = [false; 3];
        self.events.up = [true, false, false];
        self.menu.forget_key();
        let on = self.memory.settings.pause_on_focus;
        if let Some(s) = &mut self.session {
            s.input.release();
            if self.kind != Kind::Bench && (s.live() || (s.local && on)) {
                s.pause();
            }
        }
    }

    // --- Запуск и выход ---

    pub fn note(&self, text: &str) {
        log::info!("{text}");
    }

    fn fail(&mut self, text: &str, back: Page, retry: Option<&'static str>) {
        log::error!("показана ошибка: {text}");
        self.failure = text.to_owned();
        self.open = true;
        if back == Page::Connect {
            return self.menu.connect_failed(text);
        }
        self.menu.say(Status { text: text.to_owned(), progress: None, back, retry, log: true });
    }

    fn say(&mut self, text: &str, back: Page) {
        self.open = true;
        self.menu.say(Status { text: text.to_owned(), back, ..Status::default() });
    }

    /// Закрыть мир в стороне: последняя запись может быть долгой
    fn stop_server(&mut self) {
        let bench = self.kind == Kind::Bench;
        if let Some(server) = self.server.take() {
            let worlds = self.worlds.clone();
            let played = match &self.last {
                Some(Last::World { id, .. }) if !bench => Some(id.clone()),
                _ => None,
            };
            let written = self.written.clone();
            self.closing.push(thread::spawn(move || {
                if !server.stop() {
                    log::error!("Мир не записался при выходе");
                }
                // В списке миров — время, когда из него вышли
                if let Some(Err(e)) = played.map(|id| worlds::touch(&worlds, &id)) {
                    log::warn!("Время игры не записалось: {e}");
                }
                written.fetch_add(1, Ordering::Relaxed);
                if bench && let Err(e) = worlds::clear_bench(&worlds) {
                    log::warn!("Временный мир не стёрся, сотрётся в следующий раз: {e}");
                }
            }));
        }
    }

    /// Запустить мир в своём потоке; сначала дописать прежний
    fn start(&mut self, last: Last, wake: bool, make: impl FnOnce() -> Started + Send + 'static) {
        self.stop_server();
        let before = std::mem::take(&mut self.closing);
        let (tell, wait) = channel();
        thread::spawn(move || {
            for c in before {
                let _ = c.join();
            }
            let _ = tell.send(make());
        });
        self.starting = Some((wait, last, wake));
    }

    pub fn play(&mut self, world: &str, name: &str, fresh: bool) {
        // Не запустится — «Назад» ведёт туда, откуда запускали
        let back = self.menu.origin();
        self.say("Запуск мира…", back);
        let (root, id) = (self.worlds.clone(), world.to_owned());
        self.kind = Kind::Single;
        let last = Last::World { id: id.clone(), name: name.to_owned() };
        self.start(last, fresh, move || open_world(&root, &id, true));
    }

    pub fn start_bench(&mut self) {
        self.stop_server();
        self.bench = Some(Check::new());
        self.kind = Kind::Bench;
        self.say("Запуск мира…", Page::Main);
        let root = self.worlds.clone();
        let last = Last::World { id: String::new(), name: "проверка FPS".into() };
        self.start(last, false, move || {
            let (root, id) = worlds::create_bench(&root).map_err(|e| e.to_string())?;
            open_world(&root, &id, true)
        });
    }

    pub fn connect(&mut self, address: Address) {
        let nick = self.nick();
        let label = address.label.clone();
        self.note(&format!("подключение к {label}"));
        self.say(&format!("Подключение к {label}…"), Page::Connect);
        self.kind = Kind::Remote;
        // Название мира друга известно, если он нашёлся в сети сам. Иначе спросим у его компьютера, а пока это адрес
        let found = self.found.iter().flatten().find(|g| g.address.to_string() == address.host && g.port == address.port);
        self.naming = if found.is_none() { ask_name(&address) } else { None };
        self.world = found.map_or_else(|| label.clone(), |g| g.name.clone());
        self.last = Some(Last::Remote(address.clone()));
        let resume = self.memory.key(&label, &nick);
        self.entering = Some(Entering { link: Link::net(address, &nick, resume), kind: Kind::Remote, label, wake: false });
    }

    fn enter(&mut self, kind: Kind, label: String, wake: bool) {
        let nick = self.nick();
        let Some(server) = &self.server else { return };
        self.kind = kind;
        let link = Link::local(server.connect(), &nick);
        self.entering = Some(Entering { link, kind, label, wake });
    }

    fn nick(&mut self) -> String {
        self.tick = self.tick.wrapping_mul(1_103_515_245).wrapping_add((self.now * 1e6) as u32 | 1);
        let nick = self.menu.take_nick(self.tick >> 8);
        if self.memory.settings.nick != nick {
            self.memory.settings.nick.clone_from(&nick);
            self.save_at = Some(self.now);
        }
        nick
    }

    fn begin_session(&mut self, w: Welcome, e: Entering) {
        if e.kind == Kind::Remote {
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_millis() as f64);
            self.memory.remember(&e.label, now);
            if let Some(key) = &w.resume {
                let nick = self.memory.settings.nick.clone();
                self.memory.keep_key(&e.label, &nick, key);
            }
            self.save_at = Some(self.now);
        }
        let setup = Setup {
            local: matches!(e.kind, Kind::Single | Kind::Bench),
            skin: self.skin.clone(),
            wake: e.wake,
            radius: self.memory.settings.radius,
            begin: self.begin,
            seed: (self.now * 1e6) as u32 | 1,
        };
        self.games += 1;
        let mut s = Session::new(w, e.link, setup);
        for note in self.notes.drain(..).chain(self.save_trouble.clone()) {
            s.say(note);
        }
        self.session = Some(s);
        self.hud = Hud::new();
        self.say("Загрузка мира…", self.menu.origin());
        self.menu.status.progress = Some(0.0);
    }

    /// Выйти из мира в меню. Свой мир сначала снимают на память: до следующего кадра он ещё цел
    pub fn leave(&mut self) {
        let alive = self.session.as_ref().is_some_and(|s| s.ended.is_none());
        if self.kind == Kind::Single && alive && self.playing() && !self.parting {
            self.parting = true;
        } else {
            self.part();
        }
    }

    fn part(&mut self) {
        self.parting = false;
        if let Some(s) = &mut self.session {
            s.leave();
        }
    }

    /// Окну: нужен снимок мира — вид из глаз, без руки, надписей и меню
    pub fn wants_picture(&self) -> bool {
        self.parting
    }

    /// Окно закрывают прямо из своего мира: снимок нужен и тогда
    pub fn last_picture(&self) -> bool {
        self.kind == Kind::Single && self.playing()
    }

    /// Снимок мира для списка. Пишется в стороне; не вышел — остаётся прежний, выходу это не мешает
    pub fn picture(&mut self, shot: Result<Picture, String>) {
        let dir = match &self.last {
            Some(Last::World { id, .. }) => worlds::paths(&self.worlds, id).map(|p| p.0),
            _ => None,
        };
        match (shot, dir) {
            (Ok(p), Some(dir)) => {
                let written = self.written.clone();
                self.closing.push(thread::spawn(move || {
                    if let Err(e) = save_picture(&dir, &p) {
                        log::warn!("Картинка мира не записалась, осталась прежняя: {e}");
                    }
                    written.fetch_add(1, Ordering::Relaxed);
                }));
            }
            (Err(e), _) => log::warn!("Снимок мира не вышел, остался прежний: {e}"),
            (_, None) => {}
        }
        if self.parting {
            self.part();
        }
    }

    /// Окно закрывают. Нет — если с хозяином мира выйдут гости: сначала спросим. Закрыли ещё раз — значит, да
    pub fn may_quit(&mut self) -> bool {
        let Some(s) = self.session.as_mut().filter(|_| self.lan.is_some()) else { return true };
        let guests: Vec<&str> = s.players.iter().filter(|p| p.id != s.id).map(|p| p.nick.as_str()).collect();
        if guests.is_empty() || self.open && self.menu.asks_to_quit() {
            return true;
        }
        self.menu.ask_leave(&guests.join(", "), Order::Quit);
        s.pause();
        self.open = true;
        false
    }

    fn after_game(&mut self) {
        let Some(end) = self.session.as_mut().and_then(|s| s.ended.take()) else { return };
        self.session = None;
        (self.lan, self.opening, self.parting) = (None, 0, false);
        self.open = true;
        self.menu.opened("");
        self.binds.forget();
        let message = end.message;
        match self.kind {
            Kind::Bench => {
                self.stop_server();
                let check = self.bench.take();
                if let Some(m) = message {
                    self.fail(&m, Page::Main, None);
                } else if check.is_some_and(|c| c.stage == bench::Stage::Done) {
                    self.menu.show(Page::Bench);
                } else {
                    self.menu.show(Page::Main);
                }
            }
            Kind::Single => {
                self.stop_server();
                match message {
                    Some(m) => self.fail(&m, Page::Main, end.restart.then_some("Запустить снова")),
                    None => self.menu.show(Page::Main),
                }
            }
            Kind::Remote => match message {
                Some(m) if end.retry => self.fail(&m, Page::Main, Some("Переподключиться")),
                Some(m) => self.fail(&m, Page::Connect, None),
                None => self.menu.show(Page::Main),
            },
        }
    }

    fn retry(&mut self) {
        match self.last.clone() {
            Some(Last::World { id, name }) => self.play(&id, &name, false),
            Some(Last::Remote(a)) => self.connect(a),
            None => self.menu.show(Page::Main),
        }
    }

    /// Открыть свой мир для друзей, не выходя из него. Порт — обычный, а занят — любой свободный
    fn open_lan(&mut self) {
        let usual = self.memory.settings.port;
        let open = |port| Open { host: self.host, port, name: Some(self.world.clone()) };
        let Some(server) = &mut self.server else { return self.menu.opened("Мир не запущен.") };
        let port = server.open_lan(open(usual)).or_else(|why| {
            log::warn!("порт {usual}: {why}");
            server.open_lan(open(0))
        });
        match port {
            Ok(port) => {
                log::info!("мир открыт для сети, порт {port}");
                self.lan = Some(Lan { port, addresses: lan::addresses() });
                self.menu.opened("");
                if let Some(s) = &mut self.session {
                    s.opened();
                    s.say("Мир открыт для сети. Адрес для друзей — в паузе, «Управление сервером».");
                }
            }
            Err(why) => {
                log::error!("мир не открылся для сети: {why}");
                self.menu.opened(&format!("Не получилось: {why}"));
            }
        }
    }

    /// Закрыть доступ и играть дальше одному
    fn close_lan(&mut self) {
        if self.lan.take().is_none() {
            return;
        }
        if let Some(server) = &mut self.server {
            self.closing.extend(server.close_lan());
        }
        if let Some(s) = &mut self.session {
            s.closed();
            s.say("Доступ по сети закрыт: ты снова один в этом мире.");
        }
    }

    fn obey(&mut self, order: Order) {
        match order {
            Order::Play { world, name, fresh } => self.play(&world, &name, fresh),
            Order::Connect(a) => self.connect(a),
            Order::Cancel => {
                self.entering = None;
                if self.session.is_some() || self.starting.is_some() {
                    self.bench = None;
                    self.session = None;
                    if let Some((wait, ..)) = self.starting.take() {
                        // Мир ещё открывается: закроем, как только откроется
                        self.closing.push(thread::spawn(move || {
                            if let Ok(Ok(server)) = wait.recv() {
                                server.stop();
                            }
                        }));
                    }
                }
                self.stop_server();
            }
            Order::Retry => self.retry(),
            Order::Bench => self.start_bench(),
            Order::CopyLog => {
                let extra = if self.menu.page == Page::Bench { self.bench_text.clone() } else { self.failure.clone() };
                self.asks.push(Ask::CopyLog(extra));
            }
            Order::Quit => self.asks.push(Ask::Quit),
            Order::Resume => {
                if let Some(s) = &mut self.session {
                    s.resume();
                }
            }
            Order::Leave => self.leave(),
            Order::OpenLan => self.opening = 2,
            Order::CloseLan => self.close_lan(),
            Order::Copy(text) => self.asks.push(Ask::Copy(text)),
            Order::Kick(nick) => {
                if let Some(s) = &self.session {
                    s.kick(&nick);
                }
            }
            Order::Difficulty(d) => {
                if let Some(s) = &self.session {
                    s.set_difficulty(d);
                }
            }
        }
    }

    // --- Кадр ---

    /// Новости из потоков: мир открылся, сервер поздоровался, запись не удалась
    fn listen(&mut self) {
        if let Some((wait, last, wake)) = self.starting.take() {
            match wait.try_recv() {
                Err(TryRecvError::Empty) => self.starting = Some((wait, last, wake)),
                Ok(Ok(server)) => self.started(server, last, wake),
                Ok(Err(why)) => self.not_started(&why),
                Err(TryRecvError::Disconnected) => self.not_started("внутренняя ошибка"),
            }
        }
        if let Some(mut e) = self.entering.take() {
            match e.link.take() {
                None => self.entering = Some(e),
                Some(News::Welcome { welcome, .. }) => self.begin_session(*welcome, e),
                Some(News::Refused(r)) => {
                    let back = if e.kind == Kind::Remote { Page::Connect } else { self.menu.origin() };
                    self.stop_server();
                    self.fail(&r.message, back, None);
                }
                Some(_) => self.entering = Some(e),
            }
        }
        match self.naming.as_ref().map(Receiver::try_recv) {
            Some(Ok(name)) if self.kind == Kind::Remote => (self.world, self.naming) = (name, None),
            Some(Err(TryRecvError::Empty)) | None => {}
            Some(_) => self.naming = None,
        }
        let notices: Vec<Notice> = self.server.as_ref().map(|s| s.notices.try_iter().collect()).unwrap_or_default();
        for n in notices {
            self.hear(n);
        }
    }

    fn started(&mut self, server: Server, last: Last, wake: bool) {
        let warnings = server.warnings.clone();
        for w in &warnings {
            log::warn!("[мир] {w}");
        }
        if !warnings.is_empty() {
            self.banner = Some(Banner { text: warnings.join(" "), log: false });
        }
        self.notes = warnings;
        self.server = Some(server);
        if let Last::World { name, .. } = &last {
            self.world.clone_from(name);
            self.enter(self.kind, name.clone(), wake);
        }
        self.last = Some(last);
    }

    fn not_started(&mut self, why: &str) {
        self.bench = None;
        self.fail(&format!("Не удалось запустить мир: {why}"), self.menu.origin(), None);
    }

    fn hear(&mut self, n: Notice) {
        match n {
            Notice::Saved(_) => {}
            Notice::SaveFailed(text) => {
                log::error!("[мир] {text}");
                self.banner = Some(Banner { text: text.clone(), log: false });
                self.save_trouble = Some(text.clone());
                if let Some(s) = &mut self.session {
                    s.say(text);
                }
            }
            Notice::SaveOk => {
                let text = "Мир снова сохраняется.";
                log::info!("[мир] {text}");
                (self.save_trouble, self.banner) = (None, None);
                if let Some(s) = &mut self.session {
                    s.say(text);
                }
            }
            Notice::Crashed(text, _) => {
                log::error!("[мир] {text}");
                if let Some(s) = &mut self.session {
                    s.ended = Some(crate::session::End { message: Some(text), retry: false, restart: true });
                }
            }
        }
    }

    fn look_for_games(&mut self) {
        if !(self.open && self.menu.page == Page::Connect) {
            (self.found, self.search_at) = (None, 0.0);
            return;
        }
        if let Some(rx) = &self.search {
            match rx.try_recv() {
                Ok(list) => {
                    self.found = Some(list);
                    (self.search, self.search_at) = (None, self.now + SEARCH_EVERY);
                }
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => (self.search, self.search_at) = (None, self.now + SEARCH_EVERY),
            }
        } else if self.now >= self.search_at {
            let (tell, wait) = channel();
            thread::spawn(move || drop(tell.send(lan::find(lan::WAIT, lan::PORT, &lan::targets()).unwrap_or_default())));
            self.search = Some(wait);
        }
    }

    /// Один кадр: мир, меню и экран игры. Картинка интерфейса — в `ui.paper`
    /// Сообщение сценки вместо сообщения сервера
    pub fn tell(&mut self, m: FromServer) {
        if let Some(s) = &mut self.session {
            s.tell(m, &Ctx { binds: &self.binds, settings: &mut self.memory.settings });
        }
    }

    pub fn frame(&mut self, now: f64, size: (u32, u32), scale: f32) -> Vec<Ask> {
        let dt = (now - self.now).max(0.0);
        self.now = now;
        if let Some(st) = &mut self.studio {
            let events = std::mem::take(&mut self.events);
            self.events = Events { at: events.at, held: events.held, ..Events::default() };
            self.ui.begin(size, scale, now, events);
            st.frame(&mut self.ui, now);
            self.ui.end();
            return Vec::new();
        }
        // Прошлый кадр просил снимок мира, а окно его не сделало — уходим без него
        if self.parting {
            self.part();
        }
        if self.opening > 0 {
            self.opening -= 1;
            if self.opening == 0 {
                self.open_lan();
            }
        }
        let written = self.written.load(Ordering::Relaxed);
        if std::mem::replace(&mut self.noticed, written) != written {
            self.menu.worlds_changed();
        }
        self.listen();
        self.look_for_games();
        self.binds.tick(dt);
        if let Some(s) = &mut self.session {
            s.aspect = f64::from(size.0) / f64::from(size.1.max(1));
            if let (Some(check), true) = (&mut self.bench, s.stage == Stage::Playing) {
                let mut keys = Binds::default();
                check.steer(s, &mut keys, dt);
                s.update(dt, &mut Ctx { binds: &keys, settings: &mut self.memory.settings });
            } else {
                s.update(dt, &mut Ctx { binds: &self.binds, settings: &mut self.memory.settings });
            }
            if std::mem::take(&mut s.settings_changed) {
                self.save_at = Some(now + SAVE_AFTER);
            }
            if self.open && self.menu.page == Page::Status {
                if s.stage == Stage::Playing {
                    self.open = false;
                } else {
                    self.menu.status.progress = Some(s.progress());
                }
            }
        }
        self.after_game();
        self.draw(now, size, scale);
        if let Some(at) = self.save_at
            && now >= at
        {
            self.save_at = None;
            self.memory.settings.binds = self.binds.save();
            self.memory.save();
        }
        std::mem::take(&mut self.asks)
    }

    /// Пауза — экран меню поверх игры: он открывается и закрывается вслед за ней
    fn follow_pause(&mut self) -> bool {
        let paused = self.session.as_ref().is_some_and(|s| s.paused);
        if paused && !self.open {
            self.open = true;
            self.menu.show(Page::Pause);
        } else if !paused && self.open && self.session.is_some() && self.menu.over_game() {
            self.open = false;
        }
        paused
    }

    fn draw(&mut self, now: f64, size: (u32, u32), scale: f32) {
        let paused = self.follow_pause();
        let events = std::mem::take(&mut self.events);
        self.events = Events { at: events.at, held: events.held, shift: events.shift, ctrl: events.ctrl, ..Events::default() };
        self.ui.begin(size, scale, now, events);
        // Под меню и паузой ничего своего у игры на экране нет
        if !self.open
            && let Some(s) = &mut self.session
        {
            let covered = s.window.is_some();
            self.hud.fps = self.meter.fps;
            self.hud.map =
                if self.bench.is_some() { ("off", 0) } else { (self.memory.settings.minimap, self.memory.settings.minimap_zoom) };
            let caves = self.caves.text(s, &self.binds, now).map(str::to_owned);
            self.hud.debug = self.debug.then(|| caves.unwrap_or_else(|| debug_text(s, &self.meter, &self.graphics.describe())));
            if self.panel.open {
                self.hud.map.0 = "off";
            }
            for act in self.hud.draw(&mut self.ui, s, &self.binds, covered, paused) {
                match act {
                    Act::Slot(i) => s.select(i),
                    Act::Send => s.send_chat(),
                    Act::WakeUp => s.wake_up(),
                }
            }
            self.watch = self.watch.filter(|w| s.herd.clock < w.1);
            if let Some(id) = self.panel.watched().or(self.watch.map(|w| w.0)) {
                debug::tag(&mut self.ui, s, id);
            }
            self.panel.draw(&mut self.ui, s, &self.binds);
            for deed in self.pack.draw(&mut self.ui, s, &self.binds) {
                match deed {
                    Deed::Bag(a) => {
                        if !s.bag_act(a) {
                            self.pack.say("Освободите карманы: в рюкзаке нет места", now);
                        }
                    }
                    Deed::Chest(slot, click) => s.chest_move(slot, click),
                    Deed::Craft(recipe) => {
                        if let Some(Window::Station(_, at)) = s.window {
                            s.craft(at, recipe);
                        }
                    }
                    Deed::Close => s.close_window(),
                    Deed::Settings => {
                        s.close_window();
                        s.pause();
                        self.menu.from_game();
                        self.open = true;
                    }
                }
            }
        }
        let mut orders = Vec::new();
        if self.open {
            self.ui.above();
            let game = self.session.as_ref().map(|s| Game {
                world: &self.world,
                creative: s.creative,
                mine: self.kind == Kind::Single,
                lan: self.lan.as_ref(),
                players: s.players.iter().filter(|p| p.id != s.id).collect(),
                difficulty: s.difficulty,
                graphics: self.graphics.describe(),
            });
            let mut desk =
                Desk { memory: &mut self.memory, binds: &mut self.binds, game, found: self.found.as_deref(), cards: &self.cards };
            orders = self.menu.draw(&mut self.ui, &mut desk);
        }
        self.show_banner();
        self.show_bench();
        self.ui.end();
        if let Some(text) = self.ui.copied.take() {
            self.asks.push(Ask::Copy(text));
        }
        if std::mem::take(&mut self.menu.changed) {
            self.memory.settings.binds = self.binds.save();
            self.save_at = Some(now + SAVE_AFTER);
        }
        for o in orders {
            self.obey(o);
        }
    }

    fn show_banner(&mut self) {
        let Some(b) = self.banner.clone() else { return };
        let ui = &mut self.ui;
        let f = crate::ui::Font { line: 1.4, ..font(14.0, 600, rgb(0xff_ffff), &[]) };
        let small = font(13.0, 700, rgb(0xff_ffff), &[]);
        let mut buttons = Vec::new();
        if b.log {
            let name = "Скопировать лог";
            buttons.push((name, ui.measure(name, &small, None)[0] + 24.0));
        }
        let side: f32 = buttons.iter().map(|b| b.1 + 10.0).sum::<f32>() + 38.0;
        let most = (ui.size[0] - 32.0).min(640.0) - 30.0;
        let size = ui.measure(&b.text, &f, Some(most - side));
        let (w, h) = (size[0] + side + 30.0, size[1].max(28.0) + 24.0);
        let (x, y) = ((ui.size[0] - w) / 2.0, ui.size[1] - 84.0 - h);
        ui.above();
        ui.fill([x, y + h, w, 3.0], rgba(0, 0.35));
        ui.rect([x, y, w, h], &crate::ui::Look::fill(rgb(0x75_483b)).edge(2.0, rgb(0x35_271f)));
        ui.block([x + 16.0, y + 12.0], &b.text, &f, most - side);
        let mut at = x + 16.0 + size[0] + 10.0;
        let mut hit = false;
        for (name, bw) in buttons {
            let area = [at, y + 12.0, bw, 28.0];
            ui.rect(area, &crate::ui::Look::fill(rgb(0x4e_7650)).edge(2.0, rgb(0x26_3a2b)));
            ui.label(area, name, &small, crate::ui::To::Middle);
            hit |= ui.touch(crate::ui::id(("плашка", name)), area, false).click;
            at += bw + 10.0;
        }
        let area = [at, y + 12.0, 28.0, 28.0];
        ui.fill(area, rgba(0x1a_241e, 0.6));
        ui.label(area, "×", &font(18.0, 400, rgb(0xff_ffff), &[]), crate::ui::To::Middle);
        if ui.touch(crate::ui::id("плашка ×"), area, false).click {
            self.banner = None;
        }
        if hit {
            self.asks.push(Ask::CopyLog(self.failure.clone()));
        }
    }

    fn show_bench(&mut self) {
        let (Some(check), true) = (&self.bench, self.playing()) else { return };
        let key = self.binds.label("pause", false);
        let text = match check.left() {
            None => format!("Проверка FPS: готовлю мир… · {key} — прервать"),
            Some(left) => format!("Проверка FPS: {} · осталось {} с · {key} — прервать", self.hud.fps, left.ceil()),
        };
        let f = font(15.0, 400, rgb(0xff_ffff), &[]);
        let size = self.ui.measure(&text, &f, None);
        let (w, h) = (size[0] + 32.0, size[1] + 16.0);
        let x = (self.ui.size[0] - w) / 2.0;
        self.ui.fill([x, 16.0, w, h], rgba(0x14_1e16, 0.82));
        self.ui.text([x + 16.0, 24.0], &text, &f);
    }

    /// Кадр показан: счёт для проверки FPS. `gap` — мс с прошлого, `work` — сколько из них заняла игра
    pub fn shown(&mut self, gap: f64, work: f64, stats: (u32, u32)) {
        let (Some(check), Some(s)) = (&mut self.bench, &self.session) else { return };
        if s.stage != Stage::Playing || !check.frame(gap, work, stats, s.world.settled()) {
            return;
        }
        log::info!("проверка FPS: {}", if check.stage == bench::Stage::Done { "готово" } else { check.stage.name() });
        if check.stage != bench::Stage::Done {
            return;
        }
        let about: Vec<(&str, String)> = self.about.iter().map(|(k, v)| (k.as_str(), v.clone())).collect();
        self.bench_text = check.report(&about);
        if let Some((_, text)) = &self.first_half {
            self.bench_text = format!("{text}\n{}", self.bench_text);
        }
        if let Some(all) = check.total() {
            let [look, fly] = check.parts();
            let fps = |s: Option<bench::Summary>| format!("{} FPS", s.map_or(0.0, |s| s.fps.round()));
            let was = self.first_half.as_ref().and_then(|(name, _)| name.split_once('|'));
            let was = was.map(|(api, fps)| (format!("Перед этим, через {api}"), format!("{fps} FPS")));
            self.menu.result = crate::menu::Result {
                fps: all.fps,
                rows: vec![
                    (bench::Stage::Look.name().into(), fps(look)),
                    (bench::Stage::Fly.name().into(), fps(fly)),
                    ("Худший 1% кадров".into(), format!("{} FPS", all.low.round())),
                    ("Самый долгий кадр".into(), format!("{} мс", all.gap_max.round())),
                ]
                .into_iter()
                .chain(was)
                .collect(),
                verdict: verdict(&all).into(),
            };
        }
        self.leave();
    }

    /// Прошлый запуск упал: сказать об этом в меню и дать скопировать лог
    pub fn mourn(&mut self) {
        let text = "В прошлый раз игра закрылась из-за сбоя. Если это повторяется, отправьте лог.".into();
        self.banner = Some(Banner { text, log: true });
    }

    pub fn bench_text(&self) -> &str {
        &self.bench_text
    }

    /// Выход из программы: записать мир и настройки, дождаться всех
    pub fn close(&mut self) {
        self.session = None;
        self.entering = None;
        if let Some((wait, ..)) = self.starting.take()
            && let Ok(Ok(server)) = wait.recv()
        {
            self.server = Some(server);
        }
        self.memory.settings.binds = self.binds.save();
        self.memory.save();
        self.stop_server();
        for c in self.closing.drain(..) {
            let _ = c.join();
        }
        self.memory.flush();
    }

    /// Действие по имени: для кнопок и проверок
    pub fn does(&self, press: &Press, id: &str) -> bool {
        self.binds.matches(press, Place::Play).contains(&id)
    }
}

/// Отладочный экран
fn debug_text(s: &Session, m: &Meter, graphics: &str) -> String {
    let q = s.world.queues();
    let eye = s.eyes();
    let [x, y, z] = [eye.x, eye.y, eye.z].map(|v| v.floor() as i32);
    let (sky, block) = (s.world.light(x, y, z), s.world.block_light(x, y, z));
    let level = dreamland_core::sky::effective_level(f64::from(sky), s.sky.level).round();
    format!(
        "FPS {} · кадр: в среднем {:.1} мс, худший {:.1} мс · между кадрами до {:.1} мс\n\
         чанков: {} · в очереди генерации {} · сборки {} · воркеров {}\n{}\nграфика: {graphics} · {}\n\
         свет: {level} из 14 / блоки {block} (здесь днём {sky}, небо сейчас {:.1})\ndraw calls {} · треугольников {}",
        m.fps,
        m.work,
        m.work_max,
        m.gap_max,
        q.loaded,
        q.gen_jobs,
        q.mesh_jobs,
        q.workers,
        m.clouds,
        m.gpu,
        s.sky.level,
        m.calls,
        m.triangles
    )
}

/// Как называется мир по этому адресу. Не ответит — останется адрес
fn ask_name(a: &Address) -> Option<Receiver<String>> {
    let (ip, port) = (a.host.parse::<Ipv4Addr>().ok()?, a.port);
    let (tell, wait) = channel();
    thread::spawn(move || {
        let games = lan::find(lan::WAIT, lan::PORT, &[ip]).unwrap_or_default();
        if let Some(g) = games.into_iter().find(|g| g.port == port) {
            let _ = tell.send(g.name);
        }
    });
    Some(wait)
}

fn save_picture(dir: &Path, shot: &Picture) -> Result<(), String> {
    let small = preview::cover(shot, preview::SIZE[0], preview::SIZE[1]);
    let data = preview::write_png(&small).ok_or("не сжалась")?;
    let file = SafeFile::new(dir.join(worlds::PREVIEW), safe_file::Options { backups: 0, ..safe_file::Options::default() });
    let ticket = file.ticket();
    file.write(&data, ticket).map(drop).map_err(|e| e.to_string())
}

fn open_world(root: &Path, id: &str, local: bool) -> Started {
    let (dir, legacy) = worlds::paths(root, id).ok_or("такого мира нет")?;
    let info = worlds::info(root, id);
    if info.is_some()
        && let Err(e) = worlds::touch(root, id)
    {
        log::warn!("Время игры не записалось: {e}");
    }
    let options = Options { local, seed: worlds::random_seed() as u32, ..Options::default() };
    Server::start(ServerSetup { legacy, ..ServerSetup::new(dir, options) })
}
