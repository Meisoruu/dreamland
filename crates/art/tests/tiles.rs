//! Точки всех плиток и снаряжение на персонаже — те же, что в игре на JavaScript

use dreamland_art::gear;
use dreamland_art::{TILE_BYTES, all_tiles};
use dreamland_core::blocks::TILE_NAMES;
use sha2::{Digest, Sha256};

fn hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|v| format!("{v:02x}")).collect()
}

#[test]
fn tiles_match() {
    let all = all_tiles();
    // Построчно: имя плитки и её отпечаток (golden/tiles.mjs)
    let list =
        std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../golden/tiles.txt")).expect("нет golden/tiles.txt");
    let mut wrong = Vec::new();
    for (t, line) in list.lines().enumerate() {
        let (name, print) = line.split_once(' ').unwrap();
        assert_eq!(name, TILE_NAMES[t]);
        if hex(&all[t * TILE_BYTES..][..TILE_BYTES])[..12] != *print {
            wrong.push(name);
        }
    }
    assert!(wrong.is_empty(), "не совпали {}: {wrong:?}", wrong.len());
    let known = list.lines().count() * TILE_BYTES; // дальше — новые плитки, которых в прежней игре нет
    assert_eq!(hex(&all[..known]), "28a791ee5a65e7c88699f479aa2d851746970deab4f5caaea11e32dc953eb7f1");
}

#[test]
fn gear_matches() {
    let packed =
        std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../../golden/gear.json.gz")).expect("нет golden/gear.json.gz");
    let want: serde_json::Value = serde_json::from_reader(flate2::read::GzDecoder::new(&packed[..])).unwrap();
    assert_eq!(hex(&gear::sheet().pixels), want["sheet"].as_str().unwrap());
    let near = |list: &serde_json::Value, got: Vec<f32>, what: &str| {
        let list = list.as_array().unwrap();
        assert_eq!(list.len(), got.len(), "{what}");
        for (a, b) in list.iter().zip(got) {
            assert!((a.as_f64().unwrap() - f64::from(b)).abs() < 1e-6, "{what}: {a} и {b}");
        }
    };
    for (key, parts) in want["parts"].as_object().unwrap() {
        let (id, slim) = key.split_once(':').map_or((key.as_str(), false), |k| (k.0, true));
        let got = gear::worn(id, slim);
        let parts = parts.as_array().unwrap();
        assert_eq!(got.len(), parts.len(), "{key}");
        for (p, w) in parts.iter().zip(got) {
            let name = match w.part {
                gear::Part::Head => "head",
                gear::Part::Torso => "torso",
                gear::Part::Cape => "cape",
                gear::Part::RightArm => "rArm",
                gear::Part::LeftArm => "lArm",
                gear::Part::RightLeg => "rLeg",
                gear::Part::LeftLeg => "lLeg",
            };
            assert_eq!((p["part"].as_str().unwrap(), p["glow"].as_bool().unwrap()), (name, w.glow), "{key}");
            near(&p["at"], w.mesh.vertices.iter().flat_map(|v| v.at).collect(), key);
            near(&p["uv"], w.mesh.vertices.iter().flat_map(|v| [v.uv[0], 1.0 - v.uv[1]]).collect(), key);
            near(&p["color"], w.mesh.vertices.iter().flat_map(|v| v.color).collect(), key);
            near(&p["index"], w.mesh.index.iter().map(|&i| f32::from(i)).collect(), key);
        }
    }
}
