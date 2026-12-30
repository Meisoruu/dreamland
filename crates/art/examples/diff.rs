//! Насколько два листа значков различаются, по клеткам: `cargo run --example diff -- a.png b.png`
use dreamland_art::models::read_png;

fn main() {
    let read = |i: usize| read_png(&std::fs::read(std::env::args().nth(i).unwrap()).unwrap()).unwrap();
    let (a, b) = (read(1), read(2));
    let mut worst: Vec<(f64, u32)> = (0..150)
        .map(|n| {
            let (x0, y0) = (n % 20 * 52, n / 20 * 52);
            let mut sum = 0.0;
            for y in 0..52 {
                for x in 0..52 {
                    let (p, q) = (a.at(x0 + x, y0 + y), b.at(x0 + x, y0 + y));
                    sum += (0..3).map(|k| f64::from(p[k].abs_diff(q[k]))).sum::<f64>() / 3.0;
                }
            }
            (sum / 2704.0, n)
        })
        .collect();
    worst.sort_by(|a, b| b.0.total_cmp(&a.0));
    println!("среднее {:.2} из 255", worst.iter().map(|w| w.0).sum::<f64>() / 150.0);
    for (d, n) in &worst[..14] {
        println!("{d:.2} клетка {n} {}", dreamland_core::items::Item::list().nth(*n as usize).unwrap().name());
    }
}
