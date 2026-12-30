//! Кусок снимка крупно или два снимка рядом:
//!   cargo run --example crop -- выход.png во_сколько_раз x y ширина высота снимок.png [второй.png …]
use dreamland_art::models::read_png;
use dreamland_art::shelf::Picture;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let n: Vec<u32> = args[1..6].iter().map(|v| v.parse().unwrap()).collect();
    let [k, x0, y0, w, h] = n[..] else { unreachable!() };
    let pictures: Vec<Picture> = args[6..].iter().map(|p| read_png(&std::fs::read(p).unwrap()).unwrap()).collect();
    let gap = 6;
    let count = pictures.len() as u32;
    let mut out = Picture::new((w * k + gap) * count - gap, h * k);
    for (i, p) in (0..).zip(&pictures) {
        for y in 0..h * k {
            for x in 0..w * k {
                let (px, py) = (x0 + x / k, y0 + y / k);
                if px < p.width && py < p.height {
                    let [r, g, b, _] = p.at(px, py);
                    out.set(i * (w * k + gap) + x, y, [r, g, b, 255]);
                }
            }
        }
    }
    let mut png = png::Encoder::new(std::fs::File::create(&args[0]).unwrap(), out.width, out.height);
    png.set_color(png::ColorType::Rgba);
    png.write_header().unwrap().write_image_data(&out.pixels).unwrap();
}
