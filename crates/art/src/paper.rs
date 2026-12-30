//! Лист интерфейса: прямоугольники с рамками, переливами, картинками и буквами. Рисуются по порядку, поверх кадра;
//! смешение — как в браузере, в sRGB, без перевода в линейные цвета.

use bytemuck::{Pod, Zeroable};

use crate::shelf::Picture;

/// Сторона страницы картинок
pub const PAGE: u32 = 1024;

/// Картинку увеличивать точками, без сглаживания
pub const SHARP: u32 = 1;
/// Тень внутрь: от края к середине
pub const INNER: u32 = 2;
/// Картинка — одна прозрачность (буквы): цвет берётся из заливки
pub const MASK: u32 = 4;
/// Середины нет, только рамка
pub const HOLLOW: u32 = 8;
/// Буква: её край делается плотнее, как в браузере, — светлое на тёмном иначе кажется тонким
pub const INK: u32 = 16;
/// Точки картинки видны точками, но их края сглажены: картинку можно двигать и крутить
pub const DOTS: u32 = 32;

/// Точки — экрана; цвета — sRGB, прозрачность не умножена
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct Quad {
    /// Левый верхний угол и размер
    pub area: [f32; 4],
    /// Место на странице картинок, точки
    pub picture: [f32; 4],
    /// Что видно: левый верхний и правый нижний угол
    pub clip: [f32; 4],
    /// Скругление, толщина рамки, размытие края, направление перелива в радианах (0 — вверх, как в CSS)
    pub shape: [f32; 4],
    /// Поворот в радианах и прозрачность всего
    pub turn: f32,
    pub alpha: f32,
    /// Страница картинок + 1; 0 — без картинки
    pub page: u32,
    pub flags: u32,
    /// Перелив: откуда и куда
    pub from: [u8; 4],
    pub to: [u8; 4],
    pub edge: [u8; 4],
    pub rest: u32,
}

/// Место картинки: страница и прямоугольник на ней
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Spot {
    pub page: u32,
    pub at: [u32; 2],
    pub size: [u32; 2],
}

struct Page {
    pixels: Vec<u8>,
    /// Полки: верх, высота и сколько занято
    rows: Vec<[u32; 3]>,
    free: u32,
}

/// Страницы картинок: буквы, значки, скины
#[derive(Default)]
pub struct Atlas {
    pages: Vec<Page>,
    /// Что изменилось с прошлого кадра
    pub dirty: Vec<Spot>,
    /// Растёт, когда всё начато заново
    pub epoch: u32,
}

impl Atlas {
    pub fn pages(&self) -> u32 {
        self.pages.len() as u32
    }

    pub fn pixels(&self, page: u32) -> &[u8] {
        &self.pages[page as usize].pixels
    }

    /// Забыть всё: сменился размер букв и значков
    pub fn clear(&mut self) {
        self.pages.clear();
        self.dirty.clear();
        self.epoch += 1;
    }

    /// Положить картинку; `None` — больше страницы. Вокруг остаётся пустая точка, чтобы соседи не просвечивали
    pub fn add(&mut self, width: u32, height: u32, pixels: &[u8]) -> Option<Spot> {
        let (w, h) = (width + 1, height + 1);
        if w > PAGE || h > PAGE {
            return None;
        }
        let place = |p: &mut Page| {
            let fits = |r: &[u32; 3]| r[1] >= h && r[1] <= h + h / 4 + 2 && r[2] + w <= PAGE;
            if let Some(r) = p.rows.iter_mut().filter(|r| fits(r)).min_by_key(|r| r[1]) {
                r[2] += w;
                return Some([r[2] - w, r[0]]);
            }
            (p.free + h <= PAGE).then(|| {
                p.rows.push([p.free, h, w]);
                p.free += h;
                [0, p.free - h]
            })
        };
        let found = self.pages.iter_mut().enumerate().find_map(|(n, p)| place(p).map(|at| (n, at)));
        let (n, at) = found.or_else(|| {
            self.pages.push(Page { pixels: vec![0; (PAGE * PAGE * 4) as usize], rows: Vec::new(), free: 0 });
            let n = self.pages.len() - 1;
            place(&mut self.pages[n]).map(|at| (n, at))
        })?;
        let spot = Spot { page: n as u32, at, size: [width, height] };
        self.write(spot, pixels);
        Some(spot)
    }

    pub fn picture(&mut self, p: &Picture) -> Option<Spot> {
        self.add(p.width, p.height, &p.pixels)
    }

    /// Поменять картинку на том же месте
    pub fn write(&mut self, s: Spot, pixels: &[u8]) {
        let row = (s.size[0] * 4) as usize;
        if row == 0 {
            return;
        }
        let page = &mut self.pages[s.page as usize].pixels;
        for (y, line) in pixels.chunks_exact(row).take(s.size[1] as usize).enumerate() {
            let at = ((s.at[1] as usize + y) * PAGE as usize + s.at[0] as usize) * 4;
            page[at..at + row].copy_from_slice(line);
        }
        self.dirty.push(s);
    }
}

#[derive(Default)]
pub struct Paper {
    pub quads: Vec<Quad>,
    pub atlas: Atlas,
}

impl Paper {
    pub fn clear(&mut self) {
        self.quads.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Картинки не налезают друг на друга, большие не ломают укладку, запись попадает на своё место
    #[test]
    fn pictures_do_not_overlap() {
        let mut atlas = Atlas::default();
        let mut taken = vec![false; (PAGE * PAGE * 4) as usize];
        for i in 0..3500u32 {
            let (w, h) = (4 + i * 7 % 37, 4 + i * 11 % 29);
            let color = [i as u8, (i >> 8) as u8, 7, 255];
            let s = atlas.add(w, h, &color.repeat((w * h) as usize)).unwrap();
            for y in s.at[1]..s.at[1] + h {
                for x in s.at[0]..s.at[0] + w {
                    let k = (s.page * PAGE * PAGE + y * PAGE + x) as usize;
                    assert!(!std::mem::replace(&mut taken[k], true), "{s:?}");
                }
            }
            let k = ((s.at[1] * PAGE + s.at[0]) * 4) as usize;
            assert_eq!(atlas.pixels(s.page)[k..k + 4], color);
        }
        assert_eq!(atlas.pages(), 2);
        assert_eq!(atlas.add(PAGE, 5, &[]), None);
        atlas.clear();
        assert_eq!((atlas.pages(), atlas.epoch), (0, 1));
    }
}
