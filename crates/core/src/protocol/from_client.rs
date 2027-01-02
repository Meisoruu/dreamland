//! Сообщения игроков серверу. Клиенту верить нельзя: номера, ячейки, клетки и строки проверяются здесь, а можно ли
//! так сделать в мире — решает сервер. На испорченное действие с номером `seq` сервер всё равно отвечает (возвращает
//! инвентарь или блок), поэтому у таких сообщений негодная часть — None, а не отказ от всего сообщения.

use serde_json::{Value, json};

use super::check::*;
use super::from_server::MAX_HP;
use super::{Cell, clean_chat, clean_nick};
use crate::blocks::{Id, tables};
use crate::config::{CHUNK, HEIGHT, WORLD_LIMIT};
use crate::items::Item;
use crate::items::inventory::{Action, Button, From};
use crate::math::{Point, clamp, round};
use crate::mobs::enemies::{Difficulty, Kind};
use crate::physics::climb::is_pose;
use crate::{js, skin};

/// Ячеек в панели
const HOTBAR: i32 = 9;
/// Чанков в одном запросе
pub const CHUNKS_MAX: usize = 64;

#[derive(Clone, PartialEq, Debug)]
pub struct Hello {
    /// Версия протокола; None — не число
    pub v: Option<i64>,
    pub nick: String,
    /// Ключ возвращения на своё место и пропуск хозяина
    pub resume: Option<String>,
    pub token: Option<String>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Move {
    /// None — за пределами мира: сервер вернёт игрока на место
    pub at: Option<Point>,
    pub yaw: f64,
    pub pitch: f64,
    pub crouch: bool,
    /// Лезет на уступ: поза от 2, иначе 0
    pub climb: f64,
    pub slot: Option<usize>,
}

/// Поставить блок или убрать (воздух)
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Set {
    pub seq: Option<i64>,
    pub cell: Option<Cell>,
    pub block: Option<Id>,
    pub slot: Option<usize>,
    /// Факел на стене: с какой стороны
    pub wall: Option<u8>,
    /// Плита или ступень у потолка
    pub up: bool,
}

#[derive(Clone, PartialEq, Debug)]
pub enum InvOp {
    Bag(Action),
    /// Создание у станции
    Craft {
        at: Option<Cell>,
        recipe: String,
    },
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum FarmOp {
    Eat,
    Finish,
    Cancel,
    /// Бросить яйцо, какашку или снежок; сила от 1 до [`MAX_POWER`](crate::throwing::MAX_POWER)
    Throw(f64),
    Animal(Option<i64>),
    Till(Cell),
    Fill(Cell),
    Pour(Cell),
    /// Посадить, удобрить, собрать — смотря что в руке и на клетке
    Touch(Cell),
}

/// Начал пить
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Start {
    Drink(usize),
    Sip(usize, Cell),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum UseAct {
    Drink,
    Sip,
    Fill,
    Fuel,
    Boil,
}

impl UseAct {
    const ALL: [(Self, &str); 5] =
        [(Self::Drink, "drink"), (Self::Sip, "sip"), (Self::Fill, "fill"), (Self::Fuel, "fuel"), (Self::Boil, "boil")];
    /// На всё, кроме глотка, сервер отвечает инвентарём
    pub fn answered(self) -> bool {
        self != Self::Sip
    }
    fn name(self) -> &'static str {
        Self::ALL[self as usize].1
    }
}

#[derive(Clone, PartialEq, Debug)]
pub enum FromClient {
    Hello(Hello),
    /// None — такой сложности нет: сервер подскажет, какие есть
    Difficulty(Option<Difficulty>),
    Farm {
        slot: usize,
        op: FarmOp,
    },
    Home(Cell),
    Wake,
    ChestMove {
        token: i64,
        seq: i64,
        /// Ячейка окна: панель и рюкзак, сундук, карманы
        slot: usize,
        /// Щелчок; None — перенести всё (Shift)
        click: Option<Button>,
    },
    ChestClose,
    Shear {
        id: i64,
        slot: Option<usize>,
    },
    Pause(bool),
    CaveVisit(Cell),
    Swing(usize),
    Move(Move),
    Skin(String),
    Chunks(Vec<[i32; 2]>),
    Set(Set),
    Chat(String),
    Ping {
        t: Option<f64>,
        rtt: Option<i32>,
    },
    Kick(String),
    Respawn {
        by: Option<i64>,
    },
    Attack {
        id: i64,
        slot: Option<usize>,
    },
    HitEnemy {
        id: i64,
        slot: Option<usize>,
    },
    HitSheep {
        id: i64,
        slot: Option<usize>,
    },
    EnemyDebug {
        open: bool,
        aggressive: Option<bool>,
        spawn: Option<Kind>,
    },
    Dig(Cell),
    Inv {
        seq: Option<i64>,
        op: Option<InvOp>,
    },
    /// None — начал негодное: прежнее начатое забывается
    UseStart(Option<Start>),
    UseStop,
    Use {
        seq: Option<i64>,
        act: Option<UseAct>,
        slot: Option<usize>,
        cell: Option<Cell>,
    },
    Hp {
        v: i32,
        rev: i64,
    },
}

/// Целое, которое точно помещается в число прежней игры
fn safe(v: &Value) -> Option<i64> {
    int(v).filter(|n| n.abs() < 1 << 53)
}
fn hotbar(v: &Value) -> Option<usize> {
    small(v, 0, HOTBAR - 1).map(|n| n as usize)
}
fn target(m: &Value) -> Option<Cell> {
    cell(&m["x"], &m["y"], &m["z"])
}
/// Клетка, которую можно менять: самый низ мира нельзя
fn soft(m: &Value) -> Option<Cell> {
    target(m).filter(|c| c[1] >= 1)
}
fn string(v: &Value) -> Option<String> {
    v.as_str().map(str::to_owned)
}

fn movement(m: &Value) -> Option<Move> {
    let [x, y, z, yaw, pitch] = ["x", "y", "z", "yaw", "pitch"].map(|k| m[k].as_f64());
    let at = Point::new(x?, y?, z?);
    let limit = f64::from(WORLD_LIMIT);
    let inside = at.x.abs() <= limit && at.z.abs() <= limit && (-32.0..=HEIGHT as f64 + 64.0).contains(&at.y);
    let pose = m["sn"].as_f64().filter(|&p| is_pose(p)).unwrap_or(0.0);
    Some(Move {
        at: inside.then_some(at),
        yaw: yaw?,
        pitch: pitch?,
        crouch: pose == 1.0,
        climb: if pose >= 2.0 { pose } else { 0.0 },
        slot: hotbar(&m["slot"]),
    })
}

fn inv_op(m: &Value) -> Option<InvOp> {
    let op = word(&m["op"], ["click", "shift", "close", "creative", "creativeSet", "drop", "equip", "stationCraft"])?;
    if op == "stationCraft" {
        return Some(InvOp::Craft { at: target(m), recipe: string(&m["recipe"]).unwrap_or_default() });
    }
    Some(InvOp::Bag(match Action::parse(m)? {
        Action::Drop(from, _) => Action::Drop(from, flag(&m["all"])),
        a => a,
    }))
}

fn farm(m: &Value) -> Option<FromClient> {
    let op = match m["op"].as_str().unwrap_or("") {
        "eat" => FarmOp::Eat,
        "finish" => FarmOp::Finish,
        "cancel" => FarmOp::Cancel,
        "throw" => FarmOp::Throw(m["power"].as_f64().unwrap_or(1.0).clamp(1.0, crate::throwing::MAX_POWER)),
        "animal" => FarmOp::Animal(int(&m["id"])),
        "till" => FarmOp::Till(soft(m)?),
        "fill" => FarmOp::Fill(soft(m)?),
        "pour" => FarmOp::Pour(soft(m)?),
        _ => FarmOp::Touch(soft(m)?),
    };
    Some(FromClient::Farm { slot: hotbar(&m["slot"])?, op })
}

fn start(m: &Value) -> Option<Start> {
    let slot = hotbar(&m["slot"])?;
    match m["act"].as_str()? {
        "drink" => Some(Start::Drink(slot)),
        "sip" => Some(Start::Sip(slot, target(m)?)),
        _ => None,
    }
}

impl FromClient {
    /// None — сообщение не разобрать: сервер его пропускает
    pub fn parse(m: &Value) -> Option<Self> {
        let id = || int(&m["id"]);
        let slot = hotbar(&m["slot"]);
        Some(match m["type"].as_str()? {
            "hello" => Self::Hello(Hello {
                v: int(&m["v"]),
                nick: nick(&m["nick"]),
                resume: string(&m["resume"]),
                token: string(&m["token"]),
            }),
            "difficulty" => Self::Difficulty(m["value"].as_str().and_then(Difficulty::find)),
            "farm" => farm(m)?,
            "home" => Self::Home(soft(m)?),
            "wake" => Self::Wake,
            "chestMove" => Self::ChestMove {
                token: safe(&m["token"])?,
                seq: safe(&m["seq"])?,
                slot: small(&m["slot"], 0, 255)? as usize,
                click: match word(&m["op"], ["click", "shift"])? {
                    "click" if m["button"] == "right" => Some(Button::Right),
                    "click" => Some(Button::Left),
                    _ => None,
                },
            },
            "chestClose" => Self::ChestClose,
            "shear" => Self::Shear { id: id()?, slot },
            "pause" => Self::Pause(flag(&m["on"])),
            "caveVisit" => {
                let inside =
                    |c: &Cell| c[0].abs() < WORLD_LIMIT && c[2].abs() < WORLD_LIMIT && (2..HEIGHT as i32 - 2).contains(&c[1]);
                Self::CaveVisit(target(m).filter(inside)?)
            }
            "swing" => Self::Swing(slot?),
            "move" => Self::Move(movement(m)?),
            "skin" => Self::Skin(string(&m["data"]).filter(|s| skin::is_skin(s))?),
            "chunks" => {
                let far = WORLD_LIMIT.div_euclid(CHUNK as i32) + i32::from(WORLD_LIMIT % CHUNK as i32 != 0);
                let one = |e: &Value| Some([small(e.get(0)?, -far, far)?, small(e.get(1)?, -far, far)?]);
                Self::Chunks(first(&m["list"], CHUNKS_MAX)?.filter(|e| e.is_array()).filter_map(one).collect())
            }
            "set" => Self::Set(Set {
                seq: int(&m["seq"]),
                cell: soft(m),
                block: block(&m["b"]),
                slot,
                wall: small(&m["wall"], 0, 3).map(|d| d as u8),
                up: flag(&m["up"]),
            }),
            "chat" => Self::Chat(m["text"].as_str().map(clean_chat).filter(|t| !t.is_empty())?),
            "ping" => Self::Ping { t: m["t"].as_f64(), rtt: m["rtt"].as_f64().map(|n| clamp(round(n), 0.0, 9999.0) as i32) },
            "kick" => Self::Kick(m["nick"].as_str().map(clean_nick).unwrap_or_default()),
            "respawn" => Self::Respawn { by: int(&m["by"]) },
            "attack" => Self::Attack { id: id()?, slot },
            "hitEnemy" => Self::HitEnemy { id: id()?, slot },
            "hitSheep" => Self::HitSheep { id: id()?, slot },
            "enemyDebug" => Self::EnemyDebug {
                open: flag(&m["open"]),
                aggressive: m["aggressive"].as_bool(),
                spawn: m["spawn"].as_str().and_then(Kind::find),
            },
            "dig" => Self::Dig(target(m)?),
            "inv" => Self::Inv { seq: int(&m["seq"]), op: inv_op(m) },
            "useStart" => Self::UseStart(start(m)),
            "useStop" => Self::UseStop,
            "use" => Self::Use {
                seq: int(&m["seq"]),
                act: UseAct::ALL.iter().find(|a| m["act"] == a.1).map(|a| a.0),
                slot,
                cell: target(m),
            },
            "hp" => Self::Hp { v: small(&m["v"], 0, MAX_HP)?, rev: if m["rev"].is_null() { 0 } else { int(&m["rev"])? } },
            _ => return None,
        })
    }

    /// Так, как понимают и прежние серверы
    pub fn to_json(&self) -> Value {
        let at = |c: Option<Cell>| c.map_or([None; 3], |c| c.map(Some));
        match self {
            Self::Hello(h) => json!({ "type": "hello", "v": h.v, "nick": h.nick, "resume": h.resume, "token": h.token }),
            Self::Difficulty(d) => json!({ "type": "difficulty", "value": d.map(Difficulty::key) }),
            Self::Farm { slot, op } => write_farm(*slot, *op),
            Self::Home([x, y, z]) => json!({ "type": "home", "x": x, "y": y, "z": z }),
            Self::Wake => json!({ "type": "wake" }),
            Self::ChestMove { token, seq, slot, click } => json!({
                "type": "chestMove", "token": token, "seq": seq, "slot": slot,
                "op": if click.is_some() { "click" } else { "shift" }, "button": click.map(button),
            }),
            Self::ChestClose => json!({ "type": "chestClose" }),
            Self::Shear { id, slot } => json!({ "type": "shear", "id": id, "slot": slot }),
            Self::Pause(on) => json!({ "type": "pause", "on": on }),
            Self::CaveVisit([x, y, z]) => json!({ "type": "caveVisit", "x": x, "y": y, "z": z }),
            Self::Swing(slot) => json!({ "type": "swing", "slot": slot }),
            Self::Move(m) => {
                let p = m.at.unwrap_or(Point::new(0.0, -1000.0, 0.0));
                json!({
                    "type": "move", "x": js::num(p.x), "y": js::num(p.y), "z": js::num(p.z),
                    "yaw": js::num(m.yaw), "pitch": js::num(m.pitch),
                    "sn": js::num(if m.crouch { 1.0 } else { m.climb }), "slot": m.slot,
                })
            }
            Self::Skin(data) => json!({ "type": "skin", "data": data }),
            Self::Chunks(list) => json!({ "type": "chunks", "list": list }),
            Self::Set(s) => {
                let [x, y, z] = at(s.cell);
                json!({
                    "type": "set", "x": x, "y": y, "z": z, "b": s.block.map(|b| &tables().blocks[b as usize].name),
                    "slot": s.slot, "seq": s.seq, "wall": s.wall, "up": s.up,
                })
            }
            Self::Chat(text) => json!({ "type": "chat", "text": text }),
            Self::Ping { t, rtt } => json!({ "type": "ping", "t": t.map(js::num), "rtt": rtt }),
            Self::Kick(nick) => json!({ "type": "kick", "nick": nick }),
            Self::Respawn { by } => json!({ "type": "respawn", "by": by }),
            Self::Attack { id, slot } => json!({ "type": "attack", "id": id, "slot": slot }),
            Self::HitEnemy { id, slot } => json!({ "type": "hitEnemy", "id": id, "slot": slot }),
            Self::HitSheep { id, slot } => json!({ "type": "hitSheep", "id": id, "slot": slot }),
            Self::EnemyDebug { open, aggressive, spawn } => {
                json!({ "type": "enemyDebug", "open": open, "aggressive": aggressive, "spawn": spawn.map(Kind::key) })
            }
            Self::Dig([x, y, z]) => json!({ "type": "dig", "x": x, "y": y, "z": z }),
            Self::Inv { seq, op } => {
                let mut m = op.as_ref().map_or_else(|| json!({}), write_inv);
                m["type"] = "inv".into();
                m["seq"] = json!(seq);
                m
            }
            Self::UseStart(s) => match s {
                None => json!({ "type": "useStart" }),
                Some(Start::Drink(slot)) => json!({ "type": "useStart", "act": "drink", "slot": slot }),
                Some(Start::Sip(slot, [x, y, z])) => {
                    json!({ "type": "useStart", "act": "sip", "slot": slot, "x": x, "y": y, "z": z })
                }
            },
            Self::UseStop => json!({ "type": "useStop" }),
            Self::Use { seq, act, slot, cell } => {
                let [x, y, z] = at(*cell);
                json!({ "type": "use", "act": act.map(UseAct::name), "x": x, "y": y, "z": z, "slot": slot, "seq": seq })
            }
            Self::Hp { v, rev } => json!({ "type": "hp", "v": v, "rev": rev }),
        }
    }
}

fn button(b: Button) -> &'static str {
    if b == Button::Right { "right" } else { "left" }
}

fn write_farm(slot: usize, op: FarmOp) -> Value {
    let simple = |op: &str| json!({ "type": "farm", "slot": slot, "op": op });
    let at = |op: &str, [x, y, z]: Cell| json!({ "type": "farm", "slot": slot, "op": op, "x": x, "y": y, "z": z });
    match op {
        FarmOp::Eat => simple("eat"),
        FarmOp::Finish => simple("finish"),
        FarmOp::Cancel => simple("cancel"),
        FarmOp::Throw(power) if power > 1.0 => json!({ "type": "farm", "slot": slot, "op": "throw", "power": power }),
        FarmOp::Throw(_) => simple("throw"),
        FarmOp::Animal(id) => json!({ "type": "farm", "slot": slot, "op": "animal", "id": id }),
        FarmOp::Till(c) => at("till", c),
        FarmOp::Fill(c) => at("fill", c),
        FarmOp::Pour(c) => at("pour", c),
        FarmOp::Touch(c) => at("use", c),
    }
}

fn write_inv(op: &InvOp) -> Value {
    let id = |i: Item| i.name();
    match op {
        InvOp::Craft { at, recipe } => {
            let [x, y, z] = at.map_or([None; 3], |c| c.map(Some));
            json!({ "op": "stationCraft", "recipe": recipe, "x": x, "y": y, "z": z })
        }
        InvOp::Bag(a) => match *a {
            Action::Click(slot, b) => json!({ "op": "click", "slot": slot, "button": button(b) }),
            Action::Shift(slot) => json!({ "op": "shift", "slot": slot }),
            Action::Close => json!({ "op": "close" }),
            Action::Creative(i) => json!({ "op": "creative", "id": id(i) }),
            Action::CreativeSet(slot, i) => json!({ "op": "creativeSet", "slot": slot, "id": id(i) }),
            Action::Equip(slot) => json!({ "op": "equip", "slot": slot }),
            Action::Drop(From::Slot(slot), all) => json!({ "op": "drop", "slot": slot, "all": all }),
            Action::Drop(From::Cursor, all) => json!({ "op": "drop", "slot": "cursor", "all": all }),
            // Поставил блок и износ инструмента сервер считает сам: по сети они не ходят
            Action::Use(_) | Action::Wear(_) => json!({}),
        },
    }
}
