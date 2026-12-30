//! Корова на сервере: дела идут чередом, клипы не начинаются заново каждый шаг, копыта не скользят.

use dreamland_core::blocks::shapes::Blocks;
use dreamland_core::blocks::{AIR, GRASS, Id};
use dreamland_core::items::Item;
use dreamland_core::math::{Mulberry32, hypot2};
use dreamland_core::mobs::cow::{CowAnimation as A, GAIT};
use dreamland_core::mobs::sheep::{Pack, State, Watcher};
use dreamland_server::sheep::{Animal, Flock};

/// Луг: трава до самого края, а за x = 6 — ступенька в блок
struct Meadow {
    step: bool,
}

impl Blocks for Meadow {
    fn get(&self, x: i32, y: i32, _: i32) -> Id {
        let top = if self.step && x >= 6 { 11 } else { 10 };
        if y < top { GRASS } else { AIR }
    }
}

const NOON: f64 = 0.25;
const MIDNIGHT: f64 = 0.75;
/// Как часто думает стадо на сервере
const TICK: f64 = 0.1;

struct Scene {
    w: Meadow,
    flock: Flock,
    random: Mulberry32,
    clock: f64,
    phase: f64,
    players: Vec<Watcher>,
    /// Клипы первой коровы по порядку: что и когда началось
    seen: Vec<(A, f64)>,
}

fn anim(a: &Animal) -> (A, f64) {
    let c = a.body.cow.as_ref().unwrap();
    (c.anim, c.start)
}

impl Scene {
    fn new(cows: usize, seed: u32) -> Self {
        let w = Meadow { step: false };
        let mut flock = Flock::new(seed as i32);
        let herd = flock.spawn_herd(&w, 0.5, 0.5, cows);
        assert_eq!(herd.len(), cows);
        flock.list.iter_mut().for_each(|a| a.body.kind = 1);
        let far = Watcher { id: 9, x: 30.0, y: 10.0, z: 0.0, sneak: true, ..Watcher::default() };
        Self { w, flock, random: Mulberry32::new(seed), clock: 50.0, phase: NOON, players: vec![far], seen: Vec::new() }
    }

    fn step(&mut self) {
        self.clock += TICK;
        self.flock.step(&self.w, TICK, &self.players, self.phase, self.clock, &mut self.random);
        if let Some(a) = self.flock.list.first() {
            let now = anim(a);
            if self.seen.last() != Some(&now) {
                self.seen.push(now);
            }
        }
    }

    fn run(&mut self, seconds: f64) {
        (0..(seconds / TICK).round() as i32).for_each(|_| self.step());
    }

    fn cow(&self) -> &Animal {
        &self.flock.list[0]
    }

    /// Подряд идущие клипы, без повторов одного и того же
    fn clips(&self) -> Vec<A> {
        self.seen.iter().map(|s| s.0).collect()
    }

    /// Встречается ли такая цепочка подряд
    fn has(&self, chain: &[A]) -> bool {
        self.clips().windows(chain.len()).any(|w| w == chain)
    }
}

#[test]
fn cow_lives_a_day_without_restarting_clips() {
    let mut met = std::collections::HashSet::new();
    let mut chains = [false; 4];
    for seed in 1..=12 {
        let mut s = Scene::new(1, seed);
        s.run(240.0);
        for w in s.seen.windows(2) {
            let ((a, t), (b, next)) = (w[0], w[1]);
            // Цикл заново не начинается, разовый клип доигрывает до конца
            assert!(a != b || !a.looped(), "{a:?} начался заново: {t} → {next}");
            assert!(a.looped() || next >= t + a.duration() - 1e-9, "{a:?} оборван: {t} → {next}, дальше {b:?}");
        }
        met.extend(s.clips());
        chains[0] |= s.has(&[A::Idle, A::Walk, A::Idle]);
        chains[1] |= s.has(&[A::Idle, A::EatStart, A::EatLoop, A::EatEnd, A::Idle]);
        chains[2] |= s.has(&[A::Idle, A::LieDown, A::Sleep, A::WakeUp, A::Idle]);
        chains[3] |= s.has(&[A::Idle, A::IdleLookAround]);
        // Где еда или сон — туда только через свой клип
        for w in s.clips().windows(2) {
            assert!(w[1] != A::EatLoop || w[0] == A::EatStart, "{w:?}");
            assert!(w[1] != A::Sleep || w[0] == A::LieDown, "{w:?}");
            assert!(w[0] != A::EatLoop || w[1] == A::EatEnd, "{w:?}");
            assert!(w[0] != A::Sleep || w[1] == A::WakeUp, "{w:?}");
        }
    }
    assert_eq!(chains, [true; 4], "ходит, ест, спит, осматривается");
    for a in [A::Chew, A::Moo, A::LickNose, A::ShakeBody, A::TailSwish] {
        assert!(met.contains(&a), "за сорок минут ни разу: {a:?}");
    }
}

#[test]
fn cow_hooves_do_not_slide() {
    let mut s = Scene::new(1, 5);
    let mut was = s.cow().body.pos();
    let (mut still, mut steps) = (0, 0);
    for _ in 0..3000 {
        s.step();
        let b = &s.cow().body;
        let (gone, now) = (hypot2(b.x - was.x, b.z - was.z), anim(s.cow()).0);
        let full = match now {
            A::Walk => GAIT.walk * TICK,
            A::Run => GAIT.run * TICK,
            A::Jump => continue,
            _ => 0.0,
        };
        // Последний шаг бывает короче: корова дошла
        assert!(gone <= full + 1e-9, "{now:?}: прошла {gone}, а копыта — {full}");
        steps += i32::from(full > 0.0);
        still += i32::from(full > 0.0 && gone < full * 0.99);
        was = b.pos();
    }
    assert!(steps > 100 && still * 20 < steps, "шагов {steps}, на месте {still}");
}

#[test]
fn a_hit_cow_freezes_then_runs_then_walks() {
    let mut s = Scene::new(3, 7);
    s.run(5.0);
    let id = s.cow().id();
    let at = s.cow().body.pos();
    s.seen.clear();
    s.flock.hit(id, 1.0, at.x + 1.0, at.z, s.clock);
    s.run(8.0);
    assert!(s.has(&[A::Hurt, A::Scared, A::Run, A::Walk]), "{:?}", s.clips());
    assert!(hypot2(s.cow().body.x - at.x, s.cow().body.z - at.z) > 5.0);
    // Соседи испугались тоже, но их никто не бил
    assert!(s.flock.list[1..].iter().all(|a| a.body.hp == 8.0));
    // Второй удар на бегу: замирать некогда
    let mut s = Scene::new(1, 7);
    s.run(3.0);
    s.flock.hit(1, 1.0, 9.0, 0.0, s.clock);
    s.run(2.5);
    assert_eq!(anim(s.cow()).0, A::Run);
    s.seen.clear();
    s.flock.hit(1, 1.0, 9.0, 0.0, s.clock);
    s.run(1.5);
    assert_eq!(s.clips(), [A::Hurt, A::Run]);
}

#[test]
fn a_dead_cow_is_gone_from_the_herd_for_good() {
    for doing in ["walk", "eat", "sleep", "flee", "alert", "Jump"] {
        let mut s = Scene::new(1, 3);
        s.run(1.0);
        s.flock.set_state(1, doing, None, &mut s.random);
        s.run(1.4);
        let (dead, _) = s.flock.hit(1, 100.0, 0.0, 0.0, s.clock).unwrap();
        assert!(dead && s.flock.list.is_empty(), "{doing}");
        s.run(2.0);
        assert!(s.flock.changed(0.0).is_empty(), "{doing}: погибшая ожила");
    }
}

#[test]
fn cows_notice_and_fear_players() {
    let mut s = Scene::new(2, 4);
    s.run(6.0);
    let at = s.cow().body.pos();
    let mut p = Watcher { id: 1, x: at.x + 5.0, y: 10.0, z: at.z, sneak: true, ..Watcher::default() };
    s.players = vec![p];
    s.run(12.0);
    let curious = s.seen.iter().filter(|c| c.0 == A::Curious).count();
    assert!((1..=2).contains(&curious), "разглядывает, но не без конца: {curious}");
    // Подбежал — замерла и бежит, соседка с ней
    let at = s.cow().body.pos();
    (p.x, p.z, p.sneak) = (at.x + 2.0, at.z, false);
    s.players = vec![p];
    s.seen.clear();
    s.run(3.0);
    assert!(s.has(&[A::Scared, A::Run]), "{:?}", s.clips());
    assert_eq!(s.flock.list[1].body.state, State::Flee);
}

#[test]
fn cows_follow_food_and_lick_when_fed() {
    let mut s = Scene::new(1, 8);
    s.run(2.0);
    s.flock.set_state(1, "eat", None, &mut s.random);
    s.run(1.5);
    let lead = dreamland_core::mobs::sheep::Lead { x: 8.5, z: 0.5, player: 1, sheep: None };
    s.players[0].feed = Item::find("wheat");
    s.seen.clear();
    for _ in 0..160 {
        s.flock.list[0].body.lead = Some(lead);
        s.step();
    }
    // Дощипала круг, подняла голову — и пошла: издали трусцой, вблизи шагом
    let clips: Vec<A> = s.clips().into_iter().filter(|a| *a != A::Idle).collect();
    assert_eq!(clips, [A::EatLoop, A::EatEnd, A::Run, A::Walk]);
    assert_eq!(anim(s.cow()).0, A::Idle);
    let far = hypot2(s.cow().body.x - 8.5, s.cow().body.z - 0.5);
    assert!((1.2..2.4).contains(&far), "остановилась в {far}");
    s.flock.list[0].body.lead = None;
    s.seen.clear();
    assert!(s.flock.set_state(1, "joy_hop", None, &mut s.random));
    s.run(1.5);
    assert_eq!(s.clips()[..2], [A::LickNose, A::Idle]);
}

#[test]
fn cow_jumps_a_step_once() {
    let mut s = Scene::new(1, 2);
    s.w.step = true;
    s.run(1.0);
    let lead = dreamland_core::mobs::sheep::Lead { x: 11.5, z: 0.5, player: 1, sheep: None };
    s.seen.clear();
    let (mut high, mut before) = (0.0_f64, 10.0_f64);
    for _ in 0..140 {
        s.flock.list[0].body.lead = Some(lead);
        s.step();
        let y = s.cow().body.y;
        assert!(y >= before - 1e-9, "высота только растёт: дугу рисует клип");
        (high, before) = (high.max(y), y);
        // В блоке не застревает
        assert_eq!(s.w.at(s.cow().body.x, y + 0.01, s.cow().body.z), AIR);
    }
    assert_eq!(high, 11.0);
    assert_eq!(s.clips().iter().filter(|a| **a == A::Jump).count(), 1, "{:?}", s.clips());
}

#[test]
fn cows_sleep_at_night_apart_and_wake_at_dawn() {
    let mut s = Scene::new(4, 6);
    s.phase = 0.47;
    s.run(40.0);
    s.phase = MIDNIGHT;
    s.run(40.0);
    assert!(s.flock.list.iter().all(|a| anim(a).0 == A::Sleep), "{:?}", s.flock.list.iter().map(anim).collect::<Vec<_>>());
    for (i, a) in s.flock.list.iter().enumerate() {
        for b in &s.flock.list[i + 1..] {
            assert!(a.body.pos().flat(b.body.pos()) > 1.2, "спят друг на друге");
        }
    }
    // Мир сохранили и открыли снова: спит дальше
    let saved = s.flock.save();
    s.flock = Flock::new(6);
    s.flock.load(&saved);
    s.run(1.0);
    assert!(s.flock.list.iter().all(|a| anim(a).0 == A::Sleep));
    s.phase = NOON;
    s.seen.clear();
    s.run(10.0);
    assert!(s.has(&[A::WakeUp, A::Idle]) && s.flock.list.iter().all(|a| a.body.state != State::Sleep));
}

/// Всё, что видят игроки, помещается в прежнее сообщение
#[test]
fn cow_clip_travels_in_the_old_message() {
    let mut s = Scene::new(2, 9);
    s.run(3.0);
    for name in A::ALL.iter().filter(|a| **a != A::Death).map(|a| a.name()) {
        assert!(s.flock.set_state(1, name, None, &mut s.random), "{name}");
        let pack: Pack = s.cow().pack(0.0);
        let flags = pack[13] as i32;
        let (clip, _) = anim(s.cow());
        assert_eq!((flags >> 16) & 31, clip as i32 + 1);
        assert_eq!(clip.name(), name);
        assert_eq!((flags >> 2) & 3, 1);
        assert_eq!((flags >> 8) & 255, s.cow().body.coat);
        let m = dreamland_core::protocol::from_server::FromServer::Sheep(vec![pack]);
        assert!(dreamland_core::protocol::from_server::FromServer::parse(&m.to_json()).is_some(), "{name}");
    }
    assert!(!s.flock.set_state(1, "Death", None, &mut s.random), "смерть — не занятие");
    assert!(!s.flock.set_state(1, "нет такого", None, &mut s.random));
    // Прежние имена состояний у коровы тоже работают
    for name in dreamland_core::mobs::sheep::STATE_NAMES {
        assert!(s.flock.set_state(1, name, Some(&s.players[0]), &mut s.random), "{name}");
        s.run(0.5);
    }
    // Соседка живёт своей жизнью
    assert_ne!(anim(&s.flock.list[0]).1, anim(&s.flock.list[1]).1);
}
