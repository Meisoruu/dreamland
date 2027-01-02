//! Робот играет по-настоящему: те же клавиши и мышь, тот же сервер, время идёт как в жизни.

use std::fs;
use std::io::{BufRead, BufReader, Write as _};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use dreamland_core::blocks::shapes::Blocks;
use dreamland_core::blocks::{AIR, BIRCH_LOG, CAMPFIRE, CAMPFIRE_LIT, tables};
use dreamland_core::items::Item;
use dreamland_core::items::inventory::Action;
use dreamland_core::items::inventory::Button;
use dreamland_core::math::{Point, floor};
use dreamland_core::mobs::enemies::Difficulty;
use dreamland_core::protocol::Address;
use dreamland_core::protocol::Cell;
use dreamland_server::game::Options;
use dreamland_server::host::{Open, Server, Setup as Host};
use dreamland_server::worlds;

use super::{Ctx, End, Session, Setup, Window};
use crate::binds::{Binds, Press};
use crate::link::{Link, News};
use crate::settings::Settings;

struct Robot {
    s: Session,
    binds: Binds,
    settings: Settings,
    last: Instant,
    held: Vec<&'static str>,
}

fn welcome(link: &mut Link) -> dreamland_core::protocol::from_server::Welcome {
    let until = Instant::now() + Duration::from_secs(15);
    while Instant::now() < until {
        match link.take() {
            Some(News::Welcome { welcome, .. }) => return *welcome,
            Some(News::Refused(r)) => panic!("не пустили: {} {}", r.code, r.message),
            _ => thread::sleep(Duration::from_millis(5)),
        }
    }
    panic!("сервер не поздоровался");
}

impl Robot {
    fn enter(mut link: Link, wake: bool) -> Self {
        let w = welcome(&mut link);
        let local = link.is_local();
        let setup = Setup { local, skin: None, wake, radius: 3, begin: || {}, seed: 7 };
        let s = Session::new(w, link, setup);
        let mut r = Self { s, binds: Binds::default(), settings: Settings::default(), last: Instant::now(), held: Vec::new() };
        r.until(60.0, "мир загрузился", |s| s.live() && s.wake.is_none());
        r.wait(0.2);
        r
    }

    fn tick(&mut self) {
        thread::sleep(Duration::from_millis(6));
        let dt = self.last.elapsed().as_secs_f64();
        self.last = Instant::now();
        self.binds.tick(dt);
        self.s.update(dt, &mut Ctx { binds: &self.binds, settings: &mut self.settings });
    }

    fn until(&mut self, secs: f64, what: &str, mut done: impl FnMut(&Session) -> bool) {
        let end = Instant::now() + Duration::from_secs_f64(secs);
        while !done(&self.s) {
            assert!(Instant::now() < end, "не дождались: {what}; {:?} {:?}", self.s.ended, self.lines());
            self.tick();
        }
    }

    fn wait(&mut self, secs: f64) {
        let end = Instant::now() + Duration::from_secs_f64(secs);
        while Instant::now() < end {
            self.tick();
        }
    }

    fn lines(&self) -> Vec<&str> {
        self.s.chat.lines.iter().map(|l| l.text.as_str()).collect()
    }

    fn down(&mut self, code: &'static str) {
        if !self.held.contains(&code) {
            self.held.push(code);
            let press = Press { code, shift: self.held.contains(&"ShiftLeft"), ..Press::default() };
            self.binds.down(&press);
            self.s.press(&press, &Ctx { binds: &self.binds, settings: &mut self.settings });
        }
    }

    fn up(&mut self, code: &'static str) {
        self.held.retain(|c| *c != code);
        self.binds.up(&Press { code, ..Press::default() });
    }

    fn tap(&mut self, code: &'static str) {
        self.down(code);
        self.tick();
        self.up(code);
        self.tick();
    }

    fn look(&mut self, p: Point) {
        let e = self.s.eyes();
        let (dx, dy, dz) = (p.x - e.x, p.y - e.y, p.z - e.z);
        self.s.player.yaw = (-dx).atan2(-dz);
        self.s.player.pitch = dy.atan2(dx.hypot(dz));
    }

    /// Идёт прямо, на уступы запрыгивает, а упёрся — обходит
    fn walk(&mut self, to: Point, near: f64) {
        self.walk_while(to, near, |_| true);
    }

    fn walk_while(&mut self, to: Point, near: f64, needed: impl Fn(&Session) -> bool) {
        let end = Instant::now() + Duration::from_secs(40);
        let (mut was, mut stuck, mut side) = (self.s.player.pos, 0, "KeyA");
        while self.s.player.pos.flat(to) > near && needed(&self.s) {
            assert!(Instant::now() < end, "не дошёл: {:?} → {to:?}", self.s.player.pos);
            let eye = self.s.eyes().y;
            self.look(Point::new(to.x, eye, to.z));
            self.down("KeyW");
            self.tick();
            let p = self.s.player.pos;
            stuck = if p.flat(was) < 0.004 { stuck + 1 } else { 0 };
            was = p;
            if stuck > 3 || self.s.player.in_water {
                self.down("Space");
            } else {
                self.up("Space");
            }
            if stuck > 60 {
                self.down(side);
                self.wait(0.5);
                self.up(side);
                (stuck, side) = (0, if side == "KeyA" { "KeyD" } else { "KeyA" });
            }
        }
        self.up("KeyW");
        self.up("Space");
        self.until(3.0, "остановился", |s| s.player.on_ground || s.player.in_water);
    }

    /// Ближайшая к точке клетка с блоком, до которой можно дотянуться с земли
    fn find(&self, wanted: impl Fn(&str) -> bool, far: i32) -> Cell {
        let (p, w, t) = (self.s.player.pos, &self.s.world, tables());
        let (px, py, pz) = (floor(p.x), floor(p.y), floor(p.z));
        let mut best = (f64::INFINITY, [0; 3]);
        for x in px - far..=px + far {
            for z in pz - far..=pz + far {
                for y in py - 6..=py + 6 {
                    let c = super::middle([x, y, z]);
                    if wanted(&t.blocks[w.get(x, y, z) as usize].name) && c.distance(p) < best.0 {
                        best = (c.distance(p), [x, y, z]);
                    }
                }
            }
        }
        assert!(best.0.is_finite(), "нужного блока рядом нет");
        best.1
    }

    fn count(&self, item: Item) -> i32 {
        self.s.inv.slots.iter().flatten().filter(|s| s.item == item).map(|s| s.n as i32).sum()
    }

    /// Добыть блок и поднять, что выпало
    fn dig(&mut self, cell: Cell) {
        let [x, y, z] = cell;
        self.look(super::middle(cell));
        self.tick();
        self.tick();
        let seen = self.s.target.map(|t| t.cell());
        assert_eq!(seen, Some(cell), "под прицелом другое");
        self.down("Mouse0");
        self.until(20.0, "блок сломан", |s| s.world.get(x, y, z) == AIR);
        self.up("Mouse0");
        self.until(5.0, "сервер подтвердил", |s| s.unsure.is_empty());
    }

    fn collect(&mut self) {
        self.until(5.0, "предмет упал", |s| s.drops.list.values().any(|d| d.item.name() != "poop"));
        self.wait(0.8);
        self.gather();
    }

    fn gather(&mut self) {
        let end = Instant::now() + Duration::from_secs(25);
        // Коровы вдалеке оставляют своё — за этим робот не бегает
        let own = |s: &Session| s.drops.list.iter().find(|(_, d)| d.item.name() != "poop").map(|(id, d)| (*id, d.at));
        while let Some((id, at)) = own(&self.s) {
            assert!(
                Instant::now() < end,
                "не поднять: {:?}, сам в {:?}",
                self.s.drops.list.values().map(|d| (d.item.name(), d.n, d.at)).collect::<Vec<_>>(),
                self.s.player.pos
            );
            // Вещь может лежать в ямке: встать прямо над ней
            self.walk_while(at, 0.25, |s| s.drops.list.contains_key(&id));
            self.wait(0.4);
        }
    }
}

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("dreamland-test-{}-{name}", std::process::id()));
    drop(fs::remove_dir_all(&dir));
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// Середина верха блока под этой клеткой
fn on_top([x, y, z]: Cell) -> Point {
    Point::new(f64::from(x) + 0.5, f64::from(y) - 0.02, f64::from(z) + 0.5)
}

/// Всё, что обещано игроку: дерево, стена, смерть, вещи назад
fn story(r: &mut Robot) -> (Cell, Item) {
    assert_eq!(r.s.hp, 20);
    r.down("KeyT");
    r.up("KeyT");
    r.tick();
    r.s.chat.input.as_mut().unwrap().insert("привет");
    r.s.send_chat();
    r.until(5.0, "своё слово в чате", |s| s.chat.lines.iter().any(|l| l.text == "привет"));

    let log = r.find(|n| n.ends_with("log"), 40);
    let [x, y, z] = log;
    r.walk(super::middle(log), 2.2);
    // Нижние поленья ствола
    let mut low = y;
    while tables().blocks[r.s.world.get(x, low - 1, z) as usize].name.ends_with("log") {
        low -= 1;
    }
    let item = Item::of_block(r.s.world.get(x, low, z)).unwrap();
    for i in 0..2 {
        r.dig([x, low + i, z]);
    }
    r.collect();
    assert!(r.count(item) >= 2, "поленьев {}", r.count(item));

    // Стена в два полена рядом с собой
    let slot = r.s.inv.slots[..9].iter().position(|s| s.is_some_and(|s| s.item == item)).unwrap();
    r.tap(["Digit1", "Digit2", "Digit3", "Digit4", "Digit5", "Digit6", "Digit7", "Digit8", "Digit9"][slot]);
    let spot = free_spot(r);
    let have = r.count(item);
    for i in 0..2 {
        let [x, y, z] = [spot[0], spot[1] + i, spot[2]];
        r.look(on_top([x, y, z]));
        r.tick();
        r.tick();
        r.tap("Mouse2");
        assert_eq!(Item::of_block(r.s.world.get(x, y, z)), Some(item), "полено не встало сразу: {:?}", r.s.notice);
        r.until(5.0, "сервер подтвердил полено", |s| s.unsure.is_empty() && s.pending.is_empty());
        r.wait(0.3);
    }
    assert_eq!(r.count(item), have - 2);
    r.dig([spot[0], spot[1] + 1, spot[2]]);
    r.collect();
    let have = r.count(item);
    // У бока нижнего полено ложится, а в сумку возвращается обычным
    let cell = lay(r, spot);
    assert_eq!(r.count(item), have - 1);
    r.dig(cell);
    r.collect();
    assert_eq!(r.count(item), have);

    // Сумка открылась, стопку взяли и вернули
    r.tap("KeyE");
    assert!(matches!(r.s.window, Some(Window::Bag)) && !r.s.live());
    let slot = r.s.inv.slots.iter().position(|s| s.is_some_and(|s| s.item == item)).unwrap();
    r.s.bag_act(Action::Click(slot, Button::Left));
    assert_eq!(r.s.inv.cursor.map(|s| s.item), Some(item));
    r.tap("KeyE");
    assert!(r.s.window.is_none() && r.s.inv.cursor.is_none());
    assert_eq!(r.count(item), have);

    // Умер — вещи остались там, где стоял
    let died = r.s.player.pos;
    r.s.damage(30, "Вы разбились", None);
    assert!(r.s.dead());
    r.until(8.0, "возродился", |s| !s.dead());
    r.until(5.0, "вещи отмечены", |s| s.graves.len() == 1);
    assert_eq!((r.s.hp, r.count(item)), (20, 0));
    assert!(r.lines().iter().any(|l| l.starts_with("Вы разбились")), "{:?}", r.lines());
    r.walk(died, 0.6);
    r.wait(0.5);
    r.gather(); // часть уже поднята по дороге
    r.until(8.0, "вещи собраны", |s| s.graves.is_empty());
    r.until(5.0, "вещи в сумке", |s| s.inv.slots.iter().flatten().any(|s| s.item == item));
    assert_eq!(r.count(item), have);
    (spot, item)
}

fn returned(r: &Robot, (spot, item): (Cell, Item), at: Point, have: i32) {
    assert_eq!(Item::of_block(r.s.world.get(spot[0], spot[1], spot[2])), Some(item), "стена не сохранилась");
    assert_eq!(r.count(item), have);
    assert!(r.s.player.pos.distance(at) < 1.5, "{:?} вместо {at:?}", r.s.player.pos);
}

/// Свободная клетка рядом, верх опоры которой виден. Компьютер бывает занят, и робот ещё не встал: ищет несколько секунд
fn free_spot(r: &mut Robot) -> Cell {
    for _ in 0..12 {
        if let Some(cell) = look_around(r) {
            return cell;
        }
        r.wait(0.4);
    }
    panic!("рядом нет свободного места: робот в {:?}, на земле — {}", r.s.player.pos, r.s.player.on_ground);
}

fn look_around(r: &mut Robot) -> Option<Cell> {
    let p = r.s.player.pos;
    let (gx, gz) = (floor(p.x), floor(p.z));
    for d in [2, 3] {
        for [dx, dz] in [[d, 0], [-d, 0], [0, d], [0, -d], [d, 1], [1, d], [-d, 1], [1, -d], [2, d], [-2, -d], [d, -2], [-d, 2]] {
            for y in [floor(p.y), floor(p.y) - 1, floor(p.y) + 1] {
                let (x, z) = (gx + dx, gz + dz);
                r.look(on_top([x, y, z]));
                r.tick();
                r.tick();
                let seen = r.s.target.is_some_and(|t| t.cell() == [x, y - 1, z] && t.normal == [0, 1, 0]);
                let w = &r.s.world;
                if seen && w.get(x, y, z) == AIR && w.get(x, y + 1, z) == AIR {
                    return Some([x, y, z]);
                }
            }
        }
    }
    None
}

/// Прислоняет бревно из руки к боку блока, что ближе к глазам. Оно лежит торцом к нему
fn lay(r: &mut Robot, [x, y, z]: Cell) -> Cell {
    // Отойти: в клетке, где стоишь, бревно не положить
    let c = super::middle([x, y, z]);
    r.look(c);
    r.down("KeyS");
    r.until(5.0, "отошёл от стены", |s| s.player.pos.flat(c) > 2.3);
    r.up("KeyS");
    r.wait(0.3);
    let e = r.s.eyes();
    let (dx, dz) = (e.x - c.x, e.z - c.z);
    let (normal, along) =
        if dx.abs() > dz.abs() { ([dx.signum() as i32, 0, 0], "_x") } else { ([0, 0, dz.signum() as i32], "_z") };
    r.look(Point::new(c.x + f64::from(normal[0]) * 0.49, c.y, c.z + f64::from(normal[2]) * 0.49));
    r.tick();
    r.tick();
    assert_eq!(r.s.target.map(|t| (t.cell(), t.normal)), Some(([x, y, z], normal)), "под прицелом не бок");
    r.tap("Mouse2");
    let cell = [x + normal[0], y, z + normal[2]];
    let name = |s: &Session| &*tables().blocks[s.world.get(cell[0], cell[1], cell[2]) as usize].name;
    assert!(name(&r.s).ends_with(along), "{along}: {}, {:?}", name(&r.s), r.s.notice);
    r.until(5.0, "сервер подтвердил полено", |s| s.unsure.is_empty() && s.pending.is_empty());
    assert!(name(&r.s).ends_with(along), "сервер положил иначе: {}", name(&r.s));
    r.wait(0.3);
    cell
}

/// Костёр: поставить, разжечь палкой, подбросить, переждать паузу и дождаться, пока догорит
fn campfire(r: &mut Robot) -> Cell {
    for (slot, name) in ["birch_log", "campfire", "stick"].into_iter().enumerate() {
        r.s.bag_act(Action::CreativeSet(slot, Item::find(name).unwrap()));
    }
    r.tap("Digit2");
    let spot = free_spot(r);
    let [x, y, z] = spot;
    r.look(on_top(spot));
    r.tick();
    r.tick();
    r.tap("Mouse2");
    r.until(5.0, "костёр стоит", |s| s.world.get(x, y, z) == CAMPFIRE && s.unsure.is_empty());
    r.wait(0.4);
    r.tap("Digit3");
    let feed = |r: &mut Robot| {
        r.look(Point::new(f64::from(x) + 0.5, f64::from(y) + 0.2, f64::from(z) + 0.5));
        r.tick();
        r.tick();
        assert_eq!(r.s.target.map(|t| t.cell()), Some(spot), "под прицелом не костёр");
        r.tap("Mouse2");
    };
    let left = |s: &Session| s.gauges.get(&spot).map_or(0.0, |g| g.burn.left);
    feed(r);
    r.until(5.0, "разгорелся", |s| s.world.get(x, y, z) == CAMPFIRE_LIT && left(s) > 0.0);
    assert!(left(&r.s) > 13.0 && left(&r.s) <= 15.0, "палка горит {}", left(&r.s));

    r.tap("Escape");
    assert!(r.s.paused);
    r.wait(0.3);
    let was = left(&r.s);
    r.wait(1.0);
    assert!((left(&r.s) - was).abs() < 0.05, "таймер идёт на паузе: {was} и {}", left(&r.s));
    r.tap("Escape");
    r.wait(1.0);
    let now = left(&r.s);
    assert!(now < was - 0.7 && now > was - 1.6, "после паузы таймер прыгнул: {was} и {now}");

    feed(r);
    r.until(5.0, "подбросили", |s| left(s) > now + 12.0);
    let start = Instant::now();
    let due = left(&r.s);
    r.until(40.0, "догорел", |s| s.world.get(x, y, z) == CAMPFIRE);
    let took = start.elapsed().as_secs_f64();
    assert!((took - due).abs() < 1.5, "таймер обещал {due}, а горел {took}");
    assert!(r.s.fx.smoulders.iter().any(|s| s.0 == spot), "угли не дымят");
    r.until(3.0, "таймер пропал", |s| s.gauges.is_empty());
    spot
}

/// Сундук: поставить, положить стопку, закрыть, открыть, забрать
fn chest(r: &mut Robot) {
    let item = |n: &str| Item::find(n).unwrap();
    for (slot, name) in ["chest", "bread"].into_iter().enumerate() {
        r.s.bag_act(Action::CreativeSet(slot, item(name)));
    }
    r.tap("Digit1");
    let spot = free_spot(r);
    r.look(on_top(spot));
    r.tick();
    r.tick();
    r.tap("Mouse2");
    // Как он повернётся, решает сервер, поэтому заранее его не видно
    r.until(5.0, "сундук встал", |s| {
        tables().home[s.world.get(spot[0], spot[1], spot[2]) as usize].as_ref().is_some_and(|h| h.item == "chest")
    });
    r.wait(0.4);
    let [x, y, z] = spot.map(f64::from);
    let open = |r: &mut Robot| -> Vec<Option<(Item, u32)>> {
        r.look(Point::new(x + 0.5, y + 0.4, z + 0.5));
        r.tick();
        r.tick();
        assert_eq!(r.s.target.map(|t| t.cell()), Some(spot), "под прицелом не сундук");
        r.tap("Mouse2");
        r.until(5.0, "сундук открылся", |s| matches!(s.window, Some(Window::Chest(_))));
        inside(r)
    };
    fn inside(r: &Robot) -> Vec<Option<(Item, u32)>> {
        let Some(Window::Chest(c)) = &r.s.window else { panic!("окно закрылось") };
        c.slots.iter().map(|s| s.map(|s| (s.item, s.n))).collect()
    }
    let full = |r: &Robot| inside(r).into_iter().flatten().collect::<Vec<_>>();
    assert!(open(r).iter().all(Option::is_none));
    let bread = r.count(item("bread"));
    assert!(bread > 0);
    r.s.chest_move(1, None);
    r.until(5.0, "хлеб в сундуке", |s| matches!(&s.window, Some(Window::Chest(c)) if c.slots.iter().flatten().count() == 1));
    assert_eq!((full(r), r.count(item("bread"))), (vec![(item("bread"), bread as u32)], 0));
    r.tap("Escape");
    assert!(r.s.window.is_none() && !r.s.paused);
    r.wait(0.5);
    let at = open(r).iter().position(Option::is_some).expect("сундук опустел");
    r.s.chest_move(dreamland_core::items::inventory::MAIN_END + at, None);
    r.until(5.0, "хлеб снова в сумке", |s| matches!(&s.window, Some(Window::Chest(c)) if c.slots.iter().all(Option::is_none)));
    assert_eq!(r.count(item("bread")), bread);
    r.tap("Escape");
}

fn new_world(root: &Path) -> PathBuf {
    world(root, false)
}

fn world(root: &Path, creative: bool) -> PathBuf {
    let info = worlds::create(root, "Проверка", creative, Difficulty::Peaceful, "лес у дома").unwrap();
    root.join(info.id)
}

#[test]
fn alone_with_a_server_next_door() {
    let root = folder("alone");
    let dir = new_world(&root);
    let start = || Server::start(Host::new(dir.clone(), Options { local: true, ..Options::default() })).unwrap();
    let server = start();
    let mut r = Robot::enter(Link::local(server.connect(), "Робот"), true);
    let made = story(&mut r);

    // Пауза останавливает свой мир
    r.tap("Escape");
    assert!(r.s.paused);
    let t = r.s.time;
    r.wait(0.5);
    assert!((r.s.time - t).abs() < 0.2, "время идёт на паузе");
    r.tap("Escape");
    assert!(!r.s.paused);
    r.wait(0.5);
    assert!(r.s.time > t + 0.3);

    let (at, have) = (r.s.player.pos, r.count(made.1));
    drop(r);
    assert!(server.stop());
    let server = start();
    let r = Robot::enter(Link::local(server.connect(), "Робот"), false);
    returned(&r, made, at, have);
    drop(r);
    server.stop();
    drop(fs::remove_dir_all(root));
}

/// Провод между игрой и сервером, который можно выдернуть
struct Wire {
    port: u16,
    lines: Arc<Mutex<Vec<TcpStream>>>,
}

impl Wire {
    fn new(to: u16) -> Self {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let lines = Arc::<Mutex<Vec<TcpStream>>>::default();
        let all = lines.clone();
        thread::spawn(move || {
            for a in l.incoming().flatten() {
                let Ok(b) = TcpStream::connect(("127.0.0.1", to)) else { continue };
                all.lock().unwrap().extend([a.try_clone().unwrap(), b.try_clone().unwrap()]);
                for (mut from, mut to) in [(a.try_clone().unwrap(), b.try_clone().unwrap()), (b, a)] {
                    thread::spawn(move || {
                        drop(std::io::copy(&mut from, &mut to));
                        drop(to.shutdown(Shutdown::Both));
                    });
                }
            }
        });
        Self { port, lines }
    }

    fn cut(&self) {
        for s in self.lines.lock().unwrap().drain(..) {
            drop(s.shutdown(Shutdown::Both));
        }
    }
}

fn address(port: u16) -> Address {
    Address { host: "127.0.0.1".into(), port, label: String::new() }
}

/// По сети: та же история, обрыв связи и возвращение
fn far_away(port: u16) -> (Cell, Item, Point, i32) {
    let wire = Wire::new(port);
    let mut r = Robot::enter(Link::net(address(wire.port), "Робот", None), false);
    let made = story(&mut r);
    wire.cut();
    r.until(10.0, "заметил обрыв", |s| s.lost_text().is_some());
    r.until(20.0, "вернулся", |s| s.chat.lines.iter().any(|l| l.text == "Связь восстановлена."));
    assert!(r.s.lost.is_none());
    r.until(20.0, "мир снова здесь", |s| s.world.settled());
    r.wait(0.5);
    let (at, have) = (r.s.player.pos, r.count(made.1));
    returned(&r, made, at, have);

    // Второй игрок видит первого, их слова доходят
    let mut b = Robot::enter(Link::net(address(port), "Гость", None), false);
    r.wait(0.3);
    assert_eq!(b.s.remotes.list.values().map(|p| p.nick.as_str()).collect::<Vec<_>>(), ["Робот"]);
    b.s.command("вижу тебя");
    r.until(5.0, "слова гостя", |s| s.chat.lines.iter().any(|l| l.text == "вижу тебя"));
    (made.0, made.1, at, have)
}

#[test]
fn over_the_net() {
    let root = folder("net");
    let dir = new_world(&root);
    let start = || {
        let mut server = Server::start(Host::new(dir.clone(), Options::default())).unwrap();
        server.listen(Open { host: std::net::Ipv4Addr::LOCALHOST, port: 0, name: None }).unwrap();
        server
    };
    let server = start();
    let (spot, item, at, have) = far_away(server.port().unwrap());
    server.stop();
    let server = start();
    let r = Robot::enter(Link::net(address(server.port().unwrap()), "Робот", None), false);
    returned(&r, (spot, item), at, have);
    drop(r);
    server.stop();
    drop(fs::remove_dir_all(root));
}

/// Прежний сервер на JavaScript
struct Old(Child, u16);

impl Old {
    fn start(dir: &Path) -> Self {
        let here = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let mut c = Command::new("node")
            .arg(here.join("golden/port/old-server.mjs"))
            .args([here.join("reference"), dir.into()])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("нужен Node");
        let mut line = String::new();
        BufReader::new(c.stdout.take().unwrap()).read_line(&mut line).unwrap();
        let port = line.trim().strip_prefix("порт ").and_then(|p| p.parse().ok()).expect("прежний сервер не поднялся");
        Self(c, port)
    }

    fn stop(mut self) {
        drop(self.0.stdin.take().map(|mut i| i.write_all(b"stop\n")));
        assert!(self.0.wait().unwrap().success());
    }
}

#[test]
#[ignore = "нужны Node и прежняя игра в reference"]
fn on_the_old_server() {
    let root = folder("old");
    let dir = new_world(&root);
    let old = Old::start(&dir);
    let (spot, item, at, have) = far_away(old.1);
    old.stop();
    // Мир, в котором играли на прежнем сервере, открывает новый
    let server = Server::start(Host::new(dir.clone(), Options { local: true, ..Options::default() })).unwrap();
    let r = Robot::enter(Link::local(server.connect(), "Робот"), false);
    returned(&r, (spot, item), at, have);
    drop(r);
    server.stop();
    drop(fs::remove_dir_all(root));
}

#[test]
fn chest_next_door() {
    let root = folder("chest");
    let dir = world(&root, true);
    let server = Server::start(Host::new(dir, Options { local: true, ..Options::default() })).unwrap();
    let mut r = Robot::enter(Link::local(server.connect(), "Робот"), false);
    chest(&mut r);
    drop(r);
    server.stop();
    drop(fs::remove_dir_all(root));
}

#[test]
fn campfire_burns_as_long_as_its_timer() {
    let root = folder("campfire");
    let dir = world(&root, true);
    let start = || Server::start(Host::new(dir.clone(), Options { local: true, ..Options::default() })).unwrap();
    let server = start();
    let mut r = Robot::enter(Link::local(server.connect(), "Робот"), false);
    let [x, y, z] = campfire(&mut r);

    // Лежачее бревно переживает выход из мира, а «взять блок» даёт обычное
    r.dig([x, y, z]);
    r.tap("Digit1");
    r.look(on_top([x, y, z]));
    r.tick();
    r.tick();
    r.tap("Mouse2");
    r.until(5.0, "бревно стоит", |s| s.world.get(x, y, z) == BIRCH_LOG && s.unsure.is_empty());
    r.wait(0.3);
    let [x, y, z] = lay(&mut r, [x, y, z]);
    let lying = r.s.world.get(x, y, z);
    assert_eq!(Item::of_block(lying).map(Item::name), Some("birch_log"));
    drop(r);
    assert!(server.stop());
    let server = start();
    let r = Robot::enter(Link::local(server.connect(), "Робот"), false);
    assert_eq!(r.s.world.get(x, y, z), lying, "после выхода лежит иначе");
    drop(r);
    server.stop();
    drop(fs::remove_dir_all(root));
}

#[test]
#[ignore = "нужны Node и прежняя игра в reference"]
fn chest_on_the_old_server() {
    let root = folder("old-chest");
    let old = Old::start(&world(&root, true));
    let mut r = Robot::enter(Link::net(address(old.1), "Робот", None), false);
    chest(&mut r);
    drop(r);
    old.stop();
    drop(fs::remove_dir_all(root));
}

/// Один → открыл для сети → закрыл → снова один, и так дважды. Мир всё время тот же, хозяин не сдвинулся, гость узнаёт
/// причину, а пауза останавливает время, только пока мир ничей больше
#[test]
fn opens_and_closes_for_the_net() {
    let root = folder("lan");
    let mut server = Server::start(Host::new(new_world(&root), Options { local: true, ..Options::default() })).unwrap();
    let mut r = Robot::enter(Link::local(server.connect(), "Робот"), false);
    let made = story(&mut r);
    let (at, have) = (r.s.player.pos, r.count(made.1));
    let goes = |r: &mut Robot| {
        let t = r.s.time;
        r.wait(0.6);
        r.s.time - t > 0.3
    };
    r.tap("Escape");
    assert!(r.s.paused && !goes(&mut r), "одиночный мир стоит на паузе");
    for _ in 0..2 {
        let port = server.open_lan(Open { host: std::net::Ipv4Addr::LOCALHOST, port: 0, name: None }).unwrap();
        r.s.opened();
        assert!(r.s.paused && goes(&mut r), "пока мир открыт, время идёт и на паузе");
        let mut guest = Robot::enter(Link::net(address(port), "Гость", None), false);
        r.until(5.0, "увидел гостя", |s| s.remotes.list.values().any(|p| p.nick == "Гость"));

        let bye = server.close_lan().expect("мир был открыт");
        r.s.closed();
        guest.until(5.0, "узнал, что доступ закрыт", |s| s.ended.is_some());
        let end = guest.s.ended.clone().unwrap();
        assert_eq!((end.message.as_deref(), end.restart), (Some("Хозяин закрыл доступ к миру."), false));
        bye.join().unwrap();
        assert!(TcpStream::connect(("127.0.0.1", port)).is_err(), "порт свободен");
        assert!(server.close_lan().is_none());
        r.until(5.0, "гость пропал", |s| s.remotes.list.is_empty() && s.players.iter().all(|p| p.id == s.id));
        assert!(r.s.ended.is_none() && r.s.paused && !goes(&mut r), "закрыли — мир снова стоит");
    }
    r.tap("Escape");
    assert!(goes(&mut r));
    returned(&r, made, at, have);
    drop(r);
    assert!(server.stop());
    drop(fs::remove_dir_all(root));
}

#[test]
fn kicked_for_good() {
    let root = folder("kick");
    let dir = new_world(&root);
    let server = Server::start(Host::new(dir, Options { local: true, ..Options::default() })).unwrap();
    let mut r = Robot::enter(Link::local(server.connect(), "Робот"), false);
    server.stop();
    r.until(5.0, "узнал, что мира больше нет", |s| s.ended.is_some());
    assert_eq!(
        r.s.ended,
        Some(End {
            message: Some("Ошибка игры. Мир можно перезапустить.".into()), retry: false, restart: true
        })
    );
    drop(fs::remove_dir_all(root));
}

/// Хозяин и гость смотрят на одних коров: те же клипы с того же мгновения, тот же кадр, то же место
#[test]
fn two_players_see_the_same_cows() {
    let root = folder("cows");
    let options = Options { token: Some("хозяин".into()), ..Options::default() };
    let mut server = Server::start(Host::new(world(&root, true), options)).unwrap();
    server.listen(Open { host: std::net::Ipv4Addr::LOCALHOST, port: 0, name: None }).unwrap();
    let port = server.port().unwrap();
    let mut host = Robot::enter(Link::dial(address(port), "Робот", None, Some("хозяин".into())), false);
    host.s.command("/time день");
    host.wait(1.1);
    let cows = |s: &Session| s.herd.list.iter().filter(|(_, b)| b.cow.is_some()).map(|(&id, _)| id).collect::<Vec<_>>();
    let wild = cows(&host.s);
    // Не на всяком месте корове есть где встать — тогда смотрим в другую сторону
    for _ in 0..6 {
        host.s.command("/cow 3");
        host.wait(1.1);
        if cows(&host.s).len() >= wild.len() + 2 {
            break;
        }
        host.s.player.yaw += 1.0;
        host.wait(0.3);
    }
    let mut guest = Robot::enter(Link::net(address(port), "Гость", None), false);
    // Пока гость входил, игра хозяина стояла: отставшие часы она подводит плавно, но подводит обязательно
    let end = Instant::now() + Duration::from_secs(40);
    while (guest.s.clock() - host.s.clock()).abs() > 0.05 {
        assert!(Instant::now() < end, "часы не сошлись: {} и {}", host.s.clock(), guest.s.clock());
        host.tick();
        guest.tick();
    }
    let mut herd: Vec<i32> = cows(&host.s).into_iter().filter(|id| !wild.contains(id)).collect();
    herd.sort_unstable();
    assert!(herd.len() >= 2, "коров {}: {:?}", herd.len(), host.lines());

    // Разница бывает одна: новость к одному из них ещё в пути. Она редкая и сразу проходит
    let (mut looked, mut late, mut clips) = (0, 0, std::collections::HashSet::new());
    let mut apart: std::collections::HashMap<i32, Instant> = std::collections::HashMap::new();
    let end = Instant::now() + Duration::from_secs(20);
    while Instant::now() < end {
        host.tick();
        guest.tick();
        let clock = host.s.clock();
        assert!((guest.s.clock() - clock).abs() < 0.25, "часы разошлись: {clock} и {}", guest.s.clock());
        for &id in &herd {
            let (a, b) = (&host.s.herd.list[&id], &guest.s.herd.list[&id]);
            let (mine, theirs) = (a.cow.as_ref().unwrap(), b.cow.as_ref().unwrap());
            let same = (mine.sent(), mine.anim(), mine.frame(clock)) == (theirs.sent(), theirs.anim(), theirs.frame(clock));
            looked += 1;
            if same && a.at.distance(b.at) < 0.25 {
                clips.insert(mine.anim());
                apart.remove(&id);
                continue;
            }
            late += 1;
            let since = apart.entry(id).or_insert_with(Instant::now).elapsed();
            assert!(
                since < Duration::from_secs(1),
                "корова {id} у игроков разная: {} {:?} и {} {:?}",
                mine.about(clock),
                a.at,
                theirs.about(clock),
                b.at
            );
        }
    }
    assert!(clips.len() >= 2, "коровы ничего не делали: {clips:?}");
    assert!(late * 50 < looked, "по-разному {late} раз из {looked}");
    println!("смотрели {looked} раз, новость ещё в пути — {late}, клипы {clips:?}");
    drop((host, guest));
    server.stop();
    drop(fs::remove_dir_all(root));
}

/// Какашка летит с кнопки мыши: в пол — остаётся след, вверх — падает себе на голову
#[test]
fn throws_poop() {
    let root = folder("poop");
    let server = Server::start(Host::new(world(&root, true), Options { local: true, ..Options::default() })).unwrap();
    let mut r = Robot::enter(Link::local(server.connect(), "Робот"), false);
    r.s.bag_act(Action::CreativeSet(0, Item::of("poop")));
    r.tap("Digit1");
    r.until(5.0, "какашка в руке", |s| s.held() == Some(Item::of("poop")) && s.pending.is_empty());

    // Стоя линии нет; присел — целится и копит силу, но не жуёт и сам не бросает
    let spot = free_spot(&mut r);
    r.look(on_top(spot));
    r.wait(0.3);
    assert_eq!(r.s.aiming, 0.0);
    r.down("ShiftLeft");
    r.until(2.0, "присел", |s| s.player.crouch);
    let mut was = 0.0;
    for _ in 0..40 {
        r.tick();
        assert_eq!((r.s.season.eating(), r.s.fx.poops.len()), (None, 0));
        assert!(r.s.aiming >= was);
        was = r.s.aiming;
    }
    r.wait(2.0);
    assert_eq!(r.s.aiming, dreamland_core::throwing::CHARGE, "дальше предела не копится");
    r.look(on_top(spot));
    r.tick();
    // Последней рисуется метка: туда и должна попасть
    let goal = r.s.fx.specks.last().unwrap().at;
    r.tap("Mouse2");
    r.until(5.0, "след там, где была метка", |s| !s.fx.splats.is_empty());
    let hit = r.s.fx.splats[0].at;
    assert!(hit.distance(Point::new(goal[0], goal[1], goal[2])) < 0.15, "метка {goal:?}, а попала в {hit:?}");
    assert!(r.s.aiming < dreamland_core::throwing::CHARGE, "после броска сила копится заново");
    r.up("ShiftLeft");
    r.until(2.0, "встал", |s| !s.player.crouch && s.aiming == 0.0);
    r.s.fx.splats.clear();

    // В твёрдую землю: рядом река, а на воде следа нет
    r.look(on_top(spot));
    r.wait(0.3);
    r.tap("Mouse2");
    r.until(5.0, "след", |s| !s.fx.splats.is_empty());
    assert!(r.s.smear.is_none() && r.s.fx.poops.is_empty());
    let at = r.s.fx.splats[0];
    assert!(!crate::poop::patches(&r.s.world, &at, at.half()).is_empty(), "следу есть на чём лежать: {at:?}");

    r.s.player.pitch = std::f64::consts::FRAC_PI_2;
    r.wait(0.5);
    r.tap("Mouse2");
    r.until(6.0, "попала в голову", |s| s.smear.is_some());
    r.wait(1.0);
    assert!(r.s.smear.is_some(), "держится две секунды");
    r.wait(1.3);
    assert!(r.s.smear.is_none() && !r.s.fx.splats.is_empty(), "экран чист, а след ещё на месте");
    r.until(11.0, "след пропал", |s| s.fx.splats.is_empty());

    // Резко обернулся и сразу бросил: летит туда, куда смотрит сейчас, а не туда, куда смотрел миг назад
    for k in 1..=4 {
        (r.s.player.yaw, r.s.player.pitch) = (f64::from(k) * 1.7, 0.6);
        r.tap("Mouse2");
        r.until(2.0, "полетела", |s| !s.fx.poops.is_empty());
        let (v, yaw) = (r.s.fx.poops[0].speed, r.s.player.yaw);
        let aim = (-yaw.sin() * v.x - yaw.cos() * v.z) / v.x.hypot(v.z);
        assert!(aim > 0.999, "бросок {k}: смотрел на {yaw:.2}, а улетела {v:?}");
        r.until(6.0, "упала", |s| s.fx.poops.is_empty());
    }
    drop(r);
    server.stop();
    drop(fs::remove_dir_all(root));
}

/// Снежок летит с кнопки мыши, рассыпается и экран не пачкает
#[test]
fn throws_snowball() {
    let root = folder("snowball");
    let server = Server::start(Host::new(world(&root, true), Options { local: true, ..Options::default() })).unwrap();
    let mut r = Robot::enter(Link::local(server.connect(), "Робот"), false);
    r.s.bag_act(Action::CreativeSet(0, Item::of("snowball")));
    r.tap("Digit1");
    r.until(5.0, "снежок в руке", |s| s.held() == Some(Item::of("snowball")) && s.pending.is_empty());
    r.s.player.pitch = 0.6;
    r.wait(0.3);
    r.tap("Mouse2");
    r.until(2.0, "полетел", |s| s.fx.snowballs() == 1);
    r.until(8.0, "долетел", |s| s.fx.snowballs() == 0);
    assert!(r.s.smear.is_none() && r.s.fx.splats.is_empty() && r.s.fx.poops.is_empty());
    drop(r);
    server.stop();
    drop(fs::remove_dir_all(root));
}

/// Луч сверху и боковая грань уже поставленного блока: оба раза заменяется покров.
#[test]
fn snow_placement_with_mouse_survives_reload() {
    use dreamland_core::blocks::{GRASS, PLANKS, SNOWY_GRASS, land::FIRST_LAYER, shapes::World};
    use dreamland_server::store::WorldStore;
    let root = folder("snow-place");
    let dir = world(&root, false);
    let file = dir.join("level.json");
    let mut data: serde_json::Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    data["players"]["Робот"] = serde_json::json!({"x":15.5,"y":120,"z":3.5,"inv":{"s":[["planks",4]]}});
    fs::write(&file, data.to_string()).unwrap();
    let mut w = WorldStore::open(&dir, None).unwrap();
    for z in 0..=3 {
        w.set(15, 119, z, if z <= 1 { SNOWY_GRASS } else { GRASS });
        w.set(
            15,
            120,
            z,
            match z {
                0 => FIRST_LAYER + 3,
                1 => FIRST_LAYER,
                _ => AIR,
            },
        );
    }
    w.save_now();
    drop(w);
    let server = Server::start(Host::new(dir.clone(), Options { local: true, ..Options::default() })).unwrap();
    let mut r = Robot::enter(Link::local(server.connect(), "Робот"), false);
    r.tap("Digit1");
    for (z, at, normal) in [(0, Point::new(15.5, 120.5, 0.5), [0, 1, 0]), (1, Point::new(15.5, 120.8, 1.0), [0, 0, 1])] {
        r.look(at);
        r.wait(0.35);
        let hit = r.s.target.unwrap();
        assert_eq!((hit.cell(), hit.normal), ([15, 120, 0], normal));
        r.tap("Mouse2");
        r.until(5.0, "поставлен блок", |s| s.unsure.is_empty() && s.world.get(15, 120, z) == PLANKS);
        assert_eq!(r.s.world.get(15, 119, z), GRASS);
        assert_eq!(r.s.world.get(15, 121, z), AIR);
    }
    drop(r);
    server.stop();
    let w = WorldStore::open(&dir, None).unwrap();
    for z in 0..=1 {
        assert_eq!((w.get(15, 119, z), w.get(15, 120, z), w.get(15, 121, z)), (GRASS, PLANKS, AIR));
    }
    drop(w);
    drop(fs::remove_dir_all(root));
}
