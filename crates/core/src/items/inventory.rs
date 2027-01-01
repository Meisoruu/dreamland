//! Инвентарь игрока. Решает сервер, игра применяет то же самое сразу, чтобы окно отзывалось без задержки.
//!
//! Ячейки: 0–8 — панель быстрого доступа, 9–35 — рюкзак, 36–39 — сетка создания 2×2, 40 — результат создания,
//! 41–44 — снаряжение (голова, тело, ноги, ступни), 45–53 — карманы: они есть, только пока надеты штаны с карманами.

use serde_json::{Value, json};

use super::gear::{Abilities, POCKETS, Worn, abilities};
use super::{COOK, FUELS, Item, Stack, craft_result};
use crate::js;

pub const HOTBAR: usize = 9;
pub const MAIN_END: usize = 36;
pub const CRAFT_START: usize = 36;
pub const CRAFT_END: usize = 40;
pub const RESULT: usize = 40;
pub const ARMOR_START: usize = 41;
pub const ARMOR_END: usize = 45;
pub const POCKET_START: usize = 45;
pub const POCKET_END: usize = POCKET_START + POCKETS;
pub const SLOTS: usize = POCKET_END;
/// С этой ячейки в окне сундука идут карманы
pub const CHEST_POCKETS: usize = 64;
/// Ячеек у печи: сырьё, топливо, готовое
const STOVE: usize = 3;

pub fn is_craft(i: usize) -> bool {
    (CRAFT_START..CRAFT_END).contains(&i)
}
pub fn is_armor(i: usize) -> bool {
    (ARMOR_START..ARMOR_END).contains(&i)
}
pub fn is_pocket(i: usize) -> bool {
    (POCKET_START..POCKET_END).contains(&i)
}

const fn cells<const N: usize>(from: usize) -> [usize; N] {
    let mut out = [0; N];
    let mut i = 0;
    while i < N {
        out[i] = if i < MAIN_END { from + i } else { POCKET_START + i - MAIN_END };
        i += 1;
    }
    out
}
static MAIN: [usize; MAIN_END] = cells(0);
static WITH_POCKETS: [usize; MAIN_END + POCKETS] = cells(0);

type Slots = [Option<Stack>; SLOTS];

#[derive(Clone, PartialEq, Debug)]
pub struct Inventory {
    pub slots: Slots,
    /// Стопка «в руке»: взята из ячейки и ещё не положена
    pub cursor: Option<Stack>,
}

impl Default for Inventory {
    fn default() -> Self {
        Self { slots: [None; SLOTS], cursor: None }
    }
}

/// Стопка из сохранения или сети: `[id, n, d]` или `{ id, n, d }`; негодная — None
pub fn clean_stack(raw: &Value) -> Option<Stack> {
    let get = |i: usize, key: &str| if raw.is_array() { raw.get(i) } else { raw.get(key) }.unwrap_or(&Value::Null);
    let item = Item::find(get(0, "id").as_str()?)?;
    let n = js::number(if raw.is_array() { raw.get(1) } else { raw.get("n") }?).floor();
    if n.is_nan() || n < 1.0 {
        return None;
    }
    let mut st = Stack::new(item, n.min(f64::from(item.max())) as u32);
    let d = js::number(get(2, "d")).floor();
    if let Some(tool) = item.tool().filter(|_| d > 0.0) {
        st.d = d.min(f64::from(tool.uses - 1)) as u32;
    }
    Some(st)
}

pub fn pack_stack(st: Option<Stack>) -> Value {
    match st {
        None => json!(0),
        Some(s) if s.d != 0 => json!([s.item.name(), s.n, s.d]),
        Some(s) => json!([s.item.name(), s.n]),
    }
}

/// Стопка с именами полей: так лежат вещи в сундуках
pub fn named_stack(st: Option<Stack>) -> Value {
    match st {
        None => Value::Null,
        Some(s) if s.d != 0 => json!({ "id": s.item.name(), "n": s.n, "d": s.d }),
        Some(s) => json!({ "id": s.item.name(), "n": s.n }),
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Button {
    Left,
    Right,
}

/// Откуда бросают: ячейка или «рука»
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum From {
    Slot(usize),
    Cursor,
}

/// Действие игрока над инвентарём; ячейки уже проверены
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Action {
    Click(usize, Button),
    Shift(usize),
    Close,
    Creative(Item),
    CreativeSet(usize, Item),
    /// Поставил блок
    Use(usize),
    /// Износ инструмента
    Wear(usize),
    Equip(usize),
    Drop(From, bool),
}

impl Action {
    /// Из сообщения сети. None — такого действия нет или ячейка негодная: сервер ничего не меняет
    pub fn parse(a: &Value) -> Option<Self> {
        let slot = || js::integer(&a["slot"]).filter(|n| (0.0..SLOTS as f64).contains(n)).map(|n| n as usize);
        let item = || a["id"].as_str().and_then(Item::find);
        Some(match a["op"].as_str()? {
            "click" => Self::Click(slot()?, if a["button"] == "right" { Button::Right } else { Button::Left }),
            "shift" => Self::Shift(slot()?),
            "close" => Self::Close,
            "creative" => Self::Creative(item()?),
            "creativeSet" => Self::CreativeSet(slot().filter(|&i| i < MAIN_END)?, item()?),
            "use" => Self::Use(slot()?),
            "wear" => Self::Wear(slot()?),
            "equip" => Self::Equip(slot()?),
            "drop" => Self::Drop(if a["slot"] == "cursor" { From::Cursor } else { From::Slot(slot()?) }, js::truthy(&a["all"])),
            _ => return None,
        })
    }
}

/// Что получилось: изменилось ли и что выбросить
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Outcome {
    pub changed: bool,
    pub out: Vec<Stack>,
}

fn same_kind(a: Stack, b: Stack) -> bool {
    a.item == b.item && a.item.max() > 1
}

fn worn_at(st: Option<Stack>, i: usize) -> bool {
    st.is_some_and(|s| s.item.info().wear == Some((i - ARMOR_START) as u8))
}

fn add_to(slots: &mut [Option<Stack>], st: Stack, cells: &[usize]) -> u32 {
    let (mut left, max) = (st.n, st.item.max());
    if max > 1 {
        for &i in cells {
            if let Some(s) = &mut slots[i]
                && s.item == st.item
                && s.n < max
            {
                let k = left.min(max - s.n);
                s.n += k;
                left -= k;
            }
        }
    }
    for &i in cells {
        if left > 0 && slots[i].is_none() {
            let k = left.min(max);
            slots[i] = Some(Stack { n: k, ..st });
            left -= k;
        }
    }
    left
}

impl Inventory {
    pub fn pack(&self) -> Value {
        json!({ "s": self.slots.iter().map(|&s| pack_stack(s)).collect::<Vec<_>>(), "c": pack_stack(self.cursor) })
    }

    pub fn unpack(raw: &Value) -> Self {
        let mut inv = Self::default();
        let Some(list) = raw["s"].as_array() else { return inv };
        for (i, v) in list.iter().take(SLOTS).enumerate() {
            let st = if i == RESULT { None } else { clean_stack(v) };
            if !is_armor(i) || worn_at(st, i) {
                inv.slots[i] = st;
            }
        }
        inv.cursor = clean_stack(&raw["c"]);
        inv.update_result();
        inv
    }

    /// Погиб: всё, что было в ячейках (кроме результата создания) и «в руке»; инвентарь остаётся пустым
    pub fn take_all(&mut self) -> Vec<Stack> {
        self.slots[RESULT] = None;
        let old = std::mem::take(self);
        old.slots.into_iter().flatten().chain(old.cursor).collect()
    }

    /// Надетое: голова, тело, ноги, ступни
    pub fn worn(&self) -> Worn {
        std::array::from_fn(|k| self.slots[ARMOR_START + k].map(|s| s.item))
    }

    pub fn gear(&self) -> Abilities {
        abilities(&self.worn())
    }

    /// Ячейки, где лежат вещи: панель, рюкзак и карманы, если они есть
    pub fn bag(&self) -> &'static [usize] {
        if self.gear().pockets { &WITH_POCKETS } else { &MAIN }
    }

    pub fn count(&self, item: Item) -> u32 {
        self.bag().iter().filter_map(|&i| self.slots[i]).filter(|s| s.item == item).map(|s| s.n).sum()
    }

    pub fn update_result(&mut self) {
        self.slots[RESULT] = craft_result(&self.slots[CRAFT_START..CRAFT_END]);
    }

    /// Место i займёт next. Карманы пропадают — всё из них уходит в рюкзак; не помещается — false, и ничего
    /// не меняется. extra — снятая вещь, если она тоже должна лечь в рюкзак
    fn change_worn(&mut self, i: usize, next: Option<Stack>, extra: Option<Stack>) -> bool {
        let mut worn = self.worn();
        worn[i - ARMOR_START] = next.map(|s| s.item);
        let lose = self.gear().pockets && !abilities(&worn).pockets;
        let mut moving: Vec<Stack> = extra.into_iter().collect();
        if lose {
            moving.extend(self.slots[POCKET_START..POCKET_END].iter().flatten());
        }
        let mut test = self.slots;
        if moving.into_iter().any(|st| add_to(&mut test, st, &MAIN) > 0) {
            return false;
        }
        test[i] = next;
        if lose {
            test[POCKET_START..POCKET_END].fill(None);
        }
        self.slots = test;
        true
    }

    /// Надеть вещь из ячейки; что было надето — на её место
    pub fn equip(&mut self, from: usize) -> bool {
        let Some(st) = self.slots.get(from).copied().flatten() else { return false };
        let Some(wear) = st.item.info().wear else { return false };
        if from >= MAIN_END && !is_pocket(from) {
            return false;
        }
        let i = ARMOR_START + wear as usize;
        let old = self.slots[i];
        if !self.change_worn(i, Some(st), None) {
            return false;
        }
        self.slots[from] = old;
        true
    }

    /// Положить в рюкзак: сначала дополнить такие же, потом пустые. Возвращает, сколько не влезло
    pub fn add(&mut self, st: Stack) -> u32 {
        let bag = self.bag();
        add_to(&mut self.slots, st, bag)
    }

    /// Сколько штук предмета ещё поместится
    pub fn room(&self, item: Item) -> u32 {
        let max = item.max();
        self.bag()
            .iter()
            .map(|&i| match self.slots[i] {
                None => max,
                Some(s) if s.item == item && max > 1 => max - s.n.min(max),
                Some(_) => 0,
            })
            .sum()
    }

    /// Результат забрали: из каждой занятой клетки сетки — по одной штуке
    fn consume_craft(&mut self) {
        for i in CRAFT_START..CRAFT_END {
            if let Some(s) = &mut self.slots[i] {
                s.n -= 1;
                if s.n == 0 {
                    self.slots[i] = None;
                }
            }
        }
        self.update_result();
    }

    /// Щелчок по ячейке: левой — вся стопка, правой — половина или по одной. true — что-то изменилось
    pub fn click(&mut self, i: usize, button: Button) -> bool {
        if i >= SLOTS {
            return false;
        }
        if i == RESULT {
            let Some(r) = self.slots[RESULT] else { return false };
            match &mut self.cursor {
                None => self.cursor = Some(r),
                Some(c) if same_kind(*c, r) && c.n + r.n <= r.item.max() => c.n += r.n,
                Some(_) => return false,
            }
            self.consume_craft();
            return true;
        }
        if is_pocket(i) && !self.gear().pockets {
            return false;
        }
        let (cur, s) = (self.cursor, self.slots[i]);
        if is_armor(i) {
            // Снять, надеть или поменять на такую же
            if (cur.is_none() && s.is_none()) || (cur.is_some() && !worn_at(cur, i)) || !self.change_worn(i, cur, None) {
                return false;
            }
            self.cursor = s;
            return true;
        }
        let less = |st: Stack| (st.n > 1).then(|| Stack { n: st.n - 1, ..st });
        let (cursor, slot) = match (cur, s, button) {
            (None, None, _) => return false,
            (None, Some(s), Button::Right) => {
                let half = s.n.div_ceil(2);
                (Some(Stack { n: half, ..s }), (s.n > half).then(|| Stack { n: s.n - half, ..s }))
            }
            (Some(c), None, Button::Right) => (less(c), Some(Stack { n: 1, ..c })),
            (Some(c), Some(s), Button::Right) if same_kind(c, s) => {
                if s.n >= s.item.max() {
                    return false;
                }
                (less(c), Some(Stack { n: s.n + 1, ..s }))
            }
            (Some(c), Some(s), Button::Left) if same_kind(c, s) => {
                let k = c.n.min(s.item.max().saturating_sub(s.n));
                if k == 0 {
                    return false;
                }
                ((c.n > k).then(|| Stack { n: c.n - k, ..c }), Some(Stack { n: s.n + k, ..s }))
            }
            // Взять, положить или поменять местами
            (cur, s, _) => (s, cur),
        };
        self.cursor = cursor;
        self.slots[i] = slot;
        if is_craft(i) {
            self.update_result();
        }
        true
    }

    /// Shift + щелчок: панель ↔ рюкзак, сетка → рюкзак, результат → создать сколько влезет;
    /// снаряжение — на свободное место на персонаже, надетое — в рюкзак
    pub fn quick_move(&mut self, i: usize) -> bool {
        if i >= SLOTS {
            return false;
        }
        if i == RESULT {
            let mut made = false;
            for _ in 0..64 {
                let Some(r) = self.slots[RESULT].filter(|r| self.room(r.item) >= r.n) else { break };
                self.add(r);
                self.consume_craft();
                made = true;
            }
            return made;
        }
        let Some(s) = self.slots[i] else { return false };
        if is_armor(i) {
            return self.change_worn(i, None, Some(s));
        }
        if is_pocket(i) && !self.gear().pockets {
            return false;
        }
        if !is_craft(i)
            && let Some(wear) = s.item.info().wear
            && self.slots[ARMOR_START + wear as usize].is_none()
        {
            return self.equip(i);
        }
        let bag = self.bag();
        let order = match i {
            0..HOTBAR => &bag[HOTBAR..],
            HOTBAR..MAIN_END => &MAIN[..HOTBAR],
            _ if is_pocket(i) => &MAIN,
            _ => bag,
        };
        self.slots[i] = None;
        let left = add_to(&mut self.slots, s, order);
        if left > 0 {
            self.slots[i] = Some(Stack { n: left, ..s });
        }
        if is_craft(i) {
            self.update_result();
        }
        left != s.n
    }

    /// Действие в окне сундука, бочки или печи (её узнаём по трём ячейкам). Ячейки окна: 0–35 — панель и рюкзак,
    /// дальше сам сундук, с [`CHEST_POCKETS`] — карманы. click: None — перенести всё (Shift)
    pub fn chest_move(&mut self, chest: &mut [Option<Stack>], slot: usize, click: Option<Button>) -> bool {
        let stove = chest.len() == STOVE;
        let accepts = |i: usize, item: Item| match i {
            0 => COOK.iter().any(|c| c.0 == item.name()),
            1 => FUELS.iter().any(|f| f.0 == item.name()),
            _ => false,
        };
        // Своя ячейка: сундук тут ни при чём, если это щелчок
        let own = match slot {
            0..MAIN_END => Some(slot),
            CHEST_POCKETS.. if slot < CHEST_POCKETS + POCKETS => {
                if !self.gear().pockets {
                    return false;
                }
                Some(slot - CHEST_POCKETS + POCKET_START)
            }
            _ => None,
        };
        if own.is_none() && slot - MAIN_END >= chest.len() {
            return false;
        }
        if let Some(button) = click {
            if let Some(i) = own {
                return self.click(i, button);
            }
            let i = slot - MAIN_END;
            if stove && self.cursor.is_some_and(|c| !accepts(i, c.item)) {
                return false;
            }
            let mut other = Self { cursor: self.cursor, ..Self::default() };
            other.slots[i] = chest[i];
            let ok = other.click(i, button);
            (self.cursor, chest[i]) = (other.cursor, other.slots[i]);
            return ok;
        }
        let cell = match own {
            Some(i) => self.slots[i],
            None => chest[slot - MAIN_END],
        };
        let Some(st) = cell else { return false };
        let left = if own.is_none() {
            self.add(st)
        } else {
            let cells: Vec<usize> = (0..chest.len()).filter(|&i| !stove || accepts(i, st.item)).collect();
            add_to(chest, st, &cells)
        };
        let rest = (left > 0).then_some(Stack { n: left, ..st });
        match own {
            Some(i) => self.slots[i] = rest,
            None => chest[slot - MAIN_END] = rest,
        }
        left != st.n
    }

    /// Окно закрыто: сетка создания и «рука» — обратно в рюкзак. Возвращает то, что не влезло
    pub fn close_window(&mut self) -> Vec<Stack> {
        let mut out = Vec::new();
        let hand = self.cursor.take();
        for from in [None].into_iter().chain((CRAFT_START..CRAFT_END).map(Some)) {
            let Some(st) = from.map_or(hand, |i: usize| self.slots[i].take()) else { continue };
            let left = self.add(st);
            if left > 0 {
                out.push(Stack { n: left, ..st });
            }
        }
        self.update_result();
        out
    }

    /// Взять count штук из ячейки или из «руки»
    pub fn take(&mut self, from: From, count: u32) -> Option<Stack> {
        let cell = match from {
            From::Slot(RESULT) => return None,
            From::Slot(i) => self.slots.get_mut(i)?,
            From::Cursor => &mut self.cursor,
        };
        let s = cell.as_mut().filter(|_| count > 0)?;
        let out = Stack { n: count.min(s.n), ..*s };
        s.n -= out.n;
        if s.n == 0 {
            *cell = None;
        }
        if matches!(from, From::Slot(i) if is_craft(i)) {
            self.update_result();
        }
        Some(out)
    }

    /// Износ инструмента в ячейке: true — сломался (ячейка опустела)
    pub fn wear(&mut self, i: usize) -> bool {
        let Some(Some(s)) = self.slots.get_mut(i) else { return false };
        let Some(tool) = s.item.tool() else { return false };
        s.d += 1;
        let broken = s.d >= tool.uses;
        if broken {
            self.slots[i] = None;
        }
        broken
    }

    /// Творческий режим и пустая панель — заполнить её блоками. true — заполнили
    pub fn fill_creative_bar(&mut self, items: &[Item]) -> bool {
        if self.slots[..HOTBAR].iter().any(Option::is_some) {
            return false;
        }
        for (slot, &item) in self.slots[..HOTBAR].iter_mut().zip(items) {
            *slot = Some(Stack::new(item, item.max()));
        }
        true
    }

    /// Одно действие игрока. creative — разрешён ли творческий режим
    pub fn apply(&mut self, a: Action, creative: bool) -> Outcome {
        let changed = match a {
            Action::Click(i, button) => self.click(i, button),
            Action::Shift(i) => self.quick_move(i),
            Action::Close => return Outcome { changed: true, out: self.close_window() },
            Action::Creative(item) => {
                if creative {
                    self.cursor = Some(Stack::new(item, item.max()));
                }
                creative
            }
            Action::CreativeSet(slot, item) => {
                if creative {
                    self.slots[slot] = Some(Stack::new(item, item.max()));
                }
                creative
            }
            Action::Use(i) => !creative && self.take(From::Slot(i), 1).is_some(), // в творческом блоки не тратятся
            Action::Wear(i) => !creative && self.wear(i),
            Action::Equip(i) => self.equip(i),
            Action::Drop(from, all) => return self.throw(from, all),
        };
        Outcome { changed, out: Vec::new() }
    }

    fn throw(&mut self, from: From, all: bool) -> Outcome {
        let st = match from {
            From::Cursor => self.cursor,
            From::Slot(i) => self.slots.get(i).copied().flatten(),
        };
        let Some(st) = st else { return Outcome::default() };
        if let From::Slot(i) = from
            && is_armor(i)
        {
            let off = self.change_worn(i, None, None);
            return Outcome { changed: off, out: if off { vec![st] } else { Vec::new() } };
        }
        // Результат создания бросить нельзя, но ответ — «изменилось», как в прежней игре
        Outcome { changed: true, out: self.take(from, if all { st.n } else { 1 }).into_iter().collect() }
    }
}
