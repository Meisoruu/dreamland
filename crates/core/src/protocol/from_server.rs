//! Сообщения сервера. Игра проверяет и их: числа в границах, строки обрезаны, лишнее отброшено.
//! [`FromServer::parse`] возвращает только годное, [`FromServer::to_json`] пишет так, как понимают прежние версии.

use std::sync::Arc;

use serde_json::{Map, Value, json};

use super::Cell;
use super::check::*;
use crate::blocks::{Id, tables};
use crate::config::{CHAT_MAX, CHUNK, CHUNK_VOLUME, PROTOCOL, WORLD_LIMIT};
use crate::items::gear::{Worn, clean_worn};
use crate::items::inventory::{Inventory, clean_stack, named_stack};
use crate::items::{Item, Stack};
use crate::math::{Point, clamp, hypot2};
use crate::mobs::enemies::{self, Blow, Difficulty, Kind, rules, skeletons};
use crate::mobs::sheep::clips::Clip;
use crate::mobs::sheep::faces::Face;
use crate::mobs::sheep::{Pack, State};
use crate::physics::climb::is_pose;
use crate::sky::clouds::Sky;
use crate::survival::fuel::Burn;
use crate::survival::{Cause, Needs, SURVIVAL};
use crate::world::terrain::blend::CELL;
use crate::{js, skin};

/// 10 сердец половинками
pub const MAX_HP: i32 = 20;
/// Кипячение дольше не длится, с
const BOIL_MAX: f64 = 120.0;
/// Музыка, которую может включить сервер
const MUSIC: [&str; 1] = ["start"];
const FARM_FX: [&str; 7] = ["grow", "hoe", "water", "love", "shell", "thunder", "plop"];
const HOME_FX: [&str; 7] = ["door", "gate", "open", "close", "shear", "transfer", "barrel"];
/// Дольше ни один костёр не горит, с: остальное в сообщении — ошибка
const BURN_MAX: f64 = 86_400.0;
const ROAST: [&str; 4] = ["chicken", "potato", "mutton", "beef"];

#[derive(Clone, PartialEq, Debug)]
pub struct Player {
    pub id: i64,
    pub nick: String,
    pub item: Option<Item>,
    pub worn: Worn,
    pub at: Point,
    pub yaw: f64,
    pub pitch: f64,
    pub crouch: bool,
    pub poison: bool,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Welcome {
    pub id: i64,
    pub nick: String,
    pub host: bool,
    pub local: bool,
    pub seed: i64,
    pub land: u8,
    /// Клетки прежней земли, если мир начат до новой
    pub old_land: Option<Arc<[(i32, i32)]>>,
    pub trees: bool,
    pub caves: u8,
    pub flora: bool,
    pub difficulty: Difficulty,
    pub creative: bool,
    pub time: f64,
    pub day: i64,
    pub day_length: f64,
    pub at: Point,
    pub players: Vec<Player>,
    /// Ключ, по которому сервер узнает вернувшегося игрока
    pub resume: Option<String>,
    pub fly: bool,
    pub skins: bool,
    pub gestures: bool,
    pub sky: Sky,
    pub inv: Inventory,
    pub thirst: f64,
    pub poison: f64,
    pub thirsty: bool,
    pub hp: i32,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Boil {
    Start(Cell, f64),
    Done,
    /// Почему сброшено: fire, far, item
    Cancel(Option<&'static str>),
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Drop {
    pub id: i64,
    pub item: Item,
    pub n: i64,
    pub at: Point,
}

/// Где лежат вещи погибшего
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Grave {
    pub id: i64,
    pub at: Point,
    pub stacks: i64,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Enemy {
    pub id: i64,
    pub kind: Kind,
    pub armed: bool,
    /// Каким приёмом бьёт Камнеспин или медведь
    pub blow: Option<Blow>,
    pub at: Point,
    pub yaw: f64,
    pub state: enemies::State,
    pub age: f64,
    pub hp: i64,
    /// Игрок, а меньше нуля — овца
    pub target: i64,
    pub fire: bool,
    /// Растёт с каждым ударом
    pub serial: i64,
    /// 0…1: исчезает вдали от игроков
    pub fade: f64,
    /// Путь — только при открытой отладке
    pub route: Option<Vec<Point>>,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Enemies {
    pub list: Vec<Enemy>,
    /// Момент снимка по часам сервера, с
    pub t: Option<f64>,
    pub ms: f64,
    pub count: i64,
    pub aggressive: bool,
    pub difficulty: Difficulty,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Moved {
    pub id: i64,
    pub at: Point,
    pub yaw: f64,
    pub pitch: f64,
    /// 0, 1 — присел, 2…4 — лезет на уступ
    pub pose: f64,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Online {
    pub id: i64,
    pub nick: String,
    pub ping: i64,
    pub host: bool,
}

#[derive(Clone, PartialEq, Debug)]
pub enum FromServer {
    Welcome(Box<Welcome>),
    Needs {
        thirst: f64,
        poison: f64,
        on: bool,
    },
    /// Урон без смерти: снять amount половинок, но не ниже floor
    Harm {
        cause: Cause,
        amount: i32,
        floor: i32,
    },
    Boil(Boil),
    /// Другой игрок отравлен или выздоровел
    Fx {
        id: i64,
        poison: bool,
    },
    Equip {
        id: i64,
        item: Option<Item>,
    },
    Worn {
        id: i64,
        list: Worn,
    },
    Gesture {
        id: i64,
        place: bool,
        item: Option<Item>,
    },
    /// Другой игрок пьёт или перестал
    Act {
        id: i64,
        drink: bool,
    },
    Fly(bool),
    Chest {
        token: i64,
        heat: f64,
        progress: f64,
        slots: Vec<Option<Stack>>,
    },
    ChestClose,
    /// Кто спит: игрок, кровать, поворот
    Sleep {
        total: i64,
        list: Vec<(i64, Cell, u8)>,
    },
    Egg {
        at: Point,
        speed: Point,
    },
    /// Какашка полетела. Этого и двух следующих сообщений прежние версии не знают и пропускают их
    Poop {
        at: Point,
        speed: Point,
    },
    /// Шлёпнулась о блок. Грань: −X, +X, −Y, +Y, −Z, +Z
    Splat {
        at: Point,
        face: usize,
    },
    /// Попала в игрока
    PoopHit {
        id: i64,
        head: bool,
        at: Point,
    },
    /// Снежок полетел
    Snowball {
        at: Point,
        speed: Point,
    },
    /// Снежок рассыпался о блок или игрока
    SnowHit(Point),
    /// Погода 0…5 и сила осадков
    Season {
        n: i32,
        on: bool,
        weather: u8,
    },
    FarmFx(Cell, &'static str),
    Roast(Cell, Option<&'static str>, f64),
    /// Сколько ещё горит костёр. Версия 2.1.0 этого сообщения не знает и пропускает его
    Burn(Cell, Burn),
    HomeFx(Cell, &'static str),
    /// ack — номер последнего учтённого действия
    Inv {
        ack: i64,
        inv: Box<Inventory>,
    },
    Mode {
        creative: bool,
    },
    Items(Vec<Drop>),
    Graves {
        list: Vec<Grave>,
        fresh: Option<i64>,
    },
    /// По мне попал игрок
    Hurt {
        amount: i32,
        by: i64,
        nick: String,
        kx: f64,
        kz: f64,
    },
    Hit(i64),
    Difficulty(Difficulty),
    EnemyHurt {
        kind: Kind,
        hp: i32,
        rev: i64,
        kx: f64,
        kz: f64,
    },
    Enemies(Enemies),
    Sheep(Vec<Pack>),
    Music(&'static str),
    SheepGone {
        id: i64,
        dead: bool,
        t: Option<f64>,
    },
    SheepHit(i64),
    ItemGone {
        id: i64,
        to: Option<i64>,
    },
    /// Изменения чанка: индекс и блок; постройки для облаков
    Chunk {
        cx: i32,
        cz: i32,
        mods: Vec<(u16, Id)>,
        obst: Vec<[i32; 3]>,
    },
    Join(Player),
    Skin {
        id: i64,
        data: String,
    },
    Leave(i64),
    Pos(Vec<Moved>),
    Block(Cell, Id),
    Blocks(Vec<(Cell, Id)>),
    Fall {
        at: Cell,
        to: i32,
        id: Id,
        origin: Id,
    },
    /// Без ника — сообщение игры
    Chat {
        /// Номер игрока; у слов самой игры его нет
        id: Option<i64>,
        nick: Option<String>,
        text: String,
    },
    Players(Vec<Online>),
    Pong(f64),
    Time {
        t: f64,
        day: Option<i64>,
    },
    Paused {
        on: bool,
        time: f64,
        day: i64,
    },
    Sky(Sky),
    Obst(Vec<[i32; 3]>),
    Correct(Point),
    Respawned(Point),
    Error {
        code: String,
        message: String,
    },
}

fn player(p: &Value) -> Option<Player> {
    let (id, at) = (int(&p["id"])?, place(p)?);
    let nick = Some(nick(&p["nick"])).filter(|n| !n.is_empty())?;
    Some(Player {
        id,
        nick,
        item: item(&p["item"]),
        worn: clean_worn(&p["worn"]),
        at,
        yaw: angle(&p["yaw"]),
        pitch: angle(&p["pitch"]),
        crouch: flag(&p["crouch"]),
        poison: flag(&p["poison"]),
    })
}

fn needs(v: &Value) -> Option<(f64, f64)> {
    v["th"].as_f64().zip(v["ps"].as_f64())?;
    let n = Needs::unpack(v, &SURVIVAL);
    Some((n.thirst, n.poison))
}

/// Клетки карты построек; одна негодная — отбрасывается всё
fn walls(v: &Value, max: usize) -> Option<Vec<[i32; 3]>> {
    let list = v.as_array().filter(|a| a.len().is_multiple_of(3) && a.len() <= max * 3)?;
    let far = WORLD_LIMIT / 4 + 4;
    let one = |c: &[Value; 3]| Some([small(&c[0], -far, far)?, small(&c[1], -far, far)?, small(&c[2], 0, 4096)?]);
    list.as_chunks::<3>().0.iter().map(one).collect()
}

fn enemy(e: &Value, armed: &[i64], blows: &[(i64, Blow)]) -> Option<Enemy> {
    let a = e.as_array().filter(|a| a.len() == 14)?;
    let kind = Kind::find(a[1].as_str()?)?;
    let state = a[6].as_str().filter(|s| s.encode_utf16().count() <= 16)?;
    let route = match &a[13] {
        Value::Null => None,
        r => Some(r.as_array().filter(|r| r.len() <= 24)?.iter().map(place).collect::<Option<_>>()?),
    };
    let id = int(&a[0])?;
    Some(Enemy {
        id,
        kind,
        armed: kind == Kind::Skeleton && armed.contains(&id),
        blow: blows.iter().find(|b| b.1.kind() == kind && b.0 == id).map(|b| b.1),
        at: point(&a[2], &a[3], &a[4])?,
        yaw: a[5].as_f64()?,
        // Незнакомое состояние — из версии новее: существо просто стоит или идёт
        state: enemies::State::find(state).unwrap_or_default(),
        age: a[7].as_f64().filter(|&v| v >= 0.0)?,
        hp: int(&a[8])?,
        target: int(&a[9])?,
        fire: a[10].as_bool()?,
        serial: int(&a[11])?,
        fade: a[12].as_f64().filter(|v| (0.0..=1.0).contains(v))?,
        route,
    })
}

fn sheep(e: &Value) -> Option<Pack> {
    let a = e.as_array().filter(|a| a.len() == 15)?;
    let positive = |v: &Value| v.as_f64().filter(|&n| n >= 0.0);
    let below = |v: &Value, n: usize| small(v, 0, n as i32 - 1);
    int(&a[0])?;
    below(&a[1], State::COUNT)?;
    below(&a[2], Clip::ALL.len())?;
    positive(&a[3])?;
    point(&a[4], &a[5], &a[6])?;
    coord(&a[8]).and(coord(&a[9]))?;
    positive(&a[10])?;
    positive(&a[11]).filter(|&v| v <= 20.0)?;
    below(&a[12], Face::ALL.len())?;
    int(&a[13])?;
    whole(&a[14])?;
    let mut out = [0.0; 15];
    for (o, v) in out.iter_mut().zip(a) {
        *o = v.as_f64()?;
    }
    Some(out)
}

/// Клетки парами чисел подряд
fn cells(v: &Value) -> Option<Arc<[(i32, i32)]>> {
    let far = WORLD_LIMIT / CELL + 8;
    let list: Vec<i32> = first(v, 1 << 18)?.map(|n| small(n, -far, far)).collect::<Option<_>>()?;
    Some(list.as_chunks().0.iter().map(|&[x, z]| (x, z)).collect())
}

fn welcome(m: &Value) -> Option<Welcome> {
    let hex = |s: &&str| s.len() == 32 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
    let (thirst, poison) = needs(&m["needs"]).unwrap_or((SURVIVAL.thirst.max, 0.0));
    Some(Welcome {
        id: int(&m["id"])?,
        seed: int(&m["seed"])?,
        time: m["time"].as_f64()?,
        day_length: m["dayLength"].as_f64().filter(|&v| v > 0.0)?,
        at: place(&m["pos"])?,
        nick: nick(&m["nick"]),
        host: flag(&m["host"]),
        local: flag(&m["local"]),
        land: small(&m["land"], 1, 4).unwrap_or(1) as u8,
        old_land: cells(&m["oldLand"]),
        trees: flag(&m["trees"]),
        caves: small(&m["caves"], 2, 4).unwrap_or(1) as u8,
        flora: flag(&m["flora"]),
        difficulty: m["difficulty"].as_str().and_then(Difficulty::find).unwrap_or_default(),
        creative: m["mode"] == "creative",
        day: whole(&m["day"]).unwrap_or(0),
        players: first(&m["players"], 64).map_or(Vec::new(), |list| list.filter_map(player).collect()),
        resume: m["resume"].as_str().filter(hex).map(str::to_owned),
        fly: flag(&m["fly"]),
        skins: flag(&m["skins"]),
        gestures: flag(&m["gestures"]),
        sky: Sky::load(&m["sky"]),
        inv: Inventory::unpack(&m["inv"]),
        thirst,
        poison,
        thirsty: flag(&m["thirst"]),
        hp: small(&m["hp"], 1, MAX_HP).unwrap_or(MAX_HP),
    })
}

fn chunk(m: &Value) -> Option<FromServer> {
    let far = WORLD_LIMIT / CHUNK as i32 + 1;
    let raw = m["m"].as_array().filter(|a| a.len().is_multiple_of(2) && a.len() <= CHUNK_VOLUME * 2)?;
    let one = |c: &[Value; 2]| Some((small(&c[0], 256, CHUNK_VOLUME as i32 - 1)? as u16, block_id(&c[1])?));
    Some(FromServer::Chunk {
        cx: small(&m["cx"], -far, far)?,
        cz: small(&m["cz"], -far, far)?,
        mods: raw.as_chunks::<2>().0.iter().map(one).collect::<Option<_>>()?,
        obst: walls(&m["o"], 16).unwrap_or_default(),
    })
}

fn chest(m: &Value) -> Option<FromServer> {
    let slots = m["slots"].as_array().filter(|a| [27, 18, 3].contains(&a.len()))?;
    let limited = |v: &Value, max| v.as_f64().map_or(0.0, |n| clamp(n, 0.0, max));
    Some(FromServer::Chest {
        token: int(&m["token"])?,
        heat: limited(&m["heat"], 90.0),
        progress: limited(&m["progress"], 8.0),
        slots: slots.iter().map(clean_stack).collect(),
    })
}

fn enemies_of(m: &Value) -> Option<Enemies> {
    let armed: Vec<i64> = first(&m["armed"], skeletons::LIMIT).map_or(Vec::new(), |l| l.filter_map(int).collect());
    let blow = |b: &Value| {
        let [id, name] = b.as_array()?.as_slice() else { return None };
        Some((int(id)?, Blow::find(name.as_str()?)?))
    };
    let blows: Vec<_> = first(&m["moves"], rules::LIMIT).map_or(Vec::new(), |l| l.filter_map(blow).collect());
    Some(Enemies {
        list: first(&m["list"], rules::LIMIT + skeletons::LIMIT)?.filter_map(|e| enemy(e, &armed, &blows)).collect(),
        t: m["t"].as_f64(),
        ms: m["ms"].as_f64()?,
        count: int(&m["count"])?,
        aggressive: flag(&m["aggressive"]),
        difficulty: Difficulty::find(m["difficulty"].as_str()?)?,
    })
}

impl FromServer {
    /// Проверенное сообщение или None
    pub fn parse(m: &Value) -> Option<Self> {
        let id = || int(&m["id"]);
        Some(match m["type"].as_str()? {
            "welcome" => Self::Welcome(Box::new(welcome(m)?)),
            "needs" => {
                let (thirst, poison) = needs(m)?;
                Self::Needs { thirst, poison, on: flag(&m["on"]) }
            }
            "harm" => Self::Harm {
                cause: Cause::find(m["cause"].as_str()?)?,
                amount: small(&m["amount"], 1, MAX_HP)?,
                floor: small(&m["floor"], 0, MAX_HP)?,
            },
            "boil" => Self::Boil(match m["state"].as_str()? {
                "start" => {
                    Boil::Start(cell(&m["x"], &m["y"], &m["z"])?, m["dur"].as_f64().filter(|&d| d > 0.0 && d <= BOIL_MAX)?)
                }
                "done" => Boil::Done,
                "cancel" => Boil::Cancel(word(&m["reason"], ["fire", "far", "item"])),
                _ => return None,
            }),
            "fx" => Self::Fx { id: id()?, poison: flag(&m["poison"]) },
            "equip" => Self::Equip { id: id()?, item: item(&m["item"]) },
            "worn" => Self::Worn { id: id()?, list: clean_worn(&m["list"]) },
            "gesture" => Self::Gesture { id: id()?, place: flag(&m["place"]), item: item(&m["item"]) },
            "act" => {
                let drink = m["a"] == "drink";
                if !drink && !m["a"].is_null() {
                    return None;
                }
                Self::Act { id: id()?, drink }
            }
            "fly" => Self::Fly(flag(&m["allowed"])),
            "chest" => chest(m)?,
            "chestClose" => Self::ChestClose,
            "sleep" => Self::Sleep {
                total: int(&m["total"])?,
                list: first(&m["list"], 64)?
                    .filter_map(|a| {
                        let a = a.as_array().filter(|a| a.len() == 5)?;
                        Some((int(&a[0])?, cell(&a[1], &a[2], &a[3])?, small(&a[4], 0, 3)? as u8))
                    })
                    .collect(),
            },
            "egg" => Self::Egg { at: place(m)?, speed: Point::new(m["vx"].as_f64()?, m["vy"].as_f64()?, m["vz"].as_f64()?) },
            "poop" => Self::Poop { at: place(m)?, speed: Point::new(m["vx"].as_f64()?, m["vy"].as_f64()?, m["vz"].as_f64()?) },
            "splat" => Self::Splat { at: place(m)?, face: small(&m["face"], 0, 5)? as usize },
            "poopHit" => Self::PoopHit { id: id()?, head: flag(&m["head"]), at: place(m)? },
            "snowball" => {
                Self::Snowball { at: place(m)?, speed: Point::new(m["vx"].as_f64()?, m["vy"].as_f64()?, m["vz"].as_f64()?) }
            }
            "snowHit" => Self::SnowHit(place(m)?),
            "season" => Self::Season {
                weather: small(&m["weather"], 0, 5)? as u8,
                n: int(&m["n"])?.clamp(0, 20) as i32,
                on: flag(&m["on"]),
            },
            "farmFx" => Self::FarmFx(cell_of(&m["p"])?, word(&m["name"], FARM_FX)?),
            "roast" => {
                let raw = m.get("id")?;
                let food = if raw.is_null() { None } else { Some(word(raw, ROAST)?) };
                Self::Roast(cell_of(&m["p"])?, food, m["t"].as_f64()?)
            }
            "burn" => {
                let secs = |v: &Value| v.as_f64().filter(|v| (0.0..=BURN_MAX).contains(v));
                Self::Burn(cell_of(&m["p"])?, Burn { left: secs(&m["left"])?, full: secs(&m["full"])? })
            }
            "homeFx" => Self::HomeFx(cell_of(&m["p"])?, word(&m["name"], HOME_FX)?),
            "inv" => Self::Inv { ack: int(&m["ack"])?, inv: Box::new(Inventory::unpack(m)) },
            "mode" => Self::Mode { creative: m["mode"] == "creative" },
            "items" => Self::Items(
                first(&m["list"], 512)?
                    .filter_map(|e| {
                        let e = e.as_array().filter(|e| e.len() >= 6)?;
                        let n = int(&e[2]).filter(|&n| n > 0)?;
                        Some(Drop { id: int(&e[0])?, item: item(&e[1])?, n, at: point(&e[3], &e[4], &e[5])? })
                    })
                    .collect(),
            ),
            "graves" => Self::Graves {
                fresh: int(&m["fresh"]),
                list: first(&m["list"], 16)?
                    .filter_map(|g| {
                        let g = g.as_array().filter(|g| g.len() >= 5)?;
                        let stacks = int(&g[4]).filter(|&n| n > 0)?;
                        Some(Grave { id: int(&g[0])?, at: point(&g[1], &g[2], &g[3])?, stacks })
                    })
                    .collect(),
            },
            "hurt" => Self::Hurt {
                amount: small(&m["amount"], 1, 20)?,
                by: int(&m["by"])?,
                kx: clamp(m["kx"].as_f64()?, -1.0, 1.0),
                kz: clamp(m["kz"].as_f64()?, -1.0, 1.0),
                nick: known_nick(&m["nick"]),
            },
            "hit" => Self::Hit(id()?),
            "difficulty" => Self::Difficulty(Difficulty::find(m["value"].as_str()?)?),
            "enemyHurt" => {
                let (kx, kz) = m["kx"].as_f64().zip(m["kz"].as_f64()).filter(|&(x, z)| hypot2(x, z) <= 2.0)?;
                Self::EnemyHurt {
                    kind: Kind::find(m["kind"].as_str()?)?,
                    hp: small(&m["hp"], 0, MAX_HP)?,
                    rev: int(&m["rev"])?,
                    kx,
                    kz,
                }
            }
            "enemies" => Self::Enemies(enemies_of(m)?),
            "sheep" => Self::Sheep(first(&m["list"], 512)?.filter_map(sheep).collect()),
            "music" => Self::Music(word(&m["name"], MUSIC)?),
            "sheepGone" => Self::SheepGone { id: id()?, dead: flag(&m["dead"]), t: m["t"].as_f64().filter(|&t| t >= 0.0) },
            "sheepHit" => Self::SheepHit(id()?),
            "itemGone" => Self::ItemGone { id: int(&m["eid"])?, to: int(&m["to"]) },
            "chunk" => chunk(m)?,
            "join" => Self::Join(player(m)?),
            "skin" => Self::Skin { id: id()?, data: m["data"].as_str().filter(|d| skin::is_skin(d))?.to_owned() },
            "leave" => Self::Leave(id()?),
            "pos" => Self::Pos(
                first(&m["list"], 64)?
                    .filter_map(|e| {
                        let e = e.as_array().filter(|e| e.len() >= 6)?;
                        let pose = e.get(6).and_then(Value::as_f64).filter(|&v| is_pose(v)).unwrap_or(0.0);
                        let at = point(&e[1], &e[2], &e[3])?;
                        Some(Moved { id: int(&e[0])?, at, yaw: e[4].as_f64()?, pitch: e[5].as_f64()?, pose })
                    })
                    .collect(),
            ),
            "block" => Self::Block(cell(&m["x"], &m["y"], &m["z"])?, block(&m["b"])?),
            "blocks" => {
                let list = m["list"].as_array().filter(|a| a.len() <= 320 && a.len().is_multiple_of(4))?;
                let one = |c: &[Value; 4]| Some((cell(&c[0], &c[1], &c[2])?, block_id(&c[3])?));
                Self::Blocks(list.as_chunks::<4>().0.iter().map(one).collect::<Option<_>>()?)
            }
            "fall" => {
                let at = cell(&m["x"], &m["y"], &m["z"])?;
                Self::Fall { at, to: small(&m["to"], 0, at[1] - 1)?, id: block(&m["b"])?, origin: block(&m["o"])? }
            }
            "chat" => {
                let text = Some(text(&m["text"], CHAT_MAX + 40)).filter(|t| !t.is_empty())?;
                Self::Chat { id: int(&m["id"]), nick: (!flag(&m["system"])).then(|| known_nick(&m["nick"])), text }
            }
            "players" => Self::Players(
                first(&m["list"], 64)?
                    .filter_map(|p| {
                        Some(Online {
                            id: int(&p["id"])?,
                            nick: known_nick(&p["nick"]),
                            ping: int(&p["ping"]).unwrap_or(0).clamp(0, 9999),
                            host: flag(&p["host"]),
                        })
                    })
                    .collect(),
            ),
            "pong" => Self::Pong(m["t"].as_f64()?),
            "time" => Self::Time { t: m["t"].as_f64()?, day: whole(&m["day"]) },
            "paused" => Self::Paused { on: m["on"].as_bool()?, time: m["time"].as_f64()?, day: whole(&m["day"])? },
            "sky" => Self::Sky(Sky::load(&m["sky"])),
            "obst" => Self::Obst(walls(&m["list"], 50_000)?),
            "correct" => Self::Correct(place(m)?),
            "respawned" => Self::Respawned(place(m)?),
            "error" => {
                let message = text(&m["message"], 240);
                let message =
                    if message.is_empty() { "Сервер отказал в подключении.".into() } else { message };
                Self::Error { code: text(&m["code"], 20), message }
            }
            _ => return None,
        })
    }

    pub fn to_json(&self) -> Value {
        let (kind, body) = self.write();
        let mut out = Map::new();
        out.insert("type".into(), kind.into());
        if let Value::Object(fields) = body {
            out.extend(fields);
        }
        Value::Object(out)
    }

    fn write(&self) -> (&'static str, Value) {
        let n = js::num;
        let at = |p: &Point| json!({ "x": n(p.x), "y": n(p.y), "z": n(p.z) });
        let name = |i: &Option<Item>| i.map(Item::name);
        let block = |id: Id| tables().blocks[id as usize].name.as_str();
        let flat = |list: &[[i32; 3]]| list.concat();
        match self {
            Self::Welcome(w) => ("welcome", write_welcome(w)),
            Self::Needs { thirst, poison, on } => ("needs", json!({ "th": n(*thirst), "ps": n(*poison), "on": on })),
            Self::Harm { cause, amount, floor } => ("harm", json!({ "amount": amount, "cause": cause.name(), "floor": floor })),
            Self::Boil(Boil::Start([x, y, z], dur)) => {
                ("boil", json!({ "state": "start", "x": x, "y": y, "z": z, "dur": n(*dur) }))
            }
            Self::Boil(Boil::Done) => ("boil", json!({ "state": "done" })),
            Self::Boil(Boil::Cancel(reason)) => ("boil", json!({ "state": "cancel", "reason": reason })),
            Self::Fx { id, poison } => ("fx", json!({ "id": id, "poison": poison })),
            Self::Equip { id, item } => ("equip", json!({ "id": id, "item": name(item) })),
            Self::Worn { id, list } => ("worn", json!({ "id": id, "list": list.each_ref().map(name) })),
            Self::Gesture { id, place, item } => ("gesture", json!({ "id": id, "place": place, "item": name(item) })),
            Self::Act { id, drink } => ("act", json!({ "id": id, "a": drink.then_some("drink") })),
            Self::Fly(allowed) => ("fly", json!({ "allowed": allowed })),
            Self::Chest { token, heat, progress, slots } => {
                let slots: Vec<Value> = slots.iter().map(|&s| named_stack(s)).collect();
                ("chest", json!({ "token": token, "heat": n(*heat), "progress": n(*progress), "slots": slots }))
            }
            Self::ChestClose => ("chestClose", Value::Null),
            Self::Sleep { total, list } => {
                let list: Vec<Value> = list.iter().map(|(id, [x, y, z], turn)| json!([id, x, y, z, turn])).collect();
                ("sleep", json!({ "total": total, "list": list }))
            }
            Self::Egg { at: p, speed: v } => {
                ("egg", json!({ "x": n(p.x), "y": n(p.y), "z": n(p.z), "vx": n(v.x), "vy": n(v.y), "vz": n(v.z), "t": 0 }))
            }
            Self::Poop { at: p, speed: v } => {
                ("poop", json!({ "x": n(p.x), "y": n(p.y), "z": n(p.z), "vx": n(v.x), "vy": n(v.y), "vz": n(v.z) }))
            }
            Self::Splat { at: p, face } => ("splat", json!({ "x": n(p.x), "y": n(p.y), "z": n(p.z), "face": face })),
            Self::PoopHit { id, head, at: p } => {
                ("poopHit", json!({ "id": id, "head": head, "x": n(p.x), "y": n(p.y), "z": n(p.z) }))
            }
            Self::Snowball { at: p, speed: v } => {
                ("snowball", json!({ "x": n(p.x), "y": n(p.y), "z": n(p.z), "vx": n(v.x), "vy": n(v.y), "vz": n(v.z) }))
            }
            Self::SnowHit(p) => ("snowHit", json!({ "x": n(p.x), "y": n(p.y), "z": n(p.z) })),
            Self::Season { n, on, weather } => ("season", json!({ "n": n, "on": on, "weather": weather })),
            Self::FarmFx(p, name) => ("farmFx", json!({ "p": p, "name": name })),
            Self::Roast(p, id, t) => ("roast", json!({ "p": p, "id": id, "t": n(*t) })),
            Self::Burn(p, b) => ("burn", json!({ "p": p, "left": n(b.left), "full": n(b.full) })),
            Self::HomeFx(p, name) => ("homeFx", json!({ "p": p, "name": name })),
            Self::Inv { ack, inv } => {
                let mut out = inv.pack();
                out["ack"] = json!(ack);
                ("inv", out)
            }
            Self::Mode { creative } => ("mode", json!({ "mode": mode(*creative) })),
            Self::Items(list) => {
                let one = |d: &Drop| json!([d.id, d.item.name(), d.n, n(d.at.x), n(d.at.y), n(d.at.z)]);
                ("items", json!({ "list": list.iter().map(one).collect::<Vec<_>>() }))
            }
            Self::Graves { list, fresh } => {
                let one = |g: &Grave| json!([g.id, n(g.at.x), n(g.at.y), n(g.at.z), g.stacks]);
                ("graves", json!({ "list": list.iter().map(one).collect::<Vec<_>>(), "fresh": fresh }))
            }
            Self::Hurt { amount, by, nick, kx, kz } => {
                ("hurt", json!({ "amount": amount, "by": by, "nick": nick, "kx": n(*kx), "kz": n(*kz) }))
            }
            Self::Hit(id) => ("hit", json!({ "id": id })),
            Self::Difficulty(d) => ("difficulty", json!({ "value": d.key() })),
            Self::EnemyHurt { kind, hp, rev, kx, kz } => {
                ("enemyHurt", json!({ "kind": kind.key(), "hp": hp, "rev": rev, "kx": n(*kx), "kz": n(*kz) }))
            }
            Self::Enemies(e) => ("enemies", write_enemies(e)),
            Self::Sheep(list) => {
                let one = |p: &Pack| p.iter().map(|&v| n(v)).collect::<Vec<_>>();
                ("sheep", json!({ "list": list.iter().map(one).collect::<Vec<_>>() }))
            }
            Self::Music(name) => ("music", json!({ "name": name })),
            Self::SheepGone { id, dead, t } => ("sheepGone", json!({ "id": id, "dead": dead, "t": t.map_or(Value::Null, n) })),
            Self::SheepHit(id) => ("sheepHit", json!({ "id": id })),
            Self::ItemGone { id, to } => ("itemGone", json!({ "eid": id, "to": to })),
            Self::Chunk { cx, cz, mods, obst } => {
                let mods: Vec<u16> = mods.iter().flat_map(|&(i, id)| [i, id]).collect();
                ("chunk", json!({ "cx": cx, "cz": cz, "m": mods, "o": flat(obst) }))
            }
            Self::Join(p) => ("join", write_player(p)),
            Self::Skin { id, data } => ("skin", json!({ "id": id, "data": data })),
            Self::Leave(id) => ("leave", json!({ "id": id })),
            Self::Pos(list) => {
                let one = |m: &Moved| json!([m.id, n(m.at.x), n(m.at.y), n(m.at.z), n(m.yaw), n(m.pitch), n(m.pose)]);
                ("pos", json!({ "list": list.iter().map(one).collect::<Vec<_>>() }))
            }
            Self::Block([x, y, z], id) => ("block", json!({ "x": x, "y": y, "z": z, "b": block(*id) })),
            Self::Blocks(list) => {
                let flat: Vec<i32> = list.iter().flat_map(|&([x, y, z], id)| [x, y, z, i32::from(id)]).collect();
                ("blocks", json!({ "list": flat }))
            }
            Self::Fall { at: [x, y, z], to, id, origin } => {
                ("fall", json!({ "x": x, "y": y, "z": z, "to": to, "b": block(*id), "o": block(*origin) }))
            }
            Self::Chat { nick: None, text, .. } => ("chat", json!({ "system": true, "text": text })),
            Self::Chat { id, nick, text } => ("chat", json!({ "id": id, "nick": nick, "text": text })),
            Self::Players(list) => {
                let one = |p: &Online| json!({ "id": p.id, "nick": p.nick, "ping": p.ping, "host": p.host });
                ("players", json!({ "list": list.iter().map(one).collect::<Vec<_>>() }))
            }
            Self::Pong(t) => ("pong", json!({ "t": n(*t) })),
            Self::Time { t, day } => ("time", json!({ "t": n(*t), "day": day })),
            Self::Paused { on, time, day } => ("paused", json!({ "on": on, "time": n(*time), "day": day })),
            Self::Sky(sky) => ("sky", json!({ "sky": sky.save() })),
            Self::Obst(list) => ("obst", json!({ "list": flat(list) })),
            Self::Correct(p) => ("correct", at(p)),
            Self::Respawned(p) => ("respawned", at(p)),
            Self::Error { code, message } => ("error", json!({ "code": code, "message": message })),
        }
    }
}

fn mode(creative: bool) -> &'static str {
    if creative { "creative" } else { "survival" }
}

fn write_player(p: &Player) -> Value {
    json!({
        "id": p.id, "nick": p.nick, "item": p.item.map(Item::name), "worn": p.worn.map(|i| i.map(Item::name)),
        "x": js::num(p.at.x), "y": js::num(p.at.y), "z": js::num(p.at.z), "yaw": js::num(p.yaw),
        "pitch": js::num(p.pitch), "crouch": p.crouch, "poison": p.poison,
    })
}

fn write_welcome(w: &Welcome) -> Value {
    json!({
        "v": PROTOCOL, "id": w.id, "nick": w.nick, "host": w.host, "local": w.local, "seed": w.seed, "land": w.land,
        "oldLand": w.old_land.as_ref().map(|list| list.iter().flat_map(|c| [c.0, c.1]).collect::<Vec<_>>()),
        "trees": w.trees, "caves": w.caves, "flora": w.flora, "difficulty": w.difficulty.key(),
        "mode": mode(w.creative), "time": js::num(w.time), "day": w.day, "dayLength": js::num(w.day_length),
        "pos": { "x": js::num(w.at.x), "y": js::num(w.at.y), "z": js::num(w.at.z) },
        "players": w.players.iter().map(write_player).collect::<Vec<_>>(), "resume": w.resume, "fly": w.fly,
        "skins": w.skins, "gestures": w.gestures, "sky": w.sky.save(), "inv": w.inv.pack(),
        "needs": { "th": js::num(w.thirst), "ps": js::num(w.poison) }, "thirst": w.thirsty, "hp": w.hp,
    })
}

fn write_enemies(e: &Enemies) -> Value {
    let n = js::num;
    let spot = |p: &Point| json!({ "x": n(p.x), "y": n(p.y), "z": n(p.z) });
    let one = |m: &Enemy| {
        json!([
            m.id,
            m.kind.key(),
            n(m.at.x),
            n(m.at.y),
            n(m.at.z),
            n(m.yaw),
            m.state.key(),
            n(m.age),
            m.hp,
            m.target,
            m.fire,
            m.serial,
            n(m.fade),
            m.route.as_ref().map(|r| r.iter().map(spot).collect::<Vec<_>>()),
        ])
    };
    let armed: Vec<i64> = e.list.iter().filter(|m| m.armed).map(|m| m.id).collect();
    let blows: Vec<_> = e.list.iter().filter_map(|m| Some(json!([m.id, m.blow?.key()]))).collect();
    json!({
        "list": e.list.iter().map(one).collect::<Vec<_>>(), "armed": armed, "moves": blows, "t": e.t.map_or(Value::Null, n),
        "ms": n(e.ms), "count": e.count, "aggressive": e.aggressive, "difficulty": e.difficulty.key(),
    })
}
