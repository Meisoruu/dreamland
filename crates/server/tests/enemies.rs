//! Враги: те же решения, удары и случайности, что у прежней игры. Отличие одно, по просьбе автора: погибший не бежит.

mod common;

use common::{alike, json, list, world};
use dreamland_core::blocks::shapes::World;
use dreamland_core::blocks::{AIR, STONE};
use dreamland_core::math::{Mulberry32, Point, floor};
use dreamland_core::mobs::enemies::{Difficulty, Kind, State};
use dreamland_core::mobs::sheep::Watcher;
use dreamland_core::protocol::from_server::FromServer;
use dreamland_core::world::biomes::BIOMES;
use dreamland_server::enemies::{Enemies, Enemy, Event, Player, Scene};
use dreamland_server::sheep::Flock;
use dreamland_server::skeletons::Skeletons;
use dreamland_server::store::WorldStore;
use dreamland_server::terrain::{self as T, Body};
use serde_json::{Value, json};

fn num(v: &Value) -> f64 {
    v.as_f64().unwrap()
}
fn int(v: &Value) -> i32 {
    v.as_i64().unwrap() as i32
}
fn point(v: &Value) -> Point {
    Point::new(num(&v[0]), num(&v[1]), num(&v[2]))
}
fn maybe(v: &Value) -> Option<Point> {
    (!v.is_null()).then(|| point(v))
}
fn close(a: Point, b: Point) -> bool {
    (a.x - b.x).abs() <= 1e-9 && (a.y - b.y).abs() <= 1e-9 && (a.z - b.z).abs() <= 1e-9
}
fn near(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(a), Value::Number(b)) => (a.as_f64().unwrap() - b.as_f64().unwrap()).abs() <= 1e-9,
        (Value::Array(a), Value::Array(b)) => a.len() == b.len() && a.iter().zip(b).all(|(a, b)| near(a, b)),
        _ => a == b,
    }
}

/// Игрок, как его записал эталон
fn player(p: &Value) -> Player {
    Player {
        id: int(&p[7]),
        at: point(p),
        yaw: num(&p[3]),
        sneak: p[4].as_bool().unwrap(),
        crouch: p[5].as_bool().unwrap(),
        sight: num(&p[6]),
    }
}

fn told(e: &Event, all: &Enemies) -> Option<Value> {
    Some(match e {
        Event::Drop { at, items } => {
            let dead = all.list.iter().filter(|m| !m.alive() && m.age <= 0.5);
            let m = dead.min_by(|a, b| a.at().distance(*at).total_cmp(&b.at().distance(*at))).map(|m| m.id);
            let items: Vec<_> = items.iter().map(|s| json!([s.item.name(), s.n])).collect();
            json!(["drop", m, items])
        }
        Event::Hurt { kind, player, damage, dir, power } => {
            json!(["hurt", kind.key(), player, damage, dir.0, dir.1, power])
        }
        Event::Sheep { id, at, dead } => json!(["sheep", id, at.x, at.y, at.z, dead.is_some()]),
        Event::Dung { .. } => unreachable!("прежние медведи этого не умели"),
        Event::Dirty => return None,
    })
}

fn sum(m: &Enemy) -> f64 {
    f64::from(m.id * 3) + m.state.key().len() as f64 + if m.alive() { m.numbers().iter().sum() } else { m.age }
}

fn show(m: &Enemy) -> Value {
    let mut out = vec![json!(m.id), json!(m.kind.key()), json!(m.armed), json!(m.state.key())];
    if m.alive() {
        out.extend(m.numbers().iter().map(|n| json!(n)));
    }
    Value::from(out)
}

fn replay(folder: &str, run: &Value, kinds: &[Kind]) {
    let name = run["name"].as_str().unwrap();
    let mut w = world(folder, &run["level"]);
    for b in list(&run["build"]) {
        assert!(w.set(int(&b[0]), int(&b[1]), int(&b[2]), int(&b[3]) as u16));
    }
    let seed = int(&run["seed"]);
    let mut random = Mulberry32::new(seed as u32 + 2);
    let mut flock = Flock::classic(seed);
    let (cx, cz) = (int(&run["center"][0]), int(&run["center"][1]));
    for x in cx - 6..=cx + 6 {
        for z in cz - 6..=cz + 6 {
            w.chunk(x, z);
            flock.on_chunk(&w, x, z);
        }
    }
    let fires: Vec<Point> = list(&run["fires"]).iter().map(point).collect();
    let spawns: Vec<Point> = list(&run["spawns"]).iter().map(point).collect();
    let (mut e, mut events, mut clock) = (Enemies::new(w.difficulty), Vec::new(), 50.0);
    for (i, s) in list(&run["steps"]).iter().enumerate() {
        let here = format!("{name}, шаг {i}");
        let dt = num(&s[0]);
        clock += dt;
        events.clear();
        // Место и время в эталоне — до округления, поэтому время идёт так же
        w.time = num(&s[1]);
        w.day = int(&s[2]) as _;
        let players: Vec<Player> = list(&s[3]).iter().map(player).collect();
        macro_rules! scene {
            () => {
                &mut Scene {
                    world: &w,
                    flock: &mut flock,
                    fires: &fires,
                    spawns: &spawns,
                    random: &mut random,
                    events: &mut events,
                    clock,
                }
            };
        }
        let mut result = Value::Null;
        for a in list(&s[5]) {
            match a[0].as_str().unwrap() {
                "hit" => result = json!(e.hit(scene!(), int(&a[1]), num(&a[2]), &player(&a[3]))),
                "summon" => {
                    let kind = Kind::find(a[1].as_str().unwrap()).unwrap();
                    result = json!(e.summon(scene!(), &player(&a[2]), kind));
                }
                "set" => {
                    w.set(int(&a[1]), int(&a[2]), int(&a[3]), int(&a[4]) as u16);
                }
                "noise" => e.noise(w.creative == Some(true), point(&json!([a[1], a[2], a[3]])), num(&a[4])),
                "level" => e.set_level(&mut w, Difficulty::find(a[1].as_str().unwrap()).unwrap()),
                "aggressive" => e.aggressive = a[1].as_bool().unwrap(),
                "creative" => w.creative = Some(a[1].as_bool().unwrap()),
                "lamb" => {
                    let b = &mut flock.get_mut(int(&a[1])).unwrap().body;
                    (b.x, b.y, b.z) = (num(&a[2]), num(&a[3]), num(&a[4]));
                }
                _ => {
                    let m = e.list.iter_mut().find(|m| m.id == int(&a[1])).unwrap();
                    m.body.at.y += 6.0;
                    m.body.ground = false;
                }
            }
        }
        assert_eq!(result, s[6], "{here}: {}", s[5]);
        let watchers: Vec<Watcher> = players
            .iter()
            .map(|p| Watcher {
                id: p.id,
                x: p.at.x,
                y: p.at.y,
                z: p.at.z,
                yaw: Some(p.yaw),
                pitch: 0.0,
                sneak: p.sneak,
                feed: None,
            })
            .collect();
        flock.step(&w, dt, &watchers, w.time / 600.0, clock, &mut random);
        e.step(scene!(), dt, &players, s[4].as_bool().unwrap());
        if let Some(rows) = s[11].as_array() {
            let now: Vec<Value> = e.list.iter().map(show).collect();
            for (a, b) in now.iter().zip(rows) {
                assert!(near(a, b), "{here}\nсейчас {a}\nбыло   {b}");
            }
            assert_eq!(now.len(), rows.len(), "{here}");
        }
        assert_eq!(e.list.len() as u64, s[8].as_u64().unwrap(), "{here}: сколько");
        let total: f64 = e.list.iter().map(sum).sum();
        assert!((total - num(&s[9])).abs() < 1e-6, "{here}: сумма {total}, была {}", s[9]);
        assert_eq!(random.clone().next(), num(&s[10]), "{here}: случайности");
        let told = Value::from(events.iter().filter_map(|v| told(v, &e)).collect::<Vec<_>>());
        assert!(near(&told, &s[7]), "{here}\nсейчас {told}\nбыло   {}", s[7]);
        if !s[12].is_null() {
            let Some(FromServer::Enemies(mut was)) = FromServer::parse(&s[12]) else { panic!("{here}: пакет") };
            let mut now = e.view(&w, players[0].at, i % 200 == 50);
            now.ms = was.ms;
            for (a, b) in now.list.iter_mut().zip(&mut was.list).filter(|(_, b)| b.hp == 0) {
                b.at = a.at;
            }
            assert_eq!(now, was, "{here}: что видит игрок");
        }
    }
    let probes = list(&run["probes"]);
    for (i, q) in probes.iter().enumerate() {
        let here = format!("{name}, место {i}");
        let (a, b, c) = (point(&q[0]), point(&q[1]), kinds[int(&q[2]) as usize].species(false));
        let (sky, ha, hb) = (num(&q[3]), num(&q[4]), num(&q[5]));
        assert_eq!(json!(T::visible(&w, a, b, ha, hb)), q[6], "{here}: видимость");
        assert_eq!(json!(T::sky_column(&w, a.x, a.y, a.z)), q[7], "{here}: небо");
        assert_eq!(json!(T::lit(&w, a, sky, &fires)), q[8], "{here}: свет");
        assert_eq!(json!(T::free(&w, c, a.x, a.y, a.z, false)), q[9], "{here}: свободно");
        assert_eq!(json!(T::free(&w, c, a.x, a.y, a.z, true)), q[10], "{here}: сухо");
        let (from, to) = (T::settle(&w, c, a), T::settle(&w, c, b));
        assert_eq!((from, to), (maybe(&q[11]), maybe(&q[12])), "{here}: где стоять");
        if let (Some(from), Some(to)) = (from, to) {
            assert_eq!(json!(T::clear(&w, c, from, to)), q[13], "{here}: напрямик");
            if !q[14].is_null() {
                let p = T::path(&w, c, from, to);
                let points: Vec<_> = p.points.iter().map(|p| json!([p.x, p.y, p.z])).collect();
                assert!(near(&json!([points, p.reached]), &q[14]), "{here}: путь");
            }
        }
        let start = &q[15];
        let mut m = Body { at: point(start), vy: num(&start[3]), ground: start[4].as_bool().unwrap() };
        T::advance(&w, c, &mut m, num(&q[18]), num(&q[16]), num(&q[17]));
        let end = &q[19];
        assert!(close(m.at, point(end)) && (m.vy - num(&end[3])).abs() < 1e-9, "{here}: шаг тела {m:?} {end}");
        assert_eq!(json!(m.ground), end[4], "{here}: земля");
    }
    for b in list(&run["bones"]) {
        let found: Vec<Value> = e
            .bones
            .near(&w.generator, point(&b[0]), 150.0)
            .iter()
            .map(|q| json!([q.key.map(|v| v.to_string()).join(","), q.at.x, q.at.y, q.at.z, q.yaw]))
            .collect();
        assert!(near(&json!(found), &b[1]), "{name}: груды у {}\nсейчас {found:?}\nбыло   {}", b[0], b[1]);
    }
    assert!(alike(&e.bones.save(), &run["slain"]));
    assert_eq!(json!(w.difficulty.key()), run["difficulty"]);
}

fn runs(file: &str, which: usize) {
    let gold = json(file);
    let kinds: Vec<Kind> = list(&gold["kinds"]).iter().map(|k| Kind::find(k.as_str().unwrap()).unwrap()).collect();
    replay(&format!("{file}-{which}"), &gold["runs"][which], &kinds);
}

/// Запись новой прежней игры: с приёмами Камнеспина и с медведем (добыча у него уже наша — своя шкура)
const NEW: &str = "enemies-bear.json.gz";

#[test]
fn night_matches() {
    runs(NEW, 0);
}
#[test]
fn mine_matches() {
    runs(NEW, 1);
}
#[test]
fn cave_matches() {
    runs(NEW, 2);
}
#[test]
fn arena_matches() {
    runs(NEW, 3);
}
/// В старой записи пещеры Камнеспин ни разу не ударил: всё остальное осталось прежним
#[test]
fn old_cave_matches() {
    runs("enemies.json.gz", 2);
}

/// Ровная площадка в небе и один враг на ней
fn arena(name: &str, kind: Kind) -> (WorldStore, Enemies, Flock, Point) {
    let mut w = world(name, &json!({"seed": 1, "land": 2, "trees": 2, "caves": 3, "time": 400}));
    for x in -14..=14 {
        for z in -14..=14 {
            w.set(x, 100, z, STONE);
        }
    }
    let (mut flock, mut random, mut events) = (Flock::new(1), Mulberry32::new(1), Vec::new());
    let mut e = Enemies::new(w.difficulty);
    let at = Point::new(0.5, 101.0, 0.5);
    let mut s =
        Scene { world: &w, flock: &mut flock, fires: &[], spawns: &[], random: &mut random, events: &mut events, clock: 0.0 };
    e.add(&mut s, kind, at, false).unwrap();
    (w, e, flock, at)
}

/// Просьба автора: убитый враг падает там, где его убили. Ни бег, ни удар его дальше не двигают
#[test]
fn the_dead_do_not_run() {
    for (kind, jump) in
        [(Kind::Dusk, false), (Kind::Rustle, true), (Kind::Crag, false), (Kind::Skeleton, true), (Kind::Bear, false)]
    {
        let (w, mut e, mut flock, at) = arena(&format!("dead-{}", kind.key()), kind);
        let (mut random, mut events) = (Mulberry32::new(5), Vec::new());
        let mut p = Player { id: 1, at: Point::new(0.5, 101.0, 9.5), yaw: 0.0, sneak: false, crouch: false, sight: 1.0 };
        macro_rules! scene {
            () => {
                &mut Scene {
                    world: &w,
                    flock: &mut flock,
                    fires: &[],
                    spawns: &[],
                    random: &mut random,
                    events: &mut events,
                    clock: 0.0,
                }
            };
        }
        if kind == Kind::Skeleton {
            e.hit(scene!(), 1, 1.0, &p); // груда костей просыпается от удара
        }
        // Игрок отступает, враг гонится
        let mut speed = 0.0;
        for _ in 0..400 {
            let was = e.list[0].at();
            e.step(scene!(), 0.05, &[p], false);
            speed = e.list[0].at().flat(was) / 0.05;
            if speed > 2.0 && e.list[0].state == State::Chase && e.list[0].at().distance(at) > 1.0 {
                break;
            }
            p.at.z = (e.list[0].at().z + 8.0).min(13.5);
        }
        assert!(speed > 2.0, "{}: не разогнался, {speed}", kind.key());
        if jump {
            e.list[0].body.at.y += 1.5; // убит в воздухе
            e.list[0].body.ground = false;
        }
        let from = e.list[0].at();
        let chase = p.at.z - from.z;
        assert!(chase > 0.0);
        assert!(e.hit(scene!(), 1, 1000.0, &p));
        assert_eq!(e.list[0].state, State::Death);
        let (mut spots, death) = (vec![from], e.list[0].species.death);
        while let Some(m) = e.get(1) {
            spots.push(m.at());
            e.step(scene!(), 0.05, &[p], false);
        }
        let last = *spots.last().unwrap();
        let far = spots.iter().map(|q| q.flat(from)).fold(0.0, f64::max);
        println!("{}: бежал {speed:.1} бл/с, после смерти сдвинулся на {far:.3}", kind.key());
        assert!(far < 1e-9, "{}: после смерти сдвинулся на {far}", kind.key());
        assert!((last.y - 101.0).abs() < 0.01, "{}: повис на высоте {}", kind.key(), last.y);
        let rest = &spots[spots.len() - 6..];
        assert!(rest.windows(2).all(|p| p[0].distance(p[1]) < 0.05), "{}: всё ещё едет", kind.key());
        assert!((spots.len() as f64 * 0.05 - death).abs() < 0.16, "{}: лежал {}", kind.key(), spots.len());
    }
}

/// Днём по лесу бродят одни медведи: не больше двух рядом, не на глазах и не у костра. В мирном мире их нет
#[test]
fn bears_walk_the_woods_by_day() {
    let seed = 1896654094;
    let mut w = world("day-bears", &json!({"seed": seed, "land": 2, "trees": 2, "caves": 3, "time": 200}));
    let (mut flock, mut random, mut events) = (Flock::new(seed), Mulberry32::new(7), Vec::new());
    let woods = |w: &WorldStore, x: i32, z: i32| BIOMES[w.generator.column(x, z).biome as usize].woods;
    let share = |w: &WorldStore, x: i32, z: i32| {
        (-4..=4).flat_map(|a| (-4..=4).map(move |b| (a, b))).filter(|&(a, b)| woods(w, x + a * 12, z + b * 12)).count()
    };
    let (x, z) = (-20..20).flat_map(|a| (-20..20).map(move |b| (a * 32, b * 32))).max_by_key(|&(x, z)| share(&w, x, z)).unwrap();
    for (a, b) in (-5..=5).flat_map(|a| (-5..=5).map(move |b| (a, b))) {
        w.chunk((x >> 4) + a, (z >> 4) + b);
    }
    let y = f64::from(w.generator.column(x, z).h);
    let p = Player {
        id: 1,
        at: Point::new(f64::from(x) + 0.5, y, f64::from(z) + 0.5),
        yaw: 0.0,
        sneak: false,
        crouch: false,
        sight: 1.0,
    };
    (w.creative, w.time) = (Some(true), 200.0);
    let mut stood = Vec::new();
    for (day, most, level) in [(0, 1, Difficulty::Normal), (3, 2, Difficulty::Normal), (3, 0, Difficulty::Peaceful)] {
        w.day = day;
        w.difficulty = level;
        let mut e = Enemies::new(level);
        let mut seen = 0;
        for _ in 0..4000 {
            let mut s = Scene {
                world: &w,
                flock: &mut flock,
                fires: &[],
                spawns: &[],
                random: &mut random,
                events: &mut events,
                clock: 0.0,
            };
            let was = e.list.len();
            e.step(&mut s, 0.1, &[p], true);
            if e.list.len() > was {
                let m = e.list.last().unwrap();
                let d = m.at().distance(p.at);
                assert!(d > 23.0 && woods(&w, floor(m.at().x), floor(m.at().z)), "{d}");
                stood.push(m.at());
            }
            // Скелеты пещер и Камнеспины в глубине живут своей жизнью
            let out: Vec<_> = e.list.iter().filter(|m| m.at().y > y - 12.0 && m.kind != Kind::Skeleton).collect();
            assert!(out.iter().all(|m| m.kind == Kind::Bear || m.kind == Kind::Crag), "{:?}", out[0].kind);
            seen = seen.max(out.iter().filter(|m| m.kind == Kind::Bear).count());
        }
        assert_eq!(seen, most, "день {day}, {level:?}");
    }
    assert!(stood.len() >= 3);
}

/// Спокойный медведь приседает, из него падает сзади, и он идёт дальше; пока сидит — с места не сходит
#[test]
fn a_bear_relieves_itself() {
    let (mut w, mut e, mut flock, _) = arena("bear-dung", Kind::Bear);
    w.creative = Some(true); // на игрока не отвлекается
    let (mut random, mut events) = (Mulberry32::new(5), Vec::new());
    let p = Player { id: 1, at: Point::new(0.5, 101.0, 12.5), yaw: 0.0, sneak: false, crouch: false, sight: 1.0 };
    let (mut when, mut sat) = (Vec::new(), None);
    for i in 0..7000 {
        let now = f64::from(i) * 0.05;
        let mut s =
            Scene { world: &w, flock: &mut flock, fires: &[], spawns: &[], random: &mut random, events: &mut events, clock: now };
        e.step(&mut s, 0.05, &[p], false);
        let m = &e.list[0];
        if m.state == State::Squat {
            let from = *sat.get_or_insert(m.at());
            assert!(m.at().distance(from) < 0.25, "сидит на месте");
        } else {
            sat = None;
        }
        for event in events.drain(..) {
            let Event::Dung { at, speed } = event else { continue };
            assert_eq!(m.state, State::Squat);
            let (x, z) = (at.x - m.at().x, at.z - m.at().z);
            let behind = x * m.yaw.sin() + z * m.yaw.cos();
            assert!((behind + 1.0).abs() < 1e-6 && (speed.x * x + speed.z * z) > 0.0, "сзади и от него: {behind}");
            when.push(now);
        }
    }
    assert!((10.0..65.0).contains(&when[0]), "{when:?}");
    assert!(when.len() >= 2 && when.windows(2).all(|t| (88.0..220.0).contains(&(t[1] - t[0]))), "{when:?}");
}

/// Из-под убитого убрали пол — тело падает, а не висит
#[test]
fn a_body_falls_when_the_floor_is_gone() {
    let (mut w, mut e, mut flock, _) = arena("dead-edge", Kind::Dusk);
    for x in -14..=14 {
        for z in -14..=14 {
            w.set(x, 100, z, AIR);
        }
    }
    let (mut random, mut events) = (Mulberry32::new(5), Vec::new());
    let p = Player { id: 1, at: Point::new(0.5, 101.0, 2.0), yaw: 0.0, sneak: false, crouch: false, sight: 1.0 };
    let mut s =
        Scene { world: &w, flock: &mut flock, fires: &[], spawns: &[], random: &mut random, events: &mut events, clock: 0.0 };
    assert!(e.hit(&mut s, 1, 1000.0, &p));
    let mut low = 101.0_f64;
    while let Some(m) = e.get(1) {
        low = low.min(m.at().y);
        e.step(&mut s, 0.05, &[p], false);
    }
    assert!(low < 95.0, "не упал: {low}");
}

/// Испорченный список разбитых груд не мешает открыть мир
#[test]
fn broken_bones_are_skipped() {
    let mut b = Skeletons::default();
    b.load(&json!(["1,2,3", "-4,5,-6", "1,2", "", "1,2,3,4", "a,b,c", "1,-2,3", "999999,1,1", 5, null, {"a": 1}, "1, 2,3"]));
    assert_eq!(b.save(), json!(["1,2,3", "-4,5,-6"]));
    for bad in [json!(null), json!({}), json!("x"), json!(7)] {
        b.load(&bad);
    }
    assert_eq!(list(&b.save()).len(), 2);
}
