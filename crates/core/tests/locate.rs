//! Поиск родника, шахты и биома находит то же, что прежняя игра.

mod common;

use dreamland_core::world::places::{Place, Plan};
use dreamland_core::world::{Features, Generator};
use serde_json::{Value, json};

fn list(v: &Value) -> &[Value] {
    v.as_array().unwrap()
}
fn int(v: &Value) -> i32 {
    v.as_i64().unwrap() as i32
}
fn worlds(check: impl Fn(&Generator, &Value)) {
    for w in list(&common::json("locate.json.gz")["worlds"]) {
        let is = |k: &str| w[k].as_bool().unwrap();
        let (version, land) = (int(&w["version"]) as u8, int(&w["land"]) as u8);
        let f = Features { flora: is("flora"), version, trees: is("trees"), land };
        check(&Generator::new(int(&w["seed"]), f), w);
    }
}
fn kind(p: &Plan) -> &'static str {
    if p.kind == Place::Spring { "spring" } else { "mine" }
}

#[test]
fn places_match() {
    worlds(|g, w| {
        for row in list(&w["places"]) {
            let what = if row[2] == "spring" { Place::Spring } else { Place::Mine };
            let num = |i: usize| row[i].as_f64().unwrap();
            let p = g.locate(what, num(0), num(1), num(3)).map(|p| [p.x, p.y, p.z]);
            assert_eq!(json!(p), row[4], "{row}");
        }
    });
}

#[test]
fn biomes_match() {
    worlds(|g, w| {
        for row in list(&w["biomes"]) {
            let p = g.locate_biome(int(&row[2]) as u8, int(&row[0]), int(&row[1]), 1200);
            assert_eq!(json!(p), row[3], "{row}");
        }
    });
}

#[test]
fn areas_match() {
    worlds(|g, w| {
        for row in list(&w["areas"]) {
            let at = |v: &Value| (int(&v[0]), int(&v[1]));
            let found: Vec<_> = g
                .places_in(at(&row[0]), at(&row[1]))
                .iter()
                .map(|p| {
                    let b = p.bounds;
                    json!([kind(p), p.x, p.y, p.z, b.x0, b.y0, b.z0, b.x1, b.y1, b.z1])
                })
                .collect();
            assert_eq!(json!(found), row[2], "{} {}", row[0], row[1]);
        }
    });
}
