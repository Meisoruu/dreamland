//! Ковёр из медвежьей шкуры в целой игре: на пол, на стену, без опоры, сломать

mod common;

use common::{folder, open};
use dreamland_core::blocks::home::{DIR, Home};
use dreamland_core::blocks::shapes::{Blocks, World};
use dreamland_core::blocks::{AIR, Id, STONE, tables};
use dreamland_core::config::PROTOCOL;
use dreamland_core::protocol::from_client::{FromClient, Hello, Set};
use dreamland_core::protocol::from_server::FromServer;
use dreamland_server::game::{Game, Options, Out};

type Cell = [i32; 3];

struct Room {
    game: Game,
    now: f64,
    at: Cell,
}

impl Room {
    /// Пустота вокруг клетки рядом с игроком
    fn new(name: &str) -> Self {
        let options = Options { local: true, creative: true, natural: false, seed: 12345, ..Options::default() };
        let mut game = Game::new(open(&folder(name), 100_000).unwrap(), options, 0.0);
        game.connect(1, true, 0.0);
        let hello = Hello { v: Some(i64::from(PROTOCOL)), nick: "Аня".into(), resume: None, token: None };
        game.receive(1, FromClient::Hello(hello), 0.0);
        let welcome = game.take_out().into_iter().find_map(|o| match o {
            Out::Send(_, FromServer::Welcome(w)) => Some(w.at),
            _ => None,
        });
        let p = welcome.unwrap();
        let at = [p.x.floor() as i32 + 2, p.y.floor() as i32 + 2, p.z.floor() as i32];
        let mut r = Self { game, now: 0.0, at };
        let (cx, cz) = (at[0] >> 4, at[2] >> 4);
        r.game.receive(1, FromClient::Chunks((-1..=1).flat_map(|x| (-1..=1).map(move |z| [cx + x, cz + z])).collect()), 0.0);
        r.wait(5.0);
        for [x, y, z] in r.around() {
            r.game.set(x, y, z, AIR);
        }
        r
    }

    fn around(&self) -> Vec<Cell> {
        let [x, y, z] = self.at;
        (-3..=3).flat_map(|b| (-3..=3).flat_map(move |a| (-3..=3).map(move |c| [x + a, y + b, z + c]))).collect()
    }

    fn wait(&mut self, seconds: f64) {
        for _ in 0..(seconds * 10.0) as usize {
            self.now += 100.0;
            self.game.heard(1, self.now);
            self.game.step(self.now);
            for o in self.game.take_out() {
                if let Out::Save(s) = o {
                    let done = s.run();
                    self.game.land.world.saved(done);
                }
            }
        }
    }

    fn set(&mut self, cell: Cell, id: Id, wall: Option<u8>) {
        self.wait(0.3);
        self.game.receive(
            1,
            FromClient::Set(Set { seq: Some(1), cell: Some(cell), block: Some(id), slot: Some(2), wall, up: false }),
            self.now,
        );
    }

    fn rugs(&self) -> Vec<(Cell, &'static Home)> {
        let home = |[x, y, z]: Cell| tables().home[self.game.world().get(x, y, z) as usize].as_ref().filter(|h| h.rug);
        self.around().into_iter().filter_map(|c| Some((c, home(c)?))).collect()
    }
}

fn rug() -> Id {
    tables().id("bear_rug").unwrap()
}

fn beside([x, y, z]: Cell, d: u8, k: i32) -> Cell {
    let [dx, dz] = DIR[d as usize];
    [x + dx * k, y, z + dz * k]
}

#[test]
fn lies_on_the_floor() {
    let mut r = Room::new("rug-floor");
    let [x, y, z] = r.at;
    r.set(r.at, rug(), None);
    assert!(r.rugs().is_empty(), "в воздухе не лежит");
    r.game.set(x, y - 1, z, STONE);
    r.set(r.at, rug(), None);
    assert!(r.rugs().is_empty(), "под головой пусто");
    for d in 0..4 {
        let [a, b, c] = beside([x, y - 1, z], d, 1);
        r.game.set(a, b, c, STONE);
    }
    r.set(r.at, rug(), None);
    let rugs = r.rugs();
    assert_eq!(rugs.len(), 2);
    let tail = rugs.iter().find(|r| !r.1.head).unwrap();
    let head = rugs.iter().find(|r| r.1.head).unwrap();
    assert_eq!((tail.0, head.0), (r.at, beside(r.at, tail.1.d, 1)));
    assert!(!tail.1.wall && tail.1.d == head.1.d);
    // Сломали половину — нет и второй
    r.set(head.0, AIR, None);
    assert!(r.rugs().is_empty());
}

#[test]
fn hangs_on_every_wall() {
    for d in 0..4 {
        let mut r = Room::new(&format!("rug-wall-{d}"));
        let [x, y, z] = r.at;
        let [a, b, c] = beside(r.at, d, 1);
        r.set(r.at, rug(), Some(d));
        r.game.set(a, b, c, STONE);
        r.set(r.at, rug(), Some(d));
        assert!(r.rugs().is_empty(), "стена ниже ковра");
        r.game.set(a, b + 1, c, STONE);
        r.set(r.at, rug(), Some(d));
        let got: Vec<_> = r.rugs().iter().map(|r| (r.0, r.1.d, r.1.head, r.1.wall)).collect();
        assert_eq!(got, [([x, y, z], d, false, true), ([x, y + 1, z], d, true, true)], "сторона {d}");
        // Стену за головой разобрали — ковёр падает целиком
        r.set([a, b + 1, c], AIR, None);
        r.wait(0.5);
        assert!(r.rugs().is_empty(), "сторона {d}: висит без стены");
    }
}

/// Под потолком вешается ниже: голова — в ту клетку, куда целились
#[test]
fn hangs_lower_under_a_ceiling() {
    let mut r = Room::new("rug-ceiling");
    let [x, y, z] = r.at;
    for up in [-1, 0] {
        r.game.set(x, y + up, z - 1, STONE);
    }
    r.game.set(x, y + 1, z, STONE);
    r.set(r.at, rug(), Some(0));
    let got: Vec<_> = r.rugs().iter().map(|r| (r.0, r.1.head)).collect();
    assert_eq!(got, [([x, y - 1, z], false), ([x, y, z], true)]);
}
