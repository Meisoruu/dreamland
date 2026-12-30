//! Управление: какая клавиша или кнопка мыши за что отвечает. Клавиши по умолчанию записаны только здесь; остальной
//! код спрашивает действия по имени и берёт подписи для подсказок отсюда.
//!
//! Клавиша — место на клавиатуре («KeyW», «F5»), раскладка не важна. Кнопки мыши — «Mouse0»…«Mouse4», колесо —
//! «WheelUp» и «WheelDown». Левый и правый Shift (Ctrl, Alt) — одна клавиша. Сочетание — «Ctrl+KeyQ».

use std::collections::{HashMap, HashSet};

use serde_json::{Map, Value, json};

/// Где действует клавиша. В разных местах одна и та же может значить разное, это не конфликт
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Place {
    /// В мире
    Play,
    /// В окне инвентаря
    Window,
    /// В строке чата и полях меню
    Text,
}

#[derive(Debug)]
pub struct Action {
    pub id: &'static str,
    pub title: &'static str,
    /// Обычные клавиши: основная и запасная
    pub keys: [Option<&'static str>; 2],
    pub place: Place,
    /// Что показать, когда клавиши нет
    pub empty: Option<&'static str>,
}

#[derive(Debug)]
pub struct Group {
    pub title: &'static str,
    pub actions: &'static [Action],
}

const fn act(id: &'static str, title: &'static str, main: &'static str) -> Action {
    Action { id, title, keys: [if main.is_empty() { None } else { Some(main) }, None], place: Place::Play, empty: None }
}
const fn two(id: &'static str, title: &'static str, main: &'static str, extra: &'static str) -> Action {
    Action { id, title, keys: [Some(main), Some(extra)], place: Place::Play, empty: None }
}
const fn at(place: Place, a: Action) -> Action {
    Action { place, ..a }
}

pub static GROUPS: [Group; 7] = [
    Group {
        title: "Движение",
        actions: &[
            two("forward", "Вперёд", "KeyW", "ArrowUp"),
            two("back", "Назад", "KeyS", "ArrowDown"),
            two("left", "Влево", "KeyA", "ArrowLeft"),
            two("right", "Вправо", "KeyD", "ArrowRight"),
            act("jump", "Прыжок, подъём на уступ, полёт вверх", "Space"),
            act("sneak", "Присесть, в полёте — вниз", "Shift"),
            act("sprint", "Бег (держать)", "Ctrl"),
            // Без своей клавиши — двойной прыжок
            Action { empty: Some("2 × {jump}"), ..act("fly", "Взлёт и посадка", "") },
        ],
    },
    Group {
        title: "Действия",
        actions: &[
            act("attack", "Атака, добыча блока", "Mouse0"),
            act("use", "Взаимодействие, поставить блок", "Mouse2"),
            act("pick", "Взять блок под прицелом", "Mouse1"),
            act("drop", "Выбросить предмет", "KeyQ"),
            act("dropAll", "Выбросить всю стопку", "Ctrl+KeyQ"),
        ],
    },
    Group {
        title: "Предметы",
        actions: &[
            act("inventory", "Инвентарь", "KeyE"),
            act("slot1", "Ячейка 1", "Digit1"),
            act("slot2", "Ячейка 2", "Digit2"),
            act("slot3", "Ячейка 3", "Digit3"),
            act("slot4", "Ячейка 4", "Digit4"),
            act("slot5", "Ячейка 5", "Digit5"),
            act("slot6", "Ячейка 6", "Digit6"),
            act("slot7", "Ячейка 7", "Digit7"),
            act("slot8", "Ячейка 8", "Digit8"),
            act("slot9", "Ячейка 9", "Digit9"),
            act("slotNext", "Следующая ячейка", "WheelDown"),
            act("slotPrev", "Предыдущая ячейка", "WheelUp"),
        ],
    },
    Group {
        title: "В окне инвентаря",
        actions: &[
            at(Place::Window, act("invTake", "Взять или положить стопку", "Mouse0")),
            at(Place::Window, act("invHalf", "Взять половину, положить одну штуку", "Mouse2")),
            at(Place::Window, act("invMove", "Быстро перенести (вместе с «взять»)", "Shift")),
        ],
    },
    Group {
        title: "Вид и меню",
        actions: &[
            act("camera", "Смена камеры", "F5"),
            act("pause", "Пауза, закрыть окно", "Escape"),
            act("players", "Список игроков (держать)", "Tab"),
            act("map", "Мини-карта", "KeyM"),
            two("mapZoomIn", "Карта ближе", "Equal", "NumpadAdd"),
            two("mapZoomOut", "Карта дальше", "Minus", "NumpadSubtract"),
        ],
    },
    Group {
        title: "Чат",
        actions: &[
            two("chat", "Открыть чат", "KeyT", "Enter"),
            at(Place::Text, two("chatSend", "Отправить, подтвердить ввод", "Enter", "NumpadEnter")),
            at(Place::Text, act("chatClose", "Закрыть чат", "Escape")),
        ],
    },
    Group {
        title: "Отладка",
        actions: &[
            act("debug", "Отладочный экран", "F3"),
            act("caves", "Пещеры на отладочном экране", "F4"),
            act("caveKind", "Пещеры: что искать", "Alt+KeyB"),
            act("caveFind", "Пещеры: найти", "Alt+KeyN"),
            act("caveGo", "Пещеры: перейти", "Alt+KeyT"),
            act("mobs", "Панель овец и врагов", "F9"),
            act("sheepFace", "Лицо ближайшей овцы", "F7"),
            act("sheepFaceOff", "Вернуть лицо овцы", "Shift+F7"),
            act("sheepAnim", "Анимация ближайшей овцы", "F8"),
            act("sheepAnimOff", "Вернуть анимацию овцы", "Shift+F8"),
        ],
    },
];

pub fn actions() -> impl Iterator<Item = &'static Action> {
    GROUPS.iter().flat_map(|g| g.actions)
}

pub fn action(id: &str) -> &'static Action {
    actions().find(|a| a.id == id).unwrap_or_else(|| panic!("нет действия {id}"))
}

/// Нажатая клавиша или кнопка вместе с зажатыми Ctrl, Alt и Shift
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Press<'a> {
    /// Место на клавиатуре: ShiftLeft и ShiftRight — разные
    pub code: &'a str,
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
}

const MODS: [&str; 3] = ["Ctrl", "Alt", "Shift"];
/// У колеса нет «зажато»: щелчок держит действие столько секунд
const PULSE: f64 = 0.12;

/// Левая и правая — одна клавиша
pub fn plain(code: &str) -> &str {
    match code {
        "ControlLeft" | "ControlRight" => "Ctrl",
        "AltLeft" | "AltRight" => "Alt",
        "ShiftLeft" | "ShiftRight" => "Shift",
        "MetaLeft" | "MetaRight" => "Meta",
        _ => code,
    }
}

fn sides(code: &str) -> [&str; 2] {
    match code {
        "Ctrl" => ["ControlLeft", "ControlRight"],
        "Alt" => ["AltLeft", "AltRight"],
        "Shift" => ["ShiftLeft", "ShiftRight"],
        _ => [code, code],
    }
}

impl Press<'_> {
    fn holds(&self, modifier: &str) -> bool {
        match modifier {
            "Ctrl" => self.ctrl,
            "Alt" => self.alt,
            _ => self.shift,
        }
    }

    /// Нажатие целиком: «Ctrl+KeyQ»
    pub fn combo(&self) -> String {
        let code = plain(self.code);
        let mods = MODS.iter().copied().filter(|&m| m != code && self.holds(m));
        mods.chain([code]).collect::<Vec<_>>().join("+")
    }
}

pub fn is_modifier(code: &str) -> bool {
    MODS.contains(&plain(code))
}

/// Клавиша набирает или правит текст: в поле ввода она не должна управлять игрой
pub fn types_text(code: &str) -> bool {
    let named = ["Escape", "Enter", "NumpadEnter", "Tab", "Insert", "PageUp", "PageDown", "Pause", "ScrollLock", "ContextMenu"];
    let function = code.strip_prefix('F').is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
    !(named.contains(&code) || function || ["Mouse1", "Mouse2", "Mouse3", "Mouse4"].contains(&code))
}

/// Название и короткая подпись: на ячейках панели место есть только для двух-трёх знаков
fn name(code: &str) -> (String, String) {
    let known = match code {
        "Space" => ("Пробел", "Пр"),
        "Escape" => ("Esc", ""),
        "Delete" => ("Del", ""),
        "Insert" => ("Ins", ""),
        "PageUp" => ("Page Up", ""),
        "PageDown" => ("Page Down", ""),
        "CapsLock" => ("Caps Lock", ""),
        "NumLock" => ("Num Lock", ""),
        "ScrollLock" => ("Scroll Lock", ""),
        "ContextMenu" => ("Меню", ""),
        "ArrowUp" => ("↑", ""),
        "ArrowDown" => ("↓", ""),
        "ArrowLeft" => ("←", ""),
        "ArrowRight" => ("→", ""),
        "Minus" => ("−", ""),
        "Equal" => ("=", ""),
        "BracketLeft" => ("[", ""),
        "BracketRight" => ("]", ""),
        "Backslash" | "IntlBackslash" => ("\\", ""),
        "Semicolon" => (";", ""),
        "Quote" => ("'", ""),
        "Backquote" => ("`", ""),
        "Comma" => (",", ""),
        "Period" => (".", ""),
        "Slash" => ("/", ""),
        "NumpadAdd" => ("Num +", ""),
        "NumpadSubtract" => ("Num −", ""),
        "NumpadMultiply" => ("Num *", ""),
        "NumpadDivide" => ("Num /", ""),
        "NumpadDecimal" => ("Num .", ""),
        "NumpadEnter" => ("Num Enter", ""),
        "Mouse0" => ("ЛКМ", ""),
        "Mouse1" => ("СКМ", ""),
        "Mouse2" => ("ПКМ", ""),
        "Mouse3" => ("Мышь 4", "М4"),
        "Mouse4" => ("Мышь 5", "М5"),
        "WheelUp" => ("Колесо вверх", "К↑"),
        "WheelDown" => ("Колесо вниз", "К↓"),
        "Shift" => ("Shift", "⇧"),
        _ => ("", ""),
    };
    let long = if known.0.is_empty() {
        let short = code.strip_prefix("Key").or(code.strip_prefix("Digit")).unwrap_or(code);
        short.strip_prefix("Numpad").map_or(short.to_owned(), |n| format!("Num {n}"))
    } else {
        known.0.to_owned()
    };
    let short =
        if known.1.is_empty() { long.strip_prefix("Num ").map_or(long.clone(), |n| format!("N{n}")) } else { known.1.into() };
    (long, short)
}

/// Подпись клавиши: «Ctrl + Q», «Пробел», «ПКМ»
pub fn key_label(key: &str, short: bool) -> String {
    let names = key.split('+').map(name).map(|(long, brief)| if short { brief } else { long });
    names.collect::<Vec<_>>().join(if short { "+" } else { " + " })
}

/// Почему эту клавишу нельзя назначить действию; None — можно
pub fn refusal(id: &str, key: &str) -> Option<&'static str> {
    if key.contains("Meta") {
        return Some(if cfg!(windows) {
            "Клавишу Windows занимает сама система. Выберите другую."
        } else {
            "Клавишу Super занимает сама система. Выберите другую."
        });
    }
    let code = key.rsplit('+').next().unwrap_or(key);
    let mouse = code.starts_with("Mouse") || code.starts_with("Wheel");
    let writes = types_text(code) && !key.starts_with("Ctrl+") && !key.starts_with("Alt+");
    if action(id).place == Place::Text && (mouse || writes) {
        return Some("Здесь набирают текст. Подойдёт клавиша, которая его не вводит: Enter, Esc, Tab, F1–F12.");
    }
    None
}

pub type Pair = [Option<String>; 2];

/// Ровно две клавиши — основная и запасная, без повторов; пустое место — в конце
fn pair(keys: impl IntoIterator<Item = Option<String>>) -> Pair {
    let mut out = [None, None];
    let mut n = 0;
    for key in keys.into_iter().flatten() {
        if n < 2 && !out.contains(&Some(key.clone())) {
            out[n] = Some(key);
            n += 1;
        }
    }
    out
}

fn usual(a: &Action) -> Pair {
    a.keys.map(|k| k.map(str::to_owned))
}

/// Годится ли сохранённая клавиша: «Ctrl+Shift+KeyQ»
fn good(key: &str) -> bool {
    let mut parts: Vec<&str> = key.split('+').collect();
    let Some(code) = parts.pop() else { return false };
    parts.len() <= 3
        && parts.iter().all(|p| MODS.contains(p))
        && (1..=24).contains(&code.len())
        && code.starts_with(|c: char| c.is_ascii_uppercase())
        && code.bytes().all(|b| b.is_ascii_alphanumeric())
}

/// Сохранённые назначения (возможно, испорченные) → только верные и отличные от обычных
pub fn clean_binds(raw: &Value) -> Vec<(&'static str, Pair)> {
    actions()
        .filter_map(|a| {
            let list = raw.get(a.id)?.as_array()?;
            let keys = pair(
                list.iter().take(2).map(|k| k.as_str().filter(|k| good(k) && refusal(a.id, k).is_none()).map(str::to_owned)),
            );
            (keys != usual(a)).then_some((a.id, keys))
        })
        .collect()
}

#[derive(Clone, Debug)]
pub struct Binds {
    map: HashMap<&'static str, Pair>,
    /// Зажатые сейчас клавиши и кнопки
    pressed: HashSet<String>,
    /// Щелчок колеса и до какого времени он «зажат»
    pulses: HashMap<String, f64>,
    now: f64,
}

impl Default for Binds {
    fn default() -> Self {
        Self::new(&Value::Null)
    }
}

impl Binds {
    pub fn new(saved: &Value) -> Self {
        let mut binds = Self { map: HashMap::new(), pressed: HashSet::new(), pulses: HashMap::new(), now: 0.0 };
        binds.load(saved);
        binds
    }

    pub fn load(&mut self, saved: &Value) {
        let own = clean_binds(saved);
        // Своё назначение важнее чужого обычного: новая версия игры могла занять эту клавишу под новое действие
        let taken: HashSet<(Place, String)> =
            own.iter().flat_map(|(id, keys)| keys.iter().flatten().map(|k| (action(id).place, k.clone()))).collect();
        self.map = actions()
            .map(|a| {
                let mine = own.iter().find(|(id, _)| *id == a.id).map(|(_, keys)| keys.clone());
                let free =
                    || pair(usual(a).into_iter().filter(|k| !k.as_ref().is_some_and(|k| taken.contains(&(a.place, k.clone())))));
                (a.id, mine.unwrap_or_else(free))
            })
            .collect();
    }

    /// Для настроек: только то, что отличается от обычного
    pub fn save(&self) -> Value {
        Value::Object(
            actions().filter(|a| self.changed(a.id)).map(|a| (a.id.to_owned(), json!(self.keys(a.id)))).collect::<Map<_, _>>(),
        )
    }

    pub fn keys(&self, id: &str) -> &Pair {
        &self.map[id]
    }

    pub fn changed(&self, id: &str) -> bool {
        *self.keys(id) != usual(action(id))
    }

    /// Действия этого нажатия. Точное сочетание важнее одиночной клавиши (Ctrl+Q — вся стопка, а не один предмет), но
    /// одиночная работает и с зажатым Ctrl: на бегу можно прыгать, бить и менять предмет
    pub fn matches(&self, press: &Press, place: Place) -> Vec<&'static str> {
        let code = plain(press.code);
        let (mut best, mut most) = (Vec::new(), None);
        for a in actions().filter(|a| a.place == place) {
            for key in self.keys(a.id).iter().flatten() {
                let mut parts: Vec<&str> = key.split('+').collect();
                if parts.pop() != Some(code) || !parts.iter().all(|m| press.holds(m)) {
                    continue;
                }
                if most.is_none_or(|n| parts.len() > n) {
                    best.clear();
                    most = Some(parts.len());
                }
                if most == Some(parts.len()) {
                    best.push(a.id);
                }
            }
        }
        best
    }

    pub fn is(&self, press: &Press, id: &str) -> bool {
        self.matches(press, action(id).place).contains(&id)
    }

    /// Отпускание Shift, Ctrl и Alt система иногда теряет, но с каждым нажатием приходит их настоящее состояние
    fn sync(&mut self, press: &Press) {
        for m in MODS.iter().filter(|m| !press.holds(m)) {
            for side in sides(m) {
                self.pressed.remove(side);
            }
        }
    }

    pub fn down(&mut self, press: &Press) {
        self.sync(press);
        if press.code.starts_with("Wheel") {
            self.pulses.insert(press.code.to_owned(), self.now + PULSE);
        } else {
            self.pressed.insert(press.code.to_owned());
        }
    }

    pub fn up(&mut self, press: &Press) {
        self.sync(press);
        self.pressed.remove(press.code);
    }

    /// Ушёл фокус окна: что зажато, больше не узнать
    pub fn forget(&mut self) {
        self.pressed.clear();
        self.pulses.clear();
    }

    pub fn tick(&mut self, dt: f64) {
        self.now += dt;
    }

    /// Зажата ли сейчас клавиша действия
    pub fn held(&self, id: &str) -> bool {
        let on = |code: &str| {
            sides(code).iter().any(|c| self.pressed.contains(*c)) || self.pulses.get(code).is_some_and(|&t| t > self.now)
        };
        self.keys(id).iter().flatten().any(|key| key.split('+').all(on))
    }

    pub fn label(&self, id: &str, short: bool) -> String {
        if let Some(key) = &self.keys(id)[0] {
            return key_label(key, short);
        }
        match action(id).empty {
            Some(text) => self.text(text),
            None if short => String::new(),
            None => "не назначено".into(),
        }
    }

    /// Подсказка с текущими клавишами: «{use} пустой бутылкой по воде» → «ПКМ пустой бутылкой по воде»
    pub fn text(&self, template: &str) -> String {
        let mut out = String::new();
        let mut rest = template;
        while let Some((before, after)) = rest.split_once('{') {
            out += before;
            let Some((id, tail)) = after.split_once('}') else {
                out.push('{');
                rest = after;
                continue;
            };
            let (id, short) = id.strip_suffix(":short").map_or((id, false), |id| (id, true));
            out += &self.label(id, short);
            rest = tail;
        }
        out + rest
    }

    /// У какого другого действия (в том же месте игры) уже стоит эта клавиша
    pub fn owner(&self, id: &str, key: &str) -> Option<&'static Action> {
        let place = action(id).place;
        actions().find(|a| a.id != id && a.place == place && self.keys(a.id).iter().flatten().any(|k| k == key))
    }

    /// Назначить клавишу. Занятая меняется местами: прежний владелец получает то, что стояло здесь
    pub fn assign(&mut self, id: &str, slot: usize, key: &str) {
        let mine = self.keys(id).clone();
        let old = mine[slot].clone();
        if old.as_deref() == Some(key) {
            return;
        }
        let swap = |k: Option<String>| if k.as_deref() == Some(key) { old.clone() } else { k };
        if let Some(other) = self.owner(id, key) {
            let keys = self.keys(other.id).clone().map(swap);
            self.map.insert(other.id, pair(keys));
        }
        // Клавиша уже стоит у этого же действия — просто меняем основную и запасную
        let [a, b] = mine.map(swap);
        let keys = if slot == 0 { [Some(key.to_owned()), b] } else { [a, Some(key.to_owned())] };
        self.map.insert(action(id).id, pair(keys));
    }

    pub fn clear(&mut self, id: &str, slot: usize) {
        let mut keys = self.keys(id).clone();
        keys[slot] = None;
        self.map.insert(action(id).id, pair(keys));
    }

    pub fn reset(&mut self) {
        self.load(&Value::Null);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(code: &str) -> Press<'_> {
        Press { code, ..Press::default() }
    }

    #[test]
    fn exact_combination_wins() {
        let b = Binds::default();
        assert_eq!(b.matches(&press("KeyQ"), Place::Play), ["drop"]);
        assert_eq!(b.matches(&Press { ctrl: true, ..press("KeyQ") }, Place::Play), ["dropAll"]);
        assert_eq!(b.matches(&Press { ctrl: true, ..press("Space") }, Place::Play), ["jump"]);
        assert_eq!(b.matches(&press("Escape"), Place::Text), ["chatClose"]);
        assert_eq!(b.matches(&press("Enter"), Place::Play), ["chat"]);
    }

    #[test]
    fn remembers_what_is_held() {
        let mut b = Binds::default();
        b.down(&Press { shift: true, ..press("ShiftRight") });
        b.down(&Press { shift: true, ..press("KeyW") });
        assert!(b.held("sneak") && b.held("forward") && !b.held("back"));
        // Отпускание Shift потерялось, но следующее нажатие приходит уже без него
        b.down(&press("KeyA"));
        assert!(!b.held("sneak") && b.held("left"));
        b.up(&press("KeyW"));
        assert!(!b.held("forward"));
    }

    #[test]
    fn swaps_a_taken_key() {
        let mut b = Binds::default();
        b.assign("jump", 0, "KeyQ");
        assert_eq!(b.keys("drop")[0].as_deref(), Some("Space"));
        assert_eq!(b.save(), json!({ "jump": ["KeyQ", null], "drop": ["Space", null] }));
        let again = Binds::new(&b.save());
        assert_eq!(again.keys("jump"), b.keys("jump"));
        b.reset();
        assert_eq!(b.save(), json!({}));
        // Испорченное и невозможное не принимается
        let odd =
            Binds::new(&json!({ "jump": ["key", 5], "chatSend": ["KeyF"], "нет": ["KeyF"], "use": ["Meta+KeyF", "Shift+F2"] }));
        assert_eq!(odd.keys("jump"), &[None, None]);
        assert_eq!(odd.keys("use")[0].as_deref(), Some("Shift+F2"));
    }

    #[test]
    fn names_keys() {
        let b = Binds::default();
        assert_eq!(b.text("{use} и {dropAll}, {fly}; {slot3:short} {jump:short}"), "ПКМ и Ctrl + Q, 2 × Пробел; 3 Пр");
        assert_eq!(key_label("Numpad4", false), "Num 4");
        assert_eq!(key_label("Numpad4", true), "N4");
        assert_eq!(key_label("Shift+NumpadAdd", true), "⇧+N+");
    }
}
