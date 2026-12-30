//! Выражения морды овцы — картинки 24×20 символами: тёмные глаза, маленький нос, рот «:3», розовый язык набок.
//!
//! Лицо собирается из глаза (5×5, правый — зеркальная копия левого), рта с носом (16×10) и мелочей (брови, румянец).

use crate::math::Mulberry32;

/// Номер лица — его имя в сети: новые — только в конец
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
#[repr(u8)]
pub enum Face {
    #[default]
    Base,
    Happy,
    Surprised,
    Sleepy,
    Scared,
    Knocked,
    Wink,
    Yawn,
    Blink,
}

pub const NAMES: [&str; 9] = ["base", "happy", "surprised", "sleepy", "scared", "knocked", "wink", "yawn", "blink"];

impl Face {
    pub const ALL: [Self; 9] = [
        Self::Base,
        Self::Happy,
        Self::Surprised,
        Self::Sleepy,
        Self::Scared,
        Self::Knocked,
        Self::Wink,
        Self::Yawn,
        Self::Blink,
    ];

    pub fn find(name: &str) -> Option<Self> {
        NAMES.iter().position(|n| *n == name).map(|i| Self::ALL[i])
    }

    pub fn name(self) -> &'static str {
        NAMES[self as usize]
    }
}

pub const W: usize = 24;
pub const H: usize = 20;

/// Кожа, глаз, белок, нос и рот, рот внутри, язык и его тень, травинка, румянец, бровь
pub fn color(c: char) -> [u8; 3] {
    match c {
        'E' => [43, 36, 34],
        'W' => [255, 255, 255],
        'N' => [86, 62, 60],
        'O' => [120, 52, 58],
        'T' => [226, 116, 136],
        't' => [196, 92, 112],
        'G' => [104, 178, 64],
        'g' => [70, 132, 44],
        'P' => [240, 196, 196],
        'B' => [120, 98, 92],
        _ => [246, 240, 232],
    }
}

type Eye = [&'static str; 5];
type Mouth = [&'static str; 10];

/// Полуприкрыт: веко ровной линией сверху
const EYE_HALF: Eye = [".....", ".....", "EEEEE", ".EEE.", "....."];
/// Моргнул: веко опустилось на строку
const EYE_CLOSED: Eye = [".....", ".....", ".....", "EEEEE", "....."];
/// Закрыт дугой — довольный
const EYE_ARC: Eye = [".....", ".EEE.", "E...E", ".....", "....."];
/// Чёрточка пониже — сонный
const EYE_DASH: Eye = [".....", ".....", ".....", ".....", "EEEEE"];
/// Точка — удивлённый
const EYE_DOT: Eye = [".....", ".....", "..EE.", "..EE.", "....."];
/// Открытый с бликом — подмигивает этим
const EYE_OPEN: Eye = [".....", ".EEW.", ".EEE.", ".EEE.", "....."];
/// Крестик — получила удар
const EYE_CROSS: Eye = ["E...E", ".E.E.", "..E..", ".E.E.", "E...E"];
/// Круглый с точкой зрачка — испуг
const EYE_ROUND: Eye = [".EEE.", "EWWWE", "EWEWE", "EWWWE", ".EEE."];
/// Зажмурилась «> <» — зевает
const EYE_SQUEEZE: Eye = [".....", "EE...", "..EEE", "EE...", "....."];
/// «:3» и язык набок
const MOUTH_TONGUE: Mouth = [
    "................",
    "......NNNN......",
    ".......NN.......",
    ".......NN.......",
    ".....NN..NN.....",
    ".....TTT........",
    ".....TTt........",
    "......Tt........",
    "................",
    "................",
];
/// Тот же рот, язык в другую сторону
const MOUTH_TONGUE_R: Mouth = [
    "................",
    "......NNNN......",
    ".......NN.......",
    ".......NN.......",
    ".....NN..NN.....",
    "........TTT.....",
    "........tTT.....",
    "........tT......",
    "................",
    "................",
];
/// Улыбка с травинкой поперёк
const MOUTH_GRASS: Mouth = [
    "................",
    "......NNNN......",
    ".......NN.......",
    ".......NN.......",
    "..g..N....N..g..",
    "...GGGNNNNGGG...",
    "..G...g..g...G..",
    "................",
    "................",
    "................",
];
/// Маленький спокойный рот
const MOUTH_CALM: Mouth = [
    "................",
    "......NNNN......",
    ".......NN.......",
    "................",
    "......NNNN......",
    "................",
    "................",
    "................",
    "................",
    "................",
];
/// Открытый с бликом — подмигивает этим
const MOUTH_OPEN: Mouth = [
    "................",
    "......NNNN......",
    ".......NN.......",
    "......NNNN......",
    ".....NOOOON.....",
    ".....NOTTON.....",
    "......NNNN......",
    "................",
    "................",
    "................",
];
/// Ровный рот и длинный язык набок
const MOUTH_HANG: Mouth = [
    "................",
    "......NNNN......",
    ".......NN.......",
    ".......NN.......",
    ".....NNNNNN.....",
    ".........TTT....",
    ".........TTt....",
    ".........TTt....",
    "..........t.....",
    "................",
];
/// Зевок: рот во всю ширину, нос повыше
const MOUTH_YAWN: Mouth = [
    "......NNNN......",
    ".......NN.......",
    ".....NNNNNN.....",
    "....NOOOOOON....",
    "....NOOOOOON....",
    "....NOOOOOON....",
    "....NOTTTTON....",
    ".....NTTTTN.....",
    "......NNNN......",
    "................",
];
/// Приоткрытый испуганный рот
const MOUTH_GASP: Mouth = [
    "................",
    "......NNNN......",
    ".......NN.......",
    "................",
    "......NNNN......",
    ".....NOOOON.....",
    "......NNNN......",
    "................",
    "................",
    "................",
];

/// Мелочи для левой половины (столбец, строка, цвет) — и зеркально справа
type Extra = &'static [(usize, usize, char)];
const BLUSH: Extra = &[(2, 11, 'P'), (3, 11, 'P'), (2, 12, 'P'), (3, 12, 'P')];
/// Брови «домиком»
const WORRY: Extra = &[(6, 3, 'B'), (7, 3, 'B'), (4, 4, 'B'), (5, 4, 'B')];
/// Брови вверх
const RAISED: Extra = &[(4, 3, 'B'), (5, 3, 'B'), (6, 3, 'B')];

/// Левый глаз, правый глаз, рот, мелочи
fn parts(face: Face) -> (&'static Eye, &'static Eye, &'static Mouth, Extra) {
    match face {
        Face::Base => (&EYE_HALF, &EYE_HALF, &MOUTH_TONGUE, &[]),
        Face::Happy => (&EYE_ARC, &EYE_ARC, &MOUTH_GRASS, BLUSH),
        Face::Surprised => (&EYE_DOT, &EYE_DOT, &MOUTH_OPEN, RAISED),
        Face::Sleepy => (&EYE_DASH, &EYE_DASH, &MOUTH_CALM, &[]),
        Face::Scared => (&EYE_ROUND, &EYE_ROUND, &MOUTH_GASP, WORRY),
        Face::Knocked => (&EYE_CROSS, &EYE_CROSS, &MOUTH_HANG, &[]),
        Face::Wink => (&EYE_ARC, &EYE_OPEN, &MOUTH_TONGUE_R, BLUSH),
        Face::Yawn => (&EYE_SQUEEZE, &EYE_SQUEEZE, &MOUTH_YAWN, &[]),
        // Как обычное, только глаза закрыты — моргание без скачка
        Face::Blink => (&EYE_CLOSED, &EYE_CLOSED, &MOUTH_TONGUE, &[]),
    }
}

/// Картинка лица: символы — цвета из [`color`]
pub fn grid(face: Face) -> [[char; W]; H] {
    let mut g = [['.'; W]; H];
    let mut put = |x: usize, y: usize, c: char| {
        if c != '.' {
            g[y][x] = c;
        }
    };
    let (left, right, mouth, extra) = parts(face);
    let draw = |rows: &[&str], put: &mut dyn FnMut(usize, usize, char)| {
        for (y, row) in rows.iter().enumerate() {
            row.chars().enumerate().for_each(|(x, c)| put(x, y, c));
        }
    };
    draw(left, &mut |x, y, c| put(3 + x, 5 + y, c));
    draw(right, &mut |x, y, c| put(W - 4 - x, 5 + y, c));
    draw(mouth, &mut |x, y, c| put(4 + x, 10 + y, c));
    for &(x, y, c) in extra {
        put(x, y, c);
        put(W - 1 - x, y, c);
    }
    g
}

/// Моргание: промежуток от и до, длительность, с
const BLINK: (f64, f64, f64) = (3.0, 6.0, 0.12);

/// Какое лицо показать: ручная подмена > событие клипа > от сервера; моргание — только поверх обычного лица
#[derive(Clone, Debug, Default)]
pub struct Show {
    /// От сервера
    pub sent: Face,
    /// Подмена и сколько ещё секунд
    pub forced: Option<(Face, f64)>,
    /// Лицо от события клипа и сколько ещё секунд
    pub event: Option<(Face, f64)>,
    pub asleep: bool,
    /// Секунд до моргания и сколько ещё моргать
    next: Option<f64>,
    left: f64,
}

impl Show {
    pub fn step(&mut self, dt: f64, random: &mut Mulberry32) -> Face {
        for timed in [&mut self.forced, &mut self.event] {
            if let Some((_, left)) = timed {
                *left -= dt;
                if *left <= 0.0 {
                    *timed = None;
                }
            }
        }
        let face = self.forced.or(self.event).map_or(self.sent, |f| f.0);
        // Моргаем только в спокойном состоянии
        if face != Face::Base || self.asleep {
            self.left = 0.0;
            return face;
        }
        let mut pause = || BLINK.0 + random.next() * (BLINK.1 - BLINK.0);
        let mut next = self.next.unwrap_or_else(&mut pause);
        if self.left > 0.0 {
            self.left -= dt;
            if self.left > 0.0 {
                self.next = Some(next);
                return Face::Blink;
            }
        }
        next -= dt;
        let blink = next <= 0.0;
        if blink {
            next = pause();
            self.left = BLINK.2 - dt; // этот кадр уже показывает моргание
        }
        self.next = Some(next);
        if blink { Face::Blink } else { face }
    }
}
