//! Инвентарь. Каждое своё действие видно сразу и помнится с номером. Сервер присылает инвентарь и номер последнего
//! учтённого действия: берём его и заново делаем то, чего он ещё не видел.

use dreamland_core::items::gear;
use dreamland_core::items::inventory::{ARMOR_START, Action, Button, Inventory};
use dreamland_core::protocol::Cell;
use dreamland_core::protocol::from_client::{FromClient, InvOp};

/// Ячейка снаряжения, куда надевают штаны
const PANTS: usize = ARMOR_START + 2;

use super::{BAR, Chest, Session, Stage, Window};

impl Session {
    /// Сделать у себя; номер действия или None — в творческом режиме блоки не кончаются
    pub(super) fn predict(&mut self, a: Action) -> Option<u32> {
        if self.creative && matches!(a, Action::Use(_) | Action::Wear(_)) {
            return None;
        }
        self.seq += 1;
        self.inv.apply(a, self.creative);
        self.pending.push_back((self.seq, Some(a)));
        Some(self.seq)
    }

    /// Действие из окна или клавиш. false — штаны не снять: вещи из карманов не влезут в рюкзак
    pub fn bag_act(&mut self, a: Action) -> bool {
        let before = self.inv.worn();
        let pockets = self.inv.gear().pockets;
        let Some(seq) = self.predict(a) else { return true };
        let worn = self.inv.worn();
        let put = worn.iter().zip(&before).find_map(|(now, was)| now.filter(|_| now != was));
        if let Some(g) = put.and_then(gear::of) {
            self.play(g.sound, 1.0);
            if self.window.is_none() {
                self.note(format!("{}: {}", g.title, g.hint.to_lowercase()));
            }
        } else if worn != before {
            self.play("transfer", 1.0);
        }
        self.link.send(FromClient::Inv { seq: Some(seq.into()), op: Some(InvOp::Bag(a)) });
        if matches!(a, Action::Drop(..)) {
            self.play("toss", 0.5);
        }
        let pants = matches!(a, Action::Click(PANTS, _) | Action::Shift(PANTS));
        !(pants && pockets && worn == before && self.inv.cursor.is_none())
    }

    /// Создать у верстака или наковальни: что вышло, скажет сервер
    pub fn craft(&mut self, at: Cell, recipe: &str) {
        self.seq += 1;
        self.pending.push_back((self.seq, None));
        let op = InvOp::Craft { at: Some(at), recipe: recipe.to_owned() };
        self.link.send(FromClient::Inv { seq: Some(self.seq.into()), op: Some(op) });
    }

    /// Переложить в открытом сундуке; `click` None — всю стопку сразу
    pub fn chest_move(&mut self, slot: usize, click: Option<Button>) {
        let Some(Window::Chest(c)) = &self.window else { return };
        self.seq += 1;
        self.link.send(FromClient::ChestMove { token: c.token, seq: self.seq.into(), slot, click });
        self.play("transfer", 1.0);
    }

    pub(super) fn on_inventory(&mut self, ack: i64, mut inv: Inventory) {
        self.pending.retain(|(seq, _)| i64::from(*seq) > ack);
        for a in self.pending.iter().filter_map(|p| p.1) {
            inv.apply(a, self.creative);
        }
        self.inv = inv;
        self.using.ack(ack.clamp(0, u32::MAX.into()) as u32);
    }

    pub fn open(&mut self, w: Window) {
        if self.stage != Stage::Playing || self.paused || self.chat.is_open() || self.window.is_some() || self.dead() {
            return;
        }
        self.dig = None;
        self.window = Some(w);
    }

    /// Сетка создания и то, что на курсоре, возвращаются в рюкзак (не влезло — выпадет)
    pub fn close_window(&mut self) {
        let Some(w) = self.window.take() else { return };
        if let Window::Chest(c) = w {
            self.closed = c.token;
            self.link.send(FromClient::ChestClose);
        }
        self.bag_act(Action::Close);
    }

    pub(super) fn on_chest(&mut self, chest: Chest) {
        if chest.token <= self.closed {
            return;
        }
        match &mut self.window {
            Some(Window::Chest(c)) => *c = chest,
            None if self.stage == Stage::Playing && !self.paused && !self.chat.is_open() => {
                self.dig = None;
                self.window = Some(Window::Chest(chest));
            }
            _ => self.link.send(FromClient::ChestClose),
        }
    }

    pub fn select(&mut self, i: usize) {
        if i >= BAR {
            return;
        }
        if i != self.selected {
            self.dig = None; // другой предмет в руке — добыча заново
        }
        self.selected = i;
        let title = self.held().map_or("Пусто", |i| i.info().title.as_str());
        self.note(title);
    }
}
