//! Игра целиком, без окна: робот смотрит на экран и щёлкает мышью, мир под ней настоящий.

use std::fs;
use std::time::{Duration, Instant};

use dreamland_core::blocks::shapes::Blocks;
use dreamland_core::blocks::{AIR, STONE};
use dreamland_core::mobs::enemies::Difficulty;

use super::*;
use crate::link;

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
