//! Меню мышью и отдельно клавишами: каждый экран рисуется по-настоящему, а щелчки приходят на надписи.

use std::fs;

use super::*;
use crate::ui::{Area, Events};

/// Игра, которая стоит под паузой
struct Behind {
    mine: bool,
    lan: Option<Lan>,
    players: Vec<Online>,
}

struct Table {
    menu: Menu,
    ui: Ui,
    memory: Memory,
    binds: Binds,
    now: f64,
    size: (u32, u32),
    root: PathBuf,
    game: Option<Behind>,
    found: Option<Vec<lan::Found>>,
}

impl Drop for Table {
    fn drop(&mut self) {
        drop(fs::remove_dir_all(&self.root));
    }
}

impl Table {
    fn new(name: &str) -> Self {
        let root = std::env::temp_dir().join(format!("dreamland-menu-{name}-{}", std::process::id()));
        drop(fs::remove_dir_all(&root));
        let memory = Memory::from(root.join("settings.json"), &serde_json::Value::Null);
        let menu = Menu::new(root.clone(), "");
        let mut ui = Ui::new();
        ui.at_once = true;
        let mut t =
            Self { menu, ui, memory, binds: Binds::default(), now: 0.0, size: (1280, 800), root, game: None, found: None };
        t.wait();
        t
    }

    /// Мир под паузой: свой или друга
    fn paused(name: &str, mine: bool) -> Self {
        let mut t = Self::new(name);
        t.game = Some(Behind { mine, lan: None, players: Vec::new() });
        t.now += 5.0; // пока играли, меню не рисовали
        t.ui.frame += 100;
        t.menu.show(Page::Pause);
        t.wait();
        t
    }

    fn world(&self, name: &str, hours_ago: f64) -> String {
        let id = worlds::create(&self.root, name, false, Difficulty::Normal, "5").unwrap().id;
        let file = self.root.join(&id).join("world.json");
        let mut meta: serde_json::Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
        meta["lastPlayed"] = (Local::now().timestamp_millis() as f64 - hours_ago * 3.6e6).into();
        fs::write(file, meta.to_string()).unwrap();
        id
    }

    fn frame(&mut self, events: Events) -> Vec<Order> {
        self.now += 0.02;
        self.ui.said = Some(Vec::new());
        self.ui.begin(self.size, 1.0, self.now, events);
        let desk = &mut Desk {
            memory: &mut self.memory,
            binds: &mut self.binds,
            game: self.game.as_ref().map(|g| Game {
                world: "Мир 39",
                creative: false,
                mine: g.mine,
                lan: g.lan.as_ref(),
                players: g.players.iter().collect(),
                difficulty: Difficulty::Easy,
                graphics: String::new(),
            }),
            found: self.found.as_deref(),
            cards: &[],
        };
        let orders = self.menu.draw(&mut self.ui, desk);
        self.ui.end();
        orders
    }

    /// Дать всему доехать; заодно — просьбы, которые пришли не сразу
    fn wait(&mut self) -> Vec<Order> {
        (0..30).flat_map(|_| self.frame(Events::default())).collect()
    }

    /// Все надписи кадра и где они, до сотых точки
    fn said(&mut self) -> Vec<(String, Area)> {
        self.frame(Events::default());
        self.written()
    }

    fn written(&self) -> Vec<(String, Area)> {
        let said = self.ui.said.iter().flatten();
        said.map(|(s, a)| (s.clone(), a.map(|v| (v * 100.0).round() / 100.0))).collect()
    }

    fn sees(&mut self, text: &str) -> bool {
        self.said().iter().any(|s| s.0.contains(text))
    }

    /// Где надпись; окошко рисуется последним, поэтому берём последнюю
    fn find(&mut self, text: &str) -> [f32; 2] {
        let said = self.said();
        let a = said.iter().rfind(|s| s.0 == text).unwrap_or_else(|| panic!("нет «{text}»: {said:?}")).1;
        [a[0] + a[2] / 2.0, a[1] + a[3] / 2.0]
    }

    /// Подвести мышь к надписи и убрать её из окна
    fn hover(&mut self, text: &str) {
        let [x, y] = self.find(text);
        self.frame(Events { at: Some([x - 1.0, y]), ..Events::default() });
        self.frame(Events { at: Some([x, y]), ..Events::default() });
        self.wait();
    }

    fn click_at(&mut self, at: [f32; 2]) -> Vec<Order> {
        self.press_at(at, false)
    }

    fn press_at(&mut self, at: [f32; 2], double: bool) -> Vec<Order> {
        let (at, on) = (Some(at), [true, false, false]);
        let mut out = self.frame(Events { at, ..Events::default() });
        out.extend(self.frame(Events { at, down: on, held: on, double, ..Events::default() }));
        out.extend(self.frame(Events { at, up: on, ..Events::default() }));
        out.extend(self.wait());
        out
    }

    fn click(&mut self, text: &str) -> Vec<Order> {
        let at = self.find(text);
        self.click_at(at)
    }

    fn key(&mut self, k: Key) -> Vec<Order> {
        let mut out = self.frame(Events { keys: vec![k], ..Events::default() });
        out.extend(self.wait());
        out
    }

    fn back_tab(&mut self) {
        self.frame(Events { keys: vec![Key::Tab], shift: true, ..Events::default() });
        self.wait();
    }

    fn keys(&mut self, list: &[Key]) -> Vec<Order> {
        list.iter().flat_map(|k| self.key(k.clone())).collect()
    }

    /// Середина кнопки
    fn place(&self, name: impl std::hash::Hash) -> [f32; 2] {
        let [x, y, w, h] = self.ui.place(id(name)).expect("такой кнопки нет");
        [x + w / 2.0, y + h / 2.0]
    }

    fn on(&self, name: impl std::hash::Hash) -> bool {
        self.ui.focus == Some(id(name))
    }

    fn selected(&self) -> &str {
        let list = &self.menu.worlds;
        &list.iter().find(|w| self.menu.selected.as_ref() == Some(&w.id)).expect("ничего не выбрано").name
    }
}

fn play(order: &[Order]) -> &str {
    match order {
        [Order::Play { name, .. }] => name,
        other => panic!("{other:?}"),
    }
}

const RIGHT: Key = Key::Edit(crate::field::Edit::Right);
const END: Key = Key::Edit(crate::field::Edit::End);

fn guest(nick: &str) -> Online {
    Online { id: 7, nick: nick.into(), ping: 12, host: false }
}

/// Все кнопки главного меню ведут куда надо, а Esc возвращает; меню после этого точно такое же
#[test]
fn walks_through_the_menu() {
    let mut t = Table::new("walk");
    for (name, page) in [
        ("Продолжить", Page::Worlds), // миров ещё нет
        ("Одиночная игра", Page::Worlds),
        ("Сетевая игра", Page::Connect),
        ("Настройки", Page::Settings),
        ("Выход", Page::Quit),
        ("Игрок", Page::Profile),
    ] {
        t.hover(name);
        let was = t.said();
        t.click(name);
        assert_eq!(t.menu.page, page, "{name}");
        // За экранами миров и подключения главного меню нет, за боковыми панелями оно видно
        assert_eq!(t.sees("Версия"), !matches!(page, Page::Worlds | Page::Connect), "{name}");
        t.key(Key::Escape);
        assert_eq!(t.menu.page, Page::Main, "{name}: Esc");
        assert_eq!(t.said(), was, "{name}: меню изменилось");
    }
    t.click("Настройки");
    t.click_at([300.0, 780.0]);
    assert_eq!(t.menu.page, Page::Main, "щелчок мимо");
    t.key(Key::Down);
    t.click("Выход");
    assert_eq!(t.click("Выйти"), [Order::Quit]);
}

/// Панель выезжает справа с ветром, доезжает до места и уезжает обратно
#[test]
fn panels_slide_with_the_wind() {
    let mut t = Table::new("slide");
    assert_eq!(t.menu.breeze, None, "само меню появляется тихо");
    t.menu.show(Page::Settings);
    t.frame(Events::default());
    let start = t.ui.panel;
    assert!(start[0] > 1200.0 && t.menu.breeze.take().is_some());
    t.wait();
    let [x, y, w, h] = t.ui.panel;
    assert_eq!((x, w), (1280.0 * 0.95 - 435.0, 435.0));
    assert!(y >= 40.0 && y + h <= 760.5 && t.menu.breeze.is_none());
    t.menu.show(Page::Main);
    t.frame(Events::default());
    assert!(t.menu.leaving.is_some() && t.menu.breeze.take().is_some());
    t.wait();
    assert!(t.menu.leaving.is_none());
    // Миры и подключение не выезжают: они проявляются на месте и без ветра
    t.click("Одиночная игра");
    t.key(Key::Escape);
    assert!(t.menu.breeze.is_none());
}

#[test]
fn the_nick_is_saved_only_by_its_button() {
    let mut t = Table::new("nick");
    t.click("Игрок");
    t.key(Key::Text("Аня".into()));
    t.key(Key::Escape);
    assert_eq!((t.memory.settings.nick.as_str(), t.menu.nick.text()), ("", ""));
    t.click("Игрок");
    t.key(Key::Text("Аня".into()));
    t.click("Сохранить");
    assert_eq!((t.memory.settings.nick.as_str(), t.menu.page, t.menu.changed), ("Аня", Page::Main, true));
    t.find("Аня");
}

#[test]
fn curves_match_css() {
    assert_eq!((curve([0.2, 0.8, 0.2, 1.0], 0.0).round(), curve([0.2, 0.8, 0.2, 1.0], 1.0)), (0.0, 1.0));
    assert!((curve([0.42, 0.0, 1.0, 1.0], 0.5) - 0.315).abs() < 0.01);
}

/// Пауза — строго посередине любого окна, все действия в нужном порядке и на виду
#[test]
fn the_pause_is_in_the_middle() {
    let mut t = Table::paused("middle", true);
    for size in [(1280, 720), (1920, 1080), (2560, 1080), (3440, 1440), (800, 500), (1024, 600)] {
        t.size = size;
        t.wait();
        let [x, y, w, h] = t.ui.panel;
        let (sw, sh) = (size.0 as f32, size.1 as f32);
        assert!((x + w / 2.0 - sw / 2.0).abs() <= 0.5 && (y + h / 2.0 - sh / 2.0).abs() <= 0.5, "{size:?}: {:?}", t.ui.panel);
        assert!(x >= 0.0 && y >= 0.0 && x + w <= sw && y + h <= sh, "{size:?}");
        if size == (1920, 1080) {
            assert!((540.0..=580.0).contains(&w), "ширина {w}");
        }
        let said = t.said();
        let order = ["Пауза", "Мир 39", "Продолжить", "Настройки", "Открыть для сети", "Сложность", "Сохранить и выйти в меню"];
        let tops = order.map(|name| {
            let at = said.iter().find(|s| s.0.contains(name)).unwrap_or_else(|| panic!("{size:?}: нет «{name}»")).1;
            assert!(at[1] >= y && at[1] + at[3] <= y + h, "{size:?}: «{name}» не на виду");
            at[1]
        });
        assert!(tops.is_sorted(), "{size:?}: {tops:?}");
    }
}

/// Пауза с клавиатуры: выбор сразу на «Продолжить», стрелки ходят по кругу, возврат ставит выбор на прежнее место
#[test]
fn the_pause_by_keys() {
    let mut t = Table::paused("pause-keys", true);
    assert!(t.on("продолжить"));
    assert_eq!(t.key(Key::Enter), [Order::Resume]);
    assert_eq!(t.key(Key::Escape), [Order::Resume]);
    t.key(Key::Up);
    assert!(t.on("выйти"));
    assert_eq!(t.key(Key::Enter), [Order::Leave]);
    t.key(Key::Down);
    assert!(t.on("продолжить"));

    // Вложенные экраны: Esc возвращает по одному и к той же кнопке
    t.keys(&[Key::Down, Key::Enter]);
    assert_eq!(t.menu.page, Page::Settings);
    t.back_tab();
    t.back_tab();
    t.key(Key::Enter); // предпоследняя кнопка, до неё ещё прокрутить
    assert_eq!(t.menu.page, Page::Controls);
    assert!(t.key(Key::Escape).is_empty() && t.menu.page == Page::Settings);
    assert!(t.key(Key::Escape).is_empty() && t.menu.page == Page::Pause && t.on("настройки"));

    // Tab и Shift+Tab
    t.key(Key::Tab);
    assert!(t.on("сеть"));
    t.back_tab();
    assert!(t.on("настройки"));

    // Список сложности: Esc закрывает сначала его, а стрелки ходят внутри
    t.keys(&[Key::Down, Key::Down]);
    assert!(t.on("сложность мира"));
    t.key(Key::Enter);
    assert!(t.ui.list_shown());
    assert!(t.key(Key::Escape).is_empty() && !t.ui.list_shown() && t.menu.page == Page::Pause);
    assert_eq!(t.keys(&[Key::Enter, Key::Down, Key::Enter]), [Order::Difficulty(Difficulty::Normal)]);
}

/// Пауза мышью: выбор идёт за ней, ничего не сдвигается, щелчок мимо не считается
#[test]
fn the_pause_by_mouse() {
    let mut t = Table::paused("pause-mouse", true);
    let was = t.said();
    for (name, key) in [("Настройки", "настройки"), ("Открыть для сети", "сеть"), ("Сохранить и выйти в меню", "выйти")]
    {
        let at = t.find(name);
        t.frame(Events { at: Some([at[0] - 1.0, at[1]]), ..Events::default() });
        t.frame(Events { at: Some(at), ..Events::default() });
        assert!(t.on(key), "{name}");
        assert_eq!(t.written(), was, "под мышью что-то сдвинулось");
    }
    assert!(t.click_at([20.0, 20.0]).is_empty() && t.menu.page == Page::Pause);
    assert_eq!(t.click("Продолжить"), [Order::Resume]);
    t.click("Лёгкая");
    assert!(t.ui.list_shown());
    assert_eq!(t.click("Сложная"), [Order::Difficulty(Difficulty::Hard)]);
    assert_eq!(t.click("Сохранить и выйти в меню"), [Order::Leave]);
}

/// У гостя нет ни управления сервером, ни сложности, а выход называется иначе
#[test]
fn guests_have_their_own_pause() {
    let mut t = Table::paused("guest", false);
    t.game.as_mut().unwrap().players.push(guest("Хозяин"));
    for name in ["Открыть для сети", "Управление сервером", "Сложность", "Сохранить"]
    {
        assert!(!t.sees(name), "{name}");
    }
    assert!(t.sees("Игра по сети · игроков: 2 · время идёт"));
    assert_eq!(t.click("Отключиться"), [Order::Leave]);
}

/// Открыть для сети, раздать адрес, выгнать гостя, закрыть — и всё в том же мире
#[test]
fn the_server_is_managed_from_the_pause() {
    let mut t = Table::paused("server", true);
    assert!(!t.sees("время идёт"), "одиночный мир на паузе стоит");
    assert_eq!(t.click("Открыть для сети"), [Order::OpenLan]);
    assert!(t.click("Открываю…").is_empty(), "второй раз подряд");
    t.menu.opened("Не получилось: порт занят");
    assert!(t.sees("порт занят") && t.on("сеть"));
    assert_eq!(t.key(Key::Enter), [Order::OpenLan]);
    assert!(!t.sees("порт занят"));

    let at = lan::Address { adapter: "Radmin VPN".into(), address: [26, 1, 2, 3].into(), kind: "Radmin VPN" };
    t.game.as_mut().unwrap().lan = Some(Lan { port: 25570, addresses: vec![at] });
    t.menu.opened("");
    assert!(t.sees("Открыт для сети · игроков: 1 · время идёт"));
    t.click("Управление сервером");
    assert_eq!(t.menu.page, Page::Host);
    assert!(t.sees("26.1.2.3:25570") && t.sees("Пока только ты"));
    assert_eq!(t.click("Копировать"), [Order::Copy("26.1.2.3:25570".into())]);
    assert!(t.sees("Скопировано"));

    // Пока гостей нет, доступ закрывается сразу; с гостем — после вопроса, и выбрана «Отмена»
    assert_eq!(t.click("Закрыть доступ"), [Order::CloseLan]);
    assert!(t.menu.page == Page::Pause && t.on("сеть"));
    t.key(Key::Enter);
    t.game.as_mut().unwrap().players.push(guest("Боб"));
    assert!(t.sees("Игроки: 2") && t.sees("12 мс"));
    assert_eq!(t.click("Исключить"), [Order::Kick("Боб".into())]);
    assert!(t.click("Закрыть доступ").is_empty() && t.menu.page == Page::Ask);
    assert!(t.sees("Боб") && t.on("отмена"));
    assert!(t.key(Key::Enter).is_empty() && t.menu.page == Page::Host);
    t.click("Закрыть доступ");
    assert_eq!(t.click("Закрыть"), [Order::CloseLan]);
    assert_eq!(t.menu.page, Page::Pause);

    // Хозяин уходит, а гость ещё там
    assert!(t.click("Сохранить и выйти в меню").is_empty() && t.sees("Боб") && t.on("отмена"));
    assert!(t.key(Key::Escape).is_empty() && t.menu.page == Page::Pause && t.on("выйти"));
    t.key(Key::Enter);
    assert_eq!(t.click("Выйти"), [Order::Leave]);
}

/// «Сетевая игра» — сразу форма: ошибка объясняется, введённое остаётся
#[test]
fn connects_to_a_friend() {
    let mut t = Table::new("connect");
    t.click("Сетевая игра");
    assert!(t.on("адрес") && !t.sees("Создать"));
    assert!(t.key(Key::Enter).is_empty() && t.sees("Введи адрес:"));
    let to = |host: &str, port: u16| Address { host: host.into(), port, label: format!("{host}:{port}") };
    t.key(Key::Text("26.1.2.3".into()));
    assert_eq!(t.key(Key::Enter), [Order::Connect(to("26.1.2.3", 25565))]);
    assert_eq!(t.click("Подключиться"), [Order::Connect(to("26.1.2.3", 25565))]);

    t.menu.say(Status { text: "Подключение…".into(), back: Page::Connect, ..Status::default() });
    t.wait();
    t.menu.connect_failed("Сервер не отвечает.");
    assert!(t.sees("Сервер не отвечает.") && t.menu.address.text() == "26.1.2.3");

    // Адрес вместе с портом — тоже можно: порт сам встаёт на место
    t.key(Key::All);
    t.key(Key::Text("192.168.1.5:25570".into()));
    assert_eq!(t.key(Key::Enter), [Order::Connect(to("192.168.1.5", 25570))]);
    assert_eq!((t.menu.address.text(), t.menu.join_port.text()), ("192.168.1.5", "25570"));
    t.keys(&[Key::Tab, Key::All, Key::Text("99999".into())]);
    assert!(t.key(Key::Enter).is_empty() && t.sees("от 1 до 65535"));
    t.keys(&[Key::All, Key::Text("25565".into())]);
    t.menu.address.set("8.8.8.8");
    assert!(t.key(Key::Enter).is_empty() && t.sees("Это адрес из интернета"));

    let game = |name: &str, same| lan::Found {
        id: name.into(),
        address: [192, 168, 1, 9].into(),
        port: 25565,
        name: name.into(),
        players: 1,
        max: 8,
        version: "2.4.0".into(),
        same,
    };
    // Недавний адрес виден, пока эта игра не нашлась сама
    t.memory.recent = vec![("192.168.1.9:25565".into(), 1.0), ("192.168.1.7:25565".into(), 0.5)];
    assert!(t.sees("192.168.1.9:25565") && t.sees("192.168.1.7:25565"));
    t.found = Some(vec![game("Замок", true), game("Чужая версия", false)]);
    let said = t.said();
    assert!(said.iter().all(|s| s.0 != "192.168.1.9:25565") && said.iter().any(|s| s.0 == "192.168.1.7:25565"));
    assert!(t.click("Чужая версия").is_empty());
    assert_eq!(t.click("Замок"), [Order::Connect(to("192.168.1.9", 25565))]);
    t.key(Key::Escape);
    assert_eq!(t.menu.page, Page::Main);
    t.click("Сетевая игра");
    t.click("Назад");
    assert_eq!(t.menu.page, Page::Main);
}

#[test]
fn no_worlds_yet() {
    let mut t = Table::new("empty");
    t.click("Одиночная игра");
    assert!(t.sees("У тебя пока нет миров") && t.on("создать мир"));
    t.key(Key::Enter);
    assert!(t.menu.page == Page::NewWorld && t.on("название"));
    t.key(Key::Text("Дом".into()));
    assert_eq!(play(&t.key(Key::Enter)), "Дом");
    t.key(Key::Escape);
    assert_eq!(t.menu.page, Page::Worlds);
}

/// Мышь: щелчок выбирает, двойной запускает, «Играть» запускает сразу свою строку, а «…» — никогда
#[test]
fn worlds_by_mouse() {
    let mut t = Table::new("mouse");
    for (name, ago) in [("Старый", 90.0), ("Новый", 1.0), ("Средний", 30.0)] {
        t.world(name, ago);
    }
    t.click("Одиночная игра");
    let order: Vec<_> = t.menu.worlds.iter().map(|w| w.name.as_str()).collect();
    assert_eq!(order, ["Новый", "Средний", "Старый"]);
    assert_eq!(t.selected(), "Новый");

    let was = t.said();
    assert!(t.click("Средний").is_empty());
    assert_eq!(t.selected(), "Средний");
    assert_eq!(t.said(), was, "от выбора ничего не сдвигается");
    let at = t.find("Старый");
    assert_eq!(play(&t.press_at(at, true)), "Старый");

    // «Играть» первой строки — хотя выбрана другая
    let newest = t.menu.worlds[0].id.clone();
    let first = t.place(("играть", &newest));
    t.click("Средний");
    assert_eq!(play(&t.click_at(first)), "Новый");

    // «…» первой строки
    t.click("Средний");
    let more = t.place(("ещё", &newest));
    assert!(t.press_at(more, true).is_empty(), "двойной щелчок по «…» не запускает мир");
    assert!(t.sees("Переименовать") && t.menu.more.is_some());
    assert!(t.click_at([30.0, 30.0]).is_empty() && t.menu.more.is_none() && t.menu.page == Page::Worlds);
    t.click_at(more);
    t.click("Переименовать");
    assert!(t.menu.page == Page::NewWorld && t.menu.name.text() == "Новый");
    t.key(Key::Text("Замок".into()));
    t.click("Сохранить");
    assert!(t.menu.page == Page::Worlds && t.selected() == "Замок");
}

/// То же с клавиатуры: стрелки ходят по карточкам и их кнопкам, удаление по умолчанию отменяется
#[test]
fn worlds_by_keys() {
    let mut t = Table::new("keys");
    for (name, ago) in [("Раз", 1.0), ("Два", 2.0), ("Три", 3.0)] {
        t.world(name, ago);
    }
    t.click("Одиночная игра");
    assert_eq!(play(&t.key(Key::Enter)), "Раз");
    assert_eq!(play(&t.keys(&[Key::Down, Key::Enter])), "Два");
    assert_eq!(play(&t.keys(&[RIGHT, Key::Enter])), "Два");
    assert!(t.keys(&[RIGHT, Key::Enter]).is_empty() && t.on("переименовать"));
    t.key(Key::Escape);
    let two = t.menu.selected.clone().unwrap();
    assert!(t.menu.page == Page::Worlds && t.menu.more.is_none() && t.on(("ещё", &two)));

    // Удаление: имя мира на виду, выбрана «Отмена», мир цел
    t.keys(&[Key::Enter, Key::Down, Key::Enter]);
    assert!(t.menu.page == Page::Ask && t.sees("«Два»") && t.sees("потеряны") && t.on("отмена"));
    t.key(Key::Enter);
    assert!(t.menu.page == Page::Worlds && t.selected() == "Два" && worlds::list(&t.root).len() == 3);
    t.keys(&[RIGHT, RIGHT, Key::Enter, Key::Down, Key::Enter, RIGHT, Key::Enter]);
    assert!(worlds::list(&t.root).len() == 2 && t.selected() == "Три");

    // Вверх от первой карточки — шапка, вниз — обратно к выбранной
    t.keys(&[Key::Up, Key::Up]);
    assert!(t.on("назад"));
    t.key(Key::Down);
    assert_eq!((t.selected(), t.on(("мир", t.menu.selected.as_ref().unwrap()))), ("Раз", true));
    t.keys(&[Key::Tab, Key::Tab, Key::Tab]);
    assert_eq!(t.selected(), "Три");
    t.key(Key::Escape);
    assert_eq!(t.menu.page, Page::Main);
}

/// Двести миров: до последнего можно дойти, выбранная карточка всегда видна целиком, прокрутка переживает окошко
#[test]
fn two_hundred_worlds() {
    let mut t = Table::new("many");
    for n in 0..200 {
        t.world(&format!("Мир {n}"), f64::from(n));
    }
    let from = std::time::Instant::now();
    t.click("Одиночная игра");
    println!("список из 200 миров вместе с полусотней кадров: {:.0} мс", from.elapsed().as_secs_f64() * 1e3);
    let whole = |t: &mut Table, name: &str| {
        let ([_, top, _, h], said) = (t.ui.panel, t.said());
        let at = said.iter().find(|s| s.0 == name).unwrap_or_else(|| panic!("«{name}» не видно")).1;
        assert!(at[1] > top + 110.0 && at[1] < top + h - 60.0, "{name}: {at:?}");
    };
    t.key(END);
    assert_eq!(t.selected(), "Мир 199");
    whole(&mut t, "Мир 199");
    t.key(Key::PageUp);
    assert_eq!(t.selected(), "Мир 195");
    whole(&mut t, "Мир 195");
    let was = t.said();
    t.keys(&[RIGHT, RIGHT, Key::Enter, Key::Enter]);
    assert_eq!(t.menu.page, Page::NewWorld);
    assert!(was.iter().filter(|s| s.0.starts_with("Мир ")).all(|s| t.said().contains(s)), "список под окошком уехал");
    t.key(Key::Escape);
    assert_eq!(t.said(), was);
    assert_eq!(play(&t.key(Key::Enter)), "Мир 195");
}

/// Длинное название обрезано многоточием, а целиком — в подсказке под мышью и под выбором
#[test]
fn long_names_are_cut() {
    let mut t = Table::new("long");
    let name = "Щ".repeat(worlds::NAME_MAX);
    t.world("Первый", 1.0);
    t.world(&name, 2.0);
    t.click("Одиночная игра");
    let cut = t.said().into_iter().find(|s| s.0.starts_with("ЩЩ")).unwrap();
    assert!(cut.0.ends_with('…') && !t.sees(&name));
    t.frame(Events { at: Some([cut.1[0] + 5.0, cut.1[1] + 5.0]), ..Events::default() });
    assert!(t.ui.said.as_ref().unwrap().iter().any(|s| s.0 == name), "под мышью");
    t.key(Key::Down);
    assert!(t.sees(&name), "под выбором");
}
