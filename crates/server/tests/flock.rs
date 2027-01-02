//! Стада и хозяйство: те же животные, те же решения, те же случайности, что у прежней игры.

mod common;

use common::{alike, json, list, world};
use dreamland_core::blocks::shapes::{Blocks, World};
use dreamland_core::blocks::{DIRT, GRASS};
use dreamland_core::items::Item;
use dreamland_core::js;
use dreamland_core::math::{Mulberry32, Point, cos, sin};
use dreamland_core::mobs::sheep::Watcher;
use dreamland_core::world::generator::Spawn;
use dreamland_server::sheep::Flock;
use dreamland_server::stock::{Barn, Effect, Hand, Stock};
use serde_json::{Value, json};

fn num(v: &Value) -> f64 {
    v.as_f64().unwrap()
}
fn int(v: &Value) -> i32 {
    v.as_i64().unwrap() as i32
}
fn cell(v: &Value) -> [i32; 3] {
    [int(&v[0]), int(&v[1]), int(&v[2])]
}

/// Действия хозяйства — в том же виде, в каком их записал эталон
fn told(e: &Effect) -> Option<Value> {
    Some(match e {
        Effect::Fx(p, name) => json!(["fx", p, name]),
        Effect::Egg(e) => json!(["egg", e.id, e.at.x, e.at.y, e.at.z, e.speed.x, e.speed.y, e.speed.z]),
        Effect::Spend { slot, give } => json!(["spend", slot, give]),
        Effect::Drop(p, st) => json!(["drop", p, st.item.name(), st.n]),
        Effect::Dung { .. } => unreachable!("прежние коровы этого не умели"),
        Effect::Dirty => return None,
    })
}

/// Совпадает с точностью до миллиардной
fn near(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(a), Value::Number(b)) => (a.as_f64().unwrap() - b.as_f64().unwrap()).abs() <= 1e-9,
        (Value::Array(a), Value::Array(b)) => a.len() == b.len() && a.iter().zip(b).all(|(a, b)| near(a, b)),
        _ => a == b,
    }
}

fn replay(n: usize, run: &Value, feeds: &[Option<Item>]) {
    let seed = int(&run["seed"]);
    let mut w = world(&format!("flock{n}"), &run["level"]);
    let mut random = Mulberry32::new(seed as u32 + 1);
    // Записи сделала прежняя игра: коровы в ней жили по-овечьи
    let mut flock = Flock::classic(seed);
    let mut herds = Vec::new();
    let (x, z) = (int(&run["center"][0]), int(&run["center"][1]));
    assert_eq!(Spawn { ..w.spawn }, w.generator.find_spawn());
    for cx in x - 9..=x + 9 {
        for cz in z - 9..=z + 9 {
            let h = flock.on_chunk(&w, cx, cz);
            if !h.is_empty() {
                herds.push(json!([cx, cz, h]));
            }
        }
    }
    assert_eq!(Value::from(herds), run["herds"], "стада мира {n}");
    let troughs: Vec<[i32; 3]> = list(&run["troughs"]).iter().map(cell).collect();
    for &[x, y, z] in &troughs {
        w.set(x, y, z, dreamland_core::blocks::tables().ids["trough"][4]);
    }
    let (mut stock, mut out, mut now_ms) = (Stock::default(), Vec::new(), 0.0);
    let mut last_farm = 0.0;
    for (i, s) in list(&run["steps"]).iter().enumerate() {
        let here = format!("мир {n}, шаг {i}");
        let (dt, clock) = (num(&s[0]), num(&s[1]));
        now_ms += dt * 1000.0;
        let players: Vec<Watcher> = list(&s[4])
            .iter()
            .zip(1..)
            .map(|(p, id)| Watcher {
                id,
                x: num(&p[0]),
                y: num(&p[1]),
                z: num(&p[2]),
                yaw: Some(num(&p[3])),
                pitch: 0.0,
                sneak: p[4].as_bool().unwrap(),
                feed: feeds[p[5].as_u64().unwrap() as usize],
            })
            .collect();
        out.clear();
        let storm = s[3].as_bool().unwrap();
        macro_rules! barn {
            () => {
                Barn {
                    world: &mut w,
                    flock: &mut flock,
                    random: &mut random,
                    out: &mut out,
                    clock: num(&s[2]),
                    now_ms,
                    storm,
                    troughs: &troughs,
                }
            };
        }
        let mut result = Value::Null;
        for a in list(&s[5]) {
            let id = js::int32(&a[1]).unwrap_or(0);
            match a[0].as_str().unwrap() {
                op @ ("throw" | "feed") => {
                    let h = &a[1];
                    let hand = Hand {
                        at: Point::new(num(&h["x"]), num(&h["y"]), num(&h["z"])),
                        yaw: num(&h["yaw"]),
                        pitch: num(&h["pitch"]),
                        crouch: h["crouch"].as_bool().unwrap(),
                        slot: 3,
                        item: a[2].as_str().and_then(Item::find),
                    };
                    if op == "throw" {
                        stock.throw(&mut barn!(), &hand, 1.0);
                    } else {
                        stock.feed(&mut barn!(), &hand, js::int32(&a[3]).unwrap_or(0));
                    }
                }
                "hit" => {
                    let hit = flock.hit(id, num(&a[2]), num(&a[3]), num(&a[4]), clock);
                    result = hit.map_or(Value::Null, |h| json!(h.0));
                }
                "state" => result = json!(flock.set_state(id, a[2].as_str().unwrap(), None, &mut random)),
                "shear" => flock.get_mut(id).unwrap().body.sheared = true,
                "lift" => flock.get_mut(id).unwrap().body.y += 7.0,
                _ => {
                    let saved = flock.save();
                    assert!(alike(&saved, &a[1]), "сохранение, {here}\nсейчас {saved}\nбыло   {}", a[1]);
                    flock = Flock::classic(seed);
                    flock.load(&a[1]);
                }
            }
        }
        assert_eq!(result, s[6], "{here}: {}", s[5]);
        stock.step(&mut barn!(), dt, &players);
        let done = flock.step(&w, dt, &players, (clock % 600.0) / 600.0, clock, &mut random);
        for &(id, n) in &done.fallen {
            if let Some(a) = flock.get(id) {
                let (x, z) = (a.body.x - sin(a.body.yaw) * 0.1, a.body.z - cos(a.body.yaw) * 0.1);
                flock.hit(id, f64::from(n), x, z, clock);
            }
        }
        for (cells, id) in [(&done.eaten, DIRT), (&done.grown, GRASS)] {
            for &[x, y, z] in cells {
                w.set(x, y, z, id);
            }
        }
        assert_eq!(random.clone().next(), num(&s[12]), "{here}: случайности");
        let effects = Value::from(out.iter().filter_map(told).collect::<Vec<_>>());
        assert!(near(&effects, &s[7]), "{here}\nсейчас {effects}\nбыло   {}", s[7]);
        assert_eq!((json!(done.eaten), json!(done.grown)), (s[8].clone(), s[9].clone()), "{here}: трава");
        assert_eq!(json!(done.fallen), s[10], "{here}: падение");
        let packs = json!(flock.changed(now_ms));
        assert!(alike(&packs, &s[11]), "{here}\nсейчас {packs}\nбыло   {}", s[11]);
        last_farm = num(&s[2]);
    }
    assert!(last_farm > 700.0);
    assert!(alike(&flock.save(), &run["end"]));
    let left: Vec<_> = troughs.iter().map(|&[x, y, z]| w.get(x, y, z)).collect();
    assert_eq!(json!(left), run["trough"]);
}

#[test]
fn herds_and_farm_animals_match() {
    let gold = json("flock.json.gz");
    let feeds: Vec<Option<Item>> = list(&gold["feeds"]).iter().map(|f| f.as_str().and_then(Item::find)).collect();
    std::thread::scope(|s| {
        for (n, run) in list(&gold["runs"]).iter().enumerate() {
            let feeds = &feeds;
            s.spawn(move || replay(n, run, feeds));
        }
    });
}

/// Испорченное сохранение животных не роняет игру
#[test]
fn garbage_does_not_crash() {
    let gold = json("flock.json.gz");
    let good = &gold["runs"][0]["end"];
    let junk = [json!(null), json!(-1), json!(1e300), json!("x"), json!([]), json!({}), json!(2_147_483_647), json!(0.5)];
    let mut r = Mulberry32::new(3);
    for _ in 0..3000 {
        let mut bad = good.clone();
        for _ in 0..4 {
            let s = r.below(list(&good["s"]).len() as i32) as usize;
            bad["s"][s][r.below(20) as usize] = junk[r.below(8) as usize].clone();
        }
        let key = ["s", "c", "g", "n", "h"][r.below(5) as usize];
        if r.next() < 0.3 {
            bad[key] = junk[r.below(8) as usize].clone();
        }
        let mut f = Flock::new(1);
        f.load(&bad);
        f.changed(0.0);
        f.save();
    }
}
