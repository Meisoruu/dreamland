//! Враги: сложность мира, виды существ и правила их поведения. Расстояния в блоках, время в секундах.

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Difficulty {
    Peaceful,
    Easy,
    #[default]
    Normal,
    Hard,
}

/// Числа сложности: урон врагов, частота появления, сколько секунд враг помнит цель
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Level {
    pub damage: f64,
    pub rate: f64,
    pub memory: f64,
}

impl Difficulty {
    pub const ALL: [Self; 4] = [Self::Peaceful, Self::Easy, Self::Normal, Self::Hard];

    /// Имя в сохранении, сети и команде
    pub fn key(self) -> &'static str {
        ["peaceful", "easy", "normal", "hard"][self as usize]
    }

    pub fn name(self) -> &'static str {
        ["Мирная", "Лёгкая", "Нормальная", "Сложная"][self as usize]
    }

    pub fn find(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|d| d.key() == key)
    }

    pub fn level(self) -> Level {
        let (damage, rate, memory) = match self {
            Self::Peaceful => (0.0, 0.0, 0.0),
            Self::Easy => (0.65, 0.55, 5.0),
            Self::Normal => (1.0, 1.0, 6.0),
            Self::Hard => (1.45, 1.55, 11.0),
        };
        Level { damage, rate, memory }
    }
}

/// Правила для всех видов
pub mod rules {
    /// Идёт на шум столько секунд и во столько раз быстрее шага
    pub const INVESTIGATE: f64 = 4.0;
    pub const INVESTIGATE_SPEED: f64 = 1.65;
    pub const SEARCH_SPEED: f64 = 0.85;
    pub const SEARCH_RADIUS: f64 = 4.0;
    /// Преследование: упреждение, окружение, крики своим
    pub const LEAD: f64 = 0.7;
    pub const FLANK: f64 = 7.0;
    pub const SPREAD: f64 = 1.25;
    pub const CALL: f64 = 12.0;
    pub const FOE_BIAS: f64 = 0.7;
    /// Цель недосягаема — столько секунд ходит поодаль; испугался — отбегает
    pub const SEALED: f64 = 4.0;
    pub const SCARE: f64 = 2.2;
    /// После удара, который ошеломил, столько секунд не сбить, а отбрасывает во столько раз слабее
    pub const POISE: f64 = 1.3;
    pub const FIRM: f64 = 0.3;
    /// Скорость во время замаха: вплотную и издали
    pub const ADVANCE: f64 = 0.45;
    pub const PRESS: f64 = 0.85;
    /// Прямую дорогу проверяет не дальше
    pub const DIRECT: f64 = 14.0;
    pub const LOOK: f64 = 0.2;
    pub const TARGET_BIAS: f64 = 0.78;
    pub const SHEEP_BIAS: f64 = 1.4;
    /// Шорох крадётся на таком расстоянии и с такой долей скорости
    pub const STALK: f64 = 7.0;
    pub const STALK_SPEED: f64 = 0.58;
    /// Как быстро гаснет отбрасывание
    pub const STAGGER: f64 = 5.0;
    /// Отскок после прыжка
    pub const RETREAT: f64 = 5.0;
    pub const BACK_JUMP: f64 = 3.0;
    pub const LEAP_UP: f64 = 4.8;
    pub const WAVE: f64 = 1.75;
    pub const WIND_RANGE: f64 = 0.88;
    pub const ARC: f64 = 0.42;
    /// Свои держат расстояние друг от друга и от игрока
    pub const SEPARATION: f64 = 0.16;
    pub const PERSONAL: f64 = 0.85;
    pub const REPEL: f64 = 4.0;
    pub const SHADE_SAMPLES: usize = 16;
    pub const SHADE_COOLDOWN: f64 = 0.9;
    pub const FLEE_TIME: f64 = 1.0;
    pub const SHADE_PLAN: f64 = 1.8;
    pub const ROAM: (f64, f64) = (3.0, 8.0);
    pub const ROAM_TIME: f64 = 4.0;
    /// Слышно не дальше; голос подаёт раз в столько секунд и ещё до стольких
    pub const SOUND_RANGE: f64 = 25.0;
    pub const QUIET: f64 = 6.0;
    pub const QUIET_EXTRA: f64 = 10.0;
    /// Шум игрока: не чаще, мс; бег, прыжок и сломанный блок слышно на столько
    pub const NOISE_EVERY: f64 = 300.0;
    pub const RUN_SOUND: f64 = 15.0;
    pub const JUMP_SOUND: f64 = 11.0;
    pub const BREAK_SOUND: f64 = 21.0;
    pub const MAX_STEP: f64 = 0.1;
    /// Появление: расстояние до игрока, сколько всего и на игрока, доля днём, раз в столько секунд, попыток
    pub const MIN: f64 = 24.0;
    pub const MAX: f64 = 64.0;
    pub const LIMIT: usize = 36;
    pub const PER_PLAYER: f64 = 7.0;
    pub const FIRST: f64 = 0.55;
    pub const INTERVAL: f64 = 3.0;
    pub const ATTEMPTS: usize = 10;
    /// Дальше — исчезает: через столько секунд и ещё столько тает
    pub const FADE_AT: f64 = 76.0;
    pub const EXPIRE: f64 = 18.0;
    pub const FADE: f64 = 2.0;
    pub const DARKNESS: f64 = 5.0;
    /// Солнце выше — Сумрачник горит
    pub const SUN: f64 = 0.14;
    pub const FIRE_AVOID: f64 = 6.0;
    pub const BURN: f64 = 2.0;
    pub const BURN_EVERY: f64 = 1.0;
    /// Доля Шорохов в лесу и на равнине
    pub const FOREST: f64 = 0.68;
    pub const PLAIN: f64 = 0.16;
    /// Доля медведей среди ночных врагов леса
    pub const BEARS: f64 = 0.16;
    /// Днём в лесу медведей рядом с игроком не больше, в первый день — один; новый ищет место раз в столько секунд
    pub const DAY_BEARS: usize = 2;
    pub const DAY_EVERY: f64 = 20.0;
    /// Медведь присел: когда из него падает и когда встаёт, с
    pub const SQUAT: (f64, f64) = (1.5, 2.6);
    pub const RARE: f64 = 0.12;
    /// Крадущегося замечают во столько раз ближе
    pub const SNEAK: f64 = 0.48;
    pub const SHEEP_FEAR: f64 = 10.0;
    pub const REACTION: f64 = 0.1;
    pub const JITTER: f64 = 0.12;
    /// Дальше от игроков думает реже
    pub const CLOSE: f64 = 32.0;
    pub const SLOW_TICK: f64 = 0.4;
    /// Поисков пути за шаг, клеток в поиске, раз в столько секунд
    pub const PATHS: u32 = 3;
    pub const NODES: usize = 260;
    pub const REPATH: f64 = 0.5;
    pub const DROP: i32 = 2;
    pub const GRAVITY: f64 = 24.0;
    pub const JUMP: f64 = 8.0;
    pub const IMMUNE: f64 = 0.42;
    pub const HURT: f64 = 0.18;
    /// Дальше ноги не переставляет, а ещё дальше не рисуется
    pub const STRIDE_RANGE: f64 = 36.0;
    pub const RENDER: f64 = 82.0;
}

/// Скелеты шахт и пещер
pub mod skeletons {
    /// Сколько их в одной шахте
    pub const COUNT: (i32, i32) = (2, 4);
    /// Дальше груда костей игрока не замечает; угол обзора, градусов
    pub const DETECT: f64 = 12.0;
    pub const FOV: f64 = 130.0;
    /// Доля скелетов с тупым каменным мечом
    pub const SWORD_CHANCE: f64 = 0.25;
    /// Не лежат ближе ко входу в шахту, друг к другу, к точке появления и к самому игроку
    pub const ENTRANCE: f64 = 8.0;
    pub const APART: f64 = 6.0;
    pub const SPAWN: f64 = 14.0;
    pub const NEAR: f64 = 6.0;
    /// В обычных пещерах: рядом с игроком, доля попыток, не чаще одного за столько секунд
    pub const CAVE_COUNT: usize = 2;
    pub const CAVE_CHANCE: f64 = 0.3;
    pub const CAVE_EVERY: f64 = 60.0;
    pub const LIMIT: usize = 24;
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Dusk,
    Rustle,
    Crag,
    Skeleton,
    Bear,
}

impl Kind {
    pub const ALL: [Self; 5] = [Self::Dusk, Self::Rustle, Self::Crag, Self::Skeleton, Self::Bear];

    pub fn key(self) -> &'static str {
        ["dusk", "rustle", "crag", "skeleton", "bear"][self as usize]
    }

    pub fn find(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.key() == key)
    }

    pub fn species(self, armed: bool) -> &'static Species {
        match self {
            Self::Dusk => &DUSK,
            Self::Rustle => &RUSTLE,
            Self::Crag => &CRAG,
            Self::Skeleton if armed => &SWORDSMAN,
            Self::Skeleton => &SKELETON,
            Self::Bear => &BEAR,
        }
    }
}

/// Прыжок Шороха: прыгает с такого расстояния и с такой скоростью
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Leap {
    pub pounce: f64,
    pub speed: f64,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Species {
    pub name: &'static str,
    /// Рост и половина ширины
    pub h: f64,
    pub r: f64,
    /// Тело, пока лежит грудой костей: рост и половина ширины
    pub pile: Option<(f64, f64)>,
    pub hp: f64,
    pub damage: f64,
    pub sight: f64,
    pub walk: f64,
    pub run: f64,
    pub range: f64,
    pub leap: Option<Leap>,
    /// Замах; удар внутри атаки; вся атака; отдых после неё
    pub wind: f64,
    pub contact: f64,
    pub attack: f64,
    pub recover: f64,
    pub turn: f64,
    pub accel: f64,
    /// Между ударами кружит на таком расстоянии
    pub orbit: Option<f64>,
    pub kick: f64,
    pub stride: f64,
    /// Идёт шагом, пока медленнее, и длина такого шага; у остальных походка одна
    pub walking: Option<(f64, f64)>,
    /// Увидев цель, столько секунд только ревёт; у остальных — мгновение
    pub alert: Option<f64>,
    /// Удар ошеломляет на столько секунд
    pub hurt: f64,
    /// Груда костей встаёт столько секунд
    pub rise: f64,
    /// Погибшее лежит столько секунд
    pub death: f64,
    /// Что выпадает: предмет, вероятность, до скольких
    pub loot: &'static [(&'static str, f64, i32)],
}

const DUSK: Species = Species {
    name: "Сумрачник",
    h: 1.9,
    r: 0.36,
    pile: None,
    hp: 20.0,
    damage: 3.0,
    sight: 18.0,
    walk: 0.85,
    run: 3.8,
    range: 1.85,
    leap: None,
    wind: 0.3,
    contact: 0.1,
    attack: 0.3,
    recover: 0.45,
    turn: 10.0,
    accel: 17.0,
    orbit: Some(2.1),
    kick: 5.0,
    stride: 1.48,
    walking: None,
    alert: None,
    hurt: rules::HURT,
    rise: 0.0,
    death: 1.1,
    loot: &[("dark_fiber", 1.0, 2), ("dusk_shard", 0.12, 1)],
};

const RUSTLE: Species = Species {
    name: "Шорох",
    h: 0.8,
    r: 0.39,
    hp: 12.0,
    damage: 2.0,
    sight: 24.0,
    walk: 1.3,
    run: 4.4,
    range: 1.48,
    leap: Some(Leap { pounce: 3.9, speed: 10.5 }),
    contact: 0.3,
    attack: 0.4,
    recover: 0.6,
    turn: 13.0,
    accel: 26.0,
    orbit: Some(3.6),
    kick: 6.0,
    stride: 1.2,
    loot: &[("pelt", 1.0, 1), ("fang", 0.65, 1)],
    ..DUSK
};

const CRAG: Species = Species {
    name: "Камнеспин",
    h: 2.4,
    r: 0.73,
    hp: 40.0,
    damage: 6.0,
    sight: 14.0,
    walk: 0.62,
    run: 2.1,
    range: 2.6,
    wind: 0.6,
    contact: 0.2,
    attack: 0.4,
    recover: 0.8,
    turn: 5.0,
    accel: 9.0,
    orbit: None,
    kick: 1.0,
    stride: 1.72,
    loot: &[("stone", 1.0, 4), ("coal", 1.0, 2), ("stone_core", 0.15, 1)],
    ..DUSK
};

const SKELETON: Species = Species {
    name: "Скелет",
    h: 1.9,
    r: 0.3,
    pile: Some((0.5, 0.5)),
    hp: 20.0,
    damage: 4.0,
    sight: 18.0,
    walk: 0.9,
    run: 3.6,
    range: 1.8,
    leap: None,
    wind: 0.36,
    contact: 0.12,
    attack: 0.36,
    recover: 0.7,
    turn: 9.0,
    accel: 16.0,
    orbit: None,
    kick: 4.0,
    stride: 1.5,
    walking: None,
    alert: None,
    hurt: rules::HURT,
    rise: 2.6,
    death: 1.7,
    loot: &[("coal", 0.6, 2), ("torch", 0.3, 2)],
};

const SWORDSMAN: Species = Species {
    name: "Скелет с мечом",
    damage: 5.0,
    range: 2.15,
    wind: 0.56,
    contact: 0.16,
    attack: 0.48,
    recover: 0.85,
    loot: &[("coal", 0.6, 2), ("torch", 0.3, 2), ("blunt_stone_sword", 1.0, 1)],
    ..SKELETON
};

const BEAR: Species = Species {
    name: "Медведь",
    h: 1.68,
    r: 0.68,
    hp: 32.0,
    damage: Blow::Swipe.rules().damage,
    sight: 16.0,
    walk: 0.82,
    run: 4.15,
    range: Blow::Swipe.rules().range,
    wind: Blow::Swipe.rules().wind,
    contact: Blow::Swipe.rules().contact,
    attack: Blow::Swipe.rules().attack,
    recover: Blow::Swipe.rules().recover,
    turn: 6.0,
    accel: 13.0,
    orbit: None,
    kick: 2.0,
    stride: 1.9,
    walking: Some((2.0, 0.78)),
    alert: Some(52.0 / 24.0),
    hurt: 0.35,
    death: 1.85,
    loot: &[("bear_hide", 1.0, 1), ("fang", 0.65, 1)],
    ..DUSK
};

/// Приём Камнеспина или медведя. Сервер и показ отсчитывают его части от одних и тех же отметок
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Blow {
    /// Взмах рукой поперёк
    Sweep,
    /// Обеими руками по земле: волна вокруг
    Slam,
    /// Таран
    Rush,
    /// Медведь: лапой
    Swipe,
    /// Медведь: пастью
    Bite,
}

/// Времена и сила приёма
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct BlowRules {
    pub wind: f64,
    pub contact: f64,
    pub attack: f64,
    pub recover: f64,
    pub range: f64,
    pub damage: f64,
    pub push: f64,
    /// Достаёт, пока косинус угла от взгляда не меньше
    pub arc: f64,
}

impl Blow {
    pub const ALL: [Self; 5] = [Self::Sweep, Self::Slam, Self::Rush, Self::Swipe, Self::Bite];
    /// Таран: скорость, с какого и до какого расстояния, раз во сколько секунд
    pub const RUSH_SPEED: f64 = 8.0;
    pub const RUSH_FROM: f64 = 3.6;
    pub const RUSH_TO: f64 = 6.0;
    pub const RUSH_EVERY: f64 = 6.0;

    /// Имя в сети
    pub fn key(self) -> &'static str {
        ["sweep", "slam", "rush", "swipe", "bite"][self as usize]
    }

    /// Чей приём
    pub fn kind(self) -> Kind {
        if matches!(self, Self::Swipe | Self::Bite) { Kind::Bear } else { Kind::Crag }
    }

    pub fn find(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|b| b.key() == key)
    }

    pub const fn rules(self) -> &'static BlowRules {
        match self {
            Self::Sweep => &BlowRules {
                wind: 0.5,
                contact: 0.2,
                attack: 0.45,
                recover: 0.65,
                range: 2.35,
                damage: 5.0,
                push: 1.1,
                arc: 0.28,
            },
            Self::Slam => &BlowRules {
                wind: 0.8,
                contact: 0.3,
                attack: 0.5,
                recover: 0.9,
                range: 3.05,
                damage: 7.0,
                push: rules::WAVE,
                arc: -1.0,
            },
            Self::Rush => &BlowRules {
                wind: 0.8,
                contact: 0.0,
                attack: 0.65,
                recover: 0.95,
                range: 1.65,
                damage: CRAG.damage,
                push: 1.6,
                arc: 0.55,
            },
            Self::Swipe => &BlowRules {
                wind: 0.5,
                contact: 0.15,
                attack: 0.35,
                recover: 0.45,
                range: 2.2,
                damage: 5.0,
                push: 1.0,
                arc: rules::ARC,
            },
            Self::Bite => &BlowRules {
                wind: 0.35,
                contact: 0.15,
                attack: 0.3,
                recover: 0.4,
                range: 2.0,
                damage: 6.0,
                push: 1.0,
                arc: rules::ARC,
            },
        }
    }
}

/// Что делает
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum State {
    #[default]
    Idle,
    Wander,
    Investigate,
    Alert,
    Chase,
    Search,
    Flee,
    PrepareAttack,
    Attack,
    Recovery,
    Hurt,
    Death,
    /// Груда костей лежит
    Bones,
    /// Собирается в скелет и встаёт
    Rise,
    /// Медведь присел по своим делам
    Squat,
}

impl State {
    pub const ALL: [Self; 15] = [
        Self::Idle,
        Self::Wander,
        Self::Investigate,
        Self::Alert,
        Self::Chase,
        Self::Search,
        Self::Flee,
        Self::PrepareAttack,
        Self::Attack,
        Self::Recovery,
        Self::Hurt,
        Self::Death,
        Self::Bones,
        Self::Rise,
        Self::Squat,
    ];

    /// Имя в сети
    pub fn key(self) -> &'static str {
        [
            "Idle",
            "Wander",
            "Investigate",
            "Alert",
            "Chase",
            "Search",
            "Flee",
            "PrepareAttack",
            "Attack",
            "Recovery",
            "Hurt",
            "Death",
            "Bones",
            "Rise",
            "Squat",
        ][self as usize]
    }

    pub fn find(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.key() == key)
    }

    /// Занят своим делом
    pub fn calm(self) -> bool {
        matches!(self, Self::Idle | Self::Wander | Self::Investigate)
    }

    /// Кости ещё не встали
    pub fn inert(self) -> bool {
        matches!(self, Self::Bones | Self::Rise)
    }
}

/// Рост и половина ширины сейчас: груда костей низкая и широкая
pub fn body(species: &Species, state: State) -> (f64, f64) {
    species.pile.filter(|_| state == State::Bones).unwrap_or((species.h, species.r))
}
