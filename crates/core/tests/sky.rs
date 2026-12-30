//! Небо по 600 точкам суток сверяется с прежней игрой. Эталон снимает golden/sky.mjs.

use dreamland_core::sky::{Sky, campfire_flicker, light_brightness};
use serde_json::Value;

#[test]
fn sky_matches() {
    let file = concat!(env!("CARGO_MANIFEST_DIR"), "/../../golden/sky.json");
    let golden: Value = serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap();
    let list = |v: &Value| v.as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect::<Vec<_>>();
    let dirs: Vec<[f64; 3]> = golden["dirs"].as_array().unwrap().iter().map(|d| list(d).try_into().unwrap()).collect();
    let rows = golden["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 600);
    for (i, row) in rows.iter().enumerate() {
        let want = list(row);
        let phase = i as f64 / 600.0;
        let s = Sky::new(phase, want[1]);
        let level = (i * 7 % 15) as f64;
        let mut got = vec![phase, want[1], s.h];
        got.extend(s.sun);
        got.push(s.level);
        for rgb in [s.zenith, s.horizon, s.glow, s.light, s.sun_color] {
            got.extend(rgb);
        }
        got.extend([s.sun_visible, s.moon_visible, s.stars, s.warm, s.cool]);
        got.extend(s.tint());
        got.extend([level, light_brightness(level, s.level), campfire_flicker(i as f64 * 0.37)]);
        got.extend(dirs.iter().flat_map(|&d| s.color_at(d)));
        assert_eq!(got.len(), want.len());
        for (k, (g, w)) in got.iter().zip(&want).enumerate() {
            assert!((g - w).abs() < 1e-6, "точка {i}, число {k}: {g} вместо {w}");
        }
    }
}
