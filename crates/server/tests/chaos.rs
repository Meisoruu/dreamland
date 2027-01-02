//! Трое играют как попало: ходят, строят, ломают, бросают, едят, дерутся, купаются в лаве, перезаходят.
//! Сервер не должен упасть, а мир — испортиться: у двери, кровати и ковра всегда две половины, все числа конечны,
//! а после перезапуска всё на месте.

mod common;

use std::collections::BTreeMap;
use std::fs;

use common::{folder, open};
use dreamland_core::blocks::home::{DIR, Home};
use dreamland_core::blocks::shapes::Blocks;
use dreamland_core::blocks::{AIR, Id, tables};
use dreamland_core::config::{HEIGHT, PROTOCOL};
use dreamland_core::items::Item;
use dreamland_core::items::inventory::{Action, Button, From};
use dreamland_core::math::{Mulberry32, Point, floor};
use dreamland_core::mobs::enemies::Kind;
use dreamland_core::physics::player::{Input, Player};
use dreamland_core::protocol::Cell;
use dreamland_core::protocol::from_client::{FarmOp, FromClient, Hello, InvOp, Move, Set, Start, UseAct};
use dreamland_core::protocol::from_server::FromServer;
use dreamland_server::game::{Game, Options, Out};
use serde_json::json;

const NICKS: [&str; 3] = ["Аня", "Боря", "Вера"];
/// То, с чем чаще всего случается интересное
const THINGS: [&str; 35] = [
    "poop",
    "poop",
    "snowball",
    "bear_rug",
    "bear_rug",
    "bear_rug",
    "lava_bucket",
    "water_bucket",
    "bucket",
    "iron_bucket",
    "ice",
    "ice",
    "torch",
    "door",
    "bed",
    "chest",
    "furnace",
    "workbench",
    "barrel",
    "campfire",
    "sand",
    "gravel",
    "glass",
    "fence",
    "gate",
    "wood_slab",
    "wood_stairs",
    "oak_sapling",
    "stone_hoe",
    "seeds",
    "fertilizer",
    "cactus",
    "bread",
    "stone",
    "dirt",
];
const WORDS: [&str; 18] = [
    "/time night",
    "/time day",
    "/weather rain",
    "/weather clear",
    "/weather storm",
    "/mode survival",
    "/mode creative",
    "/cow 3",
    "/sheep 3",
    "/difficulty hard",
    "/difficulty peaceful",
    "/hunger on",
    "/hunger off",
    "/thirst on",
    "/pvp on",
    "/clouds 0.5",
    "/fly Боря",
    "привет",
];

struct Bot {
    conn: u64,
    nick: &'static str,
    inside: bool,
    body: Player,
    input: Input,
    hp: i32,
    rev: i64,
    chest: i64,
    seq: i64,
    foes: Vec<i64>,
    /// Что положил в панель
    bar: [Option<Item>; 9],
    /// Сколько раз случилось то, ради чего всё затевалось
    seen: BTreeMap<&'static str, u32>,
}

fn sound(p: Point) -> bool {
    p.x.is_finite() && p.y.is_finite() && p.z.is_finite()
}

fn home(id: Id) -> Option<&'static Home> {
    tables().home[id as usize].as_ref()
}

/// Где вторая половина двери, кровати или ковра
fn partner([x, y, z]: Cell, h: &Home) -> Option<Cell> {
    let [dx, dz] = DIR[h.d as usize];
    match h.item {
        "door" => Some([x, y + if h.upper { -1 } else { 1 }, z]),
        _ if h.rug && h.wall => Some([x, y + if h.head { -1 } else { 1 }, z]),
        "bed" => Some(if h.head { [x - dx, y, z - dz] } else { [x + dx, y, z + dz] }),
        _ if h.rug => Some(if h.head { [x - dx, y, z - dz] } else { [x + dx, y, z + dz] }),
        _ => None,
    }
}

impl Bot {
    fn cell(&self, r: &mut Mulberry32) -> Cell {
        let p = self.body.pos;
        // Половина действий — под ногами и прямо перед собой, там и случаются встречи
        let far = if r.next() < 0.5 { 3 } else { 9 };
        let up = if r.next() < 0.5 { 0 } else { r.below(5) - 2 };
        // Клеток вне мира игра не присылает
        let y = (floor(p.y) + up).clamp(1, HEIGHT as i32 - 1);
        [floor(p.x) + r.below(far) - far / 2, y, floor(p.z) + r.below(far) - far / 2]
    }

    fn act(&mut self, r: &mut Mulberry32, things: &[Item]) -> FromClient {
        let slot = r.below(9) as usize;
        let cell = self.cell(r);
        self.seq += 1;
        let seq = Some(self.seq);
        let item = if r.next() < 0.8 { things[r.below(things.len() as i32) as usize] } else { any(r) };
        let bag = |op| FromClient::Inv { seq, op: Some(InvOp::Bag(op)) };
        let set = |block, r: &mut Mulberry32| {
            let wall = (r.next() < 0.5).then(|| r.below(4) as u8);
            FromClient::Set(Set { seq, cell: Some(cell), block: Some(block), slot: Some(slot), wall, up: r.next() < 0.5 })
        };
        let button = if r.next() < 0.5 { Button::Left } else { Button::Right };
        match r.below(60) {
            0..=7 => {
                self.bar[slot] = Some(item);
                bag(Action::CreativeSet(slot, item))
            }
            8..=19 => set(self.bar[slot].and_then(Item::block).unwrap_or(AIR), r),
            20..=23 => set(AIR, r),
            24 => FromClient::Dig(cell),
            25..=34 => {
                let op = [
                    FarmOp::Eat,
                    FarmOp::Finish,
                    FarmOp::Cancel,
                    FarmOp::Throw(1.0),
                    FarmOp::Throw(1.5),
                    FarmOp::Animal(Some(i64::from(r.below(30)))),
                    FarmOp::Till(cell),
                    FarmOp::Fill(cell),
                    FarmOp::Pour(cell),
                    FarmOp::Touch(cell),
                ];
                // То, что в руке, чаще пускаем в дело, а не наугад
                let n = match self.bar[slot].map_or("", Item::name) {
                    _ if r.next() < 0.3 => r.below(10),
                    "poop" | "egg" | "snowball" => 3,
                    "bucket" | "iron_bucket" => 7,
                    "water_bucket" | "lava_bucket" => 8,
                    "bread" => r.below(2),
                    "stone_hoe" => 6,
                    _ => 9,
                };
                FromClient::Farm { slot, op: op[n as usize] }
            }
            35..=37 => FromClient::Home(cell),
            38 => FromClient::Wake,
            39 | 40 => FromClient::ChestMove {
                token: self.chest,
                seq: self.seq,
                slot: r.below(80) as usize,
                click: (r.next() < 0.6).then_some(button),
            },
            41 => FromClient::ChestClose,
            42 => bag(Action::Click(r.below(36) as usize, button)),
            43 => bag(Action::Shift(r.below(36) as usize)),
            44 => bag(if r.next() < 0.5 { Action::Close } else { Action::Drop(From::Slot(slot), r.next() < 0.5) }),
            45 => bag(if r.next() < 0.5 { Action::Equip(slot) } else { Action::Drop(From::Cursor, r.next() < 0.5) }),
            46 => FromClient::Inv { seq, op: Some(InvOp::Craft { at: Some(cell), recipe: item.name().into() }) },
            47 | 48 => {
                let id = if self.foes.is_empty() { 1 } else { self.foes[r.below(self.foes.len() as i32) as usize] };
                FromClient::HitEnemy { id, slot: Some(slot) }
            }
            49 => FromClient::HitSheep { id: i64::from(r.below(30)), slot: Some(slot) },
            50 => FromClient::Shear { id: i64::from(r.below(30)), slot: Some(slot) },
            51 => FromClient::Attack { id: i64::from(r.below(4)), slot: Some(slot) },
            52 | 53 => {
                let spawn = Some(Kind::ALL[r.below(5) as usize]);
                FromClient::EnemyDebug { open: r.next() < 0.5, aggressive: Some(r.next() < 0.8), spawn }
            }
            54 | 55 => FromClient::Chat(WORDS[r.below(WORDS.len() as i32) as usize].into()),
            56 => FromClient::UseStart(Some(if r.next() < 0.5 { Start::Drink(slot) } else { Start::Sip(slot, cell) })),
            57 => {
                let act = [UseAct::Drink, UseAct::Sip, UseAct::Fill, UseAct::Fuel, UseAct::Boil][r.below(5) as usize];
                FromClient::Use { seq, act: Some(act), slot: Some(slot), cell: Some(cell) }
            }
            58 => FromClient::Swing(slot),
            _ if self.hp <= 0 || r.next() < 0.1 => {
                self.hp = 20;
                FromClient::Respawn { by: None }
            }
            _ => FromClient::Hp { v: self.hp, rev: self.rev },
        }
    }

    fn walk(&mut self, r: &mut Mulberry32, w: &impl Blocks) -> FromClient {
        if r.next() < 0.04 {
            self.body.yaw = r.next() * 6.3;
            self.body.pitch = (r.next() - 0.5) * 3.1;
            let way = |r: &mut Mulberry32| f64::from(r.below(3) - 1);
            let (forward, strafe) = (f64::from(r.below(4).min(1)), way(r));
            self.input = Input { forward, strafe, jump: r.next() < 0.4, sneak: r.next() < 0.2, sprint: r.next() < 0.4 };
        }
        if self.body.fly_allowed && r.next() < 0.01 {
            self.body.toggle_fly();
        }
        for _ in 0..3 {
            self.body.update(w, 1.0 / 60.0, &self.input);
        }
        let b = &self.body;
        assert!(sound(b.pos) && sound(b.vel), "{} провалился в никуда: {:?} {:?}", self.nick, b.pos, b.vel);
        let slot = (r.next() < 0.1).then(|| r.below(9) as usize);
        let climb = if b.climb.is_some() { 2.0 + r.next() } else { 0.0 };
        FromClient::Move(Move { at: Some(b.pos), yaw: b.yaw, pitch: b.pitch, crouch: b.crouch, climb, slot })
    }

    fn hear(&mut self, m: &FromServer) {
        let mut saw = |what| *self.seen.entry(what).or_default() += 1;
        match m {
            FromServer::Poop { .. } => saw("бросок"),
            FromServer::Splat { .. } => saw("след"),
            FromServer::PoopHit { .. } => saw("попадание"),
            FromServer::EnemyHurt { .. } => saw("удар врага"),
            FromServer::Harm { .. } => saw("урон"),
            FromServer::Respawned(_) => saw("возрождение"),
            FromServer::Chest { .. } => saw("сундук"),
            FromServer::Sleep { .. } => saw("сон"),
            FromServer::Fall { .. } => saw("обвал"),
            FromServer::FarmFx(_, what) | FromServer::HomeFx(_, what) => saw(what),
            FromServer::Block(_, id) if home(*id).is_some_and(|h| h.rug) => saw("ковёр"),
            FromServer::Block(_, id) if home(*id).is_some_and(|h| h.item == "door" || h.item == "bed") => saw("дверь, кровать"),
            FromServer::Enemies(e) if e.list.iter().any(|f| f.kind == Kind::Bear) => saw("медведь"),
            _ => {}
        }
        match m {
            FromServer::Welcome(w) => {
                self.inside = true;
                (self.body, self.hp, self.seq) = (Player::default(), w.hp, 0);
                (self.body.pos, self.body.fly_allowed) = (w.at, w.fly);
            }
            FromServer::Correct(at) | FromServer::Respawned(at) => {
                assert!(sound(*at));
                (self.body.pos, self.body.vel, self.body.climb) = (*at, Point::default(), None);
            }
            FromServer::Fly(on) => {
                self.body.fly_allowed = *on;
                self.body.fly &= *on;
            }
            FromServer::Chest { token, slots, .. } => {
                assert!(slots.iter().flatten().all(|s| s.n > 0 && s.n <= s.item.max()));
                self.chest = *token;
            }
            FromServer::Enemies(e) => {
                self.foes = e.list.iter().map(|f| f.id).collect();
                assert!(e.list.iter().all(|f| sound(f.at) && f.yaw.is_finite()), "{e:?}");
            }
            FromServer::EnemyHurt { hp, rev, kx, kz, .. } => {
                assert!(kx.is_finite() && kz.is_finite());
                (self.hp, self.rev) = (*hp, *rev);
            }
            FromServer::Harm { amount, floor, .. } => self.hp = (self.hp - amount).max(self.hp.min(*floor)),
            FromServer::Items(list) => assert!(list.iter().all(|d| sound(d.at) && d.n > 0), "{list:?}"),
            FromServer::SnowHit(at) => assert!(sound(*at)),
            FromServer::Poop { at, speed } | FromServer::Snowball { at, speed } => assert!(sound(*at) && sound(*speed)),
            FromServer::Splat { at, face } => assert!(sound(*at) && *face < 6, "{at:?} {face}"),
            FromServer::PoopHit { at, id, .. } => assert!(sound(*at) && *id > 0),
            FromServer::Inv { inv, .. } => {
                let all = inv.slots.iter().chain([&inv.cursor]).flatten();
                all.for_each(|s| assert!(s.n > 0 && s.n <= s.item.max(), "{} × {}", s.n, s.item.name()));
            }
            _ => {}
        }
    }
}

fn any(r: &mut Mulberry32) -> Item {
    Item::list().nth(r.below(Item::list().count() as i32) as usize).unwrap()
}

/// У каждой половины рядом есть своя пара
fn whole(w: &impl Blocks, at: Point) -> Result<(), String> {
    let [x, y, z] = [at.x, at.y, at.z].map(floor);
    for (a, b, c) in (-7..=7).flat_map(|a| (-5..=5).flat_map(move |b| (-7..=7).map(move |c| (x + a, y + b, z + c)))) {
        let Some(h) = home(w.get(a, b, c)) else { continue };
        let Some([i, j, k]) = partner([a, b, c], h) else { continue };
        let other = home(w.get(i, j, k));
        if !other.is_some_and(|o| o.item == h.item && o.d == h.d && o.wall == h.wall && partner([i, j, k], o) == Some([a, b, c]))
        {
            return Err(format!("половина {} в {a} {b} {c} без пары: {h:?}, рядом {other:?}", h.item));
        }
    }
    Ok(())
}

fn play(seed: u32, minutes: f64) {
    let dir = folder(&format!("chaos-{seed}"));
    let options = || Options { token: Some("host".into()), creative: true, seed, ..Options::default() };
    let things: Vec<Item> = THINGS.iter().map(|n| Item::find(n).unwrap_or_else(|| panic!("нет вещи {n}"))).collect();
    let mut r = Mulberry32::new(seed);
    let level = json!({ "seed": seed, "terrain": {}, "trees": 2, "caves": 3, "rich": true, "flora": true });
    fs::write(dir.join("level.json"), level.to_string()).unwrap();
    let mut game = Game::new(open(&dir, 200_000).unwrap(), options(), 0.0);
    let (mut now, mut conns) = (0.0, 0);
    let mut bots = NICKS.map(|nick| Bot {
        conn: 0,
        nick,
        inside: false,
        body: Player::default(),
        input: Input::default(),
        hp: 20,
        rev: 0,
        chest: 0,
        seq: 0,
        foes: Vec::new(),
        bar: [None; 9],
        seen: BTreeMap::new(),
    });
    for n in 0..(minutes * 1200.0) as u64 {
        now += 50.0;
        for b in &mut bots {
            if b.conn == 0 {
                conns += 1;
                b.conn = conns;
                game.connect(b.conn, false, now);
                let token = (b.nick == NICKS[0]).then(|| "host".to_owned());
                let v = Some(i64::from(PROTOCOL));
                game.receive(b.conn, FromClient::Hello(Hello { v, nick: b.nick.into(), resume: None, token }), now);
            }
            game.heard(b.conn, now);
            if !b.inside {
                continue;
            }
            if n % 40 == 1 {
                let (cx, cz) = (floor(b.body.pos.x) >> 4, floor(b.body.pos.z) >> 4);
                let list = (-1..=1).flat_map(|x| (-1..=1).map(move |z| [cx + x, cz + z])).collect();
                game.receive(b.conn, FromClient::Chunks(list), now);
            }
            let step = b.walk(&mut r, game.world());
            game.receive(b.conn, step, now);
            for _ in 0..r.below(3) {
                let act = b.act(&mut r, &things);
                game.receive(b.conn, act, now);
            }
            if r.next() < 0.0005 {
                game.disconnect(b.conn, now);
                (b.conn, b.inside) = (0, false);
            }
        }
        game.step(now);
        for o in game.take_out() {
            match o {
                Out::Send(to, m) => bots.iter_mut().filter(|b| to.contains(&b.conn)).for_each(|b| b.hear(&m)),
                Out::Save(s) => {
                    let done = s.run();
                    game.land.world.saved(done);
                }
                Out::Close(conn, code, why) => panic!("выгнали {conn}: {code} {why}"),
                Out::Cut(conn) => panic!("оборвали {conn}"),
                Out::Ping(_) => {}
            }
        }
        if n % 10 == 0 {
            for b in bots.iter().filter(|b| b.inside) {
                whole(game.world(), b.body.pos).unwrap_or_else(|e| panic!("зерно {seed}, шаг {n}: {e}"));
            }
        }
    }
    // Перезапуск: вокруг игроков всё как было
    let around = |w: &dyn Fn(i32, i32, i32) -> Id, p: Point| -> Vec<Id> {
        let [x, y, z] = [p.x, p.y, p.z].map(floor);
        (-9..=9)
            .flat_map(|a| (-6..=6).flat_map(move |b| (-9..=9).map(move |c| [x + a, y + b, z + c])))
            .map(|[x, y, z]| w(x, y, z))
            .collect()
    };
    let before: Vec<_> = bots.iter().map(|b| around(&|x, y, z| game.world().get(x, y, z), b.body.pos)).collect();
    game.save_now();
    drop(game);
    let again = Game::new(open(&dir, 200_000).unwrap(), options(), 0.0);
    let after: Vec<_> = bots.iter().map(|b| around(&|x, y, z| again.world().get(x, y, z), b.body.pos)).collect();
    assert!(before == after, "после перезапуска мир другой");
    for b in &bots {
        println!("{}: {:?}", b.nick, b.seen);
    }
}

fn minutes() -> f64 {
    std::env::var("CHAOS_MINUTES").ok().and_then(|m| m.parse().ok()).unwrap_or(4.0)
}
fn shift() -> u32 {
    std::env::var("CHAOS_SEED").ok().and_then(|m| m.parse().ok()).unwrap_or(0)
}

#[test]
fn first() {
    play(shift() + 1, minutes());
}

#[test]
fn second() {
    play(shift() + 2, minutes());
}

#[test]
fn third() {
    play(shift() + 3, minutes());
}
