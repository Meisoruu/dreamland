//! Сколько стоит стадо коров серверу: `cargo run --profile quick -p dreamland-server --example herd`.

use std::sync::LazyLock;
use std::time::Instant;

use dreamland_core::blocks::shapes::Blocks;
use dreamland_core::blocks::{AIR, GRASS, Id};
use dreamland_core::math::Mulberry32;
use dreamland_core::mobs::cow::{BOXES, COW, GAIT};
use dreamland_core::mobs::sheep::Watcher;
use dreamland_server::sheep::Flock;

struct Meadow;

impl Blocks for Meadow {
    fn get(&self, _: i32, y: i32, _: i32) -> Id {
        if y < 10 { GRASS } else { AIR }
    }
}

fn main() {
    const TICK: f64 = 0.1;
    let start = Instant::now();
    let lap = |what: &str| println!("{what}: {:.1} мс от начала", start.elapsed().as_secs_f64() * 1e3);
    LazyLock::force(&COW);
    lap("модель прочитана");
    LazyLock::force(&GAIT);
    lap("скорости шага посчитаны");
    LazyLock::force(&BOXES);
    lap("коробки посчитаны");
    for cows in [1, 10, 50, 100] {
        let (mut flock, mut random) = (Flock::new(7), Mulberry32::new(7));
        while flock.list.len() < cows {
            let n = (cows - flock.list.len()).min(8);
            let x = flock.list.len() as f64 * 1.5;
            flock.spawn_herd(&Meadow, x, 0.5, n);
        }
        flock.list.iter_mut().for_each(|a| a.body.kind = 1);
        let players = [Watcher { id: 1, x: 5.0, y: 10.0, z: 6.0, ..Watcher::default() }];
        let (mut clock, mut worst, mut sent) = (50.0, 0.0_f64, 0);
        let start = Instant::now();
        const STEPS: usize = 6000; // десять игровых минут
        for _ in 0..STEPS {
            clock += TICK;
            let was = Instant::now();
            flock.step(&Meadow, TICK, &players, 0.25, clock, &mut random);
            worst = worst.max(was.elapsed().as_secs_f64() * 1e3);
            sent += flock.changed(clock * 1e3).len();
        }
        let mean = start.elapsed().as_secs_f64() * 1e3 / STEPS as f64;
        println!(
            "{cows} коров: шаг {mean:.4} мс, худший {worst:.3} мс из 100; сообщений {:.2} на корову в секунду",
            sent as f64 / (STEPS as f64 * TICK) / cows as f64
        );
    }
}
