//! Сеть: страница игры для телефона и подключения по WebSocket на одном порту, поиск игр. Живёт в своём потоке,
//! с миром говорит событиями: [`Event`] туда, [`Wire`] обратно.

use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::Sender;
use std::thread::JoinHandle;
use std::time::Duration;
use std::{io, thread};

use axum::extract::ws::rejection::WebSocketUpgradeRejection;
use axum::extract::ws::{CloseFrame, Message, Utf8Bytes, WebSocket, WebSocketUpgrade};
use axum::extract::{Request, State};
use axum::response::Response;
use axum::serve::Listener;
use dreamland_core::protocol::from_client::FromClient;
use dreamland_core::protocol::{is_lan_host, parse_json};
use dreamland_core::skin;
use futures_util::{SinkExt, StreamExt};
use tokio::net::TcpStream;
use tokio::sync::{mpsc, oneshot};
use tokio::time::{Instant, sleep, timeout};

use crate::host::{Event, Line};

pub mod lan;
pub mod web;

/// Байт в одном сообщении (кроме скина)
const MESSAGE_MAX: usize = 4096;
/// Сообщений в секунду в среднем — больше значит флуд
const RATE: f64 = 120.0;
/// Запас на всплеск: вход в мир и всё, что накопилось, пока сервер был занят
const BURST: f64 = 900.0;
/// Подключение без связи на прощание не ответит — ждать дольше незачем
const GOODBYE: Duration = Duration::from_secs(2);
/// Слишком длинное сообщение (код WebSocket)
pub const TOO_BIG: u16 = 1009;

/// Что передать подключению
#[derive(Debug)]
pub enum Wire {
    Text(Utf8Bytes),
    Ping,
    Close(u16, &'static str),
    /// Разорвать не прощаясь
    Cut,
}

/// Занять порт; ошибка — готовыми словами
pub fn bind(host: Ipv4Addr, port: u16) -> Result<TcpListener, String> {
    TcpListener::bind((host, port)).map_err(|e| match e.kind() {
        io::ErrorKind::AddrInUse => {
            format!("Порт {port} занят другой программой (или сервер уже запущен). Выберите другой порт.")
        }
        io::ErrorKind::PermissionDenied => format!("Нет прав на порт {port}. Возьмите другой порт."),
        _ => e.to_string(),
    })
}

/// Работающая сеть; пропала — порт закрыт
pub struct Net {
    pub port: u16,
    stop: Option<oneshot::Sender<()>>,
    thread: Option<JoinHandle<()>>,
}

impl Net {
    /// card — показывать мир в списке игр сети: где отвечать и что
    pub fn start(
        listener: TcpListener,
        events: Sender<Event>,
        next: Arc<AtomicU64>,
        card: Option<(Ipv4Addr, lan::Card)>,
    ) -> io::Result<Self> {
        let port = listener.local_addr()?.port();
        listener.set_nonblocking(true)?;
        let runtime = tokio::runtime::Builder::new_current_thread().enable_io().enable_time().build()?;
        let (stop, stopped) = oneshot::channel();
        let (alive, mut last) = mpsc::channel::<()>(1);
        let run = async move {
            if let Some((host, card)) = card {
                tokio::spawn(lan::announce(card, host, lan::PORT));
            }
            let listener = match tokio::net::TcpListener::from_std(listener) {
                Ok(listener) => Lan(listener),
                Err(e) => return log::error!("Сеть не заработала: {e}"),
            };
            let app = axum::Router::new().fallback(visit).with_state(Hall { events, next, _alive: alive });
            let (finish, finished) = oneshot::channel::<()>();
            let finished = async {
                let _ = finished.await;
            };
            let serve = axum::serve(listener, app).with_graceful_shutdown(finished);
            tokio::spawn(async move { serve.await });
            let _ = stopped.await;
            drop(finish);
            // Мир закрыт: дождаться прощаний, но недолго
            let _ = timeout(GOODBYE * 2, last.recv()).await;
        };
        let thread = thread::Builder::new().name("сеть".into()).spawn(move || runtime.block_on(run))?;
        Ok(Self { port, stop: Some(stop), thread: Some(thread) })
    }

    /// Не принимать новых; прежние попрощаются сами, когда мир отпустит их [`Line`]
    pub fn stop(mut self) {
        self.close();
    }

    fn close(&mut self) {
        drop(self.stop.take());
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Drop for Net {
    fn drop(&mut self) {
        self.close();
    }
}

/// Принимает только соседей по локальной сети
struct Lan(tokio::net::TcpListener);

impl Listener for Lan {
    type Io = TcpStream;
    type Addr = SocketAddr;

    async fn accept(&mut self) -> (TcpStream, SocketAddr) {
        loop {
            let (io, from) = Listener::accept(&mut self.0).await;
            let ip = match from.ip() {
                IpAddr::V6(ip) => ip.to_ipv4_mapped().map_or(IpAddr::V6(ip), IpAddr::V4),
                ip => ip,
            };
            if is_lan_host(&ip.to_string()) {
                let _ = io.set_nodelay(true);
                return (io, from);
            }
        }
    }

    fn local_addr(&self) -> io::Result<SocketAddr> {
        self.0.local_addr()
    }
}

#[derive(Clone)]
struct Hall {
    events: Sender<Event>,
    next: Arc<AtomicU64>,
    /// Пока жив хоть один — сеть не закрыта
    _alive: mpsc::Sender<()>,
}

async fn visit(State(hall): State<Hall>, up: Result<WebSocketUpgrade, WebSocketUpgradeRejection>, req: Request) -> Response {
    match up {
        Ok(up) => {
            let max = skin::MAX_CHARS + 256;
            up.max_message_size(max).max_frame_size(max).on_upgrade(move |socket| talk(socket, hall))
        }
        Err(_) => web::answer(req.method(), req.uri().path()),
    }
}

/// Одно подключение от начала до конца
async fn talk(socket: WebSocket, hall: Hall) {
    let conn = hall.next.fetch_add(1, Ordering::Relaxed);
    let (line, mut wires) = mpsc::unbounded_channel();
    if hall.events.send(Event::Open(conn, Line::Net(line))).is_err() {
        return;
    }
    let (mut out, mut inp) = socket.split();
    let write = async {
        while let Some(mut wire) = wires.recv().await {
            // Всё, что накопилось за шаг, — одной отправкой
            loop {
                let m = match wire {
                    Wire::Text(text) => Message::Text(text),
                    Wire::Ping => Message::Ping(Vec::new().into()),
                    Wire::Close(code, reason) => {
                        let frame = CloseFrame { code, reason: reason.into() };
                        let _ = out.send(Message::Close(Some(frame))).await;
                        return sleep(GOODBYE).await;
                    }
                    Wire::Cut => return,
                };
                if out.feed(m).await.is_err() {
                    return;
                }
                match wires.try_recv() {
                    Ok(more) => wire = more,
                    Err(_) => break,
                }
            }
            if out.flush().await.is_err() {
                return;
            }
        }
    };
    let events = &hall.events;
    // Вернёт код, с которым закрыть; 0 — уже закрылось само
    let read = async {
        let (mut count, mut at, mut flood) = (0f64, Instant::now(), false);
        while let Some(m) = inp.next().await {
            let text = match m {
                Ok(Message::Text(text)) => text,
                Ok(Message::Binary(data)) => match Utf8Bytes::try_from(data) {
                    Ok(text) => text,
                    Err(_) => continue,
                },
                Ok(Message::Pong(_)) => {
                    let _ = events.send(Event::Heard(conn));
                    continue;
                }
                Ok(Message::Ping(_)) => continue,
                Ok(Message::Close(_)) => return 0,
                Err(e) => return if e.to_string().contains("too long") { TOO_BIG } else { 0 },
            };
            let now = Instant::now();
            count = (count - (now - at).as_secs_f64() * RATE).max(0.0) + 1.0;
            at = now;
            if count > BURST {
                if !flood {
                    let _ = events.send(Event::Flood(conn));
                }
                flood = true;
                continue;
            }
            let long = text.len() > MESSAGE_MAX;
            let m = parse_json(&text);
            if long && m.as_ref().is_some_and(|m| m["type"] != "skin") {
                return TOO_BIG;
            }
            if events.send(Event::Say { conn, m: m.and_then(|m| FromClient::parse(&m)), long }).is_err() {
                return 0;
            }
        }
        0
    };
    let code = tokio::select! {
        () = write => 0,
        code = read => code,
    };
    if code != 0 {
        let _ = out.send(Message::Close(Some(CloseFrame { code, reason: "".into() }))).await;
    }
    let _ = hall.events.send(Event::Gone(conn));
}
