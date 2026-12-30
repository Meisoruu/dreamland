//! Какие части мира видно. Чанк делится по высоте на секции 16×16×16. Сборщик заранее считает, из каких граней
//! секции в какие можно пройти по непрозрачным клеткам, — отсюда обход от камеры: секция, до которой взгляд по
//! воздуху не дотягивается, не рисуется. Под землёй не рисуется поверхность, а на поверхности — пещеры.
//!
//! Грани: −x, +x, −y, +y, −z, +z; противоположная — `f ^ 1`.

use crate::config::{CHUNK, HEIGHT};

pub const SECTIONS: usize = HEIGHT.div_ceil(CHUNK);
/// Из любой грани в любую
pub const ALL: u8 = 63;
/// Слой над миром — открытое небо
const LAYERS: usize = SECTIONS + 1;

/// `links[s · 6 + f]` — в какие грани (биты) можно выйти, войдя в секцию `s` через грань `f`
pub type Links = [u8; SECTIONS * 6];

/// Проходы всех секций. `open(y, z)` — биты прозрачных клеток ряда вдоль X
pub fn links(top: usize, open: impl Fn(usize, usize) -> u16) -> Links {
    let mut links = [ALL; SECTIONS * 6];
    let mut stack = Vec::new();
    for s in 0..=top / CHUNK {
        // Ряды вдоль X, номер — y · 16 + z. Заливаем сразу рядами, а не по клетке
        let mut left: [u16; 256] = std::array::from_fn(|r| {
            let y = s * CHUNK + (r >> 4);
            if y < HEIGHT { open(y, r & 15) } else { u16::MAX }
        });
        if left.iter().all(|&r| r == u16::MAX) {
            continue;
        }
        let out = &mut links[s * 6..s * 6 + 6];
        out.fill(0);
        for start in 0..256 {
            while left[start] != 0 {
                let mut faces = 0u8;
                stack.push((start, left[start] & left[start].wrapping_neg()));
                while let Some((r, bits)) = stack.pop() {
                    let mut fill = bits & left[r];
                    if fill == 0 {
                        continue;
                    }
                    loop {
                        let next = (fill | fill << 1 | fill >> 1) & left[r];
                        if next == fill {
                            break;
                        }
                        fill = next;
                    }
                    left[r] &= !fill;
                    faces |= (fill & 1) as u8 | ((fill >> 15) << 1) as u8;
                    let mut go = |edge: bool, face: u8, to: usize| if edge { faces |= face } else { stack.push((to, fill)) };
                    go(r < 16, 4, r.wrapping_sub(16));
                    go(r >= 240, 8, r + 16);
                    go(r & 15 == 0, 16, r.wrapping_sub(1));
                    go(r & 15 == 15, 32, r + 1);
                }
                for (f, link) in out.iter_mut().enumerate() {
                    if faces >> f & 1 == 1 {
                        *link |= faces;
                    }
                }
            }
        }
    }
    links
}

/// Видимые секции чанка: от `lo` до `hi`; `lo > hi` — не видно ничего
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Seen {
    pub lo: u8,
    pub hi: i8,
}
impl Seen {
    pub const NONE: Self = Self { lo: 99, hi: -1 };
    pub fn any(self) -> bool {
        i32::from(self.lo) <= i32::from(self.hi)
    }
}

/// Обход видимых секций со своей рабочей памятью
#[derive(Default)]
pub struct Walk {
    /// По секции и грани входа — самый свободный набор уже пройденных направлений; 255 — ещё не входили
    masks: Vec<u8>,
    queue: Vec<(u16, u8, u16, u8, u8)>,
    links: Vec<Option<Links>>,
    /// Ответ: квадрат `side × side` чанков, строка — Z
    pub seen: Vec<Seen>,
}

impl Walk {
    /// Обход от точки. `radius` — чанков в каждую сторону; `get(cx, cz)` — проходы чанка, если он собран.
    /// Луч зрения прямой, поэтому путь, повернувший назад (сначала −x, потом +x), не продолжается.
    pub fn run(&mut self, eye: [f64; 3], radius: i32, get: impl Fn(i32, i32) -> Option<Links>) {
        let w = radius as usize * 2 + 1;
        let chunk = |v: f64| (v / CHUNK as f64).floor() as i32;
        let (cx0, cz0) = (chunk(eye[0]) - radius, chunk(eye[2]) - radius);
        self.links.clear();
        self.links.extend((0..w * w).map(|k| get(cx0 + (k % w) as i32, cz0 + (k / w) as i32)));
        self.seen.clear();
        self.seen.resize(w * w, Seen::NONE);
        self.masks.clear();
        self.masks.resize(w * w * LAYERS * 6, 255);
        self.queue.clear();

        let start = chunk(eye[1]).clamp(0, LAYERS as i32 - 1) as u8;
        self.enter(w, (radius as u16, start, radius as u16, 6, 0));
        let mut at = 0;
        while let Some(&(i, s, j, face, used)) = self.queue.get(at) {
            at += 1;
            let links = if (s as usize) < SECTIONS { self.links[j as usize * w + i as usize].as_ref() } else { None };
            let exits = match links {
                Some(links) if face < 6 => links[s as usize * 6 + face as usize],
                _ => ALL,
            };
            for f in 0..6u8 {
                if exits >> f & 1 == 0 || used >> (f ^ 1) & 1 == 1 {
                    continue;
                }
                let step = |v: u16, face: u8| {
                    if f == face {
                        v.wrapping_sub(1)
                    } else if f == face + 1 {
                        v + 1
                    } else {
                        v
                    }
                };
                let (ni, ns, nj) = (step(i, 0), step(u16::from(s), 2), step(j, 4));
                if ni as usize >= w || nj as usize >= w || ns as usize >= LAYERS {
                    continue;
                }
                self.enter(w, (ni, ns as u8, nj, f ^ 1, used | 1 << f));
            }
        }
    }

    fn enter(&mut self, w: usize, (i, s, j, face, mut used): (u16, u8, u16, u8, u8)) {
        let at = j as usize * w + i as usize;
        if self.links[at].is_some() && (s as usize) < SECTIONS {
            let seen = &mut self.seen[at];
            seen.lo = seen.lo.min(s);
            seen.hi = seen.hi.max(s as i8);
        }
        if face < 6 {
            let mask = &mut self.masks[(at * LAYERS + s as usize) * 6 + face as usize];
            if *mask != 255 {
                if *mask & used == *mask {
                    return; // уже были здесь с не меньшей свободой
                }
                used &= *mask;
            }
            *mask = used;
        }
        self.queue.push((i, s, j, face, used));
    }
}
