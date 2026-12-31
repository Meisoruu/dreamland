//! Все числа новой земли в одном месте. Высоты — от нуля прежних миров: море на [`SEA`], в глубоких мирах всё это
//! поднято ещё на 60. Изменить здесь что-нибудь после выпуска — значит изменить уже созданные миры.

use crate::config::SEA_LEVEL;

pub const SEA: f64 = SEA_LEVEL as f64;

/// Шум: блоков в одной волне и сколько октав
#[derive(Clone, Copy, Debug)]
pub struct Wave {
    pub scale: f64,
    pub octaves: u32,
}

const fn wave(scale: f64, octaves: u32) -> Wave {
    Wave { scale, octaves }
}

/// Точки сплайна: значение шума → значение
pub type Points = &'static [(f64, f64)];

#[derive(Debug)]
pub struct Shape {
    /// Искажение координат: на сколько блоков и какой волной
    pub warp: (f64, Wave),
    pub continents: Wave,
    /// Сдвиг в сторону суши
    pub land: f64,
    pub erosion: Wave,
    pub ridges: Wave,
    pub hills: (f64, Wave),
    pub river: Wave,
    /// Материк → высота
    pub height: Points,
    /// Эрозия → доля гор
    pub mountains: Points,
    /// Гребень → высота горы над подножием
    pub peaks: Points,
    /// Эрозия → уступ плато
    pub plateau: Points,
    /// Доля гор → жёсткость: 1 — ровная земля, меньше — нависающие скалы
    pub squash: Points,
    /// Во сколько раз земля жёстче над своей средней высотой
    pub anchor: f64,
    /// Доля гор → сила объёмного шума
    pub rough: Points,
    /// Объёмный шум: волна по сторонам и по высоте, две октавы
    pub cliffs: [(f64, f64); 2],
    /// Вершины сжимаются к этой высоте, начиная с первой
    pub summit: (f64, f64),
    /// Выше этого земля сходит на нет
    pub ceiling: f64,
    /// Русло и долина: доли шума реки; глубина
    pub river_bed: f64,
    pub river_valley: f64,
    pub river_depth: f64,
}

#[derive(Debug)]
pub struct Climate {
    pub temp: Wave,
    pub moist: Wave,
    /// На сколько холоднее с каждым блоком высоты и с какой высоты
    pub lapse: f64,
    pub lapse_from: f64,
    /// Выше этого всегда снег
    pub snow_line: f64,
    /// Влажнее у моря и рек
    pub coast: f64,
    pub river: f64,
    /// Дождевая тень: ветер с запада, гора в стольких блоках забирает влагу
    pub shadow: (f64, f64),
}

#[derive(Debug)]
pub struct Rock {
    /// Уклон (блоков на два блока), с которого грунт не держится
    pub steep: i32,
    /// Насколько выше должен быть обрыв рядом, чтобы под ним лежала осыпь
    pub scree: i32,
    /// Складки пластов: размах и волна, крупные и мелкие
    pub folds: [(f64, f64); 2],
}

#[derive(Debug)]
pub struct Hollows {
    /// Полости: волна по сторонам и по высоте, порог
    pub rooms: (f64, f64, f64),
    /// Ходы: волна по сторонам и по высоте, толщина
    pub tunnels: (f64, f64, f64),
    /// Кровля над пещерой не тоньше
    pub roof: i32,
}

#[derive(Debug)]
pub struct Blend {
    /// Столько блоков от прежней земли ещё целиком прежние
    pub still: f64,
    /// Ширина полосы перехода
    pub width: f64,
    /// Доля новой земли, с которой биомы уже новые, и насколько рваный у них край
    pub style: f64,
    pub ragged: f64,
}

#[derive(Debug)]
pub struct Config {
    pub salt: i32,
    pub shape: Shape,
    pub climate: Climate,
    pub rock: Rock,
    pub hollows: Hollows,
    pub blend: Blend,
}

pub static CONFIG: Config = Config {
    salt: 0x2d_30a1,
    shape: Shape {
        warp: (52.0, wave(240.0, 2)),
        continents: wave(560.0, 5),
        land: 0.1,
        erosion: wave(520.0, 3),
        ridges: wave(260.0, 4),
        hills: (5.0, wave(84.0, 3)),
        river: wave(620.0, 3),
        height: &[(-0.6, 5.0), (-0.3, 9.0), (-0.12, 17.0), (-0.03, 22.5), (0.0, 24.6), (0.05, 26.5), (0.2, 29.0), (0.5, 33.0)],
        mountains: &[(-0.24, 1.0), (-0.13, 0.9), (-0.03, 0.3), (0.05, 0.0), (0.5, 0.0)],
        peaks: &[(0.0, 1.0), (0.2, 5.0), (0.4, 13.0), (0.6, 22.0), (1.0, 28.0)],
        plateau: &[(0.0, 0.0), (0.1, 0.0), (0.125, 6.0), (0.19, 7.0), (0.215, 0.0), (0.4, 0.0)],
        squash: &[(0.0, 1.0), (0.3, 0.75), (0.7, 0.45), (1.0, 0.36)],
        anchor: 1.5,
        rough: &[(0.0, 0.8), (0.3, 5.0), (0.7, 11.0), (1.0, 13.0)],
        cliffs: [(44.0, 27.0), (19.0, 17.0)],
        summit: (SEA + 14.0, SEA + 26.0),
        ceiling: 47.0,
        river_bed: 0.012,
        river_valley: 0.075,
        river_depth: 4.0,
    },
    climate: Climate {
        temp: wave(520.0, 3),
        moist: wave(440.0, 3),
        lapse: 0.011,
        lapse_from: SEA + 8.0,
        snow_line: SEA + 23.0,
        coast: 0.07,
        river: 0.05,
        shadow: (90.0, 0.13),
    },
    rock: Rock { steep: 4, scree: 6, folds: [(11.0, 150.0), (2.5, 37.0)] },
    hollows: Hollows { rooms: (46.0, 26.0, 0.42), tunnels: (54.0, 34.0, 0.06), roof: 6 },
    blend: Blend { still: 24.0, width: 128.0, style: 0.5, ragged: 0.5 },
};
