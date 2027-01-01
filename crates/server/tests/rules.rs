//! Правила воды, лавы, листвы, вещей погибших и врагов. Проверяют смысл, а не совпадение с эталоном:
//! площадка в небе настоящего мира, числа — из проверок прежней игры.

mod common;

use std::cell::Cell as Flag;
use std::f64::consts::{FRAC_PI_2, PI};

use common::{Field, world};
use dreamland_core::blocks::roots::{ROOTS, anchor, held};
use dreamland_core::blocks::shapes::{Blocks, World};
use dreamland_core::blocks::*;
use dreamland_core::items::Stack;
use dreamland_core::math::{Mulberry32, Point};
use dreamland_core::mobs::enemies::{Blow, Difficulty, Kind, State};
use dreamland_core::protocol::from_server::FromServer;
use dreamland_server::drops::Drops;
use dreamland_server::enemies::{Enemies, Enemy, Event, Player, Scene};
use dreamland_server::graves::{Graves, PER_PLAYER};
use dreamland_server::land::{self, News};
use dreamland_server::sheep::Flock;
use dreamland_server::store::WorldStore;
use dreamland_server::terrain::{clear, lit, path, stand, visible};
use serde_json::json;

fn id(name: &str) -> Id {
    tables().id(name).unwrap()
}
fn wet(v: Id) -> bool {
    tables().liquid[v as usize] != 0
}

/// Пол площадки; выше него — пусто
const FLOOR: i32 = 100;

fn sky_world(name: &str, r: i32) -> WorldStore {
    let mut w = world(name, &json!({"seed": 1, "land": 2, "trees": 2, "caves": 3, "time": 450, "day": 1}));
    let mut list = Vec::new();
    for x in -r..=r {
        for z in -r..=r {
            list.push((x, FLOOR, z, STONE));
        }
    }
    assert!(w.set_many(&list));
    w
}

// ---------- вода, лава и дёрн

/// Клетки — от пола площадки: y = 1 — первая над ним
struct Yard {
    field: Field,
    now: f64,
}
impl Yard {
    fn new(name: &str) -> Self {
        Self { field: Field::new(sky_world(name, 12), 3), now: 0.0 }
    }
    fn get(&self, x: i32, y: i32, z: i32) -> Id {
        self.field.get(x, FLOOR + y, z)
    }
    fn set(&mut self, x: i32, y: i32, z: i32, id: Id) {
        assert!(self.field.set(x, FLOOR + y, z, id));
    }
    fn tick(&mut self, dt: f64) {
        self.now += dt * 1000.0;
        land::tick(&mut self.field, self.now, dt);
    }
    fn settle(&mut self) {
        for _ in 0..4000 {
            if self.field.land.pending() == (0, 0) {
                return;
            }
            self.tick(0.25);
        }
        panic!("вода и лава не успокоились: {:?}", self.field.land.pending());
    }
}

#[test]
fn water_spreads_seven_cells_and_drains() {
    let mut y = Yard::new("rules-puddle");
    y.set(0, 1, 0, WATER);
    y.settle();
    for x in -8..=8_i32 {
        for z in -8..=8_i32 {
            assert_eq!(wet(y.get(x, 1, z)), x.abs() + z.abs() <= 7, "клетка {x},{z}");
        }
    }
    assert_eq!(y.get(7, 1, 0), WATER_FLOW_7);
    y.set(0, 1, 0, AIR);
    y.settle();
    for x in 0..=7 {
        assert_eq!(y.get(x, 1, 0), AIR, "без источника вода уходит");
    }
}

#[test]
fn walls_hold_water() {
    let mut y = Yard::new("rules-walls");
    for n in -2..=2 {
        for (x, z) in [(-2, n), (2, n), (n, -2), (n, 2)] {
            y.set(x, 1, z, STONE);
        }
    }
    y.set(0, 1, 0, WATER);
    y.settle();
    assert!(wet(y.get(1, 1, 1)));
    for n in -4..=4 {
        for (x, z) in [(-3, n), (3, n), (n, -3), (n, 3)] {
            assert_eq!(y.get(x, 1, z), AIR);
        }
    }
    // Стена на пути: обход длиннее, чем течёт вода
    let mut y = Yard::new("rules-one-wall");
    for z in -3..=3 {
        y.set(1, 1, z, STONE);
    }
    y.set(0, 1, 0, WATER);
    y.settle();
    assert!(wet(y.get(0, 1, 1)) && y.get(1, 1, 0) == STONE && y.get(2, 1, 0) == AIR);
}

#[test]
fn water_falls_and_finds_the_nearest_drop() {
    let mut y = Yard::new("rules-fall");
    y.set(0, 6, 0, WATER);
    y.settle();
    for h in 1..=5 {
        assert!(wet(y.get(0, h, 0)), "высота {h}");
    }
    assert!(wet(y.get(1, 1, 0)), "внизу растекается");
    let mut y = Yard::new("rules-under");
    y.set(0, 1, 0, STONE);
    y.set(0, 2, 0, WATER);
    y.settle();
    y.set(0, 1, 0, AIR);
    y.settle();
    assert!(wet(y.get(0, 1, 0)) && wet(y.get(1, 1, 0)), "убрали опору — потекла вниз");
    // Яма за открытым концом перегородки: вода идёт к ней, а не во все стороны
    let mut y = Yard::new("rules-pit");
    for x in -10..=10 {
        for z in -10..=10 {
            y.set(x, 1, z, STONE);
        }
    }
    for z in -2..=1 {
        y.set(1, 2, z, STONE);
    }
    y.set(1, 1, 2, AIR);
    y.set(0, 2, 0, WATER);
    while !wet(y.get(0, 2, 1)) {
        y.tick(0.05);
    }
    assert_eq!(y.get(0, 2, -1), AIR, "длинная дуга не выбрана");
}

#[test]
fn two_sources_make_a_third_and_put_out_a_campfire() {
    let mut y = Yard::new("rules-sources");
    y.set(0, 1, 0, WATER);
    y.set(2, 1, 0, SPRING_WATER);
    y.settle();
    assert_eq!(y.get(1, 1, 0), WATER);
    let mut y = Yard::new("rules-campfire");
    y.set(1, 1, 0, CAMPFIRE);
    y.set(0, 1, 0, WATER);
    y.settle();
    assert!(y.get(1, 1, 0) == CAMPFIRE_WET && wet(y.get(2, 1, 0)));
}

#[test]
fn lava_is_slow_and_short() {
    let mut y = Yard::new("rules-lava");
    let [lava, run, thin, edge, falling] = ["lava", "lava_run", "lava_thin", "lava_edge", "lava_falling"].map(id);
    y.set(0, 1, 0, lava);
    y.tick(1.45);
    assert_eq!(y.get(1, 1, 0), AIR);
    y.tick(0.05);
    assert_eq!((y.get(1, 1, 0), y.get(2, 1, 0)), (run, AIR));
    y.settle();
    assert_eq!([0, 1, 2, 3, 4].map(|x| y.get(x, 1, 0)), [lava, run, thin, edge, AIR]);
    y.set(2, 1, 0, lava);
    y.settle();
    assert_eq!(y.get(1, 1, 0), run, "третьего источника из двух не бывает");
    // Столб: внизу сила восстанавливается, без источника всё уходит
    let mut y = Yard::new("rules-lava-column");
    for h in 2..=6 {
        for (x, z) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            y.set(x, h, z, STONE);
        }
    }
    y.set(0, 6, 0, lava);
    y.settle();
    assert_eq!((y.get(0, 5, 0), y.get(0, 1, 0), y.get(3, 1, 0)), (falling, falling, edge));
    y.set(0, 6, 0, AIR);
    y.settle();
    for x in -4..=4 {
        for h in 1..=6 {
            assert!(!is_lava(y.get(x, h, 0)), "осталась лава {x},{h}");
        }
    }
}

#[test]
fn lava_and_water_make_stone() {
    let (lava, obsidian, cobblestone) = (id("lava"), id("obsidian"), id("cobblestone"));
    for (n, (x, h)) in [(0, 2), (1, 1)].into_iter().enumerate() {
        let mut y = Yard::new(&format!("rules-obsidian-{n}"));
        y.set(0, 1, 0, lava);
        y.set(x, h, 0, WATER);
        y.settle();
        assert_eq!(y.get(0, 1, 0), obsidian);
    }
    let mut y = Yard::new("rules-cobblestone");
    y.set(0, 1, 0, lava);
    y.settle();
    y.set(2, 2, 0, WATER);
    y.settle();
    assert_eq!(y.get(2, 1, 0), cobblestone);
}

// ---------- листва и корешки

/// Дерево: ствол в пять блоков и крона вокруг верхушки
fn tree(y: &mut Yard, x: i32) -> Vec<(i32, i32, i32)> {
    for h in 1..=5 {
        y.set(x, h, 0, LOG);
    }
    let mut leaves = Vec::new();
    for dx in -1..=1 {
        for dz in -1..=1 {
            for h in 4..=6 {
                if y.get(x + dx, h, dz) == AIR {
                    y.set(x + dx, h, dz, LEAVES);
                    leaves.push((x + dx, h, dz));
                }
            }
        }
    }
    leaves
}

/// Поставленные игроком листья держатся сами: осыпается только то, что вырастил генератор
#[test]
fn placed_leaves_stay() {
    let mut y = Yard::new("rules-leaves");
    let leaves = tree(&mut y, 0);
    for h in 1..=5 {
        y.set(0, h, 0, AIR);
        y.field.random = Mulberry32::new(h as u32);
        land::felled(&mut y.field, (0, FLOOR + h, 0));
    }
    for _ in 0..200 {
        y.tick(0.05);
    }
    assert!(leaves.iter().all(|&(x, h, z)| y.get(x, h, z) == LEAVES));
}

#[test]
fn roots_need_a_support() {
    for root in ROOTS {
        let mut y = Yard::new(&format!("rules-roots-{root}"));
        let a = anchor(root).unwrap();
        let near = [[0, 1, 0], [0, -1, 0], [1, 0, 0], [-1, 0, 0], [0, 0, 1], [0, 0, -1]];
        for [dx, dy, dz] in near {
            y.set(dx, 9 + dy, dz, STONE);
        }
        y.set(0, 9, 0, root);
        for [dx, dy, dz] in near.into_iter().filter(|&d| d != a) {
            y.set(dx, 9 + dy, dz, AIR);
            land::notify(&mut y.field, dx, FLOOR + 9 + dy, dz);
        }
        y.tick(0.05);
        assert_eq!(y.get(0, 9, 0), root);
        y.set(a[0], 9 + a[1], a[2], AIR);
        land::notify(&mut y.field, a[0], FLOOR + 9 + a[1], a[2]);
        y.tick(0.05);
        assert_eq!(y.get(0, 9, 0), AIR);
        assert!(y.field.news.contains(&News::Broken((0, FLOOR + 9, 0), root)), "{:?}", y.field.news);
        for (support, ok) in [(STONE, true), (AIR, false), (WATER, false), (CACTUS, false), (ROOTS[0], false)] {
            assert_eq!(held(root, |_, _, _| support, 0, 5, 0), ok, "{support}");
        }
    }
}

/// Ждать столько секунд; ответ — когда клетка впервые стала такой
fn until(y: &mut Yard, seconds: f64, at: (i32, i32, i32), id: Id) -> Option<f64> {
    let from = y.now;
    while y.now - from < seconds * 1000.0 {
        y.tick(0.25);
        if y.get(at.0, at.1, at.2) == id {
            return Some((y.now - from) / 1000.0);
        }
    }
    None
}

#[test]
fn covered_turf_turns_to_dirt() {
    let mut y = Yard::new("turf-cover");
    let turfs = ["grass", "snowy_grass", "podzol", "dry_grass", "bog_grass"];
    for (i, name) in turfs.into_iter().enumerate() {
        y.set(i as i32 * 3 - 6, 1, 0, id(name));
        y.set(i as i32 * 3 - 6, 2, 0, PLANKS);
    }
    let mut when = [0.0; 5];
    for _ in 0..61 * 4 {
        y.tick(0.25);
        for (i, w) in when.iter_mut().enumerate() {
            if *w == 0.0 && y.get(i as i32 * 3 - 6, 1, 0) == DIRT {
                *w = y.now / 1000.0;
            }
        }
    }
    assert!(when.iter().all(|w| (30.0..=61.0).contains(w)), "{when:?}");
    // Стекло, факел и цветок свет пропускают, полублок — нет
    for (x, block) in [(-6, GLASS), (-3, id("tulip"))] {
        y.set(x, 1, 5, GRASS);
        y.set(x, 2, 5, block);
    }
    y.set(3, 1, 5, GRASS);
    y.set(3, 2, 5, tables().variants["wood_slab"][0].unwrap());
    assert!(until(&mut y, 61.0, (3, 1, 5), DIRT).is_some());
    y.tick(0.25);
    until(&mut y, 61.0, (0, 9, 0), STONE);
    assert!(y.get(-6, 1, 5) == GRASS && y.get(-3, 1, 5) == GRASS);
    // Убрали блок раньше срока — цел, а новый блок ждёт свои полминуты заново
    y.set(6, 1, 5, GRASS);
    y.set(6, 2, 5, PLANKS);
    assert_eq!(until(&mut y, 25.0, (6, 1, 5), DIRT), None);
    y.set(6, 2, 5, AIR);
    y.set(6, 2, 5, PLANKS);
    assert_eq!(until(&mut y, 29.0, (6, 1, 5), DIRT), None);
    assert!(until(&mut y, 32.0, (6, 1, 5), DIRT).is_some());
}

#[test]
fn dirt_grows_over_next_to_turf() {
    let mut y = Yard::new("turf-grow");
    y.set(-8, 1, 0, id("dry_grass"));
    for x in -7..=-4 {
        y.set(x, 1, 0, DIRT);
    }
    y.set(-5, 2, 0, PLANKS); // под доской не растёт и дальше не идёт
    y.set(5, 1, 0, DIRT); // рядом дёрна нет
    let first = until(&mut y, 91.0, (-7, 1, 0), id("dry_grass")).expect("зарастает");
    assert!(first >= 30.0, "{first}");
    assert!(until(&mut y, 91.0, (-6, 1, 0), id("dry_grass")).is_some(), "и дальше по цепочке");
    assert_eq!(until(&mut y, 200.0, (-5, 1, 0), id("dry_grass")), None);
    assert!(y.get(-4, 1, 0) == DIRT && y.get(5, 1, 0) == DIRT);
    // Доску убрали — заросло всё
    y.set(-5, 2, 0, AIR);
    assert!(until(&mut y, 200.0, (-4, 1, 0), id("dry_grass")).is_some());
}

/// Ямка в настоящей земле зарастает, а нетронутая земля вокруг не меняется. После загрузки мира всё продолжается
#[test]
fn a_hole_heals_after_loading() {
    let mut y = Yard::new("turf-load");
    y.set(0, 1, 0, GRASS);
    y.set(1, 1, 0, DIRT);
    y.set(5, 1, 0, GRASS);
    y.set(5, 2, 0, PLANKS);
    let _ = y.field.land.world.save_now();
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("turf-load");
    let mut y = Yard { field: Field::new(common::open(&dir, 1000).unwrap(), 3), now: 0.0 };
    for (cx, cz) in [(0, 0), (-1, 0), (0, -1), (-1, -1)] {
        y.field.land.world.chunk(cx, cz);
        y.field.land.load(cx, cz);
    }
    assert!(until(&mut y, 91.0, (1, 1, 0), GRASS).is_some());
    until(&mut y, 61.0, (0, 9, 0), STONE);
    assert_eq!(y.get(5, 1, 0), DIRT);
    // Нетронутый мир: загрузка ничего в нём не меняет
    let mut field = Field::new(world("turf-wild", &json!({"seed": 7, "time": 450, "day": 1})), 3);
    let count = field.land.world.mod_count();
    for (cx, cz) in (-3..=3).flat_map(|x| (-3..=3).map(move |z| (x, z))) {
        field.land.world.chunk(cx, cz);
        field.land.load(cx, cz);
    }
    let water = field.land.pending();
    for i in 0..500 {
        land::tick(&mut field, f64::from(i) * 250.0, 0.25);
    }
    let turned =
        field.news.iter().filter(|n| matches!(n, News::Blocks(l) if l.iter().any(|c| c.1 == DIRT || c.1 == GRASS))).count();
    println!("вода и лава ждали {water:?}, изменений {count} → {}", field.land.world.mod_count());
    assert_eq!(turned, 0);
}

#[test]
fn sand_falls_with_everything_on_it() {
    let mut y = Yard::new("rules-sand");
    y.set(0, 8, 0, SAND);
    let root = ROOTS.into_iter().find(|&r| anchor(r) == Some([-1, 0, 0])).unwrap();
    y.set(1, 8, 0, root);
    land::notify(&mut y.field, 0, FLOOR + 8, 0);
    y.tick(0.05);
    assert_eq!((y.get(0, 8, 0), y.get(0, 1, 0), y.get(1, 8, 0)), (AIR, SAND, AIR));
    // Сквозь текучую воду песок проходит до дна
    y.set(5, 1, 5, WATER_FLOW_1);
    y.set(5, 4, 5, SAND);
    land::notify(&mut y.field, 5, FLOOR + 4, 5);
    y.tick(0.05);
    assert_eq!(y.get(5, 1, 5), SAND);
}

// ---------- вещи погибших

/// Ровный пол: ноги на высоте 5
struct Flat(Flag<u32>);
impl Blocks for Flat {
    fn get(&self, _: i32, y: i32, _: i32) -> Id {
        self.0.set(self.0.get() + 1);
        if y < 5 { STONE } else { AIR }
    }
}

#[test]
fn things_of_the_dead_stay() {
    let (w, mut r) = (Flat(Flag::new(0)), Mulberry32::new(4));
    let (mut drops, mut graves, mut now) = (Drops::default(), Graves::default(), 0.0);
    let planks = |n| Stack::of("planks", n);
    let mut run = |drops: &mut Drops, seconds: u32, near: bool| {
        for _ in 0..seconds * 20 {
            now += 0.05;
            drops.step(&w, now, 0.05, |_| near);
        }
        now
    };
    graves.add(&w, &mut drops, 0.0, "Аня", Point::new(0.5, 5.0, 0.5), &[planks(3)], &mut r);
    drops.spawn(0.0, planks(1), Point::new(0.5, 5.2, 0.5), Point::default(), 0.5);
    let now = run(&mut drops, 320, true);
    assert_eq!(drops.list.len(), 1, "обычная вещь не слилась с вещами погибшего и исчезла");
    assert_eq!((graves.of("Аня").count(), graves.of("Боря").count()), (1, 0));
    w.0.set(0);
    drops.step(&w, now, 0.05, |_| false);
    assert_eq!(w.0.get(), 0, "далёкие улёгшиеся вещи не считаются");
    assert!(graves.add(&w, &mut drops, now, "Аня", Point::default(), &[], &mut r).is_empty() && graves.list.len() == 1);
    for i in 0..=PER_PLAYER {
        let at = Point::new(i as f64 * 5.0, 5.0, 9.0);
        graves.add(&w, &mut drops, now, "Аня", at, &[planks(1)], &mut r);
    }
    assert_eq!(graves.of("Аня").count(), PER_PLAYER);
}

#[test]
fn a_mark_follows_the_things() {
    let (w, mut r) = (Flat(Flag::new(0)), Mulberry32::new(4));
    let (mut drops, mut graves) = (Drops::default(), Graves::default());
    let stacks = [Stack::of("planks", 3), Stack::of("stick", 2)];
    let made = graves.add(&w, &mut drops, 0.0, "Аня", Point::new(0.5, 30.0, 0.5), &stacks, &mut r);
    for i in 1..=120 {
        drops.step(&w, f64::from(i) * 0.05, 0.05, |_| true);
    }
    graves.refresh(&drops, [1]);
    assert!(graves.view(&drops, "Аня")[0].1.y < 6.0);
    drops.list.remove(&made[0]);
    graves.refresh(&drops, [1]);
    assert_eq!(graves.list.len(), 1, "часть вещей ещё лежит");
    drops.list.remove(&made[1]);
    graves.refresh(&drops, [1]);
    assert!(graves.list.is_empty());
    assert_eq!(graves.news.first().unwrap(), &("Аня".to_owned(), Some(1)));
    assert_eq!(graves.news.last().unwrap(), &("Аня".to_owned(), None));
    // Упал в пустоту — вещи на поверхности
    graves.add(&w, &mut drops, 0.0, "Аня", Point::new(0.5, -21.0, 0.5), &stacks, &mut r);
    assert_eq!(graves.view(&drops, "Аня")[0].1.y, 5.0);
}

// ---------- враги

const FEET: f64 = FLOOR as f64 + 1.0;
fn p(x: f64, z: f64) -> Player {
    Player { id: 1, at: Point::new(x + 0.5, FEET, z + 0.5), yaw: 0.0, sneak: false, crouch: false, sight: 1.0 }
}

struct Stage {
    w: WorldStore,
    e: Enemies,
    flock: Flock,
    fires: Vec<Point>,
    random: Mulberry32,
    hits: Vec<f64>,
    drops: usize,
}
impl Stage {
    fn new(name: &str) -> Self {
        let w = sky_world(name, 22);
        let e = Enemies::new(w.difficulty);
        let (flock, random) = (Flock::new(1), Mulberry32::new(334));
        Self { w, e, flock, fires: Vec::new(), random, hits: Vec::new(), drops: 0 }
    }
    fn block(&mut self, x: i32, up: i32, z: i32, id: Id) {
        assert!(self.w.set(x, FLOOR + 1 + up, z, id));
    }
    fn with<T>(&mut self, f: impl FnOnce(&mut Enemies, &mut Scene<'_>) -> T) -> T {
        let mut events = Vec::new();
        let mut s = Scene {
            world: &self.w,
            flock: &mut self.flock,
            fires: &self.fires,
            spawns: &[],
            random: &mut self.random,
            events: &mut events,
            clock: 0.0,
        };
        let out = f(&mut self.e, &mut s);
        for e in events {
            match e {
                Event::Hurt { damage, .. } => self.hits.push(damage),
                Event::Drop { .. } => self.drops += 1,
                _ => {}
            }
        }
        out
    }
    fn add(&mut self, kind: Kind, x: f64, z: f64) -> i32 {
        let i = self.with(|e, s| e.add(s, kind, p(x, z).at, true)).expect("есть место");
        self.e.list[i].id
    }
    fn run(&mut self, player: Player, steps: u32) {
        for _ in 0..steps {
            self.with(|e, s| e.step(s, 0.1, &[player], false));
        }
    }
    fn hit(&mut self, id: i32, damage: f64, from: Player) -> bool {
        self.with(|e, s| e.hit(s, id, damage, &from))
    }
    fn get(&self, id: i32) -> &Enemy {
        self.e.get(id).unwrap()
    }
}
const KINDS: [Kind; 4] = [Kind::Dusk, Kind::Rustle, Kind::Crag, Kind::Skeleton];

#[test]
fn an_attack_is_seen_before_it_hurts() {
    for kind in KINDS {
        let mut t = Stage::new(&format!("rules-attack-{}", kind.key()));
        let id = t.add(kind, 0.0, 0.0);
        if kind == Kind::Skeleton {
            t.e.list[0].yaw = FRAC_PI_2; // груда лежит лицом к игроку
        }
        let mut states = Vec::new();
        for _ in 0..75 {
            t.run(p(6.0, 0.0), 1);
            states.push(t.get(id).state);
            if !t.hits.is_empty() {
                break;
            }
        }
        assert_eq!(t.hits, [t.get(id).species.damage], "{}", kind.key());
        for s in [State::Alert, State::Chase, State::PrepareAttack, State::Attack] {
            assert!(states.contains(&s), "{}: не было {s:?}", kind.key());
        }
        t.run(p(6.0, 0.0), 5);
        assert_eq!((t.get(id).state, t.hits.len()), (State::Recovery, 1));
    }
}

#[test]
fn a_blow_can_be_dodged_and_a_wall_hides() {
    let mut t = Stage::new("rules-dodge");
    let id = t.add(Kind::Dusk, 0.0, 0.0);
    let mut s = p(1.0, 0.0);
    t.run(s, 6);
    assert_eq!(t.get(id).state, State::PrepareAttack);
    s.at.x = 6.0;
    t.run(s, 9);
    assert!(t.hits.is_empty());
    for z in -22..=22 {
        for up in 0..4 {
            t.block(3, up, z, STONE);
        }
    }
    assert!(!visible(&t.w, t.get(id).at(), s.at, 1.0, 1.0));
    t.run(s, 15);
    assert_eq!(t.get(id).state, State::Search);
    t.run(s, 80);
    assert_eq!(t.get(id).target, 0, "потерял");
    t.e.noise(false, s.at, 20.0);
    assert!(t.get(id).state == State::Investigate && t.hits.is_empty(), "услышал за стеной");
}

#[test]
fn paths_go_around_walls_and_over_steps() {
    let mut t = Stage::new("rules-paths");
    let (dusk, rustle) = (Kind::Dusk.species(false), Kind::Rustle.species(false));
    for z in -2..=2 {
        for up in 0..3 {
            t.block(3, up, z, STONE);
        }
    }
    for kind in [Kind::Dusk, Kind::Rustle, Kind::Crag] {
        let (c, mut from) = (kind.species(false), p(0.0, 0.0).at);
        let r = path(&t.w, c, from, p(7.0, 0.0).at);
        assert!(r.reached && r.points.len() <= 5, "{}: {}", kind.key(), r.points.len());
        assert!(r.points.iter().any(|q| q.z != 0.5));
        for q in r.points {
            assert!(clear(&t.w, c, from, q), "{} задевает стену", kind.key());
            from = q;
        }
    }
    t.block(-10, 1, 0, STONE); // низкий потолок
    let at = p(-10.0, 0.0).at;
    assert!(stand(&t.w, rustle, at.x, at.y, at.z) && !stand(&t.w, dusk, at.x, at.y, at.z));
}

#[test]
fn a_ledge_is_climbed_even_by_the_wide_one() {
    for kind in [Kind::Dusk, Kind::Crag] {
        let mut t = Stage::new(&format!("rules-ledge-{}", kind.key()));
        let id = t.add(kind, 0.0, 0.0);
        for x in 4..=12 {
            for z in -6..=6 {
                t.block(x, 0, z, STONE);
            }
        }
        let mut s = p(8.0, 0.0);
        s.at.y += 1.0;
        t.run(s, 60);
        assert_eq!(t.get(id).at().y, FEET + 1.0, "{}", kind.key());
    }
}

#[test]
fn light_and_water() {
    let mut t = Stage::new("rules-light");
    let q = p(0.0, 0.0).at;
    assert!(!lit(&t.w, q, 3.0, &[]) && lit(&t.w, q, 14.0, &[]));
    t.block(6, 0, 0, id("torch"));
    assert!(lit(&t.w, q, 3.0, &[]), "факел");
    t.block(6, 0, 0, CAMPFIRE_LIT);
    t.block(3, 0, 0, STONE);
    assert!(!lit(&t.w, q, 3.0, &[p(6.0, 0.0).at]), "костёр за стеной не светит");
    let id = t.add(Kind::Dusk, -5.0, 0.0);
    t.w.time = 150.0;
    t.run(p(8.0, 8.0), 1);
    assert!(t.get(id).fire && t.get(id).hp == 18.0, "горит на солнце");
    let at = t.get(id).at();
    t.block(at.x.floor() as i32, 0, at.z.floor() as i32, WATER);
    t.run(p(8.0, 8.0), 1);
    assert!(!t.get(id).fire, "вода тушит");
}

#[test]
fn creative_peace_and_single_loot() {
    let mut t = Stage::new("rules-peace");
    let id = t.add(Kind::Crag, 0.0, 0.0);
    // В творчестве игроков врагам не показывают
    for _ in 0..50 {
        t.with(|e, s| e.step(s, 0.1, &[], false));
    }
    assert!(t.hits.is_empty());
    let s = p(1.0, 0.0);
    assert!(t.hit(id, 2.0, s) && !t.hit(id, 50.0, s), "сразу после удара не ранить");
    t.run(s, 6);
    assert!(t.hit(id, 50.0, s));
    t.run(s, 15);
    assert!(!t.hit(id, 50.0, s) && t.drops == 1 && t.e.list.is_empty());
    t.e.set_level(&mut t.w, Difficulty::Peaceful);
    assert!(t.with(|e, s| e.add(s, Kind::Dusk, p(0.0, 0.0).at, true)).is_none());
}

#[test]
fn straight_walk_is_smooth() {
    let mut t = Stage::new("rules-straight");
    let id = t.add(Kind::Dusk, -6.0, -4.0);
    let (s, start, c) = (p(6.0, 3.0), t.get(id).at(), t.get(id).species);
    let len = start.flat(s.at);
    let (mut speed, mut yaw) = (0.0, t.get(id).yaw);
    for _ in 0..28 {
        let old = t.get(id).at();
        t.run(s, 1);
        let m = t.get(id);
        let v = m.at().flat(old) / 0.1;
        assert!(v - speed <= c.accel * 0.1 + 0.01, "разгон {v}");
        let turn = (m.yaw - yaw).sin().atan2((m.yaw - yaw).cos());
        assert!(turn.abs() <= c.turn * 0.1 + 0.01, "поворот {turn}");
        (speed, yaw) = (v, m.yaw);
        let off = (s.at.z - start.z) * (m.at().x - start.x) - (s.at.x - start.x) * (m.at().z - start.z);
        assert!(off.abs() / len < 0.05, "в стороне от прямой на {off}");
    }
    assert!(t.get(id).at().distance(s.at) < 6.0);
}

#[test]
fn hits_keep_coming_but_can_be_outrun() {
    for (kind, least) in [(Kind::Dusk, 15), (Kind::Rustle, 13), (Kind::Crag, 9)] {
        let mut t = Stage::new(&format!("rules-often-{}", kind.key()));
        t.add(kind, 0.0, 0.0);
        t.run(p(5.0, 0.0), 200);
        assert!(t.hits.len() >= least, "{}: {}", kind.key(), t.hits.len());
        // Частыми ударами врага не удержать
        let mut t = Stage::new(&format!("rules-hold-{}", kind.key()));
        let (id, s) = (t.add(kind, 0.0, 0.0), p(1.0, 0.0));
        t.e.list[0].hp = 1e6;
        for i in 0..200 {
            if i % 5 == 4 && t.get(id).at().distance(s.at) < 4.5 {
                t.hit(id, 1.0, s);
            }
            t.run(s, 1);
        }
        assert!(t.hits.len() >= 5, "{} под ударами: {}", kind.key(), t.hits.len());
    }
    for kind in [Kind::Dusk, Kind::Crag] {
        let mut t = Stage::new(&format!("rules-outrun-{}", kind.key()));
        let (id, mut s) = (t.add(kind, 0.0, 0.0), p(4.0, 0.0));
        for _ in 0..80 {
            if t.get(id).state == State::PrepareAttack {
                break;
            }
            t.run(s, 1);
        }
        assert_eq!(t.get(id).state, State::PrepareAttack);
        for _ in 0..12 {
            s.at.x += 0.56;
            t.run(s, 1);
        }
        assert!(t.hits.is_empty(), "{}: отбежал сразу", kind.key());
    }
}

#[test]
fn a_pack_surrounds_and_calls_for_help() {
    let mut t = Stage::new("rules-pack");
    let s = p(5.0, 0.0);
    let pack = [-2.0, 0.0, 2.0].map(|z| t.add(Kind::Dusk, -4.0, z));
    let far = t.add(Kind::Dusk, -15.0, 0.0);
    t.run(s, 1);
    assert!(pack.iter().all(|&id| t.get(id).target == 1) && t.get(far).state == State::Investigate);
    t.run(s, 80);
    let mut a = pack.map(|id| (t.get(id).at().z - s.at.z).atan2(t.get(id).at().x - s.at.x));
    a.sort_by(f64::total_cmp);
    let gap = (a[1] - a[0]).max(a[2] - a[1]).max(a[0] + PI * 2.0 - a[2]);
    assert!(gap < PI * 1.45, "все с одной стороны: {a:?}");
}

#[test]
fn the_unreachable_is_left_alone() {
    let mut t = Stage::new("rules-pillar");
    let id = t.add(Kind::Dusk, -4.0, 0.0);
    for up in 0..4 {
        t.block(0, up, 0, STONE);
    }
    let mut s = p(0.0, 0.0);
    s.at.y += 4.0;
    t.run(s, 60);
    let mut sum = 0.0;
    for _ in 0..40 {
        t.run(s, 1);
        sum += t.get(id).at().flat(s.at);
    }
    assert!(sum / 40.0 > 2.0 && t.hits.is_empty(), "топчется под столбом: {}", sum / 40.0);
}

#[test]
fn nobody_climbs_into_the_player() {
    for kind in KINDS {
        let mut t = Stage::new(&format!("rules-close-{}", kind.key()));
        for z in [-2.0, 0.0, 2.0] {
            t.add(kind, 0.0, z);
        }
        let s = p(4.0, 0.0);
        t.run(s, 40);
        let mut close = 0;
        for _ in 0..100 {
            t.run(s, 1);
            let near = |m: &&Enemy| {
                // Шорох после прыжка приземляется вплотную и сразу отскакивает
                let leaping = m.species.leap.is_some() && matches!(m.state, State::Attack | State::Recovery);
                !leaping && m.at().flat(s.at) < m.species.r + 0.45
            };
            close += t.e.list.iter().filter(near).count();
        }
        assert!(close < 30, "{}: вплотную {close} из 300", kind.key());
    }
}

#[test]
fn a_cloak_and_crouching_hide() {
    for (kind, sight, sneak, x, seen) in [
        (Kind::Dusk, 1.0, false, 14.0, true),
        (Kind::Dusk, 0.5, false, 14.0, false),
        (Kind::Dusk, 0.5, false, 7.0, true),
        (Kind::Rustle, 1.0, true, 15.0, false),
        (Kind::Skeleton, 1.0, false, 10.0, true),
        (Kind::Skeleton, 0.5, false, 10.0, false),
        (Kind::Skeleton, 0.5, false, 5.0, true),
        (Kind::Skeleton, 0.5, true, 5.0, false),
    ] {
        let mut t = Stage::new(&format!("rules-hide-{}-{sight}-{sneak}-{x}", kind.key()));
        let id = t.add(kind, 0.0, 0.0);
        t.e.list[0].yaw = FRAC_PI_2;
        t.run(Player { sight, sneak, ..p(x, 0.0) }, 2);
        let m = t.get(id);
        let noticed = if kind == Kind::Skeleton { m.state != State::Bones } else { m.target == 1 };
        assert_eq!(noticed, seen, "{} за {x} блоков, плащ {sight}, крадётся {sneak}: {:?}", kind.key(), m.state);
    }
}

/// Враг и игроки: шаг, приём, кому досталось
struct Duel {
    t: Stage,
    id: i32,
    who: Vec<Player>,
    hurt: Vec<(i32, f64)>,
}

impl Duel {
    /// До замаха
    fn new(name: &str, who: &[Player]) -> Self {
        Self::with(Kind::Crag, name, who)
    }
    fn with(kind: Kind, name: &str, who: &[Player]) -> Self {
        let mut t = Stage::new(name);
        let id = t.add(kind, 0.0, 0.0);
        let mut d = Self { t, id, who: who.to_vec(), hurt: Vec::new() };
        if !who.is_empty() {
            d.until(State::PrepareAttack);
        }
        d
    }
    fn step(&mut self, dt: f64) {
        let Stage { w, e, flock, fires, random, .. } = &mut self.t;
        let mut events = Vec::new();
        let mut s = Scene { world: w, flock, fires, spawns: &[], random, events: &mut events, clock: 0.0 };
        e.step(&mut s, dt, &self.who, false);
        for e in events {
            if let Event::Hurt { player, damage, .. } = e {
                self.hurt.push((player, damage));
            }
        }
    }
    fn until(&mut self, state: State) {
        for _ in 0..100 {
            if self.me().state == state {
                return;
            }
            self.step(0.05);
        }
        panic!("не дождались {state:?}, а только {:?}", self.me().state);
    }
    fn me(&self) -> &Enemy {
        self.t.get(self.id)
    }
}

/// Вблизи взмах сменяется ударом по земле, а от волны можно подпрыгнуть
#[test]
fn crag_alternates_its_blows() {
    let mut d = Duel::new("crag-turns", &[p(2.0, 0.0)]);
    assert_eq!(d.me().blow, Some(Blow::Sweep));
    d.until(State::Recovery);
    assert_eq!(d.hurt, [(1, Blow::Sweep.rules().damage)]);
    d.until(State::PrepareAttack);
    assert_eq!(d.me().blow, Some(Blow::Slam));
    d.until(State::Attack);
    d.who[0].at.y += 0.9;
    d.until(State::Recovery);
    assert_eq!(d.hurt.len(), 1);
}

/// Медведь сперва ревёт на месте, потом бьёт то лапой, то пастью; от каждого удара можно отойти. Шкура с него одна
#[test]
fn bear_roars_then_takes_turns() {
    let mut d = Duel::with(Kind::Bear, "bear-turns", &[]);
    let roar = d.me().species.alert.unwrap();
    d.who = vec![p(1.6, 0.0)];
    let from = d.me().at();
    d.until(State::Alert);
    let mut seconds = 0.0;
    while d.me().state == State::Alert {
        d.step(0.05);
        seconds += 0.05;
    }
    assert!((seconds - roar).abs() < 0.11, "ревел {seconds}");
    assert!(d.me().at().distance(from) < 0.3, "пока ревёт, не идёт");
    let mut hurt = 0.0;
    for blow in [Blow::Swipe, Blow::Bite, Blow::Swipe] {
        d.until(State::PrepareAttack);
        assert_eq!(d.me().blow, Some(blow));
        d.until(State::Recovery);
        hurt += blow.rules().damage;
        assert_eq!(d.hurt.iter().map(|h| h.1).sum::<f64>(), hurt, "{blow:?}");
    }
    d.until(State::PrepareAttack);
    d.who[0].at.x += 2.5;
    d.until(State::Recovery);
    assert_eq!(d.hurt.len(), 3, "отошёл от укуса");
    let hides = Kind::Bear.species(false).loot.iter().find(|l| l.0 == "bear_hide");
    assert_eq!(hides, Some(&("bear_hide", 1.0, 1)));
}

/// Взмах не достаёт за спиной и сквозь стену
#[test]
fn crag_sweep_misses_behind_and_through_walls() {
    for wall in [true, false] {
        let mut d = Duel::new(&format!("crag-sweep-{wall}"), &[p(2.0, 0.0)]);
        d.until(State::Attack);
        if wall {
            (0..3).for_each(|up| d.t.block(1, up, 0, STONE));
        } else {
            d.who[0].at.x -= 4.0;
        }
        d.until(State::Recovery);
        assert!(d.hurt.is_empty(), "стена {wall}: {:?}", d.hurt);
    }
}

/// Против двоих — волна по полу; стена и яма от неё спасают. Приём виден игрокам
#[test]
fn crag_slam_runs_along_the_floor() {
    for obstacle in ["wall", "hole", "open"] {
        let mut d = Duel::new(&format!("crag-slam-{obstacle}"), &[p(2.0, 0.0), Player { id: 2, ..p(-2.0, 0.0) }]);
        assert_eq!(d.me().blow, Some(Blow::Slam));
        let seen = d.t.e.view(&d.t.w, d.who[0].at, false);
        let mut packet = FromServer::Enemies(seen).to_json();
        packet["moves"].as_array_mut().unwrap().extend([json!([d.id, "unknown"]), json!([2, null])]);
        let Some(FromServer::Enemies(seen)) = FromServer::parse(&packet) else { panic!("пакет") };
        assert_eq!(seen.list[0].blow, Some(Blow::Slam));
        match obstacle {
            "wall" => d.t.block(-1, 0, 0, STONE),
            "hole" => d.t.block(-1, -1, 0, AIR),
            _ => {}
        }
        d.until(State::Recovery);
        let damage = Blow::Slam.rules().damage;
        let all = [(1, damage), (2, damage)];
        assert_eq!(d.hurt, all[..if obstacle == "open" { 2 } else { 1 }], "{obstacle}");
    }
}

/// Таран идёт по прямой и бьёт один раз даже при редких шагах; стена и обрыв его останавливают
#[test]
fn crag_rush_goes_straight() {
    for scene in ["hit", "dodge", "wall", "drop"] {
        let mut d = Duel::new(&format!("crag-rush-{scene}"), &[p(5.0, 0.0)]);
        assert_eq!(d.me().blow, Some(Blow::Rush));
        while d.me().age < 0.55 {
            d.step(0.05);
        }
        match scene {
            "dodge" => d.who[0].at.z += 3.0,
            "wall" => d.t.block(3, 0, 0, STONE),
            "drop" => d.t.block(3, -1, 0, AIR),
            _ => {}
        }
        d.until(State::Attack);
        for _ in 0..4 {
            if d.me().state == State::Attack {
                d.step(0.25);
            }
        }
        let m = d.me();
        assert_eq!(m.state, State::Recovery, "{scene}");
        let hurt: &[_] = if scene == "hit" { &[(1, Blow::Rush.rules().damage)] } else { &[] };
        assert_eq!(d.hurt, hurt, "{scene}");
        let far = m.at().x - p(0.0, 0.0).at.x;
        match scene {
            "dodge" => assert!(far > 4.4 && (m.at().z - p(0.0, 0.0).at.z).abs() < 0.01, "{far}"),
            "wall" | "drop" => assert!(far < 2.5, "{scene}: {far}"),
            _ => {}
        }
    }
}
