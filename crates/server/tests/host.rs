//! Мир в своём потоке: вход из этой же программы, сеть, поиск игр, замок папки, спасение мира при сбое.

mod common;

use std::io::{Read, Write};
use std::net::{Ipv4Addr, TcpStream};
use std::path::Path;
use std::time::{Duration, Instant};

use common::folder;
use dreamland_core::blocks::shapes::Blocks;
use dreamland_core::blocks::{AIR, STONE};
use dreamland_core::config::PROTOCOL;
use dreamland_core::protocol::from_client::{FromClient, Hello, Set};
use dreamland_core::protocol::from_server::FromServer;
use dreamland_server::game::Options;
use dreamland_server::host::{Local, Notice, Open, Server, Setup};
use dreamland_server::lock;
use dreamland_server::net::lan;
use dreamland_server::store::WorldStore;

const HOME: Open = Open { host: Ipv4Addr::LOCALHOST, port: 0, name: None };

fn start(dir: &Path, local: bool) -> Server {
    let options = Options { local, creative: true, natural: false, seed: 12345, ..Options::default() };
    Server::start(Setup::new(dir.into(), options)).unwrap()
}

fn wait<T>(who: &Local, mut want: impl FnMut(FromServer) -> Option<T>) -> T {
    let until = Instant::now() + Duration::from_secs(10);
    loop {
        let m = who.messages.recv_timeout(until - Instant::now()).expect("сервер молчит");
        if let Some(t) = want(m) {
            return t;
        }
    }
}

fn put(who: &Local, [x, y, z]: [i32; 3], id: u16) {
    let set = Set { seq: Some(1), cell: Some([x, y, z]), block: Some(id), slot: Some(2), wall: None, up: false };
    who.send(FromClient::Set(set));
}

/// Войти и поставить камень рядом с собой
fn build(who: &Local) -> [i32; 3] {
    who.send(FromClient::Hello(Hello { v: Some(i64::from(PROTOCOL)), nick: "Аня".into(), resume: None, token: None }));
    let pos = wait(who, |m| match m {
        FromServer::Welcome(w) => Some(w.at),
        _ => None,
    });
    let at = [pos.x.floor() as i32 + 1, pos.y.floor() as i32 + 3, pos.z.floor() as i32];
    who.send(FromClient::Chunks(vec![[at[0] >> 4, at[2] >> 4]]));
    wait(who, |m| matches!(m, FromServer::Chunk { .. }).then_some(()));
    put(who, at, AIR); // мир случайный: там бывает листва, а в занятую клетку камень не ставится
    put(who, at, STONE);
    wait(who, |m| matches!(m, FromServer::Block(cell, STONE) if cell == at).then_some(()));
    at
}

fn block(dir: &Path, [x, y, z]: [i32; 3]) -> u16 {
    WorldStore::open(dir, None).unwrap().get(x, y, z)
}

#[test]
fn one_program() {
    let dir = folder("host-one");
    let server = start(&dir, true);
    let who = server.connect();
    let at = build(&who);
    assert!(server.save_now());
    assert!(matches!(server.notices.recv_timeout(Duration::from_secs(1)), Ok(Notice::Saved(_))));
    assert_eq!(block(&dir, at), STONE);
    put(&who, at, AIR);
    assert!(server.stop());
    // Мир закрылся — канал хозяина тоже
    while let Ok(m) = who.messages.recv_timeout(Duration::from_secs(1)) {
        drop(m);
    }
    assert_eq!(block(&dir, at), AIR);
}

/// Сбой в потоке мира: он записан, хозяин об этом знает, запустить можно снова
#[test]
fn crash() {
    let dir = folder("host-crash");
    let server = start(&dir, true);
    let who = server.connect();
    let at = build(&who);
    server.crash();
    let news = std::iter::from_fn(|| server.notices.recv_timeout(Duration::from_secs(5)).ok());
    let why =
        news.into_iter().find_map(|n| if let Notice::Crashed(why, saved) = n { Some((why, saved.is_some())) } else { None });
    assert_eq!(why, Some(("проверка сбоя".into(), true)));
    assert!(!server.save_now() && !server.stop());
    assert_eq!(block(&dir, at), STONE);
    let again = start(&dir, true);
    build(&again.connect());
    assert!(again.stop());
}

fn ask(port: u16, text: &str) -> String {
    let mut io = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
    io.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    write!(io, "{text} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n").unwrap();
    let mut out = Vec::new();
    io.read_to_end(&mut out).unwrap();
    String::from_utf8_lossy(&out).into_owned()
}

#[test]
fn network() {
    let dir = folder("host-net");
    let mut server = start(&dir, true);
    // Хозяин ещё не вошёл — открывать нечего
    assert_eq!(server.open_lan(HOME), Err("Мир пока недоступен.".into()));
    let who = server.connect();
    build(&who);
    let name = "Мир проверки";
    let port = server.open_lan(Open { name: Some(name.into()), ..HOME }).unwrap();
    assert_eq!(server.open_lan(HOME), Ok(port), "второй раз — тот же порт");

    let page = ask(port, "GET /");
    assert!(page.starts_with("HTTP/1.1 200") && page.contains("text/html; charset=utf-8") && page.contains("<html"), "{page}");
    let page = ask(port, "HEAD /js/game.js");
    assert!(page.starts_with("HTTP/1.1 200") && page.contains("text/javascript") && page.ends_with("\r\n\r\n"), "{page}");
    assert!(ask(port, "GET /../server/server.mjs").starts_with("HTTP/1.1 404"));
    assert!(ask(port, "GET /%zz").starts_with("HTTP/1.1 400"));
    let page = ask(port, "POST /");
    assert!(page.starts_with("HTTP/1.1 405") && page.to_lowercase().contains("allow: get, head"), "{page}");

    // Порт занят другим миром
    let mut other = start(&folder("host-net-2"), false);
    assert!(other.listen(Open { port, ..HOME }).unwrap_err().starts_with(&format!("Порт {port} занят")));

    let found = lan::find(Duration::from_millis(700), lan::PORT, &[Ipv4Addr::LOCALHOST]).unwrap();
    let game = found.iter().find(|g| g.name == name).expect("мир не нашёлся в сети");
    assert_eq!((game.port, game.players, game.max, game.same), (port, 1, 16, true));

    assert!(server.stop());
    assert!(TcpStream::connect((Ipv4Addr::LOCALHOST, port)).is_err(), "порт свободен");
}

#[test]
fn replies() {
    let good = r#"{"game":"dreamland","id":"0123456789abcdef","v":36,"version":"1.2.3","max":16,"name":" Мой  мир ","port":25565,"players":3}"#;
    let ip = "192.168.1.7".parse().unwrap();
    let game = lan::parse_reply(good.as_bytes(), ip).unwrap();
    assert_eq!((game.name.as_str(), game.port, game.players, game.max, game.same), ("Мой мир", 25565, 3, 16, true));
    let change = |a: &str, b: &str| lan::parse_reply(good.replace(a, b).as_bytes(), ip);
    assert!(!change(":36", ":35").unwrap().same);
    assert_eq!(change(" Мой  мир ", " ").unwrap().name, "Мир");
    assert_eq!(change("\"players\":3", "\"players\":-3").unwrap().players, 0);
    for (a, b) in [
        ("dreamland", "другая"),
        ("0123456789abcdef", "0123"),
        ("abcdef", "ABCDEF"),
        ("25565", "0"),
        ("25565", "70000"),
        ("{", ""),
    ] {
        assert_eq!(change(a, b), None, "{b}");
    }
    assert_eq!(lan::parse_reply(good.as_bytes(), "8.8.8.8".parse().unwrap()), None);
    assert!(lan::targets().contains(&Ipv4Addr::LOCALHOST));
}

#[test]
fn folder_lock() {
    let dir = folder("host-lock");
    let lock = lock::take(&dir).unwrap().expect("папка свободна");
    assert!(lock::take(&dir).unwrap().is_none(), "вторая игра не пройдёт");
    drop(lock);
    assert!(!dir.join("lockfile").exists());
    std::fs::write(dir.join("lockfile"), "").unwrap(); // остался после сбоя — не мешает
    assert!(lock::take(&dir).unwrap().is_some());
    assert!(lock::take(&dir.join("нет такой папки")).is_err());
}
