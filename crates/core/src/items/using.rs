//! Кнопка взаимодействия: набрать воду, подбросить топливо, кипятить, пить из бутылки и прямо из воды.
//! Что выбрать по предмету в руке и цели, что и когда послать серверу. Решает сервер — игра только просит.

use serde_json::{Value, json};

use super::stations::Station;
use super::{Item, gear};
use crate::blocks::{CAMPFIRE_LIT, Id, is_campfire};
use crate::survival::{Survival, regen_factor};

pub const HINT_UNLIT: &str = "Костёр не горит — подбросьте топливо";
pub const HINT_NO_WATER: &str = "Наведите прицел на воду, чтобы набрать её в бутылку";

/// Кипячение сброшено: почему
pub fn boil_cancel(reason: &str) -> &'static str {
    match reason {
        "fire" => "Костёр погас — кипячение сброшено",
        "far" => "Отошли от костра — кипячение сброшено",
        "item" => "Бутылки с грязной водой больше нет в ячейке — кипячение сброшено",
        _ => "Кипячение сброшено",
    }
}

/// Блок под прицелом
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Target {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub block: Id,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Act {
    Fuel,
    Boil,
    Fill,
}

impl Act {
    pub fn name(self) -> &'static str {
        match self {
            Self::Fuel => "fuel",
            Self::Boil => "boil",
            Self::Fill => "fill",
        }
    }
}

/// Что сделает нажатие
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Choice {
    /// Сразу по нажатию (только первому, не по повтору)
    Now(Act, Target),
    /// Удержанием
    Drink,
    Sip(Target),
    Station(Station, Target),
    /// Не получится — подсказать
    Hint(&'static str),
    /// Надеть снаряжение из руки
    Equip,
    /// Поставить блок из руки (не блок — ничего)
    Place,
}

/// target — блок под прицелом, water — первый блок воды по лучу до твёрдого блока
pub fn choose(held: Option<Item>, target: Option<Target>, water: Option<Target>) -> Choice {
    if let Some(t) = target {
        if let Some(station) = Station::of_block(t.block) {
            return Choice::Station(station, t);
        }
        if is_campfire(t.block) {
            if held.is_some_and(|i| i.fuel() > 0.0) {
                return Choice::Now(Act::Fuel, t);
            }
            if held.is_some_and(|i| i.info().dirty == Some(true)) {
                return if t.block == CAMPFIRE_LIT { Choice::Now(Act::Boil, t) } else { Choice::Hint(HINT_UNLIT) };
            }
        }
    }
    match held {
        Some(i) if i.name() == "bottle" => water.map_or(Choice::Hint(HINT_NO_WATER), |w| Choice::Now(Act::Fill, w)),
        Some(i) if i.info().dirty.is_some() => Choice::Drink,
        Some(i) if gear::of(i).is_some() => Choice::Equip,
        None if water.is_some() => Choice::Sip(water.unwrap()),
        _ => Choice::Place,
    }
}

/// С начала питья — первый глоток (звук), дальше через столько
const GULP_FIRST: f64 = 0.2;
const GULP_EVERY: f64 = 0.4;
/// Допил бутылку, а ответа сервера нет — дальше не ждём
const WAIT_ACK: f64 = 2.0;

/// Что в руке и на что смотрит игрок
#[derive(Clone, Copy, Debug)]
pub struct Aim {
    pub held: Option<Item>,
    pub slot: usize,
    pub target: Option<Target>,
    pub water: Option<Target>,
}

/// Что показать, сыграть или послать
#[derive(Clone, PartialEq, Debug)]
pub enum Effect {
    /// Сообщение серверу
    Send(Value),
    Place,
    Hint(&'static str),
    /// Ушла просьба набрать, подбросить или кипятить
    Used(Act),
    Station(Station, Target),
    Equip,
    /// Начал пить: true — из бутылки, false — прямо из воды
    Start(bool),
    Stop,
    /// Глоток из бутылки (звук)
    Gulp,
    /// Допил бутылку
    Drank,
    /// Глоток из воды
    Sipped(Target),
}

#[derive(Clone, Copy, Debug)]
struct Going {
    slot: usize,
    /// None — из бутылки
    water: Option<Target>,
    t: f64,
    gulps: i32,
}

/// Нажатия и удержание кнопки взаимодействия
#[derive(Debug, Default)]
pub struct UseControl {
    /// Что выбрало первое нажатие этого удержания: ставить блоки повтором можно, только если с этого и началось
    placing: bool,
    now: Option<Going>,
    /// Допил: следующую бутылку — только после ответа сервера (номер действия и сколько ждём)
    wait: Option<(u32, f64)>,
    acked: u32,
}

impl UseControl {
    /// Нажатие; repeat — повтор при удержании. seq — счётчик действий с инвентарём, общий на игру
    pub fn press(&mut self, aim: &Aim, repeat: bool, seq: &mut u32, on: &mut Vec<Effect>) -> Choice {
        let c = choose(aim.held, aim.target, aim.water);
        if repeat {
            if c == Choice::Place && self.placing {
                on.push(Effect::Place);
            }
            return c;
        }
        self.placing = c == Choice::Place;
        match c {
            // Инвентарь не предсказываем: что получилось, скажет ответ сервера
            Choice::Now(act, t) => {
                *seq += 1;
                on.push(Effect::Send(
                    json!({ "type": "use", "act": act.name(), "x": t.x, "y": t.y, "z": t.z, "slot": aim.slot, "seq": *seq }),
                ));
                on.push(Effect::Used(act));
            }
            Choice::Station(station, t) => on.push(Effect::Station(station, t)),
            Choice::Hint(text) => on.push(Effect::Hint(text)),
            Choice::Equip => on.push(Effect::Equip),
            Choice::Place => on.push(Effect::Place),
            Choice::Drink | Choice::Sip(_) => {}
        }
        c
    }

    /// Каждый кадр: aim — пока кнопка зажата и игра идёт
    pub fn hold(&mut self, dt: f64, aim: Option<&Aim>, cfg: &Survival, seq: &mut u32, on: &mut Vec<Effect>) {
        if let Some((n, t)) = &mut self.wait {
            *t += dt;
            if self.acked >= *n || *t > WAIT_ACK {
                self.wait = None;
            }
        }
        let water = match aim.map(|a| choose(a.held, a.target, a.water)) {
            Some(Choice::Drink) if self.wait.is_none() => None,
            Some(Choice::Sip(w)) => Some(w),
            _ => return self.stop(on),
        };
        let slot = aim.map_or(0, |a| a.slot);
        let at = |w: Option<Target>| w.map(|w| (w.x, w.y, w.z));
        let Some(cur) = self.now.as_mut().filter(|c| c.slot == slot && at(c.water) == at(water)) else {
            self.now = Some(Going { slot, water, t: 0.0, gulps: 0 });
            on.push(Effect::Send(match water {
                None => json!({ "type": "useStart", "act": "drink", "slot": slot }),
                Some(w) => json!({ "type": "useStart", "act": "sip", "x": w.x, "y": w.y, "z": w.z, "slot": slot }),
            }));
            on.push(Effect::Start(water.is_none()));
            return;
        };
        cur.t += dt;
        let Some(w) = cur.water else {
            let open = cfg.drink.open_time;
            loop {
                let next = open + GULP_FIRST + f64::from(cur.gulps) * GULP_EVERY;
                if cur.t < next || next >= open + cfg.drink.hold_time {
                    break;
                }
                cur.gulps += 1;
                on.push(Effect::Gulp);
            }
            if cur.t < open + cfg.drink.hold_time {
                return;
            }
            *seq += 1;
            on.push(Effect::Send(json!({ "type": "use", "act": "drink", "slot": cur.slot, "seq": *seq })));
            self.now = None; // сервер сам забывает начатое после use
            self.wait = Some((*seq, 0.0));
            on.push(Effect::Drank);
            return;
        };
        if cur.t < cfg.drink.sip_time {
            return;
        }
        cur.t -= cfg.drink.sip_time;
        on.push(Effect::Send(json!({ "type": "use", "act": "sip", "x": w.x, "y": w.y, "z": w.z })));
        on.push(Effect::Sipped(w));
    }

    /// Отпустил, сменил ячейку, открыл инвентарь, пауза — сервер забывает начатое
    pub fn stop(&mut self, on: &mut Vec<Effect>) {
        if self.now.take().is_some() {
            on.push(Effect::Send(json!({ "type": "useStop" })));
            on.push(Effect::Stop);
        }
    }

    /// Ответ сервера: учтены действия до этого номера включительно
    pub fn ack(&mut self, n: u32) {
        self.acked = self.acked.max(n);
    }

    /// Переподключение: номера действий заново, начатое на сервере уже забыто
    pub fn reset(&mut self, on: &mut Vec<Effect>) {
        let had = self.now.is_some();
        *self = Self::default();
        if had {
            on.push(Effect::Stop);
        }
    }

    pub fn drinking(&self) -> bool {
        self.now.is_some_and(|g| g.water.is_none())
    }

    /// Сколько секунд уже держит бутылку: сначала открывает, потом пьёт
    pub fn bottle_time(&self) -> Option<f64> {
        self.now.filter(|g| g.water.is_none()).map(|g| g.t)
    }
}

/// Столько секунд без урона — и здоровье начинает восстанавливаться…
pub const REGEN_AFTER: f64 = 5.0;
/// …на половинку сердца раз в столько секунд (при жажде — медленнее)
pub const REGEN_EVERY: f64 = 4.0;

/// Лечение: t — накопитель. active — жажда действует. Возвращает новое здоровье
pub fn regen(t: &mut f64, dt: f64, hp: i32, max: i32, since_hurt: f64, thirst: f64, active: bool, cfg: &Survival) -> i32 {
    if hp >= max || since_hurt.is_nan() || since_hurt <= REGEN_AFTER {
        return hp;
    }
    *t += dt * regen_factor(thirst, active, cfg);
    if *t < REGEN_EVERY {
        return hp;
    }
    *t = 0.0;
    hp + 1
}

/// Своё здоровье — серверу: после каждого изменения, но не чаще; последнее значение уходит всегда
#[derive(Clone, Debug)]
pub struct HpSync {
    sent: i32,
    value: i32,
    wait: f64,
}

pub const HP_SEND_EVERY: f64 = 0.5;

impl HpSync {
    /// sent — что сервер уже знает
    pub fn new(sent: i32) -> Self {
        Self { sent, value: sent, wait: 0.0 }
    }

    /// now — отправить без ожидания (возрождение)
    pub fn set(&mut self, v: i32, now: bool) {
        self.value = v;
        if now {
            self.wait = 0.0;
        }
    }

    /// Каждый кадр: число, которое отправить сейчас
    pub fn tick(&mut self, dt: f64) -> Option<i32> {
        if self.wait > 0.0 {
            self.wait -= dt;
        }
        if self.value == self.sent || self.wait > 0.0 {
            return None;
        }
        self.sent = self.value;
        self.wait = HP_SEND_EVERY;
        Some(self.sent)
    }
}
