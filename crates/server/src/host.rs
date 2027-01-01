//! Мир в своём потоке: двадцать шагов в секунду, подключения, запись на диск, спасение мира при сбое.

use std::any::Any;
use std::collections::HashMap;
use std::net::Ipv4Addr;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, PoisonError, TryLockError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use axum::extract::ws::Utf8Bytes;
use dreamland_core::protocol::from_client::FromClient;
use dreamland_core::protocol::from_server::FromServer;
use tokio::sync::mpsc::UnboundedSender;

use crate::game::{Conn, Game, Options, Out};
use crate::net::{self, Net, Wire, lan};
use crate::safe_file::{self, stamp};
use crate::store::{MAX_MODS, Save, SaveNews, Saved, WorldStore};

const TICK: Duration = Duration::from_millis(50);
/// Загрузка мира (и перевод старого формата) — может быть долгой на большом мире
const START_WAIT: Duration = Duration::from_secs(60);
/// Последнее сохранение. Диск бывает занят другими: не дождаться — значит потерять последние минуты игры
const STOP_WAIT: Duration = Duration::from_secs(60);
const SAVE_WAIT: Duration = Duration::from_secs(5);

/// Событие для потока мира
pub enum Event {
    Open(Conn, Line),
    Gone(Conn),
    /// Пришло сообщение; None — непонятное. Длинным бывает только скин
    Say {
        conn: Conn,
        m: Option<FromClient>,
        long: bool,
    },
    /// Ответил на проверку связи
    Heard(Conn),
    /// Слишком много сообщений
    Flood(Conn),
    /// Диск закончил запись
    Saved(Saved),
    SaveNow(Sender<bool>),
    OpenLan(Sender<bool>),
    CloseLan,
    /// Сколько миллисекунд занял каждый шаг с прошлого вопроса
    Steps(Sender<Vec<f32>>),
    Stop(Sender<bool>),
    /// Для проверок: уронить поток мира
    Crash,
}

/// Куда отвечать подключению
pub enum Line {
    /// Хозяин в этой же программе: сообщения готовыми, без JSON
    Local(Sender<FromServer>),
    Net(UnboundedSender<Wire>),
}

/// Что рассказать хозяину мира
#[derive(Clone, PartialEq, Debug)]
pub enum Notice {
    /// Мир записан; время — мс с 1970 года
    Saved(f64),
    SaveFailed(String),
    /// Снова сохраняется
    SaveOk,
    /// Поток мира упал. Когда мир записан последний раз — если записан
    Crashed(String, Option<f64>),
}

pub struct Setup {
    /// Папка мира
    pub dir: PathBuf,
    /// Файл мира старого формата
    pub legacy: Option<PathBuf>,
    pub options: Options,
    pub files: safe_file::Options,
    pub max_mods: usize,
}

/// Куда положить копию мира перед тем, как вокруг него появится новая земля: рядом с мирами, по имени мира
fn before(dir: &Path) -> Option<PathBuf> {
    let (root, name) = (dir.parent()?.join(".before-2.3.0"), dir.file_name()?.to_string_lossy().into_owned());
    let free = root.join(&name);
    Some(if free.exists() { root.join(format!("{name}-{}", stamp())) } else { free })
}

impl Setup {
    pub fn new(dir: PathBuf, options: Options) -> Self {
        Self { dir, legacy: None, options, files: safe_file::Options::default(), max_mods: MAX_MODS }
    }
}

/// Как открыть мир для сети
#[derive(Clone, Debug)]
pub struct Open {
    pub host: Ipv4Addr,
    /// 0 — любой свободный
    pub port: u16,
    /// Название в списке игр сети; None — не показывать
    pub name: Option<String>,
}

/// Идущие миры — для `rescue`
static RUNNING: Mutex<Vec<(u64, Sender<Event>)>> = Mutex::new(Vec::new());
static COUNT: AtomicU64 = AtomicU64::new(0);

/// Срочно записать все идущие миры: зовётся откуда угодно, даже когда остальная программа упала.
/// None — миров нет, false — записался не каждый
pub fn rescue() -> Option<bool> {
    let running: Vec<_> = (0..50).find_map(|_| match RUNNING.try_lock() {
        Ok(list) => Some(list.iter().map(|w| w.1.clone()).collect()),
        Err(TryLockError::Poisoned(list)) => Some(list.into_inner().iter().map(|w| w.1.clone()).collect()),
        Err(TryLockError::WouldBlock) => {
            thread::sleep(Duration::from_millis(20));
            None
        }
    })?;
    let answers: Vec<_> = running
        .into_iter()
        .filter_map(|events| {
            let (tell, answer) = mpsc::channel();
            events.send(Event::SaveNow(tell)).ok().map(|()| answer)
        })
        .collect();
    // Сначала дождаться каждого: после ответа программа может закрыться
    let saved: Vec<bool> = answers.iter().map(|a| a.recv_timeout(SAVE_WAIT).unwrap_or(false)).collect();
    (!saved.is_empty()).then(|| !saved.contains(&false))
}

/// Запущенный мир
pub struct Server {
    number: u64,
    events: Sender<Event>,
    pub notices: Receiver<Notice>,
    /// Мир восстановлен из копии, начат заново и подобное
    pub warnings: Vec<String>,
    thread: Option<JoinHandle<()>>,
    net: Option<Net>,
    next: Arc<AtomicU64>,
    players: Arc<AtomicUsize>,
}

/// Хозяин мира в этой же программе. Пропал — вышел из мира
pub struct Local {
    conn: Conn,
    events: Sender<Event>,
    pub messages: Receiver<FromServer>,
}

impl Local {
    pub fn send(&self, m: FromClient) {
        let _ = self.events.send(Event::Say { conn: self.conn, m: Some(m), long: false });
    }
}

impl Drop for Local {
    fn drop(&mut self) {
        let _ = self.events.send(Event::Gone(self.conn));
    }
}

impl Server {
    /// Загрузить мир и запустить; ошибка — готовыми словами
    pub fn start(setup: Setup) -> Result<Self, String> {
        let (events, inbox) = mpsc::channel();
        let (tell, notices) = mpsc::channel();
        let (ready, wait) = mpsc::channel();
        let players = Arc::new(AtomicUsize::new(0));
        let mut host = Host {
            lines: HashMap::new(),
            clock: Clock::new(),
            tell,
            disk: Disk::start(events.clone()),
            players: players.clone(),
            saved_at: None,
            steps: Vec::new(),
        };
        let work = move || {
            let local = setup.options.local;
            let mut world = match WorldStore::open_with(&setup.dir, setup.legacy, setup.files, setup.max_mods) {
                Ok(world) => world,
                Err(e) => return drop(ready.send(Err(e.to_string()))),
            };
            // Не вышло — мир просто остаётся на прежней земле, играть можно
            if let Some(backup) = before(&setup.dir)
                && let Err(e) = world.renew(&backup)
            {
                log::warn!("Новая земля в этом мире пока не появится: {e}");
            }
            let (seed, loaded) = (world.seed(), if world.loaded { "мир загружен" } else { "новый мир" });
            let warnings = world.warnings.clone();
            let mut game = Game::new(world, setup.options, host.clock.now());
            log::info!("{} запущен (seed {seed}, {loaded})", if local { "Локальный мир" } else { "Сервер" });
            if ready.send(Ok(warnings)).is_err() {
                return;
            }
            let fell = catch_unwind(AssertUnwindSafe(|| host.run(&mut game, &inbox))).err();
            if let Some(why) = fell {
                host.crash(&mut game, &*why);
            }
        };
        let thread = thread::Builder::new().name("мир".into()).spawn(work).map_err(|e| e.to_string())?;
        let warnings = match wait.recv_timeout(START_WAIT) {
            Ok(r) => r?,
            Err(RecvTimeoutError::Timeout) => return Err("Мир не загрузился за минуту.".into()),
            Err(RecvTimeoutError::Disconnected) => return Err("Мир не загрузился: сбой при загрузке.".into()),
        };
        let number = COUNT.fetch_add(1, Ordering::Relaxed);
        RUNNING.lock().unwrap_or_else(PoisonError::into_inner).push((number, events.clone()));
        Ok(Self {
            number,
            events,
            notices,
            warnings,
            thread: Some(thread),
            net: None,
            next: Arc::new(AtomicU64::new(1)),
            players,
        })
    }

    /// Войти хозяином из этой же программы
    pub fn connect(&self) -> Local {
        let conn = self.next.fetch_add(1, Ordering::Relaxed);
        let (line, messages) = mpsc::channel();
        let _ = self.events.send(Event::Open(conn, Line::Local(line)));
        Local { conn, events: self.events.clone(), messages }
    }

    pub fn port(&self) -> Option<u16> {
        self.net.as_ref().map(|n| n.port)
    }

    pub fn players(&self) -> usize {
        self.players.load(Ordering::Relaxed)
    }

    /// Слушать порт — для отдельного сервера
    pub fn listen(&mut self, open: Open) -> Result<u16, String> {
        let listener = net::bind(open.host, open.port)?;
        self.serve(listener, open)
    }

    /// Открыть одиночную игру для других, не перезапуская мир
    pub fn open_lan(&mut self, open: Open) -> Result<u16, String> {
        if let Some(port) = self.port() {
            return Ok(port);
        }
        let listener = net::bind(open.host, open.port)?;
        if !self.ask(Event::OpenLan, START_WAIT) {
            return Err("Мир пока недоступен.".into());
        }
        self.serve(listener, open)
    }

    /// Закрыть доступ, не останавливая мир: гости выходят, хозяин остаётся один. Прощание с ними идёт в стороне
    pub fn close_lan(&mut self) -> Option<JoinHandle<()>> {
        let net = self.net.take()?;
        let _ = self.events.send(Event::CloseLan);
        thread::Builder::new().name("прощание".into()).spawn(move || net.stop()).ok()
    }

    fn serve(&mut self, listener: std::net::TcpListener, open: Open) -> Result<u16, String> {
        let port = listener.local_addr().map_err(|e| e.to_string())?.port();
        let card = open.name.map(|name| (open.host, lan::Card { name, port, players: self.players.clone() }));
        let net = Net::start(listener, self.events.clone(), self.next.clone(), card).map_err(|e| e.to_string())?;
        log::info!("Мир открыт для сети: порт {port}");
        self.net = Some(net);
        Ok(port)
    }

    fn ask(&self, what: impl FnOnce(Sender<bool>) -> Event, wait: Duration) -> bool {
        let (tell, answer) = mpsc::channel();
        self.events.send(what(tell)).is_ok() && answer.recv_timeout(wait).unwrap_or(false)
    }

    /// Сколько миллисекунд занял каждый шаг мира с прошлого вопроса
    pub fn steps(&self) -> Vec<f32> {
        let (tell, answer) = mpsc::channel();
        let _ = self.events.send(Event::Steps(tell));
        answer.recv_timeout(SAVE_WAIT).unwrap_or_default()
    }

    /// Для проверок: уронить поток мира
    #[doc(hidden)]
    pub fn crash(&self) {
        let _ = self.events.send(Event::Crash);
    }

    /// Срочно записать мир: сбой, выключение компьютера. true — мир на диске
    pub fn save_now(&self) -> bool {
        self.ask(Event::SaveNow, SAVE_WAIT)
    }

    /// Закрыть мир: дождаться идущей записи, записать последнее, попрощаться со всеми. true — мир на диске
    pub fn stop(mut self) -> bool {
        self.close()
    }

    fn close(&mut self) -> bool {
        let Some(thread) = self.thread.take() else { return true };
        let saved = self.ask(Event::Stop, STOP_WAIT);
        RUNNING.lock().unwrap_or_else(PoisonError::into_inner).retain(|w| w.0 != self.number);
        if saved {
            let _ = thread.join();
        }
        self.net = None;
        saved
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.close();
    }
}

/// Настоящее время, мс с 1970 года: идёт ровно, даже если часы Windows переводят
struct Clock(Instant, f64);

impl Clock {
    fn new() -> Self {
        Self(Instant::now(), SystemTime::now().duration_since(UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64() * 1000.0))
    }

    fn now(&self) -> f64 {
        self.1 + self.0.elapsed().as_secs_f64() * 1000.0
    }
}

/// Диск — в своём потоке: мир не ждёт записи
struct Disk {
    jobs: Option<Sender<Save>>,
    thread: Option<JoinHandle<()>>,
    /// Записей, на которые ещё нет ответа
    busy: usize,
}

impl Disk {
    fn start(events: Sender<Event>) -> Self {
        let (jobs, list) = mpsc::channel::<Save>();
        let work = move || {
            while let Ok(save) = list.recv() {
                if events.send(Event::Saved(save.run())).is_err() {
                    return;
                }
            }
        };
        let thread = thread::Builder::new().name("диск".into()).spawn(work).ok();
        Self { jobs: Some(jobs), thread, busy: 0 }
    }
}

impl Drop for Disk {
    fn drop(&mut self) {
        self.jobs = None;
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

struct Host {
    lines: HashMap<Conn, Line>,
    clock: Clock,
    tell: Sender<Notice>,
    disk: Disk,
    players: Arc<AtomicUsize>,
    saved_at: Option<f64>,
    steps: Vec<f32>,
}

/// Шагов в замере — чуть больше минуты
const STEPS: usize = 1500;

impl Host {
    fn run(&mut self, game: &mut Game, events: &Receiver<Event>) {
        let mut next = Instant::now() + TICK;
        loop {
            match events.recv_timeout(next.saturating_duration_since(Instant::now())) {
                Ok(Event::Stop(done)) => {
                    let saved = self.stop(game, events);
                    let _ = done.send(saved);
                    return;
                }
                Ok(event) => self.take(game, event),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => {
                    self.stop(game, events);
                    return;
                }
            }
            let now = Instant::now();
            let step = now >= next;
            if step {
                game.step(self.clock.now());
                // Отстали больше чем на шаг — не догонять: время мира и так идёт по часам
                next = if now - next > TICK { now + TICK } else { next + TICK };
                self.players.store(game.players(), Ordering::Relaxed);
            }
            self.flush(game);
            if step {
                if self.steps.len() >= STEPS {
                    self.steps.drain(..STEPS / 2);
                }
                self.steps.push(now.elapsed().as_secs_f32() * 1000.0);
            }
        }
    }

    fn take(&mut self, game: &mut Game, event: Event) {
        let real = self.clock.now();
        match event {
            Event::Open(conn, line) => {
                let local = matches!(line, Line::Local(_));
                self.lines.insert(conn, line);
                game.connect(conn, local, real);
            }
            Event::Gone(conn) => {
                self.lines.remove(&conn);
                game.disconnect(conn, real);
            }
            Event::Say { conn, long: true, .. } if !game.is_in(conn) => {
                self.wire(conn, Wire::Close(net::TOO_BIG, ""));
            }
            Event::Say { conn, m: Some(m), .. } => game.receive(conn, m, real),
            Event::Say { conn, m: None, .. } | Event::Heard(conn) => game.heard(conn, real),
            Event::Flood(conn) => game.flood(conn, real),
            Event::Saved(done) => self.saved(game, done),
            Event::SaveNow(done) => {
                let _ = done.send(self.save_now(game));
            }
            Event::OpenLan(done) => {
                let _ = done.send(game.open_lan(real));
            }
            Event::CloseLan => game.close_lan(real),
            Event::Steps(tell) => {
                let _ = tell.send(std::mem::take(&mut self.steps));
            }
            Event::Crash => panic!("проверка сбоя"),
            Event::Stop(_) => unreachable!(),
        }
    }

    fn wire(&self, conn: Conn, wire: Wire) {
        if let Some(Line::Net(line)) = self.lines.get(&conn) {
            let _ = line.send(wire);
        }
    }

    /// Разнести ответы мира по подключениям
    fn flush(&mut self, game: &mut Game) {
        for out in game.take_out() {
            match out {
                Out::Send(to, m) => self.send(&to, m),
                Out::Close(conn, code, reason) => match self.lines.get(&conn) {
                    Some(Line::Local(_)) => drop(self.lines.remove(&conn)),
                    _ => self.wire(conn, Wire::Close(code, reason)),
                },
                Out::Cut(conn) => self.wire(conn, Wire::Cut),
                Out::Ping(to) => to.into_iter().for_each(|conn| self.wire(conn, Wire::Ping)),
                Out::Save(save) => {
                    if self.disk.jobs.as_ref().is_some_and(|d| d.send(save).is_ok()) {
                        self.disk.busy += 1;
                    }
                }
            }
        }
    }

    fn send(&self, to: &[Conn], m: FromServer) {
        let mut text = None; // JSON — один на всех
        for conn in to {
            match self.lines.get(conn) {
                Some(Line::Net(line)) => {
                    let text = text.get_or_insert_with(|| Utf8Bytes::from(m.to_json().to_string()));
                    let _ = line.send(Wire::Text(text.clone()));
                }
                Some(Line::Local(line)) => {
                    let _ = line.send(m.clone());
                }
                None => {}
            }
        }
    }

    fn saved(&mut self, game: &mut Game, done: Saved) {
        self.disk.busy -= 1;
        let news = game.land.world.saved(done);
        self.report(news);
    }

    fn report(&mut self, news: SaveNews) -> bool {
        let good = matches!(news, SaveNews::Saved | SaveNews::Again);
        if news == SaveNews::Again {
            let _ = self.tell.send(Notice::SaveOk);
        }
        if let SaveNews::Failed(why, advice) = news {
            let _ = self.tell.send(Notice::SaveFailed(format!("Мир не сохраняется: {why}. Что делать: {advice}")));
        }
        if good {
            self.saved_at = Some(self.clock.now());
            let _ = self.tell.send(Notice::Saved(self.clock.now()));
        }
        good
    }

    fn save_now(&mut self, game: &mut Game) -> bool {
        let news = game.save_now();
        self.report(news)
    }

    fn stop(&mut self, game: &mut Game, events: &Receiver<Event>) -> bool {
        game.goodbye();
        self.flush(game);
        // Запись, которая уже идёт, должна закончиться раньше последней
        while self.disk.busy > 0 {
            match events.recv() {
                Ok(Event::Saved(done)) => self.saved(game, done),
                Ok(_) => {}
                Err(_) => break,
            }
        }
        let saved = self.save_now(game);
        self.lines.clear();
        log::info!(
            "{}",
            if saved {
                "Мир закрыт и сохранён"
            } else {
                "Мир закрыт, но сохранить его не удалось"
            }
        );
        saved
    }

    /// Последняя возможность сохранить мир, прежде чем рассказать о сбое
    fn crash(&mut self, game: &mut Game, why: &(dyn Any + Send)) {
        let text = why.downcast_ref::<String>().cloned();
        let text = text.or_else(|| why.downcast_ref::<&str>().map(|&s| s.into())).unwrap_or("неизвестная ошибка".into());
        log::error!("Мир остановился с ошибкой: {text}");
        if catch_unwind(AssertUnwindSafe(|| self.save_now(game))).is_err() {
            log::error!("При сбое мир сохранить не удалось");
        }
        let _ = self.tell.send(Notice::Crashed(text, self.saved_at));
        self.lines.clear();
    }
}
