//! Дёрн, песок и снаряжение на персонаже — те же, что в игре на JavaScript

use dreamland_art::gear;
use dreamland_art::{TILE_BYTES, all_tiles};
use dreamland_core::blocks::TILE_NAMES;
use sha2::{Digest, Sha256};

fn hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|v| format!("{v:02x}")).collect()
}

/// Прежние рисунки: верх дёрна, песок с кромками, пучки травы. Остальное нарисовано заново — `art/blocks.bbmodel`
fn old(name: &str) -> bool {
    let edge = ["dirt_rim_", "dirt_curve_", "gravel_rim_", "gravel_curve_"].iter().any(|e| name.starts_with(e));
    !edge && !include_str!("../data/blocks.txt").lines().any(|new| new == name)
}

#[test]
fn grass_and_sand_match() {
    let all = all_tiles();
    // Построчно: имя плитки и её отпечаток (golden/tiles.mjs)
    let list =
        std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../golden/tiles.txt")).expect("нет golden/tiles.txt");
    let (mut wrong, mut same) = (Vec::new(), 0);
    for (t, line) in list.lines().enumerate() {
        let (name, print) = line.split_once(' ').unwrap();
        // Кристаллы убраны, их места пусты
        if matches!(name, "crystal" | "amethyst") {
            assert!(TILE_NAMES[t].starts_with("free_"));
            continue;
        }
        assert_eq!(name, TILE_NAMES[t]);
        if !old(name) {
            continue;
        }
        if hex(&all[t * TILE_BYTES..][..TILE_BYTES])[..12] == *print {
            same += 1;
        } else {
            wrong.push(name);
        }
    }
    assert!(wrong.is_empty(), "не совпали {}: {wrong:?}", wrong.len());
    assert_eq!(same, 51, "столько рисунков осталось прежними");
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
