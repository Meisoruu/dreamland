//! Мир по зерну обязан совпасть с прежней игрой до бита: отпечатки сняты с JavaScript (golden/js-fingerprints.txt).

use dreamland_core::math::pow;
use dreamland_core::world::{Features, Generator};
use sha2::{Digest, Sha256};

const fn features(flora: bool, version: u8, trees: bool, land: u8) -> Features {
    Features { flora, version, trees, land }
}
/// Последние миры прежней игры
const NEW: Features = Features { version: 3, ..Features::NEW };
const OLD5: Features = features(true, 3, true, 1);
const OLD4: Features = features(true, 3, false, 1);
const OLD3: Features = features(true, 2, false, 1);
const OLD2: Features = features(true, 1, false, 1);
const OLD1: Features = features(false, 1, false, 1);

/// Число, как его пишет JSON.stringify
fn js(v: f64) -> String {
    if v != 0.0 && v.abs() < 1e-6 {
        let exp = v.abs().log10().floor();
        assert!(pow(10.0, exp) <= v.abs());
        return format!("{v:e}");
    }
    format!("{v}")
}
fn spawn(g: &Generator) -> String {
    let s = g.find_spawn();
    format!(r#"{{"x":{},"y":{},"z":{}}}"#, js(s.x), js(s.y), js(s.z))
}
fn hex(sum: Sha256, n: usize) -> String {
    let mut s: String = sum.finalize().iter().map(|v| format!("{v:02x}")).collect();
    s.truncate(n);
    s
}
fn add_blocks(sum: &mut Sha256, data: &[u16]) {
    let bytes: Vec<u8> = data.iter().flat_map(|v| v.to_le_bytes()).collect();
    sum.update(&bytes);
}

/// Точка появления и блоки 338 чанков: вокруг нуля и вдали
fn world(seed: i32, features: Features, point: &str, print: &str) {
    let g = Generator::new(seed, features);
    let mut sum = Sha256::new();
    let at = spawn(&g);
    assert_eq!(at, point, "точка появления, зерно {seed}");
    sum.update(&at);
    for (ox, oz) in [(0, 0), (60, -45)] {
        for cx in -6..=6 {
            for cz in -6..=6 {
                add_blocks(&mut sum, &g.generate_chunk(cx + ox, cz + oz).data[..]);
            }
        }
    }
    assert_eq!(hex(sum, 12), print, "блоки, зерно {seed}, {features:?}");
}

macro_rules! worlds {
    ($($name:ident: $features:ident, $seed:literal, $x:literal $y:literal $z:literal, $print:literal;)*) => {$(
        #[test]
        fn $name() {
            world($seed, $features, concat!("{\"x\":", $x, ",\"y\":", $y, ",\"z\":", $z, "}"), $print);
        }
    )*};
}
worlds! {
    new_20: NEW, 20, "0.5" "90" "0.5", "ec79b7fa09de";
    new_1234: NEW, 1234, "-2.5" "92" "5.5", "f354da06225f";
    new_777: NEW, 777, "-2.5" "87" "5.5", "96e45e9b77e6";
    new_big: NEW, 2147480001, "-33.5" "87" "12.5", "2b22917cbe6d";
    old5_20: OLD5, 20, "0.5" "90" "0.5", "f8f1ff1aea0b";
    old5_1234: OLD5, 1234, "0.5" "93" "0.5", "41594688ec8b";
    old5_777: OLD5, 777, "0.5" "87" "0.5", "61fa43a37b22";
    old5_big: OLD5, 2147480001, "-11.5" "86" "21.5", "89c62acb9290";
    old4_20: OLD4, 20, "0.5" "90" "0.5", "5e957eaa8898";
    old4_1234: OLD4, 1234, "0.5" "93" "0.5", "39bb2f276e54";
    old4_777: OLD4, 777, "0.5" "87" "0.5", "5772b61b055b";
    old4_big: OLD4, 2147480001, "-11.5" "86" "21.5", "02129d55dacf";
    old3_20: OLD3, 20, "0.5" "30" "0.5", "3cbc43df906f";
    old3_1234: OLD3, 1234, "0.5" "33" "0.5", "601995f8a338";
    old3_777: OLD3, 777, "0.5" "27" "0.5", "be5809541d99";
    old3_big: OLD3, 2147480001, "-11.5" "26" "21.5", "ba444807a202";
    old2_20: OLD2, 20, "0.5" "30" "0.5", "39191807bf5f";
    old2_1234: OLD2, 1234, "0.5" "33" "0.5", "6318608ef70a";
    old2_777: OLD2, 777, "0.5" "27" "0.5", "f32e525b26f0";
    old2_big: OLD2, 2147480001, "-11.5" "26" "21.5", "1d71d509aff4";
    old1_20: OLD1, 20, "0.5" "30" "0.5", "98ec609d4d3e";
    old1_1234: OLD1, 1234, "0.5" "33" "0.5", "7e26ae3de897";
    old1_777: OLD1, 777, "0.5" "27" "0.5", "e6eeb8ed7dff";
    old1_big: OLD1, 2147480001, "-11.5" "26" "21.5", "33c76f7667bb";
}

/// Старые миры — ещё и у края мира, с наибольшей высотой и отдельными столбцами (tests/biomes.test.mjs)
fn old_world(seed: i32, features: Features, print: &str) {
    let g = Generator::new(seed, features);
    let mut sum = Sha256::new();
    sum.update(spawn(&g));
    let s = g.find_spawn();
    let (cx, cz) = (s.x.floor() as i32 >> 4, s.z.floor() as i32 >> 4);
    for (i, j) in [(0, 0), (1, 0), (0, 1), (-9, 7), (22, -31), (60, 60), (-75, 12)] {
        let c = g.generate_chunk(cx + i, cz + j);
        add_blocks(&mut sum, &c.data[..]);
        sum.update(c.max_y.to_string());
    }
    for i in 0..3000 {
        let c = g.column(i * 37 - 50000, (i * 91) % 7001 - 3500);
        sum.update(format!(
            r#"{{"h":{},"biome":{},"top":{},"filler":{},"depth":{},"cont":{}}}"#,
            c.h,
            c.biome,
            c.top,
            c.filler,
            c.depth,
            js(c.cont)
        ));
    }
    assert_eq!(hex(sum, 24), print, "{features:?}, зерно {seed}");
}
#[test]
fn edges_of_first_worlds() {
    old_world(1, OLD1, "58be612462e7b428cc0442da");
}
#[test]
fn edges_of_worlds_with_plants() {
    old_world(12345, OLD2, "052a14c58e830f9e0f977d5e");
}
#[test]
fn edges_of_worlds_with_caves() {
    old_world(73, features(true, 2, true, 1), "107d131e62d78660f68a9f4f");
}
#[test]
fn edges_of_deep_worlds() {
    old_world(1, OLD5, "b913c23f50c3c159ba94d0fa");
}

/// Новые миры (их в прежней игре нет): алмазы глубоко и редко, магматическая порода — только у лавы и её мало
#[test]
fn diamonds_are_deep_and_magma_hugs_lava() {
    use dreamland_core::blocks::{DIAMOND_ORE, IRON_ORE, MAGMA, is_lava};
    let mut magma = [0; 2];
    let (mut diamonds, mut iron) = (Vec::new(), 0);
    for (i, version) in [3, 4].into_iter().enumerate() {
        for seed in [20, 1234] {
            let g = Generator::new(seed, Features { version, ..Features::NEW });
            for (cx, cz) in (0..8).flat_map(|x| (0..8).map(move |z| (x * 5, z * 5))) {
                let data = g.generate_chunk(cx, cz).data;
                let at = |x: i32, y: i32, z: i32| data[(x + z * 16 + y * 256) as usize];
                for (k, &b) in data.iter().enumerate() {
                    let [x, y, z] = [k % 16, k / 256, k / 16 % 16].map(|v| v as i32);
                    if version == 4 && b == IRON_ORE {
                        iron += 1;
                    }
                    if b == DIAMOND_ORE {
                        diamonds.push((version, y));
                    }
                    if b != MAGMA {
                        continue;
                    }
                    magma[i] += 1;
                    let near = (-2..=2i32).any(|a| {
                        (-1..=1i32).any(|b| {
                            (-2..=2i32).any(|c| {
                                let (u, v, w) = (x + a, y + b, z + c);
                                let inside = (0..16).contains(&u) && (0..16).contains(&w) && v >= 0;
                                a.abs() + b.abs() + c.abs() <= 2 && inside && is_lava(at(u, v, w))
                            })
                        })
                    });
                    assert!(version == 3 || near, "порода без лавы рядом: зерно {seed}, чанк {cx} {cz}, {x} {y} {z}");
                }
            }
        }
    }
    println!(
        "магматической породы было {}, стало {}; алмазной руды {} на 128 чанков, железной {iron}",
        magma[0],
        magma[1],
        diamonds.len()
    );
    assert!(magma[1] > 0 && magma[1] * 3 < magma[0], "было {}, стало {}", magma[0], magma[1]);
    assert!(diamonds.iter().all(|&(v, y)| v == 4 && (1..=20).contains(&y)), "{diamonds:?}");
    assert!(diamonds.len() > 60 && diamonds.len() * 4 < iron, "алмазов {}, железа {iron}", diamonds.len());
}
