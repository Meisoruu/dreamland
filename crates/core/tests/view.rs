//! Видимость секций и таблицы кромок сверяются с прежней игрой (эталоны: golden/view.mjs, golden/tables.mjs).

use dreamland_core::blocks::TILE_NAMES;
use dreamland_core::mesh::edges::edges;
use dreamland_core::mesh::light::Around;
use dreamland_core::mesh::view::{Links, Walk};
use dreamland_core::mesh::{CubeFace, Mesher, Quad, Sink};
use dreamland_core::world::{Chunk, Features, Generator};
use serde_json::Value;

struct Nothing;
impl Sink for Nothing {
    fn section(&mut self, _: usize) {}
    fn solid(&mut self, _: &CubeFace) {}
    fn cutout(&mut self, _: &CubeFace) {}
    fn detail(&mut self, _: &Quad) {}
    fn water(&mut self, _: &Quad) {}
}

fn golden(file: &str) -> Value {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../golden").join(file);
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
}

#[test]
fn sections_match() {
    const R: i32 = 7;
    const SIDE: i32 = R * 2 + 3;
    let g = Generator::new(20, Features { version: 3, land: 2, ..Features::NEW });
    let world: Vec<Chunk> = (0..SIDE * SIDE).map(|n| g.generate_chunk(n % SIDE - R - 1, n / SIDE - R - 1)).collect();
    let mut mesher = Mesher::default();
    let links: Vec<Links> = (0..(R * 2 + 1).pow(2))
        .map(|k| {
            let (i, j) = (k % (R * 2 + 1), k / (R * 2 + 1));
            let around: Around = std::array::from_fn(|n| Some(&world[((j + n as i32 / 3) * SIDE + i + n as i32 % 3) as usize]));
            mesher.build(&around, i - R, j - R, &mut Nothing).links
        })
        .collect();
    let want = golden("view.json");
    for (k, (mine, theirs)) in links.iter().zip(want["links"].as_array().unwrap()).enumerate() {
        let theirs: Vec<u8> = theirs.as_array().unwrap().iter().map(|v| v.as_u64().unwrap() as u8).collect();
        assert_eq!(mine[..], theirs[..], "проходы чанка {k}");
    }
    let mut walk = Walk::default();
    for view in want["views"].as_array().unwrap() {
        let eye: [f64; 3] = std::array::from_fn(|a| view["eye"][a].as_f64().unwrap());
        let get = |cx: i32, cz: i32| (cx.abs().max(cz.abs()) <= R).then(|| links[((cz + R) * (R * 2 + 1) + cx + R) as usize]);
        walk.run(eye, view["radius"].as_i64().unwrap() as i32, get);
        let theirs = view["seen"].as_array().unwrap();
        assert_eq!(walk.seen.len(), theirs.len());
        for (k, (mine, theirs)) in walk.seen.iter().zip(theirs).enumerate() {
            let theirs = theirs.as_array().map_or((99, -1), |v| (v[0].as_i64().unwrap(), v[1].as_i64().unwrap()));
            assert_eq!((i64::from(mine.lo), i64::from(mine.hi)), theirs, "взгляд из {eye:?}, чанк {k}");
        }
    }
}

#[test]
fn edge_choices_match() {
    let want = golden("tables.json");
    let e = edges();
    let same = |mine: Option<(u16, u8)>, theirs: &Value, what: &str| {
        let theirs = theirs.as_object().map(|t| (t["name"].as_str().unwrap(), t["turns"].as_u64().unwrap() as u8));
        assert_eq!(mine.map(|(tile, turns)| (TILE_NAMES[tile as usize], turns)), theirs, "{what}");
    };
    for (of, base) in e.of.iter().zip(["sand", "gravel", "dirt"]) {
        for (mask, &mine) in of.iter().enumerate() {
            same(mine, &want["edges"][base][mask], &format!("{base}, маска {mask}"));
        }
    }
    for (strip, key) in e.strip.iter().zip(["5", "10"]) {
        for (corners, &mine) in strip.iter().enumerate() {
            same(mine, &want["stripCorners"][key][corners], &format!("полоса {key}, углы {corners}"));
        }
    }
    let tiles = want["edgeTiles"].as_array().unwrap();
    assert_eq!(e.tiles.len(), tiles.len());
    for (mine, theirs) in e.tiles.iter().zip(tiles) {
        let number = |key: &str| theirs[key].as_u64().unwrap_or(0) as u8;
        assert_eq!(TILE_NAMES[mine.tile as usize], theirs["name"].as_str().unwrap());
        assert_eq!(TILE_NAMES[mine.base.tile() as usize], theirs["base"].as_str().unwrap());
        assert_eq!((mine.grass, mine.sand, mine.corners), (number("grass"), number("sand"), number("corners")));
    }
}
