//! Игра целиком, без окна: робот смотрит на экран и щёлкает мышью, мир под ней настоящий.

use std::collections::BTreeMap;
use std::fs;
use std::time::{Duration, Instant};

use dreamland_art::shelf::Cast;
use dreamland_core::blocks::shapes::Blocks;
use dreamland_core::blocks::{AIR, STONE};
use dreamland_core::items::Item;
use dreamland_core::items::inventory::Action;
use dreamland_core::math::Mulberry32;
use dreamland_core::mobs::enemies::{Difficulty, Kind as Foe};
use dreamland_core::protocol::from_client::FromClient;

use super::*;
use crate::link;
use crate::props::Props;

struct Desk {
    shell: Shell,
    from: Instant,
    root: PathBuf,
}

impl Desk {
    fn new(name: &str) -> Self {
        let root = std::env::temp_dir().join(format!("dreamland-shell-{name}-{}", std::process::id()));
        drop(fs::remove_dir_all(&root));
        let mut shell = Shell::new(&root, Some("Робот".into()), || {}, Ipv4Addr::LOCALHOST);
        shell.ui.at_once = true;
        shell.memory.settings.radius = 3;
        Self { shell, from: Instant::now(), root }
    }

    fn frame(&mut self) -> Vec<Ask> {
        std::thread::sleep(Duration::from_millis(6));
        self.shell.frame(self.from.elapsed().as_secs_f64(), (1280, 720), 1.0)
    }

    fn wait(&mut self, secs: f64) {
        let end = Instant::now() + Duration::from_secs_f64(secs);
        while Instant::now() < end {
            self.frame();
        }
    }

    fn until(&mut self, what: &str, done: impl Fn(&Shell) -> bool) {
        let end = Instant::now() + Duration::from_secs(40);
        while !done(&self.shell) {
            assert!(Instant::now() < end, "не дождались: {what}");
            self.frame();
        }
    }

    fn said(&mut self) -> Vec<(String, [f32; 4])> {
        self.shell.ui.said = Some(Vec::new());
        self.frame();
        self.shell.ui.said.take().unwrap()
    }

    fn sees(&mut self, text: &str) -> bool {
        self.said().iter().any(|s| s.0.contains(text))
    }

    fn mouse(&mut self, n: usize) {
        let press = Press { code: ["Mouse0", "Mouse1", "Mouse2"][n], ..Press::default() };
        self.shell.button(n, true, press);
        self.frame();
        self.shell.button(n, false, press);
        self.frame();
    }

    fn click(&mut self, text: &str) {
        let said = self.said();
        let [x, y, w, h] = said.iter().rfind(|s| s.0 == text).unwrap_or_else(|| panic!("нет «{text}»: {said:?}")).1;
        self.shell.moved(x + w / 2.0, y + h / 2.0);
        self.frame();
        self.mouse(0);
        self.wait(0.2);
    }

    fn key(&mut self, code: &str) {
        self.shell.key(Press { code, ..Press::default() }, false, None);
        self.frame();
        self.shell.release(Press { code, ..Press::default() });
        self.wait(0.2);
    }

    fn session(&self) -> &Session {
        self.shell.session.as_ref().expect("мир закрыт")
    }

    /// Сколько прошло времени в мире, пока здесь прошло столько
    fn passed(&mut self, secs: f64) -> f64 {
        let was = self.session().time;
        self.wait(secs);
        self.session().time - was
    }
}

/// Мир → пауза → настройки → игра → выход. Мир на паузе стоит, щелчки по меню до него не доходят, экран игры прячется и
/// возвращается, а при выходе у мира появляется картинка
#[test]
fn from_the_world_to_the_list_of_worlds() {
    let mut d = Desk::new("whole");
    let info = worlds::create(&d.root.join("worlds"), "Дом", true, Difficulty::Peaceful, "20").unwrap();
    d.shell.play(&info.id, "Дом", false);
    assert!(!d.shell.at_menu(), "мир загружается — музыке меню пора стихнуть");
    d.until("мир", |s| s.playing() && s.session.as_ref().is_some_and(|s| s.live() && s.world.settled()));
    d.shell.debug = true;
    d.shell.session.as_mut().unwrap().player.pitch = -1.2;
    d.until("видно землю", |s| s.session.as_ref().unwrap().target.is_some());
    assert!(d.shell.grab() && d.sees("FPS"));
    let t = d.session().target.as_ref().unwrap();
    let ground = t.cell();
    let (block, slot) = (d.session().world.get(ground[0], ground[1], ground[2]), d.session().selected);
    assert_ne!(block, AIR);

    // Пауза: курсор свободен, своего у игры на экране нет, время не идёт
    d.key("Escape");
    assert!(d.shell.open && !d.shell.grab() && d.sees("Пауза") && !d.sees("FPS"));
    assert!((d.shell.haze() - 1.0).abs() < f32::EPSILON);
    assert!(d.passed(0.6).abs() < 0.05, "время идёт на паузе");
    // Щелчки обеими кнопками, колесо и клавиши игры — всё это слышит только меню
    d.shell.moved(400.0, 60.0);
    d.mouse(0);
    d.mouse(2);
    d.shell.wheel(-1.0, |code| Press { code, ..Press::default() });
    d.key("Digit5");
    d.click("Настройки");
    assert!(d.shell.open && d.sees("Общая громкость") && d.passed(0.4).abs() < 0.05, "время идёт в настройках");
    d.key("Escape");
    d.click("Продолжить");
    assert!(!d.shell.open && d.shell.grab() && d.sees("FPS"), "экран игры вернулся, каким был");
    assert!(d.passed(0.6) > 0.3);
    assert_eq!(d.session().world.get(ground[0], ground[1], ground[2]), block, "щелчок по меню ударил по блоку");
    assert_eq!(d.session().selected, slot, "ячейка сменилась под меню");

    // Выход: мир ещё цел, пока окно его снимает; снимок не вышел — выходу это не мешает
    let small =
        |d: &Desk| dreamland_art::models::read_png(&fs::read(d.root.join("worlds").join(&info.id).join(worlds::PREVIEW)).ok()?);
    let leave = |d: &mut Desk, shot: Result<Picture, String>| {
        d.key("Escape");
        let said = d.said();
        let [x, y, w, h] = said.iter().rfind(|s| s.0 == "Сохранить и выйти в меню").unwrap().1;
        d.shell.moved(x + w / 2.0, y + h / 2.0);
        d.frame();
        d.shell.button(0, true, Press { code: "Mouse0", ..Press::default() });
        d.frame();
        d.shell.button(0, false, Press { code: "Mouse0", ..Press::default() });
        d.frame();
        assert!(d.shell.wants_picture() && d.shell.session.is_some());
        d.shell.picture(shot);
        assert!(!d.shell.wants_picture());
        d.until("меню", |s| s.at_menu() && s.server.is_none());
        let closing = std::mem::take(&mut d.shell.closing);
        closing.into_iter().for_each(|c| c.join().unwrap());
    };
    let color = |c: [u8; 4]| {
        let mut p = Picture::new(1280, 720);
        p.pixels.as_chunks_mut::<4>().0.fill(c);
        p
    };
    leave(&mut d, Ok(color([200, 40, 10, 255])));
    let p = small(&d).expect("картинки нет");
    assert_eq!(([p.width, p.height], p.at(320, 180)), (preview::SIZE, [200, 40, 10, 255]));
    d.click("Одиночная игра");
    assert!(d.sees("Мои миры") && d.sees("Сегодня"));
    let seen = worlds::info(&d.root.join("worlds"), &info.id).unwrap();
    assert!(seen.preview > 0.0 && seen.last_played > info.last_played);
    // Разделы меню — всё ещё меню: ни песня, ни отсчёт до неё не сбиваются
    d.key("Escape");
    for part in ["Одиночная игра", "Сетевая игра", "Настройки"] {
        d.click(part);
        assert!(d.shell.at_menu() && d.shell.menu.page != Page::Main);
        d.key("Escape");
        assert!(d.shell.at_menu() && d.shell.menu.page == Page::Main);
    }
    d.click("Одиночная игра");

    d.click("Играть");
    d.until("мир снова", |s| s.playing() && s.session.as_ref().is_some_and(|s| s.live() && s.world.settled()));
    leave(&mut d, Err("видеокарта занята".into()));
    assert_eq!(small(&d).expect("прежняя картинка пропала").at(320, 180), [200, 40, 10, 255]);
    d.shell.close();
    drop(fs::remove_dir_all(&d.root));
}

/// Открыть для сети и закрыть, не выходя: место, блок и время в мире те же, а окно с гостями сразу не закрыть
#[test]
fn opens_the_world_and_closes_it_again() {
    let mut d = Desk::new("lan");
    let info = worlds::create(&d.root.join("worlds"), "Дом", true, Difficulty::Peaceful, "20").unwrap();
    d.shell.memory.settings.port = 0; // любой свободный
    d.shell.play(&info.id, "Дом", false);
    // Esc слышно с первого кадра мира, а после «Продолжить» — сразу же, не дожидаясь следующего
    d.until("мир", Shell::playing);
    for paused in [true, false, true, false] {
        d.shell.key(Press { code: "Escape", ..Press::default() }, false, None);
        d.shell.release(Press { code: "Escape", ..Press::default() });
        d.frame();
        assert_eq!(d.session().paused, paused);
    }
    d.until("земля", |s| s.session.as_ref().is_some_and(|s| s.live() && s.world.settled()));
    let at = d.session().player.pos;
    let game = d.shell.games;
    let up = [at.x.floor() as i32, at.y.floor() as i32 + 4, at.z.floor() as i32];
    d.shell.session.as_mut().unwrap().world.set(up[0], up[1], up[2], STONE, false);
    d.key("Escape");
    d.click("Открыть для сети");
    d.until("открылся", |s| s.lan.is_some());
    let port = d.shell.lan.as_ref().unwrap().port;
    assert!(d.sees("Открыт для сети") && d.sees("Управление сервером") && d.passed(0.6) > 0.3);
    assert!(d.shell.may_quit(), "гостей нет — спрашивать не о чем");

    let mut guest = Link::net(Address { host: "127.0.0.1".into(), port, label: "дом".into() }, "Гость", None);
    let mut inside = false;
    let end = Instant::now() + Duration::from_secs(15);
    while !(inside && d.sees("игроков: 2")) {
        assert!(Instant::now() < end, "гость не вошёл");
        inside |= matches!(guest.take(), Some(News::Welcome { .. }));
    }
    assert!(!d.shell.may_quit() && d.sees("Закрыть игру?") && d.sees("Гость"));
    assert!(d.shell.may_quit(), "закрыли второй раз — значит, да");
    d.click("Отмена");
    d.click("Управление сервером");
    d.click("Закрыть доступ");
    d.click("Закрыть");
    let end = Instant::now() + Duration::from_secs(10);
    let why = loop {
        assert!(Instant::now() < end, "гость ничего не узнал");
        d.frame();
        if let Some(News::Status(link::Status::Lost { message, fatal: true })) = guest.take() {
            break message;
        }
    };
    assert_eq!(why, "Хозяин закрыл доступ к миру.");
    assert!(d.shell.lan.is_none() && d.sees("Открыть для сети") && !d.sees("время идёт"));
    assert!(d.passed(0.6).abs() < 0.05, "мир снова ничей больше — пауза его держит");
    let s = d.session();
    assert_eq!((s.player.pos, d.shell.games, s.world.get(up[0], up[1], up[2])), (at, game, STONE), "мир загрузился заново");
    d.shell.close();
    drop(fs::remove_dir_all(&d.root));
}

/// Играет как попало: жмёт что попало рядом с медведями, льдом, лавой и коврами. Ни игра, ни её сервер не должны упасть
fn at_random(seed: u32, secs: f64) {
    const KEYS: [&str; 36] = [
        "KeyW",
        "KeyW",
        "KeyW",
        "KeyA",
        "KeyS",
        "KeyD",
        "Space",
        "Space",
        "ShiftLeft",
        "ShiftLeft",
        "ControlLeft",
        "KeyQ",
        "KeyE",
        "KeyE",
        "Digit1",
        "Digit2",
        "Digit3",
        "Digit4",
        "Digit5",
        "Digit6",
        "Digit7",
        "Digit8",
        "Digit9",
        "F5",
        "Escape",
        "Tab",
        "KeyM",
        "Equal",
        "Minus",
        "F3",
        "F4",
        "F7",
        "F8",
        "F9",
        "KeyT",
        "Enter",
    ];
    const THINGS: [&str; 24] = [
        "poop",
        "poop",
        "poop",
        "bear_rug",
        "bear_rug",
        "lava_bucket",
        "water_bucket",
        "bucket",
        "ice",
        "ice",
        "torch",
        "door",
        "bed",
        "chest",
        "furnace",
        "workbench",
        "campfire",
        "sand",
        "glass",
        "oak_sapling",
        "stone_hoe",
        "egg",
        "bread",
        "bottle",
    ];
    const WORDS: [&str; 16] = [
        "/time night",
        "/time day",
        "/weather rain",
        "/weather storm",
        "/weather clear",
        "/mode survival",
        "/mode creative",
        "/mode creative",
        "/cow 2",
        "/sheep 2",
        "/difficulty hard",
        "/hunger on",
        "/thirst on",
        "/figure",
        "/fly Робот",
        "привет",
    ];
    let mut d = Desk::new(&format!("random-{seed}"));
    let info = worlds::create(&d.root.join("worlds"), "Дом", true, Difficulty::Normal, &seed.to_string()).unwrap();
    d.shell.play(&info.id, "Дом", false);
    d.until("мир", |s| s.playing() && s.session.as_ref().is_some_and(Session::live));
    let mut r = Mulberry32::new(seed);
    let mut pick = |n: usize| r.below(n as i32) as usize;
    let (mut props, mut held) = (Props::new(), Vec::<&'static str>::new());
    let (mut cast, mut hand, mut lines) = (Cast::default(), Cast::default(), Vec::new());
    let end = Instant::now() + Duration::from_secs_f64(secs);
    let (mut n, mut seen) = (0, BTreeMap::<&str, u32>::new());
    while Instant::now() < end {
        n += 1;
        d.frame();
        if d.shell.open {
            // Пауза: назад в игру, по меню не щёлкаем
            d.key("Escape");
            continue;
        }
        let mods = |held: &[&str]| (held.contains(&"ShiftLeft"), held.contains(&"ControlLeft"));
        let press = |code, held: &[&str]| {
            let (shift, ctrl) = mods(held);
            Press { code, shift, ctrl, alt: false }
        };
        match pick(60) {
            0..=9 => {
                let code = KEYS[pick(KEYS.len())];
                if held.contains(&code) {
                    held.retain(|c| *c != code);
                    d.shell.release(press(code, &held));
                } else {
                    d.shell.key(press(code, &held), false, None);
                    held.push(code);
                }
            }
            10..=15 => {
                let (b, code) = [(0, "Mouse0"), (1, "Mouse1"), (2, "Mouse2"), (2, "Mouse2")][pick(4)];
                if held.contains(&code) {
                    held.retain(|c| *c != code);
                    d.shell.button(b, false, press(code, &held));
                } else {
                    d.shell.button(b, true, press(code, &held));
                    held.push(code);
                }
            }
            16..=25 => d.shell.turned((pick(600) as f64 - 300.0) * 2.0, (pick(400) as f64 - 190.0) * 2.0),
            26..=29 => d.shell.moved(pick(1280) as f32, pick(720) as f32),
            30 => d.shell.wheel(if pick(2) == 0 { 1.0 } else { -1.0 }, |code| Press { code, ..Press::default() }),
            31..=33 => {
                let Some(s) = &mut d.shell.session else { break };
                let all = Item::list().count();
                let item = if pick(4) > 0 { Item::of(THINGS[pick(THINGS.len())]) } else { Item::list().nth(pick(all)).unwrap() };
                s.bag_act(Action::CreativeSet(pick(9), item));
            }
            34 if pick(6) == 0 => {
                let Some(s) = &mut d.shell.session else { break };
                s.command(WORDS[pick(WORDS.len())]);
            }
            35 if pick(12) == 0 => {
                let Some(s) = &mut d.shell.session else { break };
                s.send(FromClient::EnemyDebug { open: false, aggressive: Some(true), spawn: Some(Foe::ALL[pick(5)]) });
            }
            _ => {}
        }
        let Some(s) = &mut d.shell.session else { panic!("зерно {seed}: мир закрылся") };
        assert!(s.ended.is_none(), "зерно {seed}, кадр {n}: {:?}", s.ended);
        let p = s.player.pos;
        assert!(p.x.is_finite() && p.y.is_finite() && p.z.is_finite() && s.player.vel.y.is_finite(), "{p:?}");
        assert!(s.inv.slots.iter().flatten().all(|i| i.n > 0 && i.n <= i.item.max()));
        // Было ли то, ради чего всё затевалось
        let now = [
            ("бросок", !s.fx.poops.is_empty()),
            ("след", !s.fx.splats.is_empty()),
            ("экран", s.smear.is_some()),
            ("окно", s.window.is_some()),
            ("погиб", s.dead()),
            ("в лаве", s.in_lava()),
            ("под водой", s.underwater()),
            ("медведь", s.foes.list.values().any(|f| f.kind == Foe::Bear)),
            ("скользит", s.player.sliding),
            ("лезет", s.player.climb.is_some()),
            ("летит", s.player.fly),
        ];
        now.into_iter().filter(|e| e.1).for_each(|e| *seen.entry(e.0).or_default() += 1);
        // То, из чего складывается кадр
        if s.stage == Stage::Playing && n % 6 == 0 {
            let known: Vec<Item> = s.drops.list.values().map(|d| d.item).filter(|i| !s.drops.lift.contains_key(i)).collect();
            for item in known {
                let lift = props.lift(item);
                s.drops.lift.insert(item, lift);
            }
            cast.clear();
            hand.clear();
            lines.clear();
            props.world(s, &mut cast, &mut lines);
            props.hand(s, 16.0 / 9.0, &mut hand);
            if let Some(p) = &d.shell.pack.portrait {
                props.portrait(s, p, &mut hand);
            }
            s.world.models.clear();
        }
    }
    println!("{seed}: кадров {n}, {seen:?}");
    d.shell.close();
    drop(fs::remove_dir_all(&d.root));
}

#[test]
fn survives_a_mad_player() {
    let get = |name: &str, or: f64| std::env::var(name).ok().and_then(|v| v.parse().ok()).unwrap_or(or);
    let (secs, from, many) = (get("CHAOS_SECONDS", 12.0), get("CHAOS_SEED", 0.0) as u32, get("CHAOS_MANY", 3.0) as u32);
    let all: Vec<_> = (1..=many).map(|i| std::thread::spawn(move || at_random(from + i, secs))).collect();
    all.into_iter().for_each(|t| t.join().unwrap());
}
