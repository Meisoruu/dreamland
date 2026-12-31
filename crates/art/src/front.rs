//! Главный экран по макету автора (Dreamland.html): логотип, надписи кнопок из точек, значки и фоновые снимки.

use zune_jpeg::JpegDecoder;
use zune_jpeg::zune_core::bytestream::ZCursor;
use zune_jpeg::zune_core::colorspace::ColorSpace;
use zune_jpeg::zune_core::options::DecoderOptions;

use crate::shelf::Picture;

/// Снимки для фона: закат, река, цветочный берег
static PHOTOS: [&[u8]; 3] =
    [include_bytes!("../data/sunset.jpg"), include_bytes!("../data/river.jpg"), include_bytes!("../data/shore.jpg")];

/// Снимок `n`, размытый с отклонением `sigma` своих точек. Закат отражён слева направо: солнце не под кнопками.
/// Около 0,1 с работы — не в потоке кадров
pub fn photo(n: usize, sigma: f32) -> Option<Picture> {
    let options = DecoderOptions::default().jpeg_set_out_colorspace(ColorSpace::RGB);
    let mut file = JpegDecoder::new_with_options(ZCursor::new(PHOTOS[n % PHOTOS.len()]), options);
    let mut dots = file.decode().ok()?;
    let (w, h) = file.dimensions()?;
    if n == 0 {
        for row in dots.chunks_exact_mut(w * 3) {
            row.as_chunks_mut::<3>().0.reverse();
        }
    }
    let dots = blur(dots, w, h, sigma);
    let pixels = dots.as_chunks::<3>().0.iter().flat_map(|&[r, g, b]| [r, g, b, 255]).collect();
    Some(Picture { width: w as u32, height: h as u32, pixels })
}

/// Тот же снимок вчетверо меньше и сильно размытый
pub fn haze(p: &Picture) -> Picture {
    let small = crate::preview::cover(p, 480, 270);
    let dots = small.pixels.as_chunks::<4>().0.iter().flat_map(|c| [c[0], c[1], c[2]]).collect();
    let dots = blur(dots, 480, 270, 3.0);
    let pixels = dots.as_chunks::<3>().0.iter().flat_map(|&[r, g, b]| [r, g, b, 255]).collect();
    Picture { width: 480, height: 270, pixels }
}

/// Почти гауссово размытие: три прохода средним
fn blur(mut dots: Vec<u8>, w: usize, h: usize, sigma: f32) -> Vec<u8> {
    // Нечётная ширина окна, чтобы картинка не сдвигалась
    let ideal = (4.0 * sigma * sigma + 1.0).sqrt();
    let low = ((ideal as usize).saturating_sub(1) | 1).max(1);
    let low = if (low + 2) as f32 <= ideal { low + 2 } else { low };
    let n = low as f32;
    let narrow = ((12.0 * sigma * sigma - 3.0 * n * n - 12.0 * n - 9.0) / (-4.0 * n - 4.0)).round().clamp(0.0, 3.0) as usize;
    for pass in 0..3 {
        let r = if pass < narrow { low } else { low + 2 } / 2;
        if r > 0 {
            dots = turn_smear(&dots, w, h, r);
            dots = turn_smear(&dots, h, w, r);
        }
    }
    dots
}

/// Среднее по строкам; строки становятся столбцами, поэтому второй вызов размывает по высоте
fn turn_smear(from: &[u8], w: usize, h: usize, r: usize) -> Vec<u8> {
    let mut out = vec![0; from.len()];
    let long = (2 * r + 1) as u32;
    for y in 0..h {
        let row = from[y * w * 3..][..w * 3].as_chunks::<3>().0;
        let mut sum = [0u32; 3];
        for i in 0..=2 * r {
            let c = row[i.saturating_sub(r).min(w - 1)];
            (0..3).for_each(|k| sum[k] += u32::from(c[k]));
        }
        for x in 0..w {
            let to = &mut out[(x * h + y) * 3..][..3];
            (0..3).for_each(|k| to[k] = ((sum[k] + long / 2) / long) as u8);
            let (old, new) = (row[x.saturating_sub(r)], row[(x + r + 1).min(w - 1)]);
            (0..3).for_each(|k| sum[k] = sum[k] + u32::from(new[k]) - u32::from(old[k]));
        }
    }
    out
}

/// Буква 5 × 7: по знаку на строку, пять младших битов — точки слева направо
fn letter(c: char) -> &'static [u8; 7] {
    match c {
        'D' => b"uhhhhhu",
        'R' => b"uhhukih",
        'E' => b"vgguggv",
        'A' => b"ehhvhhh",
        'M' => b"hrllhhh",
        'L' => b"ggggggv",
        'N' => b"hppljhh",
        'П' => b"vhhhhhh",
        'р' => b"00uhhug",
        'о' => b"00ehhhe",
        'д' => b"00eaavh",
        'л' => b"00f999h",
        'ж' => b"00llell",
        'и' => b"00hjlph",
        'й' => b"4ehjlph",
        'т' => b"00v4444",
        'ь' => b"00gguhu",
        'О' => b"ehhhhhe",
        'н' => b"00hhvhh",
        'ч' => b"00hhf11",
        'а' => b"00e1fhf",
        'я' => b"00fhf9h",
        'г' => b"00vgggg",
        'С' => b"fgggggf",
        'с' => b"00fgggf",
        'е' => b"00ehvgf",
        'в' => b"00uhuhu",
        'Н' => b"hhhvhhh",
        'к' => b"00hikih",
        'В' => b"uhhuhhu",
        'ы' => b"00hhtrt",
        'х' => b"00ha4ah",
        'М' => b"hrllhhh",
        'м' => b"00hrlhh",
        'у' => b"00hhf1e",
        'з' => b"00u1e1u",
        'п' => b"00vhhhh",
        'ю' => b"00iltli",
        'У' => b"hhhf11e",
        'З' => b"eh161he",
        '?' => b"eh12404",
        _ => b"0000000",
    }
}

/// Строки надписи: бит — клетка, младший — левая
type Rows = [u128; 7];

fn rows(text: &str) -> Rows {
    let mut out = [0; 7];
    for (n, c) in text.chars().enumerate() {
        for (row, &code) in out.iter_mut().zip(letter(c)) {
            let bits = (code as char).to_digit(32).unwrap_or(0);
            (0..5).filter(|x| bits & (16 >> x) != 0).for_each(|x| *row |= 1 << (6 * n + x));
        }
    }
    out
}

/// Закрашена ли клетка надписи
fn dot(text: &Rows, x: i32, y: i32) -> bool {
    (0..128).contains(&x) && (0..7).contains(&y) && text[y as usize] >> x & 1 != 0
}

/// Точка `x, y` в клетке надписи или ближе `more` к ней: клетки обведены
fn near(text: &Rows, x: f32, y: f32, more: f32) -> bool {
    [-more, 0.0, more]
        .iter()
        .any(|dy| [-more, 0.0, more].iter().any(|dx| dot(text, (x + dx).floor() as i32, (y + dy).floor() as i32)))
}

/// 4 × 4 пробы на точку; `at` получает место в мерах рисунка `[левый край, верх, ширина, высота]`
fn sample(w: u32, h: u32, [left, top, wide, tall]: [f32; 4], at: impl Fn(f32, f32) -> Option<[u8; 3]> + Sync) -> Picture {
    let mut out = Picture::new(w, h);
    let line = |y: u32, row: &mut [u8]| {
        for (x, dot) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let (mut sum, mut hits) = ([0u32; 3], 0);
            for k in 0..16 {
                let px = (x as f32 + ((k % 4) as f32 + 0.5) / 4.0) / w as f32;
                let py = (y as f32 + ((k / 4) as f32 + 0.5) / 4.0) / h as f32;
                if let Some(c) = at(left + px * wide, top + py * tall) {
                    (0..3).for_each(|i| sum[i] += u32::from(c[i]));
                    hits += 1;
                }
            }
            if hits > 0 {
                let [r, g, b] = sum.map(|v| (v / hits) as u8);
                *dot = [r, g, b, (hits * 255 / 16) as u8];
            }
        }
    };
    // Большие — всеми ядрами: логотип рисуется в первом же кадре
    let hands = if w * h < 20_000 { 1 } else { std::thread::available_parallelism().map_or(1, |n| n.get().min(8)) };
    let part = h.div_ceil(hands as u32).max(1);
    let band = |n: usize, rows: &mut [u8]| {
        for (y, row) in rows.chunks_exact_mut(w as usize * 4).enumerate() {
            line(n as u32 * part + y as u32, row);
        }
    };
    let mut bands = out.pixels.chunks_mut((w * part * 4).max(4) as usize).enumerate();
    let first = bands.next();
    std::thread::scope(|s| {
        for (n, rows) in bands {
            let band = &band;
            s.spawn(move || band(n, rows));
        }
        if let Some((n, rows)) = first {
            band(n, rows);
        }
    });
    out
}

/// Ширина надписи кнопки: на столько её высота (9) меньше
pub fn label_width(text: &str) -> f32 {
    6.0 * text.chars().count() as f32 + 1.0
}

/// Надпись кнопки белым, высотой 9 клеток с полями
pub fn label(text: &str, w: u32, h: u32) -> Picture {
    let letters = rows(text);
    sample(w, h, [-1.0, -1.0, label_width(text), 9.0], |x, y| near(&letters, x, y, 0.175).then_some([255; 3]))
}

const fn hex(c: u32) -> [u8; 3] {
    [(c >> 16) as u8, (c >> 8) as u8, c as u8]
}

/// Место логотипа: ширина и высота в его клетках
pub const LOGO: [f32; 2] = [108.0, 25.0];

/// Логотип: буквы с пятью слоями глубины, трава сверху и лианы снизу
pub fn logo(w: u32, h: u32) -> Picture {
    const LAYERS: [[u8; 3]; 5] = [hex(0xff_e0a6), hex(0xd9_9b5c), hex(0xa9_6431), hex(0x83_4626), hex(0x51_2e1c)];
    const FACE: [[u8; 3]; 2] = [hex(0xff_f3c9), hex(0xeb_bd7c)];
    let letters = rows("DREAMLAND");
    let lean = 7f32.to_radians().tan();
    sample(w, h, [-1.0, -3.0, LOGO[0], LOGO[1]], |x, y| {
        let x = x - 2.0 + y * lean;
        let inside = |[l, t, w, h]: [f32; 4]| x >= l && y >= t && x < l + w && y < t + h;
        let vine = |a: f32| {
            let parts = [[a, 13.0, 1.0, 5.0], [a - 1.0, 17.0, 1.0, 4.0], [a - 2.0, 15.0, 2.0, 2.0], [a + 1.0, 17.0, 1.0, 2.0]];
            parts.into_iter().any(inside)
        };
        if [4.0, 28.0, 64.0, 69.0, 100.0].into_iter().any(vine) {
            return Some(hex(0x83_972c));
        }
        for a in [2.0, 17.0, 37.0, 62.0, 88.0, 97.0] {
            if inside([a, -1.0, 3.0, 1.0]) {
                return Some(hex(0x98_b541));
            }
            if [[a, -1.0, 5.0, 2.0], [a - 1.0, 0.0, 1.0, 1.0], [a + 1.0, 1.0, 1.0, 2.0]].into_iter().any(inside) {
                return Some(hex(0x51_7020));
            }
        }
        for (k, color) in LAYERS.into_iter().enumerate() {
            let y = y - k as f32;
            if !near(&letters, x / 2.0, y / 2.0, 0.18) {
                continue;
            }
            // Обводка лежит на краю каждой клетки, внутри — перелив
            let edge = |v: f32| (v / 2.0 - (v / 2.0).round()).abs() < 0.18;
            if k > 0 || edge(x) || edge(y) || !dot(&letters, (x / 2.0).floor() as i32, (y / 2.0).floor() as i32) {
                return Some(color);
            }
            let part = (y / 14.0).clamp(0.0, 1.0);
            return Some([0, 1, 2].map(|i| (f32::from(FACE[0][i]) * (1.0 - part) + f32::from(FACE[1][i]) * part) as u8));
        }
        None
    })
}

/// Мягкая тень картинки одной прозрачностью, с полями `more` со всех сторон
pub fn shadow(of: &Picture, sigma: f32, more: u32) -> Picture {
    let (w, h) = (of.width + 2 * more, of.height + 2 * more);
    let mut dots = vec![0u8; (w * h * 3) as usize];
    for y in 0..of.height {
        for x in 0..of.width {
            dots[(((y + more) * w + x + more) * 3) as usize] = of.at(x, y)[3];
        }
    }
    let dots = blur(dots, w as usize, h as usize, sigma);
    let pixels = dots.as_chunks::<3>().0.iter().flat_map(|c| [255, 255, 255, c[0]]).collect();
    Picture { width: w, height: h, pixels }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Sign {
    Continue,
    Single,
    Network,
    Settings,
    Quit,
    Pencil,
    Face,
    // Из клеток, для паузы и списка миров
    Play,
    Gear,
    Computers,
    Door,
}

/// Стрелка «играть» ступеньками
const PLAY: &[&str] = &[
    "##..........",
    "###.........",
    "#####.......",
    "######......",
    "########....",
    "#########...",
    "###########.",
    "############",
    "###########.",
    "#########...",
    "########....",
    "######......",
    "#####.......",
    "###.........",
    "##..........",
];
const GEAR: &[&str] = &[
    "........###........",
    "........###........",
    "...##...###...##...",
    "..###############..",
    "..###############..",
    "...###.......###...",
    "...##.........##...",
    "...##.........##...",
    "#####...###...#####",
    "#####...###...#####",
    "#####...###...#####",
    "...##.........##...",
    "...##.........##...",
    "...###.......###...",
    "..###############..",
    "..###############..",
    "...##...###...##...",
    "........###........",
    "........###........",
];
/// Два компьютера, соединённые проводом
const COMPUTERS: &[&str] = &[
    ".###########...............",
    "#############..............",
    "##.........##..............",
    "##.........##..............",
    "##.........##..............",
    "##.........##..............",
    "##.........##..............",
    "#############..............",
    ".###########...............",
    ".....###.......###########.",
    "...#######....#############",
    "..............##.........##",
    ".....#........##.........##",
    ".....#........##.........##",
    ".....########.##.........##",
    "..............##.........##",
    "..............#############",
    "...............###########.",
    "...................###.....",
    ".................#######...",
];
/// Дверь и стрелка наружу; «o» — само полотно двери
const DOOR: &[&str] = &[
    "############...........",
    "############...........",
    "##oooooooo##...........",
    "##oooooooo##...........",
    "##oooooooo##....##.....",
    "##oooooooo##....###....",
    "##oooooooo##.....###...",
    "##oooooooo##......###..",
    "##ooooo##o##.##########",
    "##ooooo##o##.##########",
    "##oooooooo##......###..",
    "##oooooooo##.....###...",
    "##oooooooo##....###....",
    "##oooooooo##....##.....",
    "##oooooooo##...........",
    "##oooooooo##...........",
    "############...........",
    "############...........",
];

impl Sign {
    fn cells(self) -> Option<&'static [&'static str]> {
        Some(match self {
            Self::Play => PLAY,
            Self::Gear => GEAR,
            Self::Computers => COMPUTERS,
            Self::Door => DOOR,
            _ => return None,
        })
    }

    /// Ширина и высота в клетках
    pub fn size(self) -> [f32; 2] {
        self.cells().map_or([16.0; 2], |c| [c[0].len() as f32, c.len() as f32])
    }
}

/// Значок из клеток белым: точка на границе клеток получает долю каждой
fn tiles(rows: &[&str], w: u32, h: u32) -> Picture {
    let (cols, lines) = (rows[0].len(), rows.len());
    let mut out = Picture::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let light = |k: u32| {
                let at =
                    |v: u32, k: u32, side: u32, n: usize| ((v as f32 + (k as f32 + 0.5) / 4.0) / side as f32 * n as f32) as usize;
                match rows[at(y, k / 4, h, lines).min(lines - 1)].as_bytes()[at(x, k % 4, w, cols).min(cols - 1)] {
                    b'#' => 255,
                    b'o' => 34,
                    _ => 0,
                }
            };
            out.set(x, y, [255, 255, 255, ((0..16).map(light).sum::<u32>() / 16) as u8]);
        }
    }
    out
}

type Points = &'static [[f32; 2]];

/// Значок белым; куб и лицо — цветные
pub fn sign(s: Sign, w: u32, h: u32) -> Picture {
    const WHITE: u32 = 0xff_ffff;
    const GEAR: Points = &[
        [6., 0.],
        [10., 0.],
        [10., 2.],
        [12., 3.],
        [14., 2.],
        [16., 5.],
        [14., 6.],
        [14., 10.],
        [16., 11.],
        [14., 14.],
        [12., 13.],
        [10., 14.],
        [10., 16.],
        [6., 16.],
        [6., 14.],
        [4., 13.],
        [2., 14.],
        [0., 11.],
        [2., 10.],
        [2., 6.],
        [0., 5.],
        [2., 2.],
        [4., 3.],
        [6., 2.],
    ];
    const DOOR: Points = &[
        [1., 1.],
        [10., 1.],
        [10., 5.],
        [8., 5.],
        [8., 3.],
        [3., 3.],
        [3., 13.],
        [8., 13.],
        [8., 11.],
        [10., 11.],
        [10., 15.],
        [1., 15.],
    ];
    if let Some(rows) = s.cells() {
        return tiles(rows, w, h);
    }
    // Верхние — последними
    let shapes: &[(Points, u32)] = match s {
        Sign::Continue => &[(&[[3., 1.], [15., 8.], [3., 15.]], WHITE)],
        Sign::Single => &[
            (&[[1., 4.], [8., 1.], [15., 4.], [15., 12.], [8., 16.], [1., 12.]], 0x95_6033),
            (&[[1., 4.], [8., 1.], [15., 4.], [15., 7.], [8., 10.], [1., 7.]], 0x86_bd4c),
        ],
        Sign::Network => &[
            (&[[2., 2.], [7., 2.], [7., 7.], [2., 7.]], WHITE),
            (&[[10., 3.], [14., 3.], [14., 7.], [10., 7.]], WHITE),
            (&[[0., 10.], [2., 10.], [2., 9.], [7., 9.], [7., 10.], [9., 10.], [9., 15.], [0., 15.]], WHITE),
            (&[[10., 9.], [15., 9.], [15., 10.], [16., 10.], [16., 15.], [11., 15.], [11., 10.], [10., 10.]], WHITE),
        ],
        Sign::Settings => &[(GEAR, WHITE)],
        Sign::Quit => &[(DOOR, WHITE), (&[[6., 7.], [12., 7.], [12., 5.], [16., 8.], [12., 11.], [12., 9.], [6., 9.]], WHITE)],
        Sign::Pencil => &[
            (&[[2., 11.], [10., 3.], [13., 6.], [5., 14.], [2., 14.]], WHITE),
            (&[[11., 2.], [13., 0.], [16., 3.], [14., 5.]], WHITE),
        ],
        _ => return sample(w, h, [0.0, 0.0, 8.0, 8.0], face),
    };
    sample(w, h, [0.0, 0.0, 16.0, 16.0], |x, y| {
        if s == Sign::Settings && (x - 8.0).hypot(y - 8.0) < 3.0 {
            return None;
        }
        shapes.iter().rev().find(|(p, _)| within(p, x, y)).map(|s| hex(s.1))
    })
}

fn face(x: f32, y: f32) -> Option<[u8; 3]> {
    const ROWS: [&[u8; 8]; 8] =
        [b"hhhhhhhh", b"hhhhhhhh", b"hhbbhhhh", b"hssshssh", b"hsessesh", b"bsessesb", b"bssssssb", b"bssmmssb"];
    Some(hex(match ROWS[(y as usize).min(7)][(x as usize).min(7)] {
        b'h' => 0x48_2e20,
        b's' => 0xed_bc90,
        b'e' => 0x27_1c18,
        b'm' => 0xad_684c,
        _ => 0xb4_8560,
    }))
}

fn within(points: Points, x: f32, y: f32) -> bool {
    let mut odd = false;
    for (i, a) in points.iter().enumerate() {
        let b = points[(i + 1) % points.len()];
        if (a[1] > y) != (b[1] > y) && x < (b[0] - a[0]) * (y - a[1]) / (b[1] - a[1]) + a[0] {
            odd = !odd;
        }
    }
    odd
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn photos_open_and_blur() {
        for n in 0..PHOTOS.len() {
            let (sharp, soft) = (photo(n, 0.0).unwrap(), photo(n, 4.0).unwrap());
            assert_eq!((sharp.width, sharp.height, soft.width, soft.height), (1920, 1080, 1920, 1080));
            let mean = |p: &Picture| p.pixels.iter().map(|&v| f64::from(v)).sum::<f64>() / p.pixels.len() as f64;
            assert!((mean(&sharp) - mean(&soft)).abs() < 1.0, "размытие не меняет яркость");
            let rough = |p: &Picture| (1..1920).map(|x| u32::from(p.at(x, 540)[0].abs_diff(p.at(x - 1, 540)[0]))).sum::<u32>();
            assert!(rough(&soft) * 2 < rough(&sharp));
        }
    }

    /// Размытие — около заданного отклонения и без сдвига
    #[test]
    fn blur_is_as_wide_as_asked() {
        for sigma in [1.0f32, 2.0, 5.0] {
            let (w, h) = (101, 101);
            let mut dots = vec![0u8; w * h * 3];
            for y in 0..h {
                dots[(y * w + 50) * 3] = 255; // тонкая черта сверху вниз
            }
            let out = blur(dots, w, h, sigma);
            let row: Vec<f32> = (0..w).map(|x| f32::from(out[(50 * w + x) * 3])).collect();
            let sum: f32 = row.iter().sum();
            let mean = row.iter().enumerate().map(|(x, v)| x as f32 * v).sum::<f32>() / sum;
            let wide = (row.iter().enumerate().map(|(x, v)| (x as f32 - mean).powi(2) * v).sum::<f32>() / sum).sqrt();
            assert!((mean - 50.0).abs() < 0.1 && (wide / sigma - 1.0).abs() < 0.2, "{sigma}: {mean} {wide}");
        }
    }

    #[test]
    fn every_menu_letter_is_drawn() {
        for text in [
            "Продолжить",
            "Одиночная игра",
            "Сетевая игра",
            "Настройки",
            "Выход",
            "DREAMLAND",
            "Пауза",
            "Мои миры",
            "Новый мир",
            "Переименовать",
            "Удалить мир?",
            "Управление сервером",
            "Закрыть доступ?",
            "Выйти в меню?",
            "Закрыть игру?",
        ] {
            assert!(text.chars().count() <= 21, "{text}");
            for c in text.chars().filter(|&c| c != ' ') {
                assert_ne!(letter(c), b"0000000", "нет буквы {c}");
            }
        }
        for s in [Sign::Play, Sign::Gear, Sign::Computers, Sign::Door] {
            let rows = s.cells().unwrap();
            assert!(rows.iter().all(|r| r.len() == rows[0].len()), "{s:?}");
            let [w, h] = s.size();
            let p = sign(s, 2 * w as u32, 2 * h as u32);
            assert!(p.pixels.as_chunks::<4>().0.iter().all(|c| [0, 34, 255].contains(&c[3])), "{s:?}: клетки по две точки");
        }
        let p = logo(432, 100);
        let filled = p.pixels.as_chunks::<4>().0.iter().filter(|c| c[3] > 0).count();
        assert!((0.3..0.9).contains(&(filled as f64 / 43200.0)));
    }
}
