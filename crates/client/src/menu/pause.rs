//! Пауза, управление своим сервером, вопросы с отменой и подключение к другу.

use dreamland_art::front::Sign;

use super::*;
use crate::board::{
    self, BRIGHT, CREAM, DANGER, FIELD, GLASS, GOLD, HOVER, Plank, SAND, Sheet, TROUBLE, WALL, plank, sheet, slab,
};
use crate::ui::{Font, Roam, id};

const RULE: [u8; 4] = rgb(0x9d_a874);
const THIN: [u8; 4] = rgb(0x71_8462);

/// Вопрос, на который можно ответить «Отмена»
pub(super) struct Question {
    pub title: &'static str,
    /// О чём речь: название мира
    pub name: String,
    pub text: String,
    pub yes: &'static str,
    pub act: Act,
    pub back: Page,
}

/// Что сделать, если да
pub(super) enum Act {
    Order(Order),
    /// Удалить мир
    Delete(String),
}

/// «адрес:порт» — на две части; у IPv6 порт отделяют скобки
fn split_port(text: &str) -> (&str, Option<&str>) {
    let text = text.trim();
    match text.rsplit_once(':') {
        Some((host, port))
            if !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()) && (!host.contains(':') || host.ends_with(']')) =>
        {
            (host, Some(port))
        }
        _ => (text, None),
    }
}

impl Menu {
    pub(super) fn pause(&mut self, ui: &mut Ui, desk: &mut Desk) {
        let Some(g) = &desk.game else { return };
        let (mut act, mut level) = (0, None);
        let mode = if g.creative { "Творчество" } else { "Выживание" };
        let net = match (g.mine, g.lan.is_some()) {
            (true, false) => None,
            (true, true) => Some("Открыт для сети"),
            (false, _) => Some("Игра по сети"),
        };
        let net = net.map(|n| format!("{n} · игроков: {} · время идёт", g.players.len() + 1));
        sheet(ui, "пауза", 580.0, GLASS, Roam::Mouse, |f| {
            f.title("Пауза", 6.0);
            f.space(8.0);
            // Длинное название уступает место режиму
            let line = font((25.0 * f.k).max(12.0), 600, SAND, &[]);
            let tail = format!("  •  {mode}");
            let room = f.w - f.ui.measure(&tail, &line, None)[0];
            let name = f.ui.shorten(g.world, &line, room);
            let at = f.place(33.0);
            f.ui.label(at, &format!("{}{tail}", name.as_deref().unwrap_or(g.world)), &line, To::Middle);
            if let Some(net) = &net {
                f.space(3.0);
                f.line(net, 20.0, GOLD, To::Middle);
            }
            f.space(19.0);
            f.rule(RULE);
            f.space(29.0);
            if f.plank("продолжить", 70.0, &plank("Продолжить").sign(Sign::Play)) {
                act = 1;
            }
            f.space(18.0);
            if f.plank("настройки", 67.0, &plank("Настройки").sign(Sign::Gear)) {
                act = 2;
            }
            if g.mine {
                f.space(18.0);
                let text = match (g.lan, self.opening) {
                    (Some(_), _) => "Управление сервером",
                    (None, true) => "Открываю…",
                    (None, false) => "Открыть для сети",
                };
                if f.plank("сеть", 67.0, &plank(text).sign(Sign::Computers).on(!self.opening)) {
                    act = 3;
                }
                if !self.lan_trouble.is_empty() {
                    f.space(8.0);
                    f.text(&self.lan_trouble, 18.0, TROUBLE, To::Middle);
                }
                f.space(25.0);
                let [x, y, w, h] = f.place(50.0);
                let (k, side) = (f.k, 325.0 * f.k);
                f.ui.label(
                    [x + 6.0 * k, y, w - side - 12.0 * k, h],
                    "Сложность",
                    &font((23.0 * k).max(12.0), 600, CREAM, &[]),
                    To::Left,
                );
                let n = f.select_in("сложность мира", [x + w - side, y, side, h], &LEVELS, g.difficulty as usize);
                level = level.or(n);
            }
            f.space(27.0);
            f.rule(THIN);
            f.space(27.0);
            let out = if g.mine { "Сохранить и выйти в меню" } else { "Отключиться" };
            if f.plank("выйти", 66.0, &plank(out).sign(Sign::Door)) {
                act = 4;
            }
        });
        if let Some(n) = level {
            self.orders.push(Order::Difficulty(Difficulty::ALL[n]));
        }
        match act {
            1 => self.orders.push(Order::Resume),
            2 => self.from_game(),
            3 if g.lan.is_some() => self.show(Page::Host),
            3 => {
                self.opening = true;
                self.lan_trouble.clear();
                self.orders.push(Order::OpenLan);
            }
            4 => {
                let guests = guests(g);
                if guests.is_empty() {
                    self.orders.push(Order::Leave);
                } else {
                    self.ask_leave(&guests, Order::Leave);
                }
            }
            _ => {}
        }
    }

    /// Хозяин уходит, а в мире гости: предупредить
    pub fn ask_leave(&mut self, guests: &str, order: Order) {
        let quit = order == Order::Quit;
        self.question = Some(Question {
            title: if quit { "Закрыть игру?" } else { "Выйти в меню?" },
            name: String::new(),
            text: format!("Мир открыт для сети. Вместе с тобой из него выйдут: {guests}. Прогресс сохранится."),
            yes: "Выйти",
            act: Act::Order(order),
            back: Page::Pause,
        });
        self.show(Page::Ask);
    }

    /// На экране уже вопрос, закрыть ли игру
    pub fn asks_to_quit(&self) -> bool {
        self.page == Page::Ask && self.question.as_ref().is_some_and(|q| matches!(q.act, Act::Order(Order::Quit)))
    }

    /// Чем кончилось «Открыть для сети»: пусто — открыт
    pub fn opened(&mut self, trouble: &str) {
        self.opening = false;
        self.lan_trouble = trouble.to_owned();
    }

    pub(super) fn host_page(&mut self, ui: &mut Ui, desk: &mut Desk) {
        let Some(g) = &desk.game else { return };
        let Some(lan) = g.lan else { return self.show(Page::Pause) };
        let (mut act, mut copy, mut kick) = (0, None, None);
        let now = ui.now;
        let copied = self.copied_address.as_ref().filter(|c| now < c.1).map(|c| c.0.clone());
        sheet(ui, "сервер", 640.0, GLASS, Roam::Mouse, |f| {
            f.title("Управление сервером", 5.0);
            f.space(6.0);
            f.line(g.world, 23.0, SAND, To::Middle);
            f.space(14.0);
            f.rule(RULE);
            f.space(18.0);
            f.line("Адрес для друзей", 20.0, GOLD, To::Left);
            f.space(8.0);
            for a in &lan.addresses {
                let text = format!("{}:{}", a.address, lan.port);
                let done = copied.as_ref() == Some(&text);
                let button = plank(if done { "Скопировано" } else { "Копировать" }).size(18.0);
                let note = if a.kind == a.adapter { a.kind.to_string() } else { format!("{} · {}", a.kind, a.adapter) };
                if row(f, 60.0, &text, &note, true, ("копировать", &text), 156.0, &button) {
                    copy = Some(text);
                }
                f.space(10.0);
            }
            if lan.addresses.is_empty() {
                let text = "Сеть не найдена. Подключи компьютер к локальной сети или включи Radmin VPN.";
                f.text(text, 18.0, SAND, To::Left);
                f.space(10.0);
            }
            f.space(10.0);
            f.line(&format!("Игроки: {}", g.players.len() + 1), 20.0, GOLD, To::Left);
            f.space(8.0);
            for p in &g.players {
                let button = Plank { lit: DANGER, ..plank("Исключить").size(18.0) };
                let ping = format!("{} мс", p.ping);
                if row(f, 52.0, &p.nick, &ping, false, ("исключить", &p.nick), 146.0, &button) {
                    kick = Some(p.nick.clone());
                }
                f.space(8.0);
            }
            if g.players.is_empty() {
                let text = "Пока только ты. Отправь другу адрес: он вводит его в главном меню, в разделе «Сетевая игра».";
                f.text(text, 18.0, SAND, To::Left);
            }
            f.space(20.0);
            f.rule(THIN);
            f.space(22.0);
            let row = [
                ("закрыть доступ", Plank { lit: DANGER, ..plank("Закрыть доступ").size(23.0) }),
                ("назад", plank("Назад").size(23.0)),
            ];
            if let Some(n) = f.planks(62.0, &row) {
                act = n + 1;
            }
        });
        if let Some(a) = copy {
            self.orders.push(Order::Copy(a.clone()));
            self.copied_address = Some((a, now + 2.5));
        }
        if let Some(nick) = kick {
            self.orders.push(Order::Kick(nick));
        }
        match act {
            1 => {
                let guests = guests(g);
                if guests.is_empty() {
                    self.orders.push(Order::CloseLan);
                    self.back();
                } else {
                    self.question = Some(Question {
                        title: "Закрыть доступ?",
                        name: String::new(),
                        text: format!("Из мира выйдут: {guests}. Ты останешься в нём и продолжишь играть в одиночку."),
                        yes: "Закрыть",
                        act: Act::Order(Order::CloseLan),
                        back: Page::Host,
                    });
                    self.show(Page::Ask);
                }
            }
            2 => self.back(),
            _ => {}
        }
    }

    pub(super) fn ask_page(&mut self, ui: &mut Ui) {
        let Some(q) = &self.question else { return self.show(Page::Main) };
        let mut hit = None;
        sheet(ui, "вопрос", 640.0, WALL, Roam::Mouse, |f| {
            f.title(q.title, 5.5);
            f.space(14.0);
            f.rule(RULE);
            f.space(20.0);
            if !q.name.is_empty() {
                f.line(&format!("«{}»", q.name), 28.0, GOLD, To::Middle);
                f.space(6.0);
            }
            f.text(&q.text, 22.0, CREAM, To::Middle);
            f.space(26.0);
            let row = [("отмена", plank("Отмена").size(24.0)), ("да", Plank { lit: DANGER, ..plank(q.yes).size(24.0) })];
            let n = f.planks(64.0, &row);
            hit = hit.or(n);
        });
        match hit {
            Some(0) => self.back(),
            Some(_) => {
                let Some(q) = self.question.take() else { return };
                match q.act {
                    Act::Order(Order::CloseLan) => {
                        self.orders.push(Order::CloseLan);
                        self.returning = true;
                        self.show(Page::Pause);
                    }
                    Act::Order(order) => {
                        self.show(q.back);
                        self.orders.push(order);
                    }
                    Act::Delete(id) => self.delete(&id),
                }
            }
            None => {}
        }
    }

    /// Адрес и порт из полей; «адрес:порт» в одном поле тоже годится
    fn connect_typed(&mut self) {
        let typed = self.address.text().to_owned();
        if let (host, Some(port)) = split_port(&typed) {
            self.address.set(host);
            self.join_port.set(port);
        }
        let host = self.address.text().trim().to_owned();
        if host.is_empty() {
            self.error = "Введи адрес: друг видит его в паузе, в «Управлении сервером».".into();
            return;
        }
        match self.join_port.text().trim().parse::<u16>() {
            Ok(port) if port > 0 => {
                let host = if host.contains(':') { format!("[{}]", host.trim_matches(['[', ']'])) } else { host };
                self.connect(&format!("{host}:{port}"));
            }
            _ => self.error = "Порт — это число от 1 до 65535. Обычно 25565.".into(),
        }
    }

    pub(super) fn connect_page(&mut self, ui: &mut Ui, desk: &mut Desk) {
        let (mut go, mut back, mut pick, mut forget) = (false, false, None, None);
        let known = |a: &String| parse_address(a).is_ok_and(|a| is_lan_host(&a.host));
        let recent: Vec<String> = desk.memory.recent.iter().map(|r| r.0.clone()).filter(known).collect();
        let found = desk.found;
        sheet(ui, "подключиться", 660.0, GLASS, Roam::Seen, |f| {
            f.title("Сетевая игра", 6.0);
            f.space(6.0);
            f.text("Введи адрес друга, чтобы подключиться по локальной сети или через Radmin VPN", 20.0, SAND, To::Middle);
            f.space(16.0);
            f.rule(RULE);
            f.space(18.0);
            let (gap, narrow) = (14.0 * f.k, 140.0 * f.k);
            let note = font((19.0 * f.k).max(12.0), 600, SAND, &[]);
            let [x, y, w, h] = f.place(25.0);
            let port = x + w - narrow;
            f.ui.label([x, y, port - x, h], "Адрес", &note, To::Left);
            f.ui.label([port, y, narrow, h], "Порт", &note, To::Left);
            f.space(4.0);
            let [x, y, w, h] = f.place(56.0);
            go |= f.field_in("адрес", [x, y, w - narrow - gap, h], &mut self.address, "192.168.1.5");
            go |= f.field_in("порт", [port, y, narrow, h], &mut self.join_port, "25565");
            // Место для ошибки есть всегда: кнопки из-за неё не прыгают
            f.space(8.0);
            let trouble = Font { line: 1.25, ..font((18.0 * f.k).max(12.0), 600, TROUBLE, &[]) };
            let at = f.place(2.0 * 1.25 * trouble.size / f.k + 3.0);
            f.ui.paragraph(at, &self.error, &trouble);
            f.space(8.0);
            let row = [
                ("подключиться", Plank { face: BRIGHT, lit: BRIGHT, ..plank("Подключиться").size(24.0) }),
                ("назад", plank("Назад").size(24.0)),
            ];
            match f.planks(64.0, &row) {
                Some(0) => go = true,
                Some(_) => back = true,
                None => {}
            }
            f.space(20.0);
            f.line("Игры рядом", 20.0, GOLD, To::Left);
            f.space(8.0);
            f.listing("рядом", 154.0, |f| {
                for g in found.unwrap_or_default() {
                    let place = format!("{}:{}", g.address, g.port);
                    let mut about = format!("{place} · игроков {} из {}", g.players, g.max);
                    if !g.same {
                        about += &format!(" · нужна версия {}", g.version);
                    }
                    if choice(f, ("игра", &g.id), &g.name, &about, g.same) {
                        pick = Some(place);
                    }
                }
                // Недавний адрес, по которому игра нашлась и сама, второй раз не нужен
                let here = |a: &&String| found.unwrap_or_default().iter().all(|g| format!("{}:{}", g.address, g.port) != **a);
                for a in recent.iter().filter(here) {
                    let [x, y, w, h] = f.place(46.0);
                    let cross = h;
                    let area = [x, y, w - cross - 8.0 * f.k, h];
                    if entry(f, id(("недавний", a)), area, a, "недавний", true) {
                        pick = Some(a.clone());
                    }
                    if plank("×").size(24.0).show(f.ui, id(("убрать", a)), [x + w - cross, y, cross, h], f.k) {
                        forget = Some(a.clone());
                    }
                    f.space(8.0);
                }
                if found.unwrap_or_default().is_empty() && recent.is_empty() {
                    let text = match found {
                        None => "Ищу открытые миры в твоей сети…",
                        Some(_) => "Пока никого. Друг открывает паузу и нажимает «Открыть для сети» — его мир появится здесь.",
                    };
                    f.text(text, 18.0, SAND, To::Left);
                }
            });
        });
        if let Some(a) = forget {
            desk.memory.forget(&a);
            self.changed = true;
        }
        if back {
            self.back();
        } else if let Some(a) = pick {
            if let (host, Some(port)) = split_port(&a) {
                self.address.set(host);
                self.join_port.set(port);
            }
            self.connect(&a);
        } else if go {
            self.connect_typed();
        }
    }
}

/// Кто у хозяина в гостях, через запятую
fn guests(g: &Game) -> String {
    let guests = g.players.iter().filter(|_| g.lan.is_some());
    guests.map(|p| p.nick.as_str()).collect::<Vec<_>>().join(", ")
}

/// Строка со сведениями слева и кнопкой справа
#[expect(clippy::too_many_arguments)]
fn row(f: &mut Sheet, h: f32, name: &str, note: &str, mono: bool, key: (&str, &str), side: f32, button: &Plank) -> bool {
    let [x, y, w, h] = f.place(h);
    let (k, side) = (f.k, side * f.k);
    slab(f.ui, [x, y, w, h], &FIELD, k);
    let room = w - side - 36.0 * k;
    let big = Font { mono, ..font((22.0 * k).max(12.0), 700, CREAM, &[]) };
    let small = font((15.0 * k).max(11.0), 600, SAND, &[]);
    f.ui.label([x + 16.0 * k, y + 0.08 * h, room, 0.5 * h], name, &big, To::Left);
    f.ui.label([x + 16.0 * k, y + 0.55 * h, room, 0.36 * h], note, &small, To::Left);
    let pad = 7.0 * k;
    button.show(f.ui, id(key), [x + w - side - pad, y + pad, side, h - 2.0 * pad], k)
}

/// Игра или адрес, к которым подключаются щелчком
fn entry(f: &mut Sheet, me: u64, area: [f32; 4], name: &str, note: &str, on: bool) -> bool {
    let k = f.k;
    let t = f.ui.touch(me, area, true);
    let face = if !on {
        FIELD
    } else if t.focus {
        board::CHOSEN
    } else if t.hover {
        HOVER
    } else {
        FIELD
    };
    slab(f.ui, area, &face, k);
    let [x, y, w, h] = area;
    let (big, small) = (font((20.0 * k).max(12.0), 700, CREAM, &[]), font((15.0 * k).max(11.0), 600, SAND, &[]));
    if !on {
        f.ui.fade(0.5);
    }
    let side = f.ui.measure(note, &small, None)[0].min(0.6 * w);
    f.ui.label([x + 16.0 * k, y, w - side - 40.0 * k, h], name, &big, To::Left);
    f.ui.label([x + w - side - 14.0 * k, y, side + 1.0, h], note, &small, To::Right);
    if !on {
        f.ui.unfade();
    }
    t.click && on
}

fn choice(f: &mut Sheet, key: (&str, &str), name: &str, note: &str, on: bool) -> bool {
    let area = f.place(46.0);
    let hit = entry(f, id(key), area, name, note, on);
    f.space(8.0);
    hit
}

#[cfg(test)]
mod tests {
    use super::split_port;

    #[test]
    fn address_and_port_in_one_line() {
        assert_eq!(split_port(" 192.168.1.5:25570 "), ("192.168.1.5", Some("25570")));
        assert_eq!(split_port("26.1.2.3"), ("26.1.2.3", None));
        assert_eq!(split_port("fd00::1"), ("fd00::1", None));
        assert_eq!(split_port("[fd00::1]:7"), ("[fd00::1]", Some("7")));
        assert_eq!(split_port("дом:"), ("дом:", None));
    }
}
