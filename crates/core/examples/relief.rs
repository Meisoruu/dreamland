//! Снимки земли без игры: сверху (с тенями склонов) и в разрезе. Для настройки генератора.
//!   cargo run --profile quick -p dreamland-core --example relief -- папка зерно [сторона] [x z] [прежний]
//! `прежний` — номер пещер и земли прежнего мира, например 31: покажет и переход к новой земле.
//! Пишет PPM; чанки строятся настоящие, вместе с деревьями и пещерами.

use std::path::Path;

use dreamland_core::blocks::{self as b, Id, tables};
use dreamland_core::world::biomes::BIOMES;
use dreamland_core::world::terrain::blend::settle;
use dreamland_core::world::{Chunk, Features, Generator, Rules, block_index};

fn color(id: Id) -> [f64; 3] {
    let c = match id {
        b::AIR => 0xbfd9ea,
        b::STONE | b::BEDROCK => 0x86888a,
        b::GRAVEL => 0x9a948e,
        b::MOSSY_STONE => 0x6f8461,
        b::GRANITE => 0xa5796b,
        b::LIMESTONE => 0xd2c9ac,
        b::SLATE => 0x4d5460,
        b::BASALT => 0x3b3b42,
        b::SAND => 0xe4d59b,
        b::RED_SAND => 0xc87843,
        b::CLAY_RED => 0xa3482f,
        b::CLAY_ORANGE => 0xc9713a,
        b::CLAY_PALE => 0xdcb48c,
        b::CLAY => 0x9fa8b5,
        b::DIRT | b::ROOTED_DIRT => 0x8a5f3c,
        b::PODZOL => 0x7a5a30,
        b::MUD => 0x54483a,
        b::GRASS => 0x74b04a,
        b::DRY_GRASS => 0xb5a94e,
        b::BOG_GRASS => 0x5f7a40,
        b::SNOWY_GRASS | b::SNOW => 0xf3f7fb,
        b::ICE => 0xa9d0ee,
        b::LAVA | b::MAGMA => 0xff6a10,
        b::COAL_ORE => 0x2a2a2a,
        _ if b::is_water(id) => 0x3a72c4,
        _ if tables().leaf_kind[id as usize] != 0 => 0x3f7a33,
        _ if tables().log_kind[id as usize] != 0 => 0x6b4a2a,
        _ => 0xd05fd0,
    };
    [16, 8, 0].map(|s| f64::from((c >> s) & 255))
}

fn save(path: &Path, w: usize, px: &[[f64; 3]]) {
    let mut out = format!("P6\n{w} {}\n255\n", px.len() / w).into_bytes();
    out.extend(px.iter().flatten().map(|v| v.clamp(0.0, 255.0) as u8));
    std::fs::write(path, out).unwrap();
}

/// Карта 6 × 6 тысяч блоков без мелочей и доли биомов
fn wide(dir: &Path, seed: i32) {
    const N: i32 = 750;
    let g = Generator::new(seed, Features::NEW);
    let mut share = [0usize; 17];
    let mut px = Vec::new();
    for i in 0..N * N {
        let c = g.rough((i % N - N / 2) * 8, (i / N - N / 2) * 8);
        share[c.biome as usize] += 1;
        let k = 0.75 + f64::from(c.h - 84) * 0.016;
        px.push(if c.h < 84 { [58.0, 114.0 + f64::from(c.h - 84) * 3.0, 196.0] } else { color(c.top).map(|v| v * k) });
    }
    let best = (0..N * N).filter(|i| (i % N - 375).abs().max((i / N - 375).abs()) < 200).max_by_key(|i| {
        // Гуще всего гор: сумма высот вокруг
        (-6..=6).map(|k| g.rough((i % N - 375 + k * 3) * 8, (i / N - 375) * 8).h).sum::<i32>()
    });
    println!("горы: {:?}", best.map(|i| ((i % N - 375) * 8, (i / N - 375) * 8)));
    save(&dir.join("wide.ppm"), N as usize, &px);
    for (b, n) in BIOMES.iter().zip(share) {
        println!("{:18} {:5.1} %", b.name, n as f64 * 100.0 / f64::from(N * N));
    }
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let num = |i: usize, or: i32| a.get(i).and_then(|v| v.parse().ok()).unwrap_or(or);
    let (dir, seed, side, x0, z0) = (Path::new(&a[0]), num(1, 20), num(2, 40), num(3, 0) >> 4, num(4, 0) >> 4);
    if side == 0 {
        return wide(dir, seed);
    }
    let old = num(5, 0);
    let rules: Rules = if old == 0 {
        Features::NEW.into()
    } else {
        let f = Features { flora: true, version: (old / 10) as u8, trees: true, land: (old % 10) as u8 };
        Rules { features: f, old: Some(settle(&Generator::new(seed, f), []).into()) }
    };
    let up = if old == 0 || old >= 30 { 0 } else { 60 };
    let threads = 6;
    let from = -side / 2;
    let rows: Vec<Chunk> = std::thread::scope(|s| {
        let jobs: Vec<_> = (0..threads)
            .map(|t| {
                let rules = rules.clone();
                s.spawn(move || {
                    let g = Generator::new(seed, rules);
                    (0..side)
                        .filter(|r| r * threads / side == t)
                        .flat_map(|r| (0..side).map(move |c| (c, r)))
                        .map(|(c, r)| g.generate_chunk(x0 + from + c, z0 + from + r))
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        jobs.into_iter().flat_map(|j| j.join().unwrap()).collect()
    });
    let n = (side * 16) as usize;
    // Мелкие миры рисуем на той же высоте, что глубокие
    let block = |x: usize, y: i32, z: usize| {
        let y = y - up;
        if y < 0 {
            return b::BEDROCK;
        }
        rows[(z >> 4) * side as usize + (x >> 4)].data[block_index(x as i32 & 15, y, z as i32 & 15)]
    };
    let solid = |id: Id| tables().solid[id as usize] != 0 || b::is_water(id) || tables().leaf_kind[id as usize] != 0;
    let top = |x: usize, z: usize| (1..124).rev().find(|&y| solid(block(x, y, z))).unwrap_or(1);
    let tops: Vec<i32> = (0..n * n).map(|i| top(i % n, i / n)).collect();
    let mut px = Vec::with_capacity(n * n);
    for z in 0..n {
        for x in 0..n {
            let h = tops[z * n + x];
            let slope = f64::from(h - tops[z.max(1) * n - n + x.max(1) - 1]);
            let k = (0.72 + f64::from(h - 84) * 0.011 + (slope * 0.07).clamp(-0.32, 0.3)).clamp(0.3, 1.35);
            px.push(color(block(x, h, z)).map(|v| v * k));
        }
    }
    save(&dir.join("top.ppm"), n, &px);

    // Вид сбоку-сверху: столбцы от дальних к ближним, видны обрывы и навесы
    let (w, tall) = (n * 2, n + 400);
    let mut px = vec![[191.0, 217.0, 234.0]; w * tall];
    for z in 0..n {
        for x in 0..n {
            for y in 74..124 {
                let id = block(x, y, z);
                if !solid(id) || (y < 123 && z + 1 < n && solid(block(x, y + 1, z)) && solid(block(x, y, z + 1))) {
                    continue;
                }
                let c = color(id);
                let row = z + 300 - (y - 74) as usize * 2;
                let lit = 0.8 + f64::from(y - 84) * 0.008;
                for d in 0..3 {
                    for u in 0..2 {
                        let shade = if d == 0 { lit } else { lit * 0.62 };
                        px[(row + d) * w + x * 2 + u] = c.map(|v| v * shade);
                    }
                }
            }
        }
    }
    save(&dir.join("side.ppm"), w, &px);

    // Разрезы: четыре полосы на разной глубине карты
    let (scale, count) = (2, 4);
    let mut px = Vec::new();
    for s in 0..count {
        let z = n * (s * 2 + 1) / (count * 2);
        for y in (0..124 * scale).rev() {
            for x in 0..n * scale {
                px.push(if y < 2 { [0.0; 3] } else { color(block(x / scale, (y / scale) as i32, z)) });
            }
        }
    }
    save(&dir.join("cut.ppm"), n * scale, &px);

    // Самые большие навесы: воздух под породой, сложенный по площадке 9 × 9
    let gap = |x: usize, z: usize| (87..tops[z * n + x]).filter(|&y| block(x, y, z) == b::AIR).count();
    let mut roofs: Vec<(usize, i32, i32)> = (0..(n / 9) * (n / 9))
        .map(|i| (i % (n / 9) * 9, i / (n / 9) * 9))
        .map(|(x, z)| {
            let sum = (0..81).map(|k| gap(x + k % 9, z + k / 9)).sum();
            (sum, (x0 + from) * 16 + x as i32 + 4, (z0 + from) * 16 + z as i32 + 4)
        })
        .collect();
    roofs.sort_unstable_by(|a, b| b.cmp(a));
    println!("навесы (x, z): {:?}", &roofs[..8]);

    // Парящие куски: порода, не связанная с землёй. Те, что у края карты, не в счёт
    let rock = |x: usize, y: i32, z: usize| {
        let id = block(x, y, z);
        tables().solid[id as usize] != 0 && tables().leaf_kind[id as usize] == 0 && tables().log_kind[id as usize] == 0
    };
    let cell = |x: usize, y: i32, z: usize| (y - 85) as usize * n * n + z * n + x;
    let mut seen = vec![false; 39 * n * n];
    let fill = |seen: &mut Vec<bool>, x: usize, y: i32, z: usize| {
        let (mut stack, mut size, mut edge) = (vec![(x, y, z)], 0, false);
        seen[cell(x, y, z)] = true;
        while let Some((x, y, z)) = stack.pop() {
            size += 1;
            edge |= y == 85 || x == 0 || z == 0 || x == n - 1 || z == n - 1;
            for (dx, dy, dz) in [(1, 0, 0), (-1, 0, 0), (0, 1, 0), (0, -1, 0), (0, 0, 1), (0, 0, -1)] {
                let (u, v, w) = (x as i32 + dx, y + dy, z as i32 + dz);
                if u < 0 || w < 0 || u >= n as i32 || w >= n as i32 || !(85..124).contains(&v) {
                    continue;
                }
                let (u, w) = (u as usize, w as usize);
                if !seen[cell(u, v, w)] && rock(u, v, w) {
                    seen[cell(u, v, w)] = true;
                    stack.push((u, v, w));
                }
            }
        }
        (size, edge)
    };
    let mut lumps = Vec::new();
    for i in 0..n * n {
        for y in 85..124 {
            if rock(i % n, y, i / n) {
                let at = (i % n, y, i / n);
                let k = cell(at.0, at.1, at.2);
                if !seen[k] {
                    lumps.push((fill(&mut seen, at.0, at.1, at.2), at));
                }
            }
        }
    }
    let mut bands = [0usize; 5];
    let mut gaps = 0;
    for z in 0..n {
        for x in 0..n {
            let h = tops[z * n + x];
            bands[((h - 60) / 12).clamp(0, 4) as usize] += 1;
            gaps += usize::from((87..h).any(|y| block(x, y, z) == b::AIR));
        }
    }
    let lost: Vec<_> = lumps.iter().filter(|l| !l.0.1).map(|l| (l.0.0, l.1)).collect();
    println!("парящих кусков {}: {:?}", lost.len(), &lost[..lost.len().min(12)]);
    println!("высоты до 71, 83, 95, 107 и выше: {bands:?}; навесов {gaps} из {}", n * n);
}
