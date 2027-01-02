//! Сообщения игроков серверу: что принимается, что отбрасывается, и что будет на случайный мусор.

use dreamland_core::items::inventory::{Action, Button, From};
use dreamland_core::math::Mulberry32;
use dreamland_core::protocol::from_client::{CHUNKS_MAX, FarmOp, FromClient, InvOp, Start, UseAct};
use dreamland_core::protocol::parse_json;
use serde_json::{Value, json};

/// Всё, что шлёт прежняя игра (значения — как в её `net.send`)
fn good() -> Vec<Value> {
    vec![
        json!({"type":"hello","v":30,"nick":"Вася","resume":"a0b1","token":"t"}),
        json!({"type":"difficulty","value":"hard"}),
        json!({"type":"farm","slot":3,"op":"till","id":null,"x":-5,"y":60,"z":7}),
        json!({"type":"farm","slot":3,"op":"fill","x":-5,"y":60,"z":7}),
        json!({"type":"farm","slot":3,"op":"pour","x":-5,"y":60,"z":7}),
        json!({"type":"farm","slot":3,"op":"use","x":-5,"y":60,"z":7}),
        json!({"type":"farm","slot":0,"op":"animal","id":12}),
        json!({"type":"farm","slot":0,"op":"throw"}),
        json!({"type":"farm","slot":0,"op":"throw","power":1.25}),
        json!({"type":"farm","slot":8,"op":"eat"}),
        json!({"type":"farm","slot":8,"op":"finish"}),
        json!({"type":"farm","slot":8,"op":"cancel"}),
        json!({"type":"home","x":1,"y":60,"z":2}),
        json!({"type":"wake"}),
        json!({"type":"chestMove","chest":true,"token":4,"seq":19,"slot":40,"op":"click","button":"right"}),
        json!({"type":"chestMove","chest":true,"token":4,"seq":20,"slot":3,"op":"shift"}),
        json!({"type":"chestClose"}),
        json!({"type":"shear","id":4,"slot":2}),
        json!({"type":"pause","on":true}),
        json!({"type":"caveVisit","x":10,"y":20,"z":-30}),
        json!({"type":"swing","slot":5}),
        json!({"type":"move","x":1.25,"y":64.5,"z":-3.75,"yaw":1.5,"pitch":-0.25,"sn":1,"slot":4}),
        json!({"type":"move","x":1.25,"y":64.5,"z":-3.75,"yaw":1.5,"pitch":-0.25,"sn":2.5,"slot":4}),
        json!({"type":"chunks","list":[[1,-2],[0,5]]}),
        json!({"type":"set","x":1,"y":60,"z":2,"b":"stone","slot":0,"seq":8}),
        json!({"type":"set","x":1,"y":60,"z":2,"b":"torch","slot":0,"seq":8,"wall":2,"up":true}),
        json!({"type":"chat","text":"привет"}),
        json!({"type":"ping","t":123.5,"rtt":40.4}),
        json!({"type":"kick","nick":"Боря"}),
        json!({"type":"respawn"}),
        json!({"type":"respawn","by":3}),
        json!({"type":"attack","id":3,"slot":1}),
        json!({"type":"hitEnemy","id":3,"slot":1}),
        json!({"type":"hitSheep","id":3,"slot":1}),
        json!({"type":"enemyDebug","open":true,"aggressive":false,"spawn":"dusk"}),
        json!({"type":"dig","x":1,"y":60,"z":2}),
        json!({"type":"inv","seq":3,"op":"click","slot":4,"button":"right"}),
        json!({"type":"inv","seq":3,"op":"shift","slot":4}),
        json!({"type":"inv","seq":3,"op":"close"}),
        json!({"type":"inv","seq":3,"op":"creative","id":"stone"}),
        json!({"type":"inv","seq":3,"op":"creativeSet","slot":2,"id":"stone"}),
        json!({"type":"inv","seq":3,"op":"drop","slot":"cursor","all":true}),
        json!({"type":"inv","seq":3,"op":"equip","slot":9}),
        json!({"type":"inv","seq":3,"op":"stationCraft","recipe":"bread","x":1,"y":60,"z":2}),
        json!({"type":"useStart","act":"drink","slot":1}),
        json!({"type":"useStart","act":"sip","slot":1,"x":1,"y":60,"z":2}),
        json!({"type":"useStop"}),
        json!({"type":"use","act":"fuel","x":1,"y":60,"z":2,"slot":1,"seq":5}),
        json!({"type":"use","act":"sip","x":1,"y":60,"z":2}),
        json!({"type":"hp","v":17,"rev":2}),
    ]
}

fn parse(m: Value) -> Option<FromClient> {
    FromClient::parse(&m)
}

#[test]
fn everything_the_game_sends_is_understood() {
    for m in good() {
        let mine = FromClient::parse(&m).unwrap_or_else(|| panic!("не разобрано: {m}"));
        let back = mine.to_json();
        assert_eq!(FromClient::parse(&back).as_ref(), Some(&mine), "{m}\n{back}");
        // Ничего из присланного не потерялось и не исказилось
        for (k, v) in m.as_object().unwrap() {
            let extra = v.is_null() || k == "chest" || k == "rtt";
            let same = v == &back[k] || v.as_f64().is_some_and(|n| back[k].as_f64() == Some(n));
            assert!(extra || same, "{k}: {m}\n{back}");
        }
    }
}

#[test]
fn values_are_read_right() {
    assert_eq!(
        parse(json!({"type":"inv","seq":3,"op":"drop","slot":"cursor","all":1})),
        Some(FromClient::Inv { seq: Some(3), op: Some(InvOp::Bag(Action::Drop(From::Cursor, false))) })
    );
    assert_eq!(
        parse(json!({"type":"chestMove","token":1,"seq":2,"slot":3,"op":"click"})),
        Some(FromClient::ChestMove { token: 1, seq: 2, slot: 3, click: Some(Button::Left) })
    );
    let Some(FromClient::Ping { rtt, .. }) = parse(json!({"type":"ping","t":1,"rtt":123456.7})) else { panic!() };
    assert_eq!(rtt, Some(9999));
    let Some(FromClient::Chat(text)) = parse(json!({"type":"chat","text":"  a\u{200b}  b\n"})) else { panic!() };
    assert_eq!(text, "a b");
    let Some(FromClient::Hello(h)) = parse(json!({"type":"hello","v":"30","nick":" <b> "})) else { panic!() };
    assert_eq!((h.v, h.nick.as_str()), (None, "b"));
    assert_eq!(
        parse(json!({"type":"farm","slot":1,"op":"plant","x":0,"y":1,"z":0})),
        Some(FromClient::Farm { slot: 1, op: FarmOp::Touch([0, 1, 0]) })
    );
    assert!(UseAct::Drink.answered() && !UseAct::Sip.answered());
}

/// Сообщение с негодной частью всё же доходит, если серверу надо ответить; иначе отбрасывается
#[test]
fn bad_parts_are_refused() {
    let bad_cells = [
        json!(1.5),
        json!(null),
        json!("1"),
        json!(1e9),
        json!(-1e300),
        json!([1]),
        json!({}),
        json!(true),
        json!(2_147_483_648u64),
    ];
    for c in &bad_cells {
        for t in ["home", "dig", "caveVisit"] {
            assert_eq!(parse(json!({"type":t,"x":c,"y":60,"z":0})), None, "{t} {c}");
        }
        let Some(FromClient::Set(s)) = parse(json!({"type":"set","x":c,"y":60,"z":0,"b":"stone","seq":7})) else { panic!("{c}") };
        assert_eq!((s.seq, s.cell), (Some(7), None));
        for t in ["swing", "farm"] {
            let m = json!({"type":t,"slot":if c.is_number() { json!(9) } else { c.clone() },"op":"eat"});
            assert_eq!(parse(m), None, "{t} {c}");
        }
    }
    for y in [0, -1, 124, 1000] {
        assert_eq!(parse(json!({"type":"home","x":0,"y":y,"z":0})), None, "высота {y}");
    }
    let Some(FromClient::Move(m)) = parse(json!({"type":"move","x":1e9,"y":60,"z":0,"yaw":0,"pitch":0,"sn":77})) else {
        panic!()
    };
    assert_eq!((m.at, m.crouch, m.climb, m.slot), (None, false, 0.0, None));
    assert_eq!(parse(json!({"type":"move","x":1,"y":60,"z":0,"yaw":null,"pitch":0})), None);
    // Поставил блок и износ — внутренние действия: по сети их не принимаем
    for op in ["use", "wear", "constructor", "", "Click"] {
        let m = parse(json!({"type":"inv","seq":4,"op":op,"slot":0}));
        assert_eq!(m, Some(FromClient::Inv { seq: Some(4), op: None }), "{op}");
    }
    for m in [json!({"act":"sip","slot":9,"x":0,"y":5,"z":0}), json!({"act":"drink","slot":-1}), json!({"act":"eat","slot":1})] {
        let mut m = m;
        m["type"] = "useStart".into();
        assert_eq!(parse(m), Some(FromClient::UseStart(None::<Start>)));
    }
    for v in [json!(-1), json!(21), json!(3.5), json!("5"), json!(null)] {
        assert_eq!(parse(json!({"type":"hp","v":v,"rev":0})), None);
    }
    assert_eq!(parse(json!({"type":"difficulty","value":"constructor"})), Some(FromClient::Difficulty(None)));
    assert_eq!(parse(json!({"type":"skin","data":"AAAA"})), None);
    for m in [json!(null), json!([]), json!("move"), json!({}), json!({"type":5}), json!({"type":"constructor"})] {
        assert_eq!(parse(m), None);
    }
}

#[test]
fn too_many_chunks_are_cut() {
    let mut list: Vec<Value> = (0..200).map(|i| json!([i, 0])).collect();
    list[1] = json!([5000, 0]);
    list[2] = json!("0,0");
    list[3] = json!([1.5, 2]);
    list[4] = json!([7]);
    let Some(FromClient::Chunks(got)) = parse(json!({"type":"chunks","list":list})) else { panic!() };
    assert_eq!(got.len(), CHUNKS_MAX - 4);
    assert_eq!(got[..2], [[0, 0], [5, 0]]);
    assert_eq!(parse(json!({"type":"chunks","list":{"0":[1,1]}})), None);
}

/// Подменённые значения и случайные байты: ни одного падения, а понятое читается так же и второй раз
#[test]
fn garbage_does_not_crash() {
    let good = good();
    let junk = [
        json!(null),
        json!(true),
        json!(-0.0),
        json!(-1),
        json!(0.5),
        json!(9),
        json!(1e300),
        json!(-1e300),
        json!(i64::MIN),
        json!(u64::MAX),
        json!(""),
        json!("cursor"),
        json!("ё\u{0}😀"),
        json!([]),
        json!([[]]),
        json!([null, 1]),
        json!({}),
        json!({"id": 1}),
        json!("x".repeat(5000)),
    ];
    let mut r = Mulberry32::new(17);
    let mut kept = 0;
    let mut check = |m: &Value| {
        if let Some(a) = FromClient::parse(m) {
            let back = a.to_json();
            assert_eq!(FromClient::parse(&back), Some(a), "{m}\n{back}");
            kept += 1;
        }
    };
    for _ in 0..120_000 {
        let mut m = good[r.below(good.len() as i32) as usize].clone();
        let keys: Vec<String> = m.as_object().unwrap().keys().cloned().collect();
        for _ in 0..=r.below(3) {
            let k = &keys[r.below(keys.len() as i32) as usize];
            if k != "type" || r.below(10) == 0 {
                m[k] = junk[r.below(junk.len() as i32) as usize].clone();
            }
        }
        check(&m);
    }
    for i in 0..120_000 {
        let mut bytes: Vec<u8> = if i % 4 == 0 {
            (0..r.below(200)).map(|_| r.below(256) as u8).collect()
        } else {
            good[r.below(good.len() as i32) as usize].to_string().into_bytes()
        };
        for _ in 0..1 + r.below(5) {
            if !bytes.is_empty() {
                let k = r.below(bytes.len() as i32) as usize;
                bytes[k] = r.below(256) as u8;
            }
        }
        if let Some(m) = parse_json(&String::from_utf8_lossy(&bytes)) {
            check(&m);
        }
    }
    assert!(kept > 50_000, "понятых мало: {kept}");
}
