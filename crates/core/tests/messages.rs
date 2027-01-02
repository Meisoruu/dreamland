//! Разбор сообщений сервера, ников и адресов сверяется с прежней игрой (эталон: golden/messages.mjs).

mod common;

use common::{alike, json};
use dreamland_core::math::Mulberry32;
use dreamland_core::protocol::from_server::FromServer;
use dreamland_core::protocol::{clean_chat, clean_nick, clean_text, is_lan_host, parse_address, parse_json, vpn_of};
use dreamland_core::skin::is_skin;
use serde_json::{Value, json};

fn rows(v: &Value) -> impl Iterator<Item = (&str, &Value)> {
    v.as_array().unwrap().iter().map(|r| (r[0].as_str().unwrap(), r))
}

/// Как сообщение уходит по сети, но без версии: прежняя игра её при разборе отбрасывает
fn written(m: &FromServer) -> Value {
    let mut v = m.to_json();
    v.as_object_mut().unwrap().remove("v");
    v
}

#[test]
fn messages_match() {
    let info = json("messages.json.gz");
    let mut wrong = Vec::new();
    for (text, row) in rows(&info["messages"]) {
        let mine = parse_json(text).and_then(|m| FromServer::parse(&m)).map_or(Value::Null, |m| written(&m));
        let mut was = row[1].clone();
        // Пещеры с алмазами прежняя игра не знала и считала их первыми
        if text.contains("\"caves\":4,") && was["caves"] == 1 {
            was["caves"] = json!(4);
        }
        // Третью землю — тоже
        if text.contains("\"land\":3,") && was["land"] == 1 {
            was["land"] = json!(3);
        }
        if text.contains("\"land\":4,") && was["land"] == 1 {
            was["land"] = json!(4);
        }
        // Приёмов Камнеспина — тоже: в её сообщениях их нет
        if was["type"] == "enemies" {
            was["moves"] = json!([]);
        }
        if !alike(&mine, &was) {
            wrong.push(format!("{text}\n  сейчас {mine}\n  было   {}", row[1]));
        }
        // Своё сообщение читается без потерь
        if !mine.is_null() {
            let again = FromServer::parse(&mine).unwrap_or_else(|| panic!("не читается своё: {mine}"));
            assert!(alike(&written(&again), &mine), "{mine}");
        }
    }
    let list: Vec<String> = wrong.iter().take(8).map(|w| w.chars().take(900).collect()).collect();
    assert!(wrong.is_empty(), "расхождений {}:\n{}", wrong.len(), list.join("\n"));
}

#[test]
fn texts_and_addresses_match() {
    let info = json("messages.json.gz");
    for (s, row) in rows(&info["clean"]) {
        assert_eq!(json!([s, clean_chat(s), clean_text(s, 20), clean_nick(s)]), *row);
    }
    for (host, row) in rows(&info["lan"]) {
        assert_eq!(json!([host, is_lan_host(host), vpn_of(host)]), *row);
    }
    for (s, row) in rows(&info["addresses"]) {
        let mine = match parse_address(s) {
            Ok(a) => json!({ "host": a.host, "port": a.port, "label": a.label }),
            Err(e) => json!({ "error": e }),
        };
        assert!(alike(&mine, &row[1]), "{s}: {mine}, а было {}", row[1]);
    }
    for (s, row) in rows(&info["skins"]) {
        assert_eq!(json!(is_skin(s)), row[1], "{} знаков", s.len());
    }
}

/// Случайные байты и испорченные сообщения: ни одного падения
#[test]
fn garbage_does_not_crash() {
    let info = json("messages.json.gz");
    let good: Vec<&str> = rows(&info["messages"]).map(|(t, _)| t).collect();
    let mut r = Mulberry32::new(5);
    for i in 0..150_000 {
        let mut bytes = if i % 3 == 0 {
            (0..r.below(200)).map(|_| r.below(256) as u8).collect()
        } else {
            good[r.below(good.len() as i32) as usize].as_bytes().to_vec()
        };
        for _ in 0..1 + r.below(6) {
            if !bytes.is_empty() {
                let k = r.below(bytes.len() as i32) as usize;
                bytes[k] = r.below(256) as u8;
            }
        }
        let text = String::from_utf8_lossy(&bytes);
        if let Some(m) = parse_json(&text).and_then(|m| FromServer::parse(&m)) {
            m.to_json();
        }
    }
}

/// Какашек прежняя игра не знала: записей нет, сверяем с самими собой
#[test]
fn poop_goes_there_and_back() {
    use dreamland_core::math::Point;
    let at = Point::new(1.5, -2.25, 3.0);
    for m in [
        FromServer::Poop { at, speed: Point::new(0.5, 15.0, -1.0) },
        FromServer::Splat { at, face: 5 },
        FromServer::Snowball { at, speed: Point::new(0.5, 15.0, -1.0) },
        FromServer::SnowHit(at),
        FromServer::PoopHit { id: 7, head: true, at },
    ] {
        assert_eq!(FromServer::parse(&written(&m)), Some(m));
    }
    let mut bad = written(&FromServer::Splat { at, face: 0 });
    bad["face"] = 6.into();
    assert_eq!(FromServer::parse(&bad), None, "такой грани нет");
}
