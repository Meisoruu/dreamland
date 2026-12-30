//! Связь с миром: свой — в соседнем потоке, готовыми сообщениями; чужой — по WebSocket. Приветствие с версией и ником,
//! проверка связи, переподключение. Сокетом занимается отдельный поток, игра только забирает готовое.

use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use dreamland_core::config::PROTOCOL;
use dreamland_core::protocol::from_client::{FromClient, Hello};
use dreamland_core::protocol::from_server::{FromServer, Welcome};
use dreamland_core::protocol::{Address, parse_json};
use dreamland_server::host::Local;
use futures_util::{SinkExt, StreamExt};
use tokio::net::TcpStream;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio::time::{Instant, interval, sleep, timeout};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{WebSocketStream, client_async};

/// Паузы между попытками вернуться, мс. Всего около полутора минут: успевает перезагрузиться роутер
const RETRY: [u64; 11] = [1000, 2000, 3000, 5000, 8000, 10_000, 10_000, 12_000, 15_000, 15_000, 15_000];
/// После таких отказов не возвращаемся. «Ник занят» при возвращении не считается: это может быть наше же старое
/// подключение, которое сервер ещё не отпустил
const FATAL: [&str; 5] = ["version", "full", "kicked", "flood", "replaced"];
const PING_EVERY: Duration = Duration::from_secs(2);
/// Без ответа дольше — связи нет
const PONG_WAIT: Duration = Duration::from_secs(8);
/// Проверка опоздала больше — компьютер спал, ожидание не считаем
const LATE: Duration = Duration::from_secs(4);
const FIRST_WAIT: Duration = Duration::from_secs(7);
const AGAIN_WAIT: Duration = Duration::from_secs(6);
const HINT: &str = "Проверьте адрес, порт и подключение к общей локальной сети.";

/// Почему не пустили: код для игры и готовые слова для человека
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Refusal {
    pub code: String,
    pub message: String,
}

impl Refusal {
    fn new(code: &str, message: impl Into<String>) -> Self {
        Self { code: code.into(), message: message.into() }
    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Status {
    /// Попытка вернуться; `silent` — сервер перестал отвечать, а не закрыл связь
    Retry { attempt: usize, of: usize, silent: bool },
    /// Вернуться не вышло. `fatal` — сервер не пустит, пробовать снова незачем
    Lost { message: String, fatal: bool },
}

pub enum News {
    /// Вошли; `again` — вернулись после обрыва
    Welcome {
        welcome: Box<Welcome>,
        again: bool,
    },
    /// Не пустили с самого начала
    Refused(Refusal),
    Message(FromServer),
    Status(Status),
}

enum Way {
    Local { line: Local, open: bool },
    Net { say: UnboundedSender<FromClient>, news: Receiver<News>, state: Arc<State>, thread: Option<JoinHandle<()>> },
}

#[derive(Default)]
struct State {
    online: AtomicBool,
    closed: AtomicBool,
    rtt: AtomicU32,
}

pub struct Link {
    way: Way,
    /// Игра ещё не готова слушать — новости ждут
    early: VecDeque<News>,
}

fn hello(nick: &str, resume: Option<String>, token: Option<String>) -> FromClient {
    FromClient::Hello(Hello { v: Some(i64::from(PROTOCOL)), nick: nick.into(), resume, token })
}

impl Link {
    /// Свой мир в этой же программе
    pub fn local(line: Local, nick: &str) -> Self {
        line.send(hello(nick, None, None));
        Self { way: Way::Local { line, open: true }, early: VecDeque::new() }
    }

    /// Чужой мир. Ответ — новостью: [`News::Welcome`] или [`News::Refused`]
    pub fn net(address: Address, nick: &str, resume: Option<String>) -> Self {
        Self::dial(address, nick, resume, None)
    }

    /// То же с пропуском хозяина: команды хозяина действуют и по сети
    pub fn dial(address: Address, nick: &str, resume: Option<String>, token: Option<String>) -> Self {
        let (say, words) = unbounded_channel();
        let (tell, news) = channel();
        let state = Arc::<State>::default();
        let wire = Wire { address, nick: nick.into(), resume, token, tell, state: state.clone() };
        let thread = thread::Builder::new()
            .name("связь".into())
            .spawn(move || match tokio::runtime::Builder::new_current_thread().enable_all().build() {
                Ok(rt) => rt.block_on(wire.run(words)),
                Err(e) => drop(wire.tell.send(News::Refused(Refusal::new("system", format!("Сеть недоступна: {e}."))))),
            })
            .ok();
        Self { way: Way::Net { say, news, state, thread }, early: VecDeque::new() }
    }

    pub fn is_local(&self) -> bool {
        matches!(self.way, Way::Local { .. })
    }

    pub fn online(&self) -> bool {
        match &self.way {
            Way::Local { open, .. } => *open,
            Way::Net { state, .. } => state.online.load(Ordering::Acquire),
        }
    }

    /// Ответ на проверку связи, мс
    pub fn rtt(&self) -> u32 {
        match &self.way {
            Way::Local { .. } => 0,
            Way::Net { state, .. } => state.rtt.load(Ordering::Relaxed),
        }
    }

    /// Без связи сообщение пропадает: после возвращения всё выясняется заново
    pub fn send(&self, m: FromClient) {
        if !self.online() {
            return;
        }
        match &self.way {
            Way::Local { line, .. } => line.send(m),
            Way::Net { say, .. } => drop(say.send(m)),
        }
    }

    /// Вернуть новость в начало очереди
    pub fn put_back(&mut self, news: News) {
        self.early.push_front(news);
    }

    pub fn take(&mut self) -> Option<News> {
        if let Some(news) = self.early.pop_front() {
            return Some(news);
        }
        match &mut self.way {
            Way::Local { line, open } => match line.messages.try_recv() {
                Ok(FromServer::Welcome(welcome)) => Some(News::Welcome { welcome, again: false }),
                Ok(FromServer::Error { code, message }) => Some(News::Refused(Refusal { code, message })),
                Ok(m) => Some(News::Message(m)),
                Err(TryRecvError::Empty) => None,
                Err(TryRecvError::Disconnected) => {
                    let message = "Ошибка игры. Мир можно перезапустить.".into();
                    std::mem::take(open).then_some(News::Status(Status::Lost { message, fatal: true }))
                }
            },
            Way::Net { news, .. } => news.try_recv().ok(),
        }
    }
}

impl Drop for Link {
    fn drop(&mut self) {
        if let Way::Net { say, state, thread, .. } = &mut self.way {
            state.closed.store(true, Ordering::Release);
            // Поток прощается с сервером, когда говорить с ним больше некому
            *say = unbounded_channel().0;
            if let Some(thread) = thread.take() {
                let _ = thread.join();
            }
        }
    }
}

type Socket = WebSocketStream<TcpStream>;

struct Wire {
    address: Address,
    nick: String,
    resume: Option<String>,
    token: Option<String>,
    tell: Sender<News>,
    state: Arc<State>,
}

/// Чем кончилось подключение
enum End {
    /// Игра вышла сама
    Left,
    /// Сервер отказал: дальше решает код
    Refused(Refusal),
    Closed,
    /// Перестал отвечать
    Silent,
}

impl Wire {
    fn closed(&self) -> bool {
        self.state.closed.load(Ordering::Acquire)
    }

    fn tell(&self, news: News) {
        let _ = self.tell.send(news);
    }

    async fn run(mut self, mut words: UnboundedReceiver<FromClient>) {
        let mut socket = match self.open(FIRST_WAIT, &mut words).await {
            Ok((socket, welcome)) => {
                self.welcome(welcome, false);
                socket
            }
            Err(why) => return self.tell(News::Refused(why)),
        };
        loop {
            let end = self.talk(&mut socket, &mut words).await;
            self.state.online.store(false, Ordering::Release);
            let silent = matches!(end, End::Silent);
            match end {
                End::Left => {
                    let _ = timeout(Duration::from_secs(1), socket.close(None)).await;
                    return;
                }
                End::Refused(why) if FATAL.contains(&why.code.as_str()) => {
                    return self.tell(News::Status(Status::Lost { message: why.message, fatal: true }));
                }
                _ => {}
            }
            match self.again(silent, &mut words).await {
                Some(new) => socket = new,
                None => return,
            }
        }
    }

    fn welcome(&mut self, welcome: Box<Welcome>, again: bool) {
        if welcome.resume.is_some() {
            self.resume.clone_from(&welcome.resume);
        }
        self.state.online.store(true, Ordering::Release);
        self.tell(News::Welcome { welcome, again });
    }

    /// Вернуться: попытки с растущей паузой
    async fn again(&mut self, silent: bool, words: &mut UnboundedReceiver<FromClient>) -> Option<Socket> {
        for (i, pause) in RETRY.into_iter().enumerate() {
            self.tell(News::Status(Status::Retry { attempt: i + 1, of: RETRY.len(), silent }));
            let until = Instant::now() + Duration::from_millis(pause);
            while Instant::now() < until {
                sleep(Duration::from_millis(50)).await;
                if self.closed() {
                    return None;
                }
            }
            match self.open(AGAIN_WAIT, words).await {
                Ok((socket, welcome)) => {
                    // Сказанное до обрыва уже неправда
                    while words.try_recv().is_ok() {}
                    self.welcome(welcome, true);
                    return Some(socket);
                }
                Err(why) if FATAL.contains(&why.code.as_str()) => {
                    self.tell(News::Status(Status::Lost { message: why.message, fatal: true }));
                    return None;
                }
                Err(_) if self.closed() => return None,
                Err(_) => {}
            }
        }
        let message = format!("Связь с сервером {} потеряна и не восстановилась.", self.address.label);
        self.tell(News::Status(Status::Lost { message, fatal: false }));
        None
    }

    /// Подключиться и дождаться приветствия
    async fn open(&self, wait: Duration, words: &mut UnboundedReceiver<FromClient>) -> Result<(Socket, Box<Welcome>), Refusal> {
        let label = &self.address.label;
        let come = async {
            let failed = || Refusal::new("unreachable", format!("Не удалось подключиться к {label}. {HINT}"));
            let stream = TcpStream::connect((self.address.host.as_str(), self.address.port)).await.map_err(|_| failed())?;
            let _ = stream.set_nodelay(true);
            let host =
                if self.address.host.contains(':') { format!("[{}]", self.address.host) } else { self.address.host.clone() };
            let url = format!("ws://{host}:{}/", self.address.port);
            let (mut socket, _) = client_async(url, stream).await.map_err(|_| failed())?;
            let first = hello(&self.nick, self.resume.clone(), self.token.clone()).to_json().to_string();
            socket.send(Message::text(first)).await.map_err(|_| failed())?;
            loop {
                match socket.next().await {
                    Some(Ok(Message::Text(text))) => match parse_json(&text).as_ref().and_then(FromServer::parse) {
                        Some(FromServer::Error { code, message }) => return Err(Refusal { code, message }),
                        Some(FromServer::Welcome(welcome)) => return Ok((socket, welcome)),
                        _ => {}
                    },
                    Some(Ok(Message::Close(_)) | Err(_)) | None => return Err(failed()),
                    Some(Ok(_)) => {}
                }
            }
        };
        let left = async {
            // Игрок нажал «Отмена», пока подключались
            while !self.closed() && !words.is_closed() {
                sleep(Duration::from_millis(50)).await;
            }
        };
        tokio::select! {
            r = timeout(wait, come) => r.unwrap_or_else(|_| {
                Err(Refusal::new("timeout", format!("Сервер {label} не отвечает. {HINT}")))
            }),
            () = left => Err(Refusal::new("left", "")),
        }
    }

    async fn talk(&self, socket: &mut Socket, words: &mut UnboundedReceiver<FromClient>) -> End {
        let start = Instant::now();
        let mut tick = interval(PING_EVERY);
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        let mut last = Instant::now();
        // Когда ушла самая старая проверка без ответа
        let mut waiting: Option<Instant> = None;
        let mut why = None;
        loop {
            tokio::select! {
                m = socket.next() => match m {
                    Some(Ok(Message::Text(text))) => match parse_json(&text).as_ref().and_then(FromServer::parse) {
                        Some(FromServer::Pong(t)) => {
                            let now = start.elapsed().as_secs_f64() * 1000.0;
                            self.state.rtt.store((now - t).round().max(0.0) as u32, Ordering::Relaxed);
                            waiting = None;
                        }
                        Some(FromServer::Error { code, message }) => why = Some(Refusal { code, message }),
                        Some(m) => self.tell(News::Message(m)),
                        None => {}
                    },
                    Some(Ok(Message::Close(_)) | Err(_)) | None => return why.map_or(End::Closed, End::Refused),
                    Some(Ok(_)) => {}
                },
                m = words.recv() => {
                    let Some(m) = m else { return End::Left };
                    if socket.send(Message::text(m.to_json().to_string())).await.is_err() {
                        return why.map_or(End::Closed, End::Refused);
                    }
                }
                _ = tick.tick() => {
                    let now = Instant::now();
                    if now - last > PING_EVERY + LATE {
                        waiting = None;
                    }
                    last = now;
                    if waiting.is_some_and(|t| now - t > PONG_WAIT) {
                        return End::Silent;
                    }
                    waiting.get_or_insert(now);
                    let t = start.elapsed().as_secs_f64() * 1000.0;
                    let ping = FromClient::Ping { t: Some(t), rtt: Some(self.state.rtt.load(Ordering::Relaxed) as i32) };
                    if socket.send(Message::text(ping.to_json().to_string())).await.is_err() {
                        return End::Closed;
                    }
                }
            }
        }
    }
}
