//! Живая земля: вода, лава, песок, кактусы, корешки, листва и карта построек — те же изменения в том же порядке,
//! что у прежней игры, клетка в клетку.

mod common;

use common::{Field, json, list, world};
use dreamland_core::blocks::shapes::World;
use dreamland_server::land::{self, News};
use serde_json::{Value, json};

fn int(v: &Value) -> i32 {
    v.as_i64().unwrap() as i32
}

fn told(news: &News) -> Value {
    match news {
        News::Block((x, y, z), id) => json!(["b", x, y, z, id]),
        News::Blocks(l) => json!(["B", l.iter().map(|((x, y, z), id)| json!([x, y, z, id])).collect::<Vec<_>>()]),
        News::Fall { from: (x, y, z), to, id, left } => json!(["f", x, y, z, to, id, left]),
        News::Broken((x, y, z), id) => json!(["x", x, y, z, id]),
    }
}

fn replay(which: usize) {
    let gold = json("land.json.gz");
    let run = &gold["runs"][which];
    let seed = int(&run["level"]["seed"]) as u32 + 4;
    let mut field = Field::new(world(&format!("land{which}"), &run["level"]), seed);
    field.land.old_rules = true; // живого дёрна и саженцев в прежней игре не было
    let mut clock = 1000.0;
    for (i, s) in list(&run["steps"]).iter().enumerate() {
        let here = format!("{}, шаг {i}", run["name"]);
        let dt = s[0].as_f64().unwrap();
        field.news.clear();
        for a in list(&s[1]) {
            let n = |k: usize| int(&a[k]);
            match a[0].as_str().unwrap() {
                op @ ("set" | "raw") => {
                    let ok = field.set(n(1), n(2), n(3), n(4) as u16);
                    assert_eq!(json!(ok), a[5], "{here}: {a}");
                    if ok && op == "set" {
                        land::notify(&mut field, n(1), n(2), n(3));
                    }
                }
                "log" => land::felled(&mut field, (n(1), n(2), n(3))),
                "open" => drop(field.land.world.chunk(n(1), n(2))),
                "load" => {
                    field.land.load(n(1), n(2));
                    land::scan(&mut field, n(1), n(2), clock);
                    let cells = field.land.obstacles.chunk(&field.land.world, n(1), n(2)).concat();
                    assert_eq!(json!(cells), a[3], "{here}: постройки");
                }
                _ => land::finish(&mut field),
            }
        }
        clock += dt * 1000.0;
        land::tick(&mut field, clock, dt);
        let now: Vec<Value> = field.news.iter().map(told).collect();
        for (k, (a, b)) in now.iter().zip(list(&s[2])).enumerate() {
            assert_eq!(a, b, "{here}, изменение {k}");
        }
        assert_eq!(now.len(), list(&s[2]).len(), "{here}: сколько изменений");
        let (water, lava) = field.land.pending();
        assert_eq!(json!([water, lava, field.land.world.mod_count()]), json!([s[3], s[4], s[5]]), "{here}: очереди");
        assert_eq!(json!(field.land.obstacles.take_dirty()), s[6], "{here}: постройки");
        assert_eq!(json!(field.random.clone().next()), s[7], "{here}: случайности");
    }
}

#[test]
fn slope_matches() {
    replay(0);
}
#[test]
fn caves_match() {
    replay(1);
}
#[test]
fn mixed_blocks_match() {
    replay(2);
}
#[test]
fn more_mixed_blocks_match() {
    replay(3);
}
#[test]
fn forest_matches() {
    replay(4);
}
