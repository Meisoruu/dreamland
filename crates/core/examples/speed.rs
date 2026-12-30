//! Сколько занимают генерация и сборка чанка на одном потоке: 225 чанков нового мира с зерном 20.
//!   cargo run --release -p dreamland-core --example speed

use std::time::Instant;

use dreamland_core::mesh::light::{Around, Light};
use dreamland_core::mesh::{CubeFace, Mesher, Quad, Sink};
use dreamland_core::world::{Chunk, Features, Generator};

#[derive(Default)]
struct Count(usize, usize);
impl Sink for Count {
    fn section(&mut self, _: usize) {}
    fn solid(&mut self, _: &CubeFace) {
        self.0 += 1;
    }
    fn cutout(&mut self, _: &CubeFace) {
        self.0 += 1;
    }
    fn detail(&mut self, _: &Quad) {
        self.1 += 1;
    }
    fn water(&mut self, _: &Quad) {
        self.1 += 1;
    }
}

fn line(what: &str, mut ms: Vec<f64>) {
    ms.sort_by(f64::total_cmp);
    let mean = ms.iter().sum::<f64>() / ms.len() as f64;
    let at = |k: f64| ms[((ms.len() - 1) as f64 * k) as usize];
    println!("{what}: в среднем {mean:.2} мс, половина до {:.2}, 95 % до {:.2}, худший {:.2}", at(0.5), at(0.95), at(1.0));
}

fn main() {
    const R: i32 = 7;
    const SIDE: i32 = R * 2 + 3;
    let g = Generator::new(20, Features::NEW);
    let (mut born, mut lit, mut built) = (Vec::new(), Vec::new(), Vec::new());
    let world: Vec<Chunk> = (0..SIDE * SIDE)
        .map(|n| {
            let t = Instant::now();
            let c = g.generate_chunk(n % SIDE - R - 1, n / SIDE - R - 1);
            born.push(t.elapsed().as_secs_f64() * 1e3);
            c
        })
        .collect();
    let (mut mesher, mut light, mut count) = (Mesher::default(), Light::default(), Count::default());
    for cz in -R..=R {
        for cx in -R..=R {
            let around: Around =
                std::array::from_fn(|n| Some(&world[((cz + R + n as i32 / 3) * SIDE + cx + R + n as i32 % 3) as usize]));
            let t = Instant::now();
            light.compute(&around);
            lit.push(t.elapsed().as_secs_f64() * 1e3);
            let t = Instant::now();
            mesher.build(&around, cx, cz, &mut count);
            built.push(t.elapsed().as_secs_f64() * 1e3);
        }
    }
    line("генерация чанка", born);
    line("из сборки — свет", lit);
    line("свет и сборка", built);
    println!("граней: кубов {}, свободных {}", count.0, count.1);
}
