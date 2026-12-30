//! Шум, хэши и округления против чисел из игры (golden/noise.bin): точно, до последнего знака

use dreamland_core::math::{self, Mulberry32, Perlin2, Perlin3, Simplex2, hash2};

#[test]
fn numbers_are_the_same() {
    let raw = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../../golden/noise.bin")).expect("нет golden/noise.bin");
    let mut js = raw.as_chunks::<8>().0.iter().map(|b| f64::from_le_bytes(*b));
    let mut n = 0;
    let mut check = |what: &str, ours: f64, js: Option<f64>| {
        assert_eq!(Some(ours), js, "{what}, число {n}");
        n += 1;
    };
    for seed in [0, 1, 20, 1234, 2147480001, 4294967295] {
        let mut r = Mulberry32::new(seed);
        for _ in 0..2000 {
            check("mulberry32", r.next(), js.next());
        }
    }
    for i in 0..12000i64 {
        let (x, z) = ((i * 7919) % 60001 - 30000, (i * 104729) % 60001 - 30000);
        check("hash2", hash2(x as i32, z as i32, (i * 31337) as i32), js.next());
    }
    let mut r = Mulberry32::new(777);
    let (p, s, v) = (Perlin2::new(&mut r), Simplex2::new(&mut r), Perlin3::new(&mut r));
    let at = |i: i32| (f64::from(i * 37 % 9001 - 4500), f64::from(i * 91 % 7001 - 3500));
    for i in 0..12000 {
        let (x, z) = at(i);
        check("Перлин 2D", p.at(x / 7.3, z / 13.7), js.next());
    }
    for i in 0..6000 {
        let (x, z) = at(i);
        check("симплекс", s.at(x / 7.3, z / 13.7), js.next());
    }
    for i in 0..12000 {
        let (x, z) = at(i);
        check("Перлин 3D", v.at(x / 24.0, f64::from(i % 124) / 14.0, z / 24.0), js.next());
    }
    for i in 0..8000 {
        let (x, z) = at(i);
        check("hypot", math::hypot(&[x / 7.3, z / 13.7]), js.next());
    }
    for i in 0..8000 {
        check("round", math::round(f64::from(i - 4000) / 8.0), js.next());
    }
}

/// Синус, косинус и степень берём из libm. С V8 они сходятся не всегда до последнего знака —
/// здесь видно, насколько; на мир это не влияет, что проверяют отпечатки
#[test]
fn trigonometry_is_close() {
    let raw = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../../golden/noise.bin")).unwrap();
    let js: Vec<f64> = raw.as_chunks::<8>().0.iter().skip(70000).map(|b| f64::from_le_bytes(*b)).collect();
    assert_eq!(js.len(), 24000);
    let (mut differ, mut worst) = (0, 0.0f64);
    let mut look = |ours: f64, js: f64| {
        if ours != js {
            differ += 1;
        }
        worst = worst.max((ours - js).abs());
    };
    for i in 0..8000 {
        let a = f64::from(i - 4000) * 0.0371;
        look(math::sin(a), js[i as usize * 2]);
        look(math::cos(a), js[i as usize * 2 + 1]);
    }
    for i in 0..8000 {
        look(math::pow(f64::from(i) / 8000.0 * 3.0, 1.55), js[16000 + i as usize]);
    }
    println!("не совпало до последнего знака: {differ} из 24000, наибольшая разница {worst:e}");
    assert!(worst < 1e-14);
}

/// Быстрый шум вдоль столбца отличается от точного меньше запаса, а сравнения с порогом совпадают всегда
#[test]
fn line_matches_volume() {
    use dreamland_core::math::{Line, Mulberry32, Perlin3};
    let mut rand = Mulberry32::new(77);
    let noise = Perlin3::new(&mut rand);
    let mut worst = 0.0_f64;
    for _ in 0..4000 {
        let (x, z) = ((rand.next() - 0.5) * 9000.0, (rand.next() - 0.5) * 9000.0);
        let (step, limit) = (1.0 / (1.0 + rand.next() * 20.0), rand.next() - 0.5);
        let mut line = Line::new(&noise, x, z);
        for y in 0..124 {
            let y = f64::from(y) * step;
            let exact = noise.at(x, y, z);
            worst = worst.max((line.near(y) - exact).abs());
            assert_eq!(line.over(y, limit), exact > limit);
            assert!(!line.over(y, exact), "значение не больше самого себя");
        }
    }
    assert!(worst < Line::BLUR / 1000.0, "расхождение {worst:e}");
}
