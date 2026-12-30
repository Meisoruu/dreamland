//! Сравнить два снимка: `compare старый.png новый.png вместе.png`. Печатает, насколько они расходятся, и кладёт
//! рядом старый, новый и разницу, усиленную вчетверо.

use std::fs::File;
use std::io::{BufReader, BufWriter};

struct Picture {
    width: usize,
    height: usize,
    /// Точки RGB
    pixels: Vec<[u8; 3]>,
}

fn read(path: &str) -> Picture {
    let mut decoder = png::Decoder::new(BufReader::new(File::open(path).unwrap_or_else(|e| panic!("{path}: {e}"))));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().expect("не PNG");
    let mut data = vec![0; reader.output_buffer_size().expect("слишком большой")];
    let info = reader.next_frame(&mut data).expect("испорчен");
    let step = info.color_type.samples();
    let pixels = data[..info.buffer_size()].chunks_exact(step).map(|p| [p[0], p[1], p[2]]).collect();
    Picture { width: info.width as usize, height: info.height as usize, pixels }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [old, new, out] = &args[..] else {
        panic!("нужно три имени: старый, новый и куда положить")
    };
    let (a, b) = (read(old), read(new));
    assert_eq!((a.width, a.height), (b.width, b.height), "снимки разного размера");
    let far = |p: &[u8; 3], q: &[u8; 3]| (0..3).map(|i| p[i].abs_diff(q[i])).max().unwrap_or(0);
    let gaps: Vec<u8> = a.pixels.iter().zip(&b.pixels).map(|(p, q)| far(p, q)).collect();
    let n = gaps.len() as f64;
    let share = |limit: u8| gaps.iter().filter(|&&g| g > limit).count() as f64 * 100.0 / n;
    let mean = |p: &Picture| {
        (0..3).map(|i| format!("{:.1}", p.pixels.iter().map(|c| f64::from(c[i])).sum::<f64>() / n)).collect::<Vec<_>>().join(" ")
    };
    println!(
        "в среднем {:.2} из 255; больше 4 — {:.1} % точек, больше 16 — {:.1} %, больше 48 — {:.1} %; средний цвет {} и {}",
        gaps.iter().map(|&g| f64::from(g)).sum::<f64>() / n,
        share(4),
        share(16),
        share(48),
        mean(&a),
        mean(&b)
    );
    let mut rows = Vec::with_capacity(gaps.len() * 9);
    for y in 0..a.height {
        let line = y * a.width..(y + 1) * a.width;
        for part in [&a.pixels[line.clone()], &b.pixels[line.clone()]] {
            rows.extend(part.iter().flatten());
        }
        rows.extend(gaps[line].iter().flat_map(|g| [g.saturating_mul(4); 3]));
    }
    let file = BufWriter::new(File::create(out).expect("не записать"));
    let mut encoder = png::Encoder::new(file, a.width as u32 * 3, a.height as u32);
    encoder.set_color(png::ColorType::Rgb);
    encoder.write_header().and_then(|mut w| w.write_image_data(&rows)).expect("не записать");
}
