//! Новая земля: одно зерно — один мир, в каком бы порядке его ни строили и на какой бы системе.

use dreamland_core::blocks::{self as b, tables};
use dreamland_core::world::terrain::blend::settle;
use dreamland_core::world::{Features, Generator, Rules, block_index};
use sha2::{Digest, Sha256};

fn print(g: &Generator, chunks: impl Iterator<Item = (i32, i32)>) -> String {
    let mut sum = Sha256::new();
    for (cx, cz) in chunks {
        let bytes: Vec<u8> = g.generate_chunk(cx, cz).data.iter().flat_map(|v| v.to_le_bytes()).collect();
        sum.update(&bytes);
    }
    sum.finalize().iter().take(6).map(|v| format!("{v:02x}")).collect()
}

fn square() -> impl Iterator<Item = (i32, i32)> {
    [(0, 0), (60, -45), (-1800, 1700)].into_iter().flat_map(|(x, z)| (0..100).map(move |i| (x + i % 10 - 5, z + i / 10 - 5)))
}

/// Изменится отпечаток — изменятся все созданные миры: так можно только до выпуска
#[test]
fn prints() {
    let prints =
        [20, 1234, 777, 2147480001].map(|seed| print(&Generator::new(seed, Features { land: 3, ..Features::NEW }), square()));
    assert_eq!(prints, ["217854ce98ae", "13db0e0187e9", "6797371925e3", "04de2720d0ec"]);
}

/// Полоса перехода у прежних миров — тоже
#[test]
fn blended_prints() {
    let prints = [(1, 1), (3, 1), (4, 2)].map(|(version, land)| {
        let old = Features { flora: true, version, trees: true, land };
        let cells = settle(&Generator::new(20, old), []);
        let g = Generator::new(20, Rules { features: old, old: Some(cells.into()) });
        print(&g, (0..160).map(|i| (12 + i % 20, i / 20)))
    });
    assert_eq!(prints, ["bf744978b18f", "d06f59b0a95b", "d4964afb4d26"]);
}

#[test]
fn order_does_not_matter() {
    let (one, two) = (Generator::new(5, Features::NEW), Generator::new(5, Features::NEW));
    let list: Vec<_> = (0..64).map(|i| (i % 8 - 40, i / 8 + 30)).collect();
    let first: Vec<_> = list.iter().map(|&(x, z)| one.generate_chunk(x, z).data).collect();
    two.generate_chunk(500, 500);
    two.locate_biome(5, 0, 0, 600);
    for (&(x, z), was) in list.iter().zip(&first).rev() {
        assert!(two.generate_chunk(x, z).data == *was, "чанк {x} {z}");
    }
}

/// Столбец говорит правду о чанке: на высоте h — земля, выше — ни камня, ни грунта; вода только до уровня моря
#[test]
fn columns_match_chunks() {
    let g = Generator::new(20, Features::NEW);
    let t = tables();
    for (cx, cz) in (0..100).map(|i| (45 + i % 10, -48 + i / 10)) {
        let c = g.generate_chunk(cx, cz);
        for (x, z) in (0..256).map(|i| (i & 15, i >> 4)) {
            let (wx, wz) = (cx * 16 + x, cz * 16 + z);
            let col = g.column(wx, wz);
            assert!((1..=116).contains(&col.h), "{wx} {wz}: {}", col.h);
            let special =
                g.caves.as_ref().unwrap().opening(&g, wx, wz) || !g.places_in((wx - 2, wz - 2), (wx + 2, wz + 2)).is_empty();
            if special {
                continue;
            }
            assert_ne!(t.solid[c.data[block_index(x, col.h, z)] as usize], 0, "{wx} {wz}: пусто на поверхности");
            for y in col.h + 1..124 {
                let id = c.data[block_index(x, y, z)];
                assert!(
                    !matches!(id, b::STONE | b::DIRT | b::GRANITE | b::LIMESTONE | b::SAND),
                    "{wx} {y} {wz}: порода над землёй"
                );
                assert!(!b::is_water(id) || y <= g.sea);
            }
        }
    }
}

#[test]
fn snow_starts_thin_on_open_ground() {
    use b::land::{FIRST_LAYER, snow_depth, supports_snow};
    use dreamland_core::world::biomes::{BIOMES, SNOW, SNOW_FOREST, SNOW_HILLS};
    let g = Generator::new(20, Rules::NEW);
    for biome in [SNOW, SNOW_FOREST, SNOW_HILLS] {
        let (bx, _, bz) = g.locate_biome(biome, 0, 0, 6000).unwrap();
        let mut covered = 0;
        for cx in (bx >> 4)..=(bx >> 4) + 1 {
            let cz = bz >> 4;
            let c = g.generate_chunk(cx, cz);
            for (x, z) in (0..256).map(|i| (i & 15, i >> 4)) {
                let col = g.column(cx * 16 + x, cz * 16 + z);
                let cold = BIOMES[col.biome as usize].cold;
                let mut open = true;
                for y in (1..=c.max_y).rev() {
                    let i = block_index(x, y, z);
                    let id = c.data[i];
                    if id == b::AIR {
                        continue;
                    }
                    if snow_depth(id).is_some() {
                        assert!(cold && open && id == FIRST_LAYER && supports_snow(c.data[i - 256]));
                        covered += 1;
                    } else if cold {
                        assert_ne!(id, b::SNOW);
                        assert!(!open || !supports_snow(id) || y == 123);
                        if matches!(id, b::GRASS | b::SNOWY_GRASS) {
                            assert_eq!(id == b::SNOWY_GRASS, c.data.get(i + 256) == Some(&FIRST_LAYER));
                        }
                    }
                    open = false;
                }
            }
        }
        assert!(covered > 0);
    }
}
