//! Какашки в целой игре: корова оставила, игрок поднял, удобрил саженец, бросил в пол и себе на голову

mod common;

use common::{folder, open};
use dreamland_core::blocks::saplings::is_sapling;
use dreamland_core::blocks::shapes::{Blocks, World};
use dreamland_core::blocks::{AIR, DIRT, GRASS, Id, tables};
use dreamland_core::config::PROTOCOL;
use dreamland_core::items::Item;
use dreamland_core::items::inventory::Action;
use dreamland_core::math::Point;
use dreamland_core::protocol::from_client::{FarmOp, FromClient, Hello, InvOp, Move, Set};
use dreamland_core::protocol::from_server::FromServer;
use dreamland_server::game::{Game, Options, Out};

struct Field {
    game: Game,
    now: f64,
    me: Point,
    heard: Vec<FromServer>,
}

impl Field {
    fn new(name: &str) -> Self {
        let options = Options { local: true, creative: true, natural: false, seed: 12345, ..Options::default() };
        let game = Game::new(open(&folder(name), 100_000).unwrap(), options, 0.0);
        let mut f = Self { game, now: 0.0, me: Point::default(), heard: Vec::new() };
        f.game.connect(1, true, 0.0);
        f.say(FromClient::Hello(Hello { v: Some(i64::from(PROTOCOL)), nick: "Аня".into(), resume: None, token: None }));
        f.wait(0.1);
        f.me = f.find(|m| if let FromServer::Welcome(w) = m { Some(w.at) } else { None }).expect("впустили");
        let (cx, cz) = ((f.me.x.floor() as i32) >> 4, (f.me.z.floor() as i32) >> 4);
        f.say(FromClient::Chunks((-1..=1).flat_map(|x| (-1..=1).map(move |z| [cx + x, cz + z])).collect()));
        f.wait(3.0);
        f.say(FromClient::Inv { seq: Some(1), op: Some(InvOp::Bag(Action::CreativeSet(0, Item::of("poop")))) });
        f.wait(0.2);
        f.heard.clear();
        f
    }

    fn say(&mut self, m: FromClient) {
        self.game.receive(1, m, self.now);
    }

    fn wait(&mut self, seconds: f64) {
        for _ in 0..(seconds * 20.0).ceil() as usize {
            self.now += 50.0;
            self.game.heard(1, self.now);
            self.game.step(self.now);
            for o in self.game.take_out() {
                match o {
                    Out::Send(_, m) => self.heard.push(m),
                    Out::Save(s) => {
                        let done = s.run();
                        self.game.land.world.saved(done);
                    }
                    _ => {}
                }
            }
        }
    }

    fn find<T>(&self, want: impl FnMut(&FromServer) -> Option<T>) -> Option<T> {
        self.heard.iter().find_map(want)
    }

    fn look(&mut self, at: Point, pitch: f64) {
        self.say(FromClient::Move(Move { at: Some(at), yaw: 0.0, pitch, crouch: false, climb: 0.0, slot: Some(0) }));
        self.wait(0.1);
    }

    fn farm(&mut self, op: FarmOp) {
        self.say(FromClient::Farm { slot: 0, op });
    }
}

#[test]
fn cow_leaves_a_pile() {
    leaves_a_pile("cow");
}

#[test]
fn sheep_leaves_a_pile() {
    leaves_a_pile("sheep");
}

fn leaves_a_pile(who: &str) {
    let mut f = Field::new(&format!("poop-{who}"));
    // Появляются каждый раз в новом месте — стелем ровный луг
    let [x, y, z] = [f.me.x, f.me.y, f.me.z].map(|v| v.floor() as i32);
    for (a, c) in (-12..=12).flat_map(|a| (-12..=12).map(move |c| (a, c))) {
        f.game.set(x + a, y - 1, z + c, GRASS);
        for b in 0..25 {
            f.game.set(x + a, y + b, z + c, AIR);
        }
    }
    f.say(FromClient::Chat(format!("/{who} 1")));
    f.wait(75.0);
    let at = f
        .find(|m| match m {
            FromServer::Items(list) => list.iter().find(|d| d.item.name() == "poop").map(|d| d.at),
            _ => None,
        })
        .expect("за минуту должна успеть");
    assert!(at.distance(f.me) < 60.0, "{at:?}");
    assert!(f.find(|m| matches!(m, FromServer::FarmFx(_, "plop")).then_some(())).is_some(), "и это слышно");
}

#[test]
fn flies_and_lands() {
    let mut f = Field::new("poop-throw");
    f.look(f.me, -1.5);
    f.farm(FarmOp::Throw(1.0));
    f.wait(2.0);
    assert!(f.find(|m| matches!(m, FromServer::Poop { .. }).then_some(())).is_some(), "полетела");
    let (at, face) = f.find(|m| if let FromServer::Splat { at, face } = m { Some((*at, *face)) } else { None }).unwrap();
    assert_eq!(face, 3, "след на полу");
    assert!(at.y <= f.me.y + 1e-6 && at.distance(f.me) < 2.5, "{at:?} {:?}", f.me);

    // Вверх — и обратно на голову
    f.heard.clear();
    for up in 1..14 {
        let [x, y, z] = [f.me.x, f.me.y + f64::from(up), f.me.z].map(|v| v.floor() as i32);
        f.game.set(x, y, z, AIR);
    }
    f.look(f.me, std::f64::consts::FRAC_PI_2);
    f.farm(FarmOp::Throw(1.0));
    f.wait(3.0);
    let hit = f.find(|m| if let FromServer::PoopHit { id, head, .. } = m { Some((*id, *head)) } else { None });
    assert!(matches!(hit, Some((_, true))), "{hit:?}");
}

/// Снежок тратится, рассыпается о пол и о голову, но не пачкает
#[test]
fn snowball_flies_and_breaks() {
    let mut f = Field::new("snowball-throw");
    for up in 1..14 {
        let [x, y, z] = [f.me.x, f.me.y + f64::from(up), f.me.z].map(|v| v.floor() as i32);
        f.game.set(x, y, z, AIR);
    }
    f.say(FromClient::Inv { seq: Some(2), op: Some(InvOp::Bag(Action::CreativeSet(0, Item::of("snowball")))) });
    f.wait(0.2);
    for pitch in [-1.5, std::f64::consts::FRAC_PI_2] {
        f.heard.clear();
        f.look(f.me, pitch);
        f.farm(FarmOp::Throw(1.0));
        f.wait(3.0);
        assert!(f.find(|m| matches!(m, FromServer::Snowball { .. }).then_some(())).is_some(), "полетел");
        let at = f.find(|m| if let FromServer::SnowHit(at) = m { Some(*at) } else { None }).expect("рассыпался");
        assert!(at.distance(f.me) < 2.5, "{at:?} {:?}", f.me);
        let dirty = |m: &FromServer| matches!(m, FromServer::Poop { .. } | FromServer::Splat { .. } | FromServer::PoopHit { .. });
        assert!(!f.heard.iter().any(dirty), "следов нет");
    }
}

/// С накопленной силой летит быстрее, но не сверх предела, и только если игрок сидит
#[test]
fn power_needs_crouching() {
    for name in ["snowball", "poop", "egg"] {
        let mut f = Field::new(&format!("power-{name}"));
        f.say(FromClient::Inv { seq: Some(2), op: Some(InvOp::Bag(Action::CreativeSet(0, Item::of(name)))) });
        f.wait(0.2);
        let usual = dreamland_core::throwing::speed(name).unwrap();
        for (crouch, want) in [(false, usual), (true, usual * 1.5)] {
            f.say(FromClient::Move(Move { at: Some(f.me), yaw: 0.0, pitch: 0.5, crouch, climb: 0.0, slot: Some(0) }));
            f.wait(0.2);
            f.heard.clear();
            f.farm(FarmOp::Throw(1.5));
            f.wait(0.2);
            let v = f
                .find(|m| match m {
                    FromServer::Egg { speed, .. } | FromServer::Poop { speed, .. } | FromServer::Snowball { speed, .. } => {
                        Some(*speed)
                    }
                    _ => None,
                })
                .expect("полетело");
            let v = (v.x * v.x + v.y * v.y + v.z * v.z).sqrt();
            assert!((v - want).abs() < 0.02, "{name}, сидит {crouch}: {v}, а надо {want}");
        }
    }
}

#[test]
fn feeds_a_sapling() {
    let mut f = Field::new("poop-sapling");
    let [x, y, z] = [f.me.x + 3.0, f.me.y + 2.0, f.me.z].map(|v| v.floor() as i32);
    for (a, b, c) in (-3..14).flat_map(|b| (-6..=6).flat_map(move |a| (-6..=6).map(move |c| (a, b, c)))) {
        f.game.set(x + a, y + b, z + c, AIR);
    }
    let put = |f: &mut Field, y: i32, id: Id| {
        let (cell, block) = (Some([x, y, z]), Some(id));
        f.say(FromClient::Set(Set { seq: Some(1), cell, block, slot: Some(2), wall: None, up: false }));
        f.wait(0.3);
    };
    put(&mut f, y - 1, DIRT);
    put(&mut f, y, tables().id("oak_sapling").unwrap());
    assert!(is_sapling(f.game.world().get(x, y, z)));
    // Без удобрения растёт не меньше пяти минут
    for _ in 0..30 {
        f.farm(FarmOp::Touch([x, y, z]));
        f.wait(0.2);
    }
    f.wait(20.0);
    assert!(tables().log_kind[f.game.world().get(x, y, z) as usize] != 0, "выросло от удобрения");
}
