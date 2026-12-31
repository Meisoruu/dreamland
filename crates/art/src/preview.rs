//! Картинки миров для списка: снимок уменьшается, обрезается по центру, пишется в PNG; у мира без снимка — заглушка.

use std::sync::OnceLock;

use crate::front::photo;
use crate::shelf::Picture;

/// Размер картинки в папке мира
pub const SIZE: [u32; 2] = [640, 360];

/// Какие точки и с каким весом складываются в точку `n` из `to`; берётся кусок `len` с места `from`, всего точек `all`
fn weights(from: f32, len: f32, to: u32, all: u32) -> Vec<(u32, Vec<f32>)> {
    let step = len / to as f32;
    let wide = step.max(1.0); // увеличивая, смешиваем соседей; уменьшая — всё, что попало
    (0..to)
        .map(|n| {
            let middle = from + (n as f32 + 0.5) * step;
            let first = (middle - wide).floor().max(0.0) as u32;
            let last = ((middle + wide).ceil() as u32).clamp(first + 1, all);
            let mut list: Vec<f32> = (first..last).map(|x| (1.0 - (x as f32 + 0.5 - middle).abs() / wide).max(0.0)).collect();
            let sum: f32 = list.iter().sum();
            if sum > 0.0 {
                list.iter_mut().for_each(|w| *w /= sum);
            } else {
                list[0] = 1.0;
            }
            (first, list)
        })
        .collect()
}

/// Заполнить `w × h` без растягивания: лишнее обрезано поровну с обеих сторон
pub fn cover(p: &Picture, w: u32, h: u32) -> Picture {
    let (pw, ph) = (p.width as f32, p.height as f32);
    let zoom = (pw / w as f32).min(ph / h as f32);
    let (cw, ch) = (w as f32 * zoom, h as f32 * zoom);
    let across = weights((pw - cw) / 2.0, cw, w, p.width);
    let down = weights((ph - ch) / 2.0, ch, h, p.height);
    let top = down.first().map_or(0, |d| d.0);
    let end = down.iter().map(|d| d.0 + d.1.len() as u32).max().unwrap_or(0);
    // Сначала по строкам, потом по столбцам
    let mut rows = vec![[0f32; 4]; (w * (end - top)) as usize];
    for y in top..end {
        let line = p.pixels[(y * p.width * 4) as usize..][..(p.width * 4) as usize].as_chunks::<4>().0;
        for (x, (first, list)) in across.iter().enumerate() {
            let out = &mut rows[((y - top) * w) as usize + x];
            for (c, k) in line[*first as usize..].iter().zip(list) {
                (0..4).for_each(|i| out[i] += f32::from(c[i]) * k);
            }
        }
    }
    let mut out = Picture::new(w, h);
    for (y, (first, list)) in down.iter().enumerate() {
        for x in 0..w {
            let mut sum = [0f32; 4];
            for (n, k) in list.iter().enumerate() {
                let c = rows[((first - top + n as u32) * w + x) as usize];
                (0..4).for_each(|i| sum[i] += c[i] * k);
            }
            out.set(x, y as u32, sum.map(|v| v.round() as u8));
        }
    }
    out
}

/// Скруглить углы прозрачностью
pub fn round(p: &mut Picture, radius: f32) {
    let (w, h) = (p.width as f32, p.height as f32);
    let r = radius.min(w / 2.0).min(h / 2.0);
    let side = r.ceil() as u32;
    let cols: Vec<u32> = (0..side).chain(p.width.saturating_sub(side)..p.width).collect();
    for y in (0..side).chain(p.height.saturating_sub(side)..p.height) {
        for &x in &cols {
            let (cx, cy) = (x as f32 + 0.5, y as f32 + 0.5);
            let far = (cx - cx.clamp(r, w - r)).hypot(cy - cy.clamp(r, h - r));
            let mut c = p.at(x, y);
            c[3] = (f32::from(c[3]) * (r - far + 0.5).clamp(0.0, 1.0)) as u8;
            p.set(x, y, c);
        }
    }
}

pub fn write_png(p: &Picture) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, p.width, p.height);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    let dots: Vec<u8> = p.pixels.as_chunks::<4>().0.iter().flat_map(|c| [c[0], c[1], c[2]]).collect();
    encoder.write_header().ok()?.write_image_data(&dots).ok()?;
    Some(out)
}

/// Мир ещё без снимка: пейзаж из крупных клеток, у каждого мира свой уголок
pub fn stub(seed: u32, w: u32, h: u32) -> Picture {
    static VIEWS: OnceLock<Vec<Picture>> = OnceLock::new();
    let views = VIEWS.get_or_init(|| (0..3).filter_map(|n| photo(n, 0.0)).map(|p| cover(&p, 192, 108)).collect());
    let mut out = Picture::new(w, h);
    let Some(view) = views.get(seed as usize % views.len().max(1)) else { return out };
    // Клеток поперёк — около сорока, как бы широка ни была картинка
    let cell = (w as f32 / 40.0).max(1.0);
    let (cols, rows) = ((w as f32 / cell).ceil() as u32, (h as f32 / cell).ceil() as u32);
    let spare = [view.width.saturating_sub(cols * 3), view.height.saturating_sub(rows * 3)];
    let at = [(seed >> 4) % (spare[0] + 1), spare[1] / 3 + (seed >> 12) % (spare[1] / 3 + 1)];
    for y in 0..h {
        for x in 0..w {
            let (cx, cy) = ((x as f32 / cell) as u32, (y as f32 / cell) as u32);
            let c = view.at((at[0] + cx * 3 + 1).min(view.width - 1), (at[1] + cy * 3 + 1).min(view.height - 1));
            // Краски приглушены к тёмно-зелёному, чтобы заглушку не путали со снимком
            let tone = |i: usize, dark: f32| (f32::from(c[i] / 20 * 20) * 0.52 + dark * 0.48) as u8;
            out.set(x, y, [tone(0, 20.0), tone(1, 46.0), tone(2, 34.0), 255]);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Слева красное, справа синее, в середине зелёная полоса
    fn flag(w: u32, h: u32) -> Picture {
        let mut p = Picture::new(w, h);
        for y in 0..h {
            for x in 0..w {
                let c = match x * 10 / w {
                    0..4 => [200, 0, 0, 255],
                    4..6 => [0, 200, 0, 255],
                    _ => [0, 0, 200, 255],
                };
                p.set(x, y, c);
            }
        }
        p
    }

    #[test]
    fn covers_without_stretching() {
        // Окно 16:9, 4:3, 21:9 и маленькое: полоса в середине остаётся своей ширины
        for (w, h) in [(1920, 1080), (1024, 768), (2560, 1080), (320, 200)] {
            let p = cover(&flag(w, h), SIZE[0], SIZE[1]);
            assert_eq!((p.width, p.height), (640, 360));
            let green = (0..640).filter(|&x| p.at(x, 180)[1] > 100).count() as f32;
            let zoom = (640.0 / w as f32).max(360.0 / h as f32);
            assert!((green - w as f32 * 0.2 * zoom).abs() < 4.0, "{w}×{h}: {green}");
            assert_eq!((p.at(320, 0), p.at(320, 359)), ([0, 200, 0, 255], [0, 200, 0, 255]));
        }
    }

    #[test]
    fn saved_and_read_back() {
        let p = cover(&flag(800, 450), SIZE[0], SIZE[1]);
        let back = crate::models::read_png(&write_png(&p).unwrap()).unwrap();
        assert_eq!((back.width, back.height), (640, 360));
        assert!(back.pixels == p.pixels);
    }

    #[test]
    fn corners_are_round_and_stubs_differ() {
        let mut p = flag(100, 40);
        round(&mut p, 8.0);
        assert_eq!([p.at(0, 0)[3], p.at(99, 39)[3], p.at(50, 0)[3], p.at(8, 8)[3]], [0, 0, 255, 255]);
        let (a, b) = (stub(0x123_4567, 483, 158), stub(0x765_4321, 483, 158));
        assert!(a.pixels != b.pixels && a.pixels.as_chunks::<4>().0.iter().all(|c| c[3] == 255));
    }
}
