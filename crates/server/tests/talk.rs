//! Разговоры с прежним сервером: новый получает те же сообщения в то же время и отвечает каждому игроку то же самое.
//! В конце сверяется и то, что записано в мир.
//!
//! `TALK=target` — сверить с короткими записями, которые `golden/talk.mjs` снимает для разбора.

mod common;

use std::collections::BTreeMap;
use std::fs;

use common::{folder, open};
use dreamland_core::math::Mulberry32;
use dreamland_core::protocol::from_client::FromClient;
use dreamland_core::protocol::from_server::FromServer;
use dreamland_server::game::{Game, Options, Out};
use dreamland_server::store::{MAX_MODS, SaveNews};
use serde_json::{Map, Value, json};

/// Числа — дробные, пустых полей нет: так сообщения сравнимы
fn plain(v: &Value) -> Value {
    match v {
        Value::Number(n) => json!(n.as_f64()),
        Value::Array(a) => a.iter().map(plain).collect(),
        Value::Object(o) => {
            let kept = o.iter().filter(|(_, v)| !v.is_null()).map(|(k, v)| (k.clone(), plain(v)));
            Value::Object(kept.collect::<Map<_, _>>())
        }
        v => v.clone(),
    }
}

/// Чем отличаются — для сообщения об ошибке
fn differ(a: &Value, b: &Value, at: &str, out: &mut Vec<String>) {
    match (a, b) {
        (Value::Object(x), Value::Object(y)) => {
            for k in x.keys().chain(y.keys().filter(|k| !x.contains_key(*k))) {
                differ(&a[k], &b[k], &format!("{at}.{k}"), out);
            }
        }
        (Value::Array(x), Value::Array(y)) if x.len() == y.len() => {
            for i in 0..x.len() {
                differ(&x[i], &y[i], &format!("{at}[{i}]"), out);
            }
        }
        _ if a == b => {}
        _ => out.push(format!("{at}: было {a}, стало {b}")),
    }
}

/// Что прежняя игра писала в сообщения, а читать это некому
fn tidy(m: &mut Value) {
    match m["type"].as_str() {
        Some("welcome") => {
            m["resume"] = Value::Null; // ключ случайный
            m["pvp"] = Value::Null; // разрешены ли бои: клиент этого не смотрит
        }
        // Пустое здесь пишем и мы
        Some("join") => {
            m["crouch"] = Value::Null;
            m["worn"] = Value::Null;
        }
        Some("gesture") if m["place"] == false => m["place"] = Value::Null,
        Some("egg") => (m["id"], m["t"]) = (Value::Null, Value::Null), // летит сразу и без номера
        Some("enemies") => {
            m["ms"] = Value::Null; // сколько считался шаг
            // Погибший, по просьбе автора, падает не так, как в прежней игре: его место не сверяется
            for e in m["list"].as_array_mut().into_iter().flatten().filter(|e| e[8] == 0) {
                (e[2], e[3], e[4]) = (Value::Null, Value::Null, Value::Null);
            }
            // Приёмов Камнеспина прежняя игра тогда не знала
            if m["moves"].as_array().is_some_and(Vec::is_empty) {
                m["moves"] = Value::Null;
            }
        }
        _ => {}
    }
}

struct Talk {
    game: Game,
    keys: BTreeMap<String, String>,
    got: BTreeMap<u64, Vec<Value>>,
}

impl Talk {
    fn listen(&mut self) {
        for out in self.game.take_out() {
            let (to, m) = match out {
                Out::Send(_, FromServer::Burn(..)) => continue, // прежняя игра не говорила, сколько горит костёр
                Out::Send(to, m) => {
                    if let FromServer::Welcome(w) = &m
                        && let Some(key) = &w.resume
                    {
                        self.keys.insert(w.nick.clone(), key.clone());
                    }
                    (to, m.to_json())
                }
                Out::Close(conn, code, reason) => (vec![conn], json!({ "close": code, "reason": reason })),
                Out::Cut(conn) => (vec![conn], json!({ "cut": 1 })),
                Out::Ping(to) => (to, json!({ "ping": 1 })),
                Out::Save(save) => {
                    let done = save.run();
                    self.game.land.world.saved(done);
                    continue;
                }
            };
            for conn in to {
                self.got.entry(conn).or_default().push(m.clone());
            }
        }
    }

    fn hear(&mut self, conn: u64, m: &Value, real: f64) {
        let mut m = m.clone();
        if let Some(nick) = m["resume"].as_str().and_then(|r| r.strip_prefix("ключ ")) {
            m["resume"] = json!(self.keys[nick]);
        }
        match FromClient::parse(&m) {
            Some(m) => self.game.receive(conn, m, real),
            None => self.game.heard(conn, real),
        }
    }
}

/// true — сошлось всё
fn replay(run: &Value) -> bool {
    let name = run["name"].as_str().unwrap();
    let dir = folder(&format!("talk-{name}"));
    fs::write(dir.join("level.json"), run["level"].to_string()).unwrap();
    for (file, data) in run["files"].as_object().unwrap() {
        let path = dir.join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, dreamland_core::base64::decode(data.as_str().unwrap()).unwrap()).unwrap();
    }
    let max = run["max"].as_u64().map_or(MAX_MODS, |n| n as usize);
    let start = run["start"].as_f64().unwrap();
    let options = Options {
        local: run["local"] == true,
        token: run["token"].as_str().map(str::to_owned),
        natural: run["natural"] == true,
        classic: true, // у прежней игры коровы жили по-овечьи
        seed: run["seed"].as_u64().unwrap() as u32,
        ..Options::default()
    };
    let mut world = open(&dir, max).unwrap();
    world.without_diamonds();
    let mut game = Game::new(world, options, start);
    game.land.old_rules = true; // живого дёрна и саженцев в прежней игре не было
    let mut talk = Talk { game, keys: BTreeMap::new(), got: BTreeMap::new() };
    let mut wrong = 0;
    for (i, e) in run["log"].as_array().unwrap().iter().enumerate() {
        let (t, what) = (e[0].as_f64().unwrap(), e[1].as_str().unwrap());
        let (conn, real) = (e[2].as_u64().unwrap_or(0), start + t);
        match what {
            "connect" => talk.game.connect(conn, false, real),
            "local" => talk.game.connect(conn, true, real),
            "gone" => talk.game.disconnect(conn, real),
            "msg" => talk.hear(conn, &e[3], real),
            "lan" => assert!(talk.game.open_lan(real)),
            "tick" => talk.game.step(real),
            what => panic!("{what}"),
        }
        talk.listen();
        let mut old: BTreeMap<u64, Vec<Value>> = BTreeMap::new();
        for part in e[4].as_array().unwrap() {
            for conn in part[0].as_array().unwrap() {
                old.entry(conn.as_u64().unwrap()).or_default().extend(part[1].as_array().unwrap().iter().cloned());
            }
        }
        let got = std::mem::take(&mut talk.got);
        let before = wrong;
        for conn in old.keys().chain(got.keys().filter(|c| !old.contains_key(*c))) {
            let none = Vec::new();
            let (a, b) = (old.get(conn).unwrap_or(&none), got.get(conn).unwrap_or(&none));
            for k in 0..a.len().max(b.len()) {
                let (mut x, mut y) = (a.get(k).cloned().unwrap_or(Value::Null), b.get(k).cloned().unwrap_or(Value::Null));
                tidy(&mut x);
                tidy(&mut y);
                let mut list = Vec::new();
                differ(&plain(&x), &plain(&y), "", &mut list);
                if !list.is_empty() {
                    wrong += 1;
                    list.truncate(6);
                    let kind = |v: &Value| v["type"].as_str().unwrap_or("—").to_owned();
                    let cut = |v: &Value| v.to_string().chars().take(900).collect::<String>();
                    println!("{name} №{i} {t} мс {what} {}: игроку {conn}, {k}-е", cut(&e[3]));
                    println!("  {} / {}: {}", kind(&x), kind(&y), list.join("; "));
                    if kind(&x) != kind(&y) {
                        println!("  было {}\n  стало {}", cut(&x), cut(&y));
                    }
                    break;
                }
            }
        }
        if what == "tick" {
            let next = Mulberry32::clone(&talk.game.random).next();
            if next != e[5].as_f64().unwrap() {
                wrong += 1;
                println!("{name} №{i} {t} мс: случайные числа разошлись");
            }
        }
        if wrong > before {
            return false;
        }
    }
    assert_eq!(talk.game.save_now(), SaveNews::Saved);
    let mut level: Value = serde_json::from_slice(&fs::read(dir.join("level.json")).unwrap()).unwrap();
    // Саженцев прежняя игра не знала: у нас они записаны пустыми списками
    for key in ["saplings", "woods"] {
        assert_eq!(level.as_object_mut().unwrap().remove(key), Some(json!([])));
    }
    let mut saved = run["saved"].clone();
    for kitchen in saved["farm"]["kitchens"].as_array_mut().into_iter().flatten() {
        kitchen[1]["last"] = Value::Null; // что показали последним: после входа всё равно показывают заново
    }
    let mut list = Vec::new();
    differ(&plain(&saved), &plain(&level), "level", &mut list);
    list.truncate(20);
    for line in &list {
        println!("{name}: {line}");
    }
    println!("{name}: {} событий", run["log"].as_array().unwrap().len());
    list.is_empty()
}

fn check(name: &str) {
    let short = std::env::var("TALK").is_ok();
    let run = common::json(&format!("{}talk-{name}.json.gz", if short { "../target/" } else { "" }));
    // Записано на сообщениях 30; в 31 добавились только алмазы, а здесь
    // «diamond» был выдуманным предметом. Отказы с тех пор на «ты»
    let now = run
        .to_string()
        .replace("\"v\":30,", "\"v\":35,")
        .replace("у сервера 30", "у сервера 35")
        .replace(", у вас ", ", у тебя ")
        .replace("Скачайте одинаковую версию.", "Нужна одинаковая версия.")
        .replace("Хост выгнал вас с сервера.", "Хозяин исключил тебя из мира.")
        .replace("\"id\":\"diamond\"", "\"id\":\"нет такого\"");
    let run: Value = serde_json::from_str(&now).expect("разговор");
    assert!(replay(&run), "ответы разошлись");
}

#[test]
fn build() {
    check("build");
}

#[test]
fn survive() {
    check("survive");
}

#[test]
fn night() {
    check("night-bear"); // в первой записи Камнеспин ещё бил одной волной, а медведя не было
}

#[test]
fn single() {
    check("single");
}

#[test]
fn farm() {
    check("farm");
}

#[test]
fn words() {
    check("words");
}

#[test]
fn sleep() {
    check("sleep");
}

#[test]
fn exact() {
    check("exact");
}
