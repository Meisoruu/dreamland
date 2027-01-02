//! Саженцы в целой игре: посадить, дождаться дерева, сохранить посередине, срубить

mod common;

use common::{folder, open};
use dreamland_core::blocks::saplings::is_sapling;
use dreamland_core::blocks::shapes::{Blocks, World};
use dreamland_core::blocks::{AIR, DIRT, Id, SNOWY_GRASS, SNOWY_LEAVES, SPRUCE_SAPLING, STONE, tables};
use dreamland_core::config::PROTOCOL;
use dreamland_core::protocol::from_client::{FromClient, Hello, Set};
use dreamland_core::protocol::from_server::FromServer;
use dreamland_server::game::{Game, Options, Out};
use dreamland_server::land;
use std::path::Path;

struct Garden {
    game: Game,
    now: f64,
    /// Клетка, где стоит саженец; под ней земля
    at: [i32; 3],
}

impl Garden {
    fn new(dir: &Path) -> Self {
        let options = Options { local: true, creative: true, natural: false, seed: 12345, ..Options::default() };
        let mut game = Game::new(open(dir, 100_000).unwrap(), options, 0.0);
        game.connect(1, true, 0.0);
        let hello = Hello { v: Some(i64::from(PROTOCOL)), nick: "Аня".into(), resume: None, token: None };
        game.receive(1, FromClient::Hello(hello), 0.0);
        let at = game
            .take_out()
            .into_iter()
            .find_map(|o| match o {
                Out::Send(_, FromServer::Welcome(w)) => {
                    Some([w.at.x.floor() as i32 + 3, w.at.y.floor() as i32 + 3, w.at.z.floor() as i32])
                }
                _ => None,
            })
            .unwrap();
        let mut g = Self { game, now: 0.0, at };
        let (cx, cz) = (at[0] >> 4, at[2] >> 4);
        g.say(FromClient::Chunks((-1..=1).flat_map(|x| (-1..=1).map(move |z| [cx + x, cz + z])).collect()));
        g.wait(5.0);
        g
    }

    /// Пустое место от ног игрока и вверх: появляются каждый раз в новом углу, и рядом могут стоять свои деревья
    fn clear(&mut self) {
        let [x, y, z] = self.at;
        for (a, b, c) in cells().chain(cells().map(|(a, b, c)| (a, b - 3, c))) {
            self.game.set(x + a, y + b, z + c, AIR);
        }
    }

    fn say(&mut self, m: FromClient) {
        self.game.receive(1, m, self.now);
    }

    fn put(&mut self, up: i32, id: Id) {
        self.wait(0.3);
        let [x, y, z] = self.at;
        self.say(FromClient::Set(Set {
            seq: Some(1),
            cell: Some([x, y + up, z]),
            block: Some(id),
            slot: Some(2),
            wall: None,
            up: false,
        }));
    }

    fn block(&self, up: i32) -> Id {
        let [x, y, z] = self.at;
        self.game.world().get(x, y + up, z)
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

    /// Сколько вокруг блоков, для которых верно
    fn count(&self, want: impl Fn(Id) -> bool) -> usize {
        let [x, y, z] = self.at;
        cells().filter(|&(a, b, c)| want(self.game.world().get(x + a, y + b, z + c))).count()
    }
}

/// Место вокруг саженца, от его клетки и вверх
fn cells() -> impl Iterator<Item = (i32, i32, i32)> {
    (0..14).flat_map(|b| (-6..=6).flat_map(move |a| (-6..=6).map(move |c| (a, b, c))))
}

fn log(id: Id) -> bool {
    tables().log_kind[id as usize] != 0
}
fn leaf(id: Id) -> bool {
    tables().leaf_kind[id as usize] != 0
}

#[test]
fn every_kind_grows() {
    for (name, trunk) in
        [("oak", "log"), ("birch", "birch_log"), ("spruce", "spruce_log"), ("acacia", "acacia_log"), ("willow", "log")]
    {
        let mut g = Garden::new(&folder(&format!("sapling-{name}")));
        g.clear();
        let id = tables().id(&format!("{name}_sapling")).unwrap();
        g.put(0, id);
        assert_eq!(g.block(0), AIR, "{name}: в воздухе не сажают");
        g.put(-1, DIRT);
        let before = g.count(leaf);
        g.put(0, id);
        assert_eq!(g.block(0), id, "{name}: не посадился");
        g.wait(290.0);
        assert_eq!(g.block(0), id, "{name}: рано");
        g.wait(320.0);
        assert_eq!(tables().blocks[g.block(0) as usize].name, trunk, "{name}");
        assert!(g.count(leaf) > before + 8, "{name}: без листвы");
    }
}

#[test]
fn snow_makes_the_spruce_snowy() {
    let mut g = Garden::new(&folder("sapling-snow"));
    g.clear();
    g.put(-1, SNOWY_GRASS);
    assert_eq!(g.block(-1), dreamland_core::blocks::GRASS);
    let [x, y, z] = g.at;
    g.game.set(x + 1, y - 1, z, DIRT);
    g.game.set(x + 1, y, z, dreamland_core::blocks::land::FIRST_LAYER);
    g.put(0, SPRUCE_SAPLING);
    let before = g.count(|id| id == SNOWY_LEAVES);
    g.wait(610.0);
    assert!(g.count(|id| id == SNOWY_LEAVES) > before + 8);
}

/// Снег на чужой листве стволу не помеха: иначе саженец ждал бы вечно
#[test]
fn grows_through_snow_on_leaves() {
    use dreamland_core::blocks::{LEAVES, land::FIRST_LAYER};
    let mut g = Garden::new(&folder("sapling-under-snow"));
    g.clear();
    g.put(-1, DIRT);
    g.put(0, tables().id("oak_sapling").unwrap());
    let [x, y, z] = g.at;
    g.game.set(x, y + 2, z, LEAVES);
    g.game.set(x, y + 3, z, FIRST_LAYER);
    g.wait(610.0);
    assert!((0..=3).all(|up| log(g.block(up))), "ствол не прошёл сквозь снег");
}

/// Под потолком дерево ждёт, без него вырастает; время ожидания и само дерево переживают сохранение; срубленное облетает
#[test]
fn waits_for_room_and_survives_saving() {
    let dir = folder("sapling-save");
    let mut g = Garden::new(&dir);
    g.clear();
    let oak = tables().id("oak_sapling").unwrap();
    g.put(-1, DIRT);
    g.put(0, oak);
    g.put(2, STONE);
    g.wait(400.0);
    let _ = g.game.save_now();
    g.game.goodbye();
    for o in g.game.take_out() {
        if let Out::Save(s) = o {
            let _ = s.run();
        }
    }
    let at = g.at;
    drop(g);

    let mut g = Garden::new(&dir);
    g.at = at;
    assert_eq!(g.block(0), oak);
    g.wait(260.0);
    assert_eq!((g.block(0), g.block(2)), (oak, STONE), "потолок не пробит");
    let (logs, leaves) = (g.count(log), g.count(leaf));
    g.put(2, AIR);
    g.wait(20.0);
    assert!(log(g.block(0)) && g.count(leaf) > leaves + 8, "место освободилось");
    let _ = g.game.save_now();
    g.game.goodbye();
    for o in g.game.take_out() {
        if let Out::Save(s) = o {
            let _ = s.run();
        }
    }
    drop(g);

    let mut g = Garden::new(&dir);
    g.at = at;
    assert!(log(g.block(0)));
    // Рубим всё, что выросло: до верха рукой с земли не достать
    let [x, y, z] = g.at;
    for (a, b, c) in cells().map(|(a, b, c)| (x + a, y + b, z + c)) {
        if log(g.game.get(a, b, c)) {
            assert!(g.game.set(a, b, c, AIR));
            land::felled(&mut g.game, (a, b, c));
        }
    }
    g.wait(40.0);
    assert_eq!(g.count(is_sapling), 0);
    assert_eq!((g.count(log), g.count(leaf)), (logs, leaves), "листва облетела");
}
