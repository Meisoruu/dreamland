//! Лист всех значков — сверить глазами с прежней игрой: `cargo run --example icons -- лист.png [размер]`

use dreamland_art::icons::icon;
use dreamland_core::items::Item;

fn main() {
    let mut args = std::env::args().skip(1);
    let path = args.next().unwrap_or_else(|| "icons.png".into());
    let side: usize = args.next().and_then(|s| s.parse().ok()).unwrap_or(48);
    let (list, cols, cell): (Vec<Item>, _, _) = (Item::list().collect(), 20, side + 4);
    let rows = list.len().div_ceil(cols);
    let (w, h) = (cols * cell, rows * cell);
    let mut out = [70u8, 88, 74, 255].repeat(w * h);
    let start = std::time::Instant::now();
    for (i, &item) in list.iter().enumerate() {
        let p = icon(item, side);
        for y in 0..side {
            for x in 0..side {
                let [r, g, b, a] = p.at(x as u32, y as u32).map(u32::from);
                let at = ((i / cols * cell + 2 + y) * w + i % cols * cell + 2 + x) * 4;
                for (d, s) in out[at..at + 3].iter_mut().zip([r, g, b]) {
                    *d = ((s * a + u32::from(*d) * (255 - a)) / 255) as u8;
                }
            }
        }
    }
    println!("{} значков за {:?}", list.len(), start.elapsed());
    let file = std::fs::File::create(path).unwrap();
    let mut e = png::Encoder::new(file, w as u32, h as u32);
    e.set_color(png::ColorType::Rgba);
    e.write_header().unwrap().write_image_data(&out).unwrap();
}
