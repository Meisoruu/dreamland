//! Надписи: раскладка `cosmic-text`, буквы лежат на страницах картинок интерфейса. Размеры — в точках экрана.

use std::collections::HashMap;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::rc::Rc;

use cosmic_text::{
    Attrs, Buffer, CacheKey, CacheKeyFlags, CacheMetrics, Family, FontSystem, Metrics, Shaping, SwashCache, SwashContent, Weight,
    Wrap, fontdb,
};
use dreamland_art::paper::{Atlas, INK, MASK, Quad, Spot};

/// Не нужна столько кадров — раскладку забываем
const FORGET: u64 = 240;
/// Сколько буквы занимают над чертой и под ней, долей размера: Segoe UI и Consolas. По ним сверстано всё окно, поэтому
/// и чужой шрифт стоит на тех же строках
const RISE: [[f32; 2]; 2] = [[1.0791, 0.251], [0.9199, 0.251]];

/// Шрифты Windows лежат в её папке. Вшивать их нельзя: лицензия не разрешает
#[cfg(windows)]
mod fonts {
    use super::fontdb::Database;

    pub const NAMES: [&str; 2] = ["Segoe UI", "Consolas"];

    pub fn load() -> Database {
        let root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
        let folder = std::path::PathBuf::from(root).join("Fonts");
        let mut db = Database::new();
        for file in [
            "segoeui.ttf",
            "segoeuib.ttf",
            "seguisb.ttf",
            "seguibl.ttf",
            "segoeuii.ttf",
            "segoeuiz.ttf",
            "seguisym.ttf",
            "consola.ttf",
            "consolab.ttf",
        ] {
            let _ = db.load_font_file(folder.join(file)); // чего-то нет — возьмём похожий
        }
        if db.is_empty() {
            db.load_system_fonts();
        }
        db
    }

    pub fn fit(_: u16, _: bool, _: bool) -> f32 {
        1.0
    }
}

/// В Linux какие шрифты стоят — заранее неизвестно, поэтому везём свои, свободные
#[cfg(not(windows))]
mod fonts {
    use super::fontdb::Database;

    pub const NAMES: [&str; 2] = ["Noto Sans", "Noto Sans Mono"];

    pub fn load() -> Database {
        let mut db = Database::new();
        let files: [&'static [u8]; 10] = [
            include_bytes!("../fonts/NotoSans-Regular.ttf"),
            include_bytes!("../fonts/NotoSans-SemiBold.ttf"),
            include_bytes!("../fonts/NotoSans-Bold.ttf"),
            include_bytes!("../fonts/NotoSans-Black.ttf"),
            include_bytes!("../fonts/NotoSans-Italic.ttf"),
            include_bytes!("../fonts/NotoSans-BoldItalic.ttf"),
            include_bytes!("../fonts/NotoSansMono-Regular.ttf"),
            include_bytes!("../fonts/NotoSansMono-Bold.ttf"),
            include_bytes!("../fonts/DejaVuSans.ttf"), // стрелки и значки, которых нет в Noto
            include_bytes!("../fonts/DejaVuSans-Bold.ttf"),
        ];
        for file in files {
            db.load_font_source(super::fontdb::Source::Binary(std::sync::Arc::new(file)));
        }
        db
    }

    /// Во сколько раз уменьшить буквы, чтобы надписи были не шире, чем в Windows. Посчитано по всем надписям игры
    pub fn fit(weight: u16, italic: bool, mono: bool) -> f32 {
        match (mono, italic, weight) {
            (true, ..) => 0.916,
            (_, true, ..600) => 0.955,
            (_, true, _) => 1.0,
            (_, _, ..650) => 0.92,
            (_, _, 650..800) => 0.935,
            _ => 0.945,
        }
    }
}

/// Кусок надписи со своим видом
#[derive(Clone, Copy, Debug)]
pub struct Piece<'a> {
    pub text: &'a str,
    pub weight: u16,
    pub color: [u8; 4],
    pub italic: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Style {
    /// Точек экрана
    pub size: f32,
    /// Высота строки, долей размера; 0 — как у шрифта
    pub line: f32,
    /// Между буквами, долей размера
    pub spacing: f32,
    /// Все буквы одной ширины
    pub mono: bool,
    /// Переносить строки по этой ширине
    pub wrap: Option<f32>,
}

/// Буква стоит с дробным шагом, как в браузере: место на экране известно только при рисовании
struct Glyph {
    font: fontdb::ID,
    id: u16,
    size: f32,
    weight: Weight,
    flags: CacheKeyFlags,
    at: [f32; 2],
    color: u8,
}

impl Glyph {
    fn place(&self, x: f32, y: f32) -> (CacheKey, i32, i32) {
        let at = (x + self.at[0], (y + self.at[1]).round());
        CacheKey::new(self.font, self.id, self.size, at, self.weight, self.flags)
    }
}

/// Разложенная надпись
pub struct Laid {
    key: u64,
    glyphs: Vec<Glyph>,
    pub width: f32,
    pub height: f32,
    /// Где кончается каждая буква: место в тексте, верх строки и край
    pub stops: Vec<(usize, f32, f32)>,
}

#[derive(Clone, Copy)]
struct Drawn {
    spot: Spot,
    left: i32,
    top: i32,
    colored: bool,
}

pub struct Text {
    fonts: Option<FontSystem>,
    swash: SwashCache,
    laid: HashMap<u64, (Rc<Laid>, u64)>,
    drawn: HashMap<CacheKey, Option<Drawn>>,
    blurs: HashMap<(u64, u32), Option<Spot>>,
    frame: u64,
}

impl Default for Text {
    fn default() -> Self {
        Self::new()
    }
}

impl Text {
    /// Только нужные шрифты; остальные не читаем — их бывают сотни
    pub fn new() -> Self {
        let db = fonts::load();
        let fonts = (!db.is_empty()).then(|| FontSystem::new_with_locale_and_db("ru".into(), db));
        Self { fonts, swash: SwashCache::new(), laid: HashMap::new(), drawn: HashMap::new(), blurs: HashMap::new(), frame: 0 }
    }

    /// Начало кадра
    pub fn tick(&mut self) {
        self.frame += 1;
        if self.frame.is_multiple_of(FORGET) {
            let old = self.frame - FORGET;
            self.laid.retain(|_, l| l.1 > old);
        }
    }

    /// Страницы картинок начаты заново
    pub fn forget(&mut self) {
        self.drawn.clear();
        self.blurs.clear();
    }

    fn key(pieces: &[Piece], s: &Style) -> u64 {
        let mut h = DefaultHasher::new();
        for p in pieces {
            (p.text, p.weight, p.italic).hash(&mut h);
        }
        (s.size.to_bits(), s.line.to_bits(), s.spacing.to_bits(), s.mono, s.wrap.map(f32::to_bits)).hash(&mut h);
        h.finish()
    }

    pub fn lay(&mut self, pieces: &[Piece], s: &Style) -> Rc<Laid> {
        let key = Self::key(pieces, s);
        if let Some(l) = self.laid.get_mut(&key) {
            l.1 = self.frame;
            return l.0.clone();
        }
        let mut out = Laid { key, glyphs: Vec::new(), width: 0.0, height: 0.0, stops: Vec::new() };
        let [rise, mut fall] = RISE[usize::from(s.mono)].map(|v| (v * s.size).round());
        if s.size >= 25.0 && pieces.iter().any(|p| p.weight >= 800) {
            fall += 1.0; // Segoe UI Black чуть глубже
        }
        let line = if s.line > 0.0 { (s.size * s.line * 64.0).floor() / 64.0 } else { rise + fall };
        let foot = ((line - rise - fall) / 2.0).floor() + rise;
        if let Some(fonts) = &mut self.fonts {
            let metrics = Metrics::new(s.size, line);
            let mut buffer = Buffer::new(fonts, metrics);
            buffer.set_wrap(if s.wrap.is_some() { Wrap::WordOrGlyph } else { Wrap::None });
            buffer.set_size(s.wrap.map(|w| w + 0.1), None);
            let family = Family::Name(fonts::NAMES[usize::from(s.mono)]);
            let look = |n: usize, p: &Piece| {
                let mut a = Attrs::new().family(family).weight(Weight(p.weight)).metadata(n);
                let size = s.size * fonts::fit(p.weight, p.italic, s.mono);
                a.metrics_opt = Some(CacheMetrics::from(Metrics::new(size, line)));
                if p.italic {
                    a = a.style(cosmic_text::Style::Italic);
                }
                if s.spacing != 0.0 { a.letter_spacing(s.spacing) } else { a }
            };
            let base = Attrs::new().family(family);
            let spans: Vec<_> = pieces.iter().enumerate().map(|(n, p)| (p.text, look(n, p))).collect();
            buffer.set_rich_text(spans, &base, Shaping::Advanced, None);
            buffer.shape_until_scroll(fonts, false);
            let whole: String = pieces.iter().map(|p| p.text).collect();
            let starts: Vec<usize> = std::iter::once(0).chain(whole.match_indices('\n').map(|m| m.0 + 1)).collect();
            for (n, run) in buffer.layout_runs().enumerate() {
                let top = n as f32 * line;
                out.width = out.width.max(run.line_w);
                out.height = top + line;
                let from = starts.get(run.line_i).copied().unwrap_or(0);
                for g in run.glyphs {
                    out.glyphs.push(Glyph {
                        font: g.font_id,
                        id: g.glyph_id,
                        size: g.font_size,
                        weight: g.font_weight,
                        flags: g.cache_key_flags,
                        at: [g.x + g.font_size * g.x_offset, top + foot + g.y - g.font_size * g.y_offset],
                        color: g.metadata as u8,
                    });
                    out.stops.push((from + g.end, top, g.x + g.w));
                }
            }
        }
        if out.height == 0.0 {
            out.height = line;
        }
        let out = Rc::new(out);
        self.laid.insert(key, (out.clone(), self.frame));
        out
    }

    fn glyph(&mut self, key: CacheKey, atlas: &mut Atlas) -> Option<Drawn> {
        if let Some(&d) = self.drawn.get(&key) {
            return d;
        }
        let image = self.fonts.as_mut().and_then(|f| self.swash.get_image_uncached(f, key));
        let made = image.filter(|i| i.placement.width > 0 && i.placement.height > 0).and_then(|i| {
            let colored = i.content == SwashContent::Color;
            let pixels: Vec<u8> = if colored { i.data } else { i.data.iter().flat_map(|&a| [255, 255, 255, a]).collect() };
            let spot = atlas.add(i.placement.width, i.placement.height, &pixels)?;
            Some(Drawn { spot, left: i.placement.left, top: i.placement.top, colored })
        });
        self.drawn.insert(key, made);
        made
    }

    /// Буквы прямоугольниками. `paint` — цвет куска по его номеру
    pub fn draw(
        &mut self,
        laid: &Laid,
        [x, y]: [f32; 2],
        paint: impl Fn(usize) -> [u8; 4],
        (clip, alpha): ([f32; 4], f32),
        atlas: &mut Atlas,
        out: &mut Vec<Quad>,
    ) {
        for g in &laid.glyphs {
            let (key, gx, gy) = g.place(x, y);
            let Some(d) = self.glyph(key, atlas) else { continue };
            let [w, h] = d.spot.size.map(|v| v as f32);
            let at = [(gx + d.left) as f32, (gy - d.top) as f32];
            if at[0] >= clip[2] || at[1] >= clip[3] || at[0] + w <= clip[0] || at[1] + h <= clip[1] {
                continue;
            }
            let color = paint(usize::from(g.color));
            out.push(Quad {
                area: [at[0], at[1], w, h],
                picture: [d.spot.at[0] as f32, d.spot.at[1] as f32, w, h],
                clip,
                alpha: if d.colored { alpha * f32::from(color[3]) / 255.0 } else { alpha },
                page: d.spot.page + 1,
                flags: if d.colored { 0 } else { MASK | INK },
                from: if d.colored { [0; 4] } else { color },
                to: if d.colored { [0; 4] } else { color },
                ..Quad::default()
            });
        }
    }

    /// Размытая тень всей надписи — одной картинкой. Возвращает картинку и запас по краям
    pub fn blurred(&mut self, laid: &Laid, radius: u32, atlas: &mut Atlas) -> Option<(Spot, f32)> {
        let more = radius * 2;
        let key = (laid.key, radius);
        if let Some(&s) = self.blurs.get(&key) {
            return s.map(|s| (s, more as f32));
        }
        let (w, h) = (laid.width.ceil() as usize + 2 * more as usize, laid.height.ceil() as usize + 2 * more as usize);
        let mut dots = vec![0.0f32; w * h];
        for g in &laid.glyphs {
            let (key, gx, gy) = g.place(more as f32, more as f32);
            let Some(i) = self.fonts.as_mut().and_then(|f| self.swash.get_image_uncached(f, key)) else { continue };
            let (gw, step) = (i.placement.width as usize, if i.content == SwashContent::Color { 4 } else { 1 });
            for (n, a) in i.data.iter().skip(step - 1).step_by(step).enumerate() {
                let x = gx + i.placement.left + (n % gw) as i32;
                let y = gy - i.placement.top + (n / gw) as i32;
                if (0..w as i32).contains(&x) && (0..h as i32).contains(&y) {
                    let d = &mut dots[y as usize * w + x as usize];
                    *d = d.max(f32::from(*a) / 255.0);
                }
            }
        }
        // Размытие CSS: гауссово, отклонение — половина радиуса
        let sigma = (radius as f32 / 2.0).max(0.5);
        let kernel: Vec<f32> = (-(more as i32)..=more as i32).map(|i| (-(i * i) as f32 / (2.0 * sigma * sigma)).exp()).collect();
        let sum: f32 = kernel.iter().sum();
        let smear = |from: &[f32], dx: usize, dy: usize| -> Vec<f32> {
            (0..w * h)
                .map(|n| {
                    let (x, y) = ((n % w) as i32, (n / w) as i32);
                    let part = |(k, v): (usize, &f32)| {
                        let i = k as i32 - more as i32;
                        let (x, y) = (x + i * dx as i32, y + i * dy as i32);
                        let inside = (0..w as i32).contains(&x) && (0..h as i32).contains(&y);
                        if inside { from[y as usize * w + x as usize] * v } else { 0.0 }
                    };
                    kernel.iter().enumerate().map(part).sum::<f32>() / sum
                })
                .collect()
        };
        let dots = smear(&smear(&dots, 1, 0), 0, 1);
        let pixels: Vec<u8> = dots.iter().flat_map(|&a| [255, 255, 255, (a * 255.0).round() as u8]).collect();
        let spot = atlas.add(w as u32, h as u32, &pixels);
        self.blurs.insert(key, spot);
        spot.map(|s| (s, more as f32))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLAIN: Piece = Piece { text: "", weight: 400, color: [255; 4], italic: false };

    /// Перенос, места букв и повтор раскладки
    #[test]
    fn lays_out_russian_text() {
        let mut t = Text::new();
        let style = Style { size: 14.0, line: 0.0, spacing: 0.0, mono: false, wrap: None };
        let one = t.lay(&[Piece { text: "Привет, мир", ..PLAIN }], &style);
        assert!((60.0..90.0).contains(&one.width), "{}", one.width);
        assert_eq!(one.height, 19.0);
        assert_eq!(one.stops.last().unwrap().0, "Привет, мир".len());
        let again = t.lay(&[Piece { text: "Привет, мир", ..PLAIN }], &style);
        assert!(Rc::ptr_eq(&one, &again));
        let two = t.lay(&[Piece { text: "Привет, мир", ..PLAIN }], &Style { wrap: Some(50.0), ..style });
        assert_eq!(two.height, 38.0);
        let mut atlas = Atlas::default();
        let mut quads = Vec::new();
        t.draw(&one, [0.0; 2], |_| [255; 4], ([0.0, 0.0, 999.0, 999.0], 1.0), &mut atlas, &mut quads);
        assert_eq!(quads.len(), 10, "пробел не рисуется");
        assert!(t.blurred(&one, 4, &mut atlas).is_some());
    }
}
