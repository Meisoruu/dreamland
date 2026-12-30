//! Снимки прежней и новой игры с одинаковыми именами: чем отличаются. Рядом ложится картинка разницы, вчетверо ярче.
//!   cargo run --example pair -- папка_старых папка_новых куда_класть_разницу
use std::path::Path;

use dreamland_art::models::read_png;
use dreamland_art::shelf::Picture;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [old, new, out] = &args[..] else { panic!("нужны три папки") };
    std::fs::create_dir_all(out).unwrap();
    let mut names: Vec<_> = std::fs::read_dir(old).unwrap().map(|f| f.unwrap().file_name()).collect();
    names.sort();
    for name in names.iter().filter(|n| Path::new(n).extension().is_some_and(|e| e == "png")) {
        let read = |dir: &str| std::fs::read(Path::new(dir).join(name)).ok().and_then(|b| read_png(&b));
        let (Some(a), Some(b)) = (read(old), read(new)) else {
            println!("{}: пары нет", name.to_string_lossy());
            continue;
        };
        let (w, h) = (a.width.min(b.width), a.height.min(b.height));
        let mut diff = Picture::new(w, h);
        let (mut sum, mut shift, mut far, mut area) = (0.0, [0i64; 3], 0u32, [w, h, 0, 0]);
        for y in 0..h {
            for x in 0..w {
                let (p, q) = (a.at(x, y), b.at(x, y));
                let d: [u8; 3] = std::array::from_fn(|k| p[k].abs_diff(q[k]));
                for k in 0..3 {
                    shift[k] += i64::from(q[k]) - i64::from(p[k]);
                }
                let most = d.into_iter().max().unwrap();
                sum += d.iter().map(|&v| f64::from(v)).sum::<f64>() / 3.0;
                if most > 40 {
                    far += 1;
                    area = [area[0].min(x), area[1].min(y), area[2].max(x), area[3].max(y)];
                }
                diff.set(x, y, [d[0].saturating_mul(4), d[1].saturating_mul(4), d[2].saturating_mul(4), 255]);
            }
        }
        println!(
            "{}: {}×{} и {}×{}, в среднем {:.2} из 255, сдвиг {:.2?}, заметно других точек {:.2} %, все внутри {area:?}",
            name.to_string_lossy(),
            a.width,
            a.height,
            b.width,
            b.height,
            sum / f64::from(w * h),
            shift.map(|v| v as f64 / f64::from(w * h)),
            f64::from(far) * 100.0 / f64::from(w * h)
        );
        let mut png = png::Encoder::new(std::fs::File::create(Path::new(out).join(name)).unwrap(), w, h);
        png.set_color(png::ColorType::Rgba);
        png.write_header().unwrap().write_image_data(&diff.pixels).unwrap();
    }
}
