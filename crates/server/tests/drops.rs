//! Вещи на земле, места гибели и часы — как у прежней игры.

mod common;

use common::{alike, json, list, world};
use dreamland_core::blocks::shapes::World;
use dreamland_core::items::Stack;
use dreamland_core::items::inventory::{Inventory, clean_stack};
use dreamland_core::math::{Mulberry32, Point};
use dreamland_server::clock::Clock;
use dreamland_server::drops::Drops;
use dreamland_server::graves::Graves;
use serde_json::{Value, json};

fn num(v: &Value) -> f64 {
    v.as_f64().unwrap()
}
fn int(v: &Value) -> i32 {
    v.as_i64().unwrap() as i32
}
fn point(v: &[Value]) -> Point {
    Point::new(num(&v[0]), num(&v[1]), num(&v[2]))
}
fn stack(v: &Value) -> Stack {
    clean_stack(v).unwrap()
}

fn replay(n: usize) {
    let gold = json("drops.json.gz");
    let run = &gold["runs"][n];
    let mut w = world(&format!("drops{n}"), &run["level"]);
    let mut random = Mulberry32::new(int(&run["level"]["seed"]) as u32 + 2);
    let (mut drops, mut graves) = (Drops::default(), Graves::default());
    for (i, s) in list(&run["steps"]).iter().enumerate() {
        let here = format!("мир {n}, шаг {i}");
        let (dt, now, near) = (num(&s[0]), num(&s[1]), s[2].as_bool().unwrap());
        graves.news.clear();
        for a in list(&s[3]) {
            let v = list(a);
            match v[0].as_str().unwrap() {
                "spawn" => {
                    drops.spawn(now, stack(&v[1]), point(&v[2..]), point(&v[5..]), num(&v[8]));
                }
                "die" => {
                    let stacks: Vec<Stack> = list(&v[5]).iter().map(stack).collect();
                    graves.add(&w, &mut drops, now, v[1].as_str().unwrap(), point(&v[2..]), &stacks, &mut random);
                }
                "set" => {
                    w.set(int(&v[1]), int(&v[2]), int(&v[3]), int(&v[4]) as u16);
                }
                "take" => assert!(drops.list.remove(&int(&v[1])).is_some(), "{here}"),
                _ => {
                    (drops, graves) = (Drops::default(), Graves::default());
                    graves.load(&mut drops, now, &v[1]);
                }
            }
        }
        let done = drops.step(&w, now, dt, |_| near);
        let ids: Vec<i32> = graves.list.keys().copied().collect();
        graves.refresh(&drops, ids);
        if !s[8].is_null() {
            for (e, was) in drops.list.values().zip(list(&s[8])) {
                let now = json!([e.id, e.st.item.name(), e.st.n, e.st.d, e.at.x, e.at.y, e.at.z]);
                assert!(alike(&now, was), "{here}\nсейчас {now}\nбыло   {was}");
            }
        }
        assert_eq!(json!([done.moved, done.gone, drops.list.len()]), json!([s[4], s[5], s[6]]), "{here}");
        let sum: f64 = drops
            .list
            .values()
            .map(|e| {
                let place = e.at.x + e.at.y * 2.0 + e.at.z + e.v.x + e.v.y + e.v.z;
                let ids = f64::from(e.id) + f64::from(e.grave.unwrap_or(0)) * 3.0 + f64::from(e.st.n);
                place + ids + e.born + e.pick_at + f64::from(u8::from(e.rest))
            })
            .sum();
        assert!((sum - num(&s[7])).abs() < 1e-6, "{here}: сумма {sum}, была {}", s[7]);
        assert_eq!(json!(graves.news), s[9], "{here}: новости");
        let view = ["Аня", "Боря"]
            .map(|k| graves.view(&drops, k).iter().map(|(id, p, n)| json!([id, p.x, p.y, p.z, n])).collect::<Vec<_>>());
        assert!(alike(&json!(view), &s[10]), "{here}: метки\nсейчас {view:?}\nбыло   {}", s[10]);
        assert_eq!(random.clone().next(), num(&s[11]), "{here}: случайности");
    }
    assert!(alike(&graves.save(&drops), &run["end"]));
}

#[test]
fn first_world_matches() {
    replay(0);
}
#[test]
fn second_world_matches() {
    replay(1);
}
#[test]
fn third_world_matches() {
    replay(2);
}

#[test]
fn everything_is_taken_from_the_dead() {
    for t in list(&json("drops.json.gz")["takes"]) {
        let mut inv = Inventory::unpack(&t[0]);
        let out: Vec<Value> = inv.take_all().iter().map(|s| json!([s.item.name(), s.n])).collect();
        assert_eq!(json!(out), t[1]);
        assert_eq!(inv.pack(), t[2]);
    }
}

#[test]
fn clock_matches() {
    let mut c = Clock::new(1000.0);
    for t in list(&json("drops.json.gz")["ticks"]) {
        let real = num(&t[2]);
        let got = match t[0].as_str().unwrap() {
            "pause" => {
                c.pause(t[1].as_bool().unwrap(), real);
                f64::from(u8::from(c.paused()))
            }
            "reset" => {
                c.reset(real);
                0.0
            }
            _ => c.step(real),
        };
        assert_eq!((got, c.now()), (num(&t[3]), num(&t[4])), "{t}");
    }
}

/// Испорченные места гибели в файле мира не мешают его открыть
#[test]
fn garbage_does_not_crash() {
    let gold = json("drops.json.gz");
    let w = world("drops-garbage", &gold["runs"][0]["level"]);
    let good =
        json!([{"nick": "Аня", "x": 1.5, "y": 60, "z": 2, "items": [["stone", 3, 0, 1, 60, 2], ["planks", 2, 0, 1, 60, 2]]}]);
    let junk = [json!(null), json!(-1), json!(1e300), json!("x"), json!([]), json!({}), json!([["stone", 1e9]]), json!(0.5)];
    let keys = ["nick", "x", "y", "z", "items"];
    let mut r = Mulberry32::new(9);
    for _ in 0..4000 {
        let mut bad = good.clone();
        for _ in 0..=r.below(2) {
            let v = junk[r.below(junk.len() as i32) as usize].clone();
            let (k, i) = (keys[r.below(5) as usize], r.below(6) as usize);
            match bad[0]["items"].as_array_mut().filter(|_| r.next() < 0.6) {
                Some(l) if !l.is_empty() && l[0].is_array() && i < l[0].as_array().unwrap().len() => l[0][i] = v,
                _ => bad[0][k] = v,
            }
        }
        let (mut drops, mut graves) = (Drops::default(), Graves::default());
        graves.load(&mut drops, 0.0, &bad);
        drops.step(&w, 1.0, 0.05, |_| true);
        let ids: Vec<i32> = graves.list.keys().copied().collect();
        graves.refresh(&drops, ids);
        assert!(graves.save(&drops).is_array());
    }
}
