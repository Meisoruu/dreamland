//! Вход в мир, возвращение на своё место, что запоминается об игроке.

use dreamland_core::blocks::tables;
use dreamland_core::config::{DAY_LENGTH, MAX_PLAYERS, PROTOCOL};
use dreamland_core::items::Item;
use dreamland_core::items::inventory::{HOTBAR, Inventory};
use dreamland_core::js;
use dreamland_core::math::Point;
use dreamland_core::protocol::clean_nick;
use dreamland_core::protocol::from_client::Hello;
use dreamland_core::protocol::from_server::{Drop, FromServer, Grave, Player, Welcome};
use serde_json::{Value, json};

use super::session::{MOVE_SLACK, Session};
use super::{Game, Out};
use crate::store::SavedPlayer;

/// Чем полна панель в творчестве
const BAR: [&str; HOTBAR] = ["grass", "dirt", "stone", "sand", "gravel", "cactus", "log", "planks", "glass"];

fn food_of(saved: Option<&SavedPlayer>) -> Option<[f64; 2]> {
    let list = saved?.food.as_ref()?.as_array().filter(|a| a.len() == 2)?;
    Some([list[0].as_f64()?, list[1].as_f64()?])
}

/// Случайный ключ: 32 знака 0–9 и a–f
pub fn random_key() -> String {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).expect("система даёт случайные числа");
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Сравнение, время которого не подсказывает, сколько знаков совпало
fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0, |d, (x, y)| d | (x ^ y)) == 0
}

impl Game {
    fn find_nick(&self, nick: &str) -> Option<i32> {
        let nick = nick.to_lowercase();
        self.sessions.values().find(|s| s.joined && s.nick.to_lowercase() == nick).map(|s| s.id)
    }

    pub(super) fn hello(&mut self, id: i32, m: Hello) {
        let local = self.who(id).local;
        if self.local && !local {
            return self.reject(id, "mode", "Это локальный мир.");
        }
        if !self.local && local {
            return self.reject(id, "mode", "Локальное подключение недоступно.");
        }
        if m.v != Some(i64::from(PROTOCOL)) {
            let yours = m.v.map_or("неизвестная".into(), |v| v.to_string());
            let text = format!("Версия игры не совпадает: у сервера {PROTOCOL}, у вас {yours}. Скачайте одинаковую версию.");
            return self.reject(id, "version", text);
        }
        let mut nick = clean_nick(&m.nick);
        if nick.is_empty() {
            return self.reject(id, "nick", "Ник пустой или из недопустимых символов (можно буквы, цифры, пробел, _ - .).");
        }
        let old = self.find_nick(&nick);
        if let Some(o) = old.map(|o| self.who(o)) {
            // Тот же игрок вернулся (ключ совпал) или прежнее подключение — «призрак», который давно молчит
            if o.local {
                return self.reject(id, "nick", "Этот ник занят хозяином мира.");
            }
            let key = self.keys.get(&nick.to_lowercase());
            let known = key.zip(m.resume.as_ref()).is_some_and(|(a, b)| same(a, b));
            if !known && self.real - o.seen <= self.timing.takeover {
                return self.reject(id, "nick", format!("Ник «{nick}» уже занят на этом сервере."));
            }
        } else if self.players() >= MAX_PLAYERS {
            return self.reject(id, "full", format!("Сервер заполнен ({MAX_PLAYERS} игроков)."));
        }

        let host = local || self.token.as_ref().zip(m.token.as_ref()).is_some_and(|(a, b)| same(a, b));
        let s = self.who_mut(id);
        s.host = host;
        let id = match old {
            Some(old) => {
                nick.clone_from(&self.who(old).nick);
                self.replace(old, id)
            }
            None => {
                self.load_player(id, &nick);
                id
            }
        };
        let fly = self.flyers.contains(&nick.to_lowercase());
        let (survival, real) = (self.survival(), self.real);
        let s = self.who_mut(id);
        s.fly = fly;
        s.ack = 0; // клиент нумерует действия заново с каждым входом
        if !survival {
            fill_bar(&mut s.inv);
        }
        s.nick.clone_from(&nick);
        s.last_move = real;
        (s.allow_h, s.allow_up) = (MOVE_SLACK, MOVE_SLACK);
        s.joined = true;
        self.welcome(id);
        let skins = self.sessions.values().filter(|o| o.joined && o.id != id);
        let skins: Vec<_> = skins.filter_map(|o| Some((i64::from(o.id), o.skin.clone()?))).collect();
        for (id_, data) in skins {
            self.send(id, FromServer::Skin { id: id_, data });
        }
        if !self.drops.list.is_empty() {
            let list: Vec<Drop> = self.drops.list.values().map(super::items::pack).collect();
            self.send(id, FromServer::Items(list));
        }
        self.show_graves(&nick, None);
        if old.is_some() {
            log::info!("{nick} переподключился");
        } else {
            let mut me = self.portrait(id);
            (me.yaw, me.pitch, me.crouch) = (0.0, 0.0, false);
            (me.item, me.worn) = (None, [None; 4]); // что в руке и на теле, скажет ближайший шаг
            self.broadcast(Some(id), FromServer::Join(me));
            self.announce(format!("{nick} зашёл"));
        }
        self.scan_around(id);
        self.tell_sleep();
        self.tell_season(id, true);
    }

    /// Вернулся — туда, где вышел; новый — в начало мира
    fn load_player(&mut self, id: i32, nick: &str) {
        let w = &self.land.world;
        let saved = w.players.get(nick).cloned();
        let start = Point::new(w.spawn.x, w.spawn.y, w.spawn.z);
        let s = self.who_mut(id);
        s.at = saved.as_ref().map_or(start, |p| p.at);
        s.inv = Inventory::unpack(saved.as_ref().and_then(|p| p.inv.as_ref()).unwrap_or(&Value::Null));
        s.bed = saved.as_ref().and_then(|p| p.bed);
        s.food = food_of(saved.as_ref()).unwrap_or([20.0, 5.0]);
        self.load_needs(id, saved.as_ref());
    }

    /// Новое подключение занимает место старого: номер и место те же, у остальных ничего не меняется
    fn replace(&mut self, old: i32, new: i32) -> i32 {
        self.leave_home(old);
        let (Some(fresh), Some(was)) = (self.sessions.remove(&new), self.sessions.remove(&old)) else { return old };
        let s = Session {
            id: old,
            bed: was.bed,
            food: was.food,
            at: was.at,
            yaw: was.yaw,
            pitch: was.pitch,
            ping: was.ping,
            inv: was.inv,
            skin: was.skin,
            needs: was.needs,
            hp: was.hp,
            told_poison: was.told_poison,
            told_drinking: was.told_drinking,
            sprint: was.sprint,
            desert: was.desert,
            ..fresh
        };
        self.conns.insert(s.conn, old);
        self.conns.remove(&was.conn);
        self.sessions.insert(old, s);
        if was.open {
            let message = "Вы зашли в игру с другого подключения.".into();
            self.out.push(Out::Send(vec![was.conn], FromServer::Error { code: "replaced".into(), message }));
            self.out.push(Out::Close(was.conn, 4000, "replaced"));
        }
        old
    }

    /// Игрок глазами остальных
    fn portrait(&self, id: i32) -> Player {
        let s = self.who(id);
        Player {
            id: i64::from(s.id),
            nick: s.nick.clone(),
            item: s.in_hand(),
            worn: s.inv.worn(),
            at: s.at,
            yaw: s.yaw,
            pitch: s.pitch,
            crouch: s.crouch,
            poison: s.needs.poison > 0.0,
        }
    }

    fn welcome(&mut self, id: i32) {
        let players = self.joined().into_iter().filter(|&o| o != id).map(|o| self.portrait(o)).collect();
        let nick = self.who(id).nick.clone();
        let resume = self.keys.entry(nick.to_lowercase()).or_insert_with(random_key).clone();
        let (thirst, poison, thirsty) = self.first_needs(id);
        let (w, s) = (&self.land.world, self.who(id));
        let rules = w.generator.rules();
        let f = rules.features;
        let m = Welcome {
            id: i64::from(id),
            nick,
            host: s.host,
            local: s.local,
            seed: i64::from(w.seed()),
            land: f.land,
            old_land: rules.old,
            trees: f.trees,
            caves: f.version,
            flora: f.flora,
            difficulty: w.difficulty,
            creative: !self.survival(),
            time: w.time,
            day: w.day,
            day_length: DAY_LENGTH,
            at: s.at,
            players,
            resume: Some(resume),
            fly: s.fly,
            skins: true,
            gestures: true,
            sky: w.sky,
            inv: s.inv.clone(),
            thirst,
            poison,
            thirsty,
            hp: s.hp,
        };
        self.send(id, FromServer::Welcome(Box::new(m)));
    }

    /// Запомнить игрока: место, вещи, сытость, жажду, здоровье, кровать
    pub(super) fn remember(&mut self, id: i32) {
        let s = self.who(id);
        let nick = s.nick.clone();
        let p = SavedPlayer {
            at: s.at,
            inv: Some(s.inv.pack()),
            food: Some(json!([js::num(s.food[0]), js::num(s.food[1])])),
            bed: s.bed,
            needs: Some(s.needs.pack()),
            hp: Some(s.hp),
            other: serde_json::Map::new(),
        };
        self.land.world.remember(&nick, p);
    }

    pub(super) fn send_inv(&mut self, id: i32) {
        let s = self.who(id);
        let m = FromServer::Inv { ack: s.ack, inv: Box::new(s.inv.clone()) };
        self.send(id, m);
    }

    /// Действие с номером seq учтено
    pub(super) fn ack(&mut self, id: i32, seq: Option<i64>) {
        let s = self.who_mut(id);
        s.ack = s.ack.max(seq.unwrap_or(0));
    }

    /// Где лежат вещи игрока — ему самому; fresh — только что появившееся место
    pub(super) fn show_graves(&mut self, nick: &str, fresh: Option<i32>) {
        self.dirty();
        let list: Vec<Grave> = self
            .graves
            .view(&self.drops, nick)
            .into_iter()
            .map(|(id, at, stacks)| Grave { id: i64::from(id), at, stacks: stacks as i64 })
            .collect();
        for id in self.joined() {
            if self.who(id).nick == nick {
                self.send(id, FromServer::Graves { list: list.clone(), fresh: fresh.map(i64::from) });
            }
        }
    }

    /// Рассказать об изменившихся местах гибели
    pub(super) fn tell_graves(&mut self) {
        for (nick, fresh) in std::mem::take(&mut self.graves.news) {
            self.show_graves(&nick, fresh);
        }
    }
}

/// Творчество: в пустую панель — блоки. true — положили
pub(super) fn fill_bar(inv: &mut Inventory) -> bool {
    debug_assert!(BAR.iter().all(|b| tables().id(b).is_some()));
    inv.fill_creative_bar(&BAR.map(Item::of))
}
