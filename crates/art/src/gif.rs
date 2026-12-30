//! Чтение GIF — ровно столько, сколько нужно просмотрщику: он кладёт рядом с игрой снимки автора из Blender.

use crate::shelf::Picture;

struct Shot {
    /// С какой сотой секунды виден
    from: u32,
    /// x, y, ширина, высота
    area: [usize; 4],
    colors: Vec<[u8; 3]>,
    clear: Option<u8>,
    /// После показа место очищается
    wipes: bool,
    dots: Vec<u8>,
}

pub struct Gif {
    shots: Vec<Shot>,
    /// Весь GIF, сотых секунды
    pub length: u32,
    shown: Option<usize>,
    canvas: Picture,
}

struct Bytes<'a>(&'a [u8]);

impl<'a> Bytes<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let (a, b) = self.0.split_at_checked(n)?;
        self.0 = b;
        Some(a)
    }

    fn byte(&mut self) -> Option<u8> {
        self.take(1).map(|b| b[0])
    }

    fn word(&mut self) -> Option<usize> {
        self.take(2).map(|b| usize::from(u16::from_le_bytes([b[0], b[1]])))
    }

    fn colors(&mut self, flags: u8) -> Option<Vec<[u8; 3]>> {
        if flags & 128 == 0 {
            return Some(Vec::new());
        }
        Some(self.take(3 << ((flags & 7) + 1))?.as_chunks::<3>().0.to_vec())
    }

    /// Куски до пустого — вместе
    fn blocks(&mut self) -> Option<Vec<u8>> {
        let mut out = Vec::new();
        loop {
            match self.byte()? {
                0 => return Some(out),
                n => out.extend(self.take(n.into())?),
            }
        }
    }
}

/// Распаковка LZW: `bits` — сколько бит у точки, `count` — сколько точек
fn unpack(data: &[u8], bits: u8, count: usize) -> Option<Vec<u8>> {
    let (clear, end) = (1usize << bits, (1usize << bits) + 1);
    // Слово — предыдущее и ещё одна точка; длина и первая точка — чтобы писать сразу на место
    let mut words: Vec<(usize, u8, usize)> = Vec::with_capacity(4096);
    let reset = |words: &mut Vec<_>| {
        words.clear();
        words.extend((0..end + 1).map(|c| (usize::MAX, c as u8, 1usize)));
    };
    reset(&mut words);
    let (mut out, mut last): (Vec<u8>, Option<usize>) = (Vec::with_capacity(count), None);
    let (mut hold, mut held, mut wide) = (0u32, 0u32, u32::from(bits) + 1);
    for &b in data {
        hold |= u32::from(b) << held;
        held += 8;
        while held >= wide {
            let code = (hold & ((1 << wide) - 1)) as usize;
            (hold, held) = (hold >> wide, held - wide);
            if code == clear {
                reset(&mut words);
                (wide, last) = (u32::from(bits) + 1, None);
                continue;
            }
            if code == end || out.len() >= count {
                return (out.len() >= count).then_some(out);
            }
            let from = out.len();
            let word = if code < words.len() { code } else { last? };
            let long = words[word].2;
            out.resize(from + long, 0);
            let mut at = word;
            for k in (0..long).rev() {
                out[from + k] = words[at].1;
                at = words[at].0;
            }
            let first = out[from];
            if code >= words.len() {
                out.push(first);
            }
            if let Some(last) = last.filter(|_| words.len() < 4096) {
                words.push((last, first, words[last].2 + 1));
                if words.len() == 1 << wide && wide < 12 {
                    wide += 1;
                }
            }
            last = Some(code);
        }
    }
    (out.len() >= count).then_some(out)
}

impl Gif {
    pub fn read(bytes: &[u8]) -> Option<Self> {
        let mut b = Bytes(bytes);
        if !b.take(6)?.starts_with(b"GIF8") {
            return None;
        }
        let (w, h) = (b.word()?, b.word()?);
        let flags = b.take(3)?[0];
        let common = b.colors(flags)?;
        let (mut shots, mut length): (Vec<Shot>, u32) = (Vec::new(), 0);
        let (mut delay, mut clear, mut wipes) = (0, None, false);
        loop {
            match b.byte()? {
                0x21 => {
                    let kind = b.byte()?;
                    let data = b.blocks()?;
                    if let (0xf9, &[flags, a, c, dot, ..]) = (kind, &data[..]) {
                        delay = u32::from(u16::from_le_bytes([a, c]));
                        (clear, wipes) = ((flags & 1 != 0).then_some(dot), flags >> 2 & 7 == 2);
                    }
                }
                0x2c => {
                    let area = [b.word()?, b.word()?, b.word()?, b.word()?];
                    let flags = b.byte()?;
                    let own = b.colors(flags)?;
                    let bits = b.byte()?;
                    let mut dots = unpack(&b.blocks()?, bits, area[2] * area[3])?;
                    if area[0] + area[2] > w || area[1] + area[3] > h {
                        return None;
                    }
                    if flags & 64 != 0 {
                        // Строки идут в четыре прохода
                        let mut rows = vec![0; dots.len()];
                        let order = [(0, 8), (4, 8), (2, 4), (1, 2)].into_iter().flat_map(|(y, by)| (y..area[3]).step_by(by));
                        for (row, y) in dots.chunks_exact(area[2]).zip(order) {
                            rows[y * area[2]..][..area[2]].copy_from_slice(row);
                        }
                        dots = rows;
                    }
                    let colors = if own.is_empty() { common.clone() } else { own };
                    shots.push(Shot { from: length, area, colors, clear, wipes, dots });
                    length += delay;
                }
                _ => break,
            }
        }
        let canvas = Picture { width: w as u32, height: h as u32, pixels: vec![0; w * h * 4] };
        (!shots.is_empty()).then_some(Self { shots, length, shown: None, canvas })
    }

    /// Что видно через столько сотых секунды от начала. Кадры копятся друг на друге, поэтому назад — с начала
    pub fn at(&mut self, time: f64) -> &Picture {
        let n = self.shots.iter().rposition(|s| f64::from(s.from) <= time).unwrap_or(0);
        if self.shown.is_some_and(|s| s > n) {
            self.shown = None;
        }
        let wide = self.canvas.width as usize;
        let from = self.shown.map_or(0, |s| s + 1);
        if from == 0 {
            self.canvas.pixels.fill(0);
        }
        for k in from..=n {
            if let Some(old) = k.checked_sub(1).map(|k| &self.shots[k]).filter(|s| s.wipes) {
                let [x, y, w, h] = old.area;
                for row in y..y + h {
                    self.canvas.pixels[(row * wide + x) * 4..][..w * 4].fill(0);
                }
            }
            let s = &self.shots[k];
            let [x, y, w, _] = s.area;
            for (row, dots) in s.dots.chunks_exact(w).enumerate() {
                let line = self.canvas.pixels[((y + row) * wide + x) * 4..][..w * 4].as_chunks_mut::<4>().0;
                for (to, dot) in line.iter_mut().zip(dots).filter(|(_, dot)| Some(**dot) != s.clear) {
                    let [r, g, b] = s.colors.get(usize::from(*dot)).copied().unwrap_or_default();
                    *to = [r, g, b, 255];
                }
            }
        }
        self.shown = Some(n);
        &self.canvas
    }

    /// Кадр анимации, с нуля. Клипы сняты по 30 в секунду, а GIF считает сотыми
    pub fn frame(&mut self, n: usize) -> &Picture {
        self.at(n as f64 * 100.0 / 30.0 + 0.51)
    }
}

#[cfg(test)]
mod tests {
    use super::Gif;

    /// Две точки в ширину: красная с синей, через 5 сотых синяя стала красной, а прозрачная осталась прежней
    #[test]
    fn frames_lie_on_each_other() {
        let mut b = b"GIF89a\x02\0\x01\0\x81\0\0".to_vec();
        b.extend([255, 0, 0, 0, 0, 255, 0, 255, 0, 0, 0, 0]);
        let mut shot = |clear: u8, dots: [u8; 2]| {
            b.extend([0x21, 0xf9, 4, clear, 5, 0, 3, 0, 0x2c, 0, 0, 0, 0, 2, 0, 1, 0, 0, 2]);
            // Коды по 3 бита: сброс, точка, точка; четвёртый — конец
            let bits = 4u16 | u16::from(dots[0]) << 3 | u16::from(dots[1]) << 6 | 5 << 9;
            b.extend([2, bits as u8, (bits >> 8) as u8, 0]);
        };
        shot(0, [0, 1]);
        shot(1, [3, 0]);
        b.push(0x3b);
        let mut gif = Gif::read(&b).unwrap();
        assert_eq!(gif.length, 10);
        let (red, blue) = ([255, 0, 0, 255], [0, 0, 255, 255]);
        assert_eq!(gif.at(0.0).pixels, [red, blue].concat());
        assert_eq!(gif.at(7.0).pixels, [red, red].concat());
        assert_eq!(gif.at(4.0).pixels, [red, blue].concat());
        assert!(Gif::read(&b[..30]).is_none());
    }
}
