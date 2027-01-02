//! Общие числа игры и сервера. Числа выживания — в [`crate::survival`], рецепты — в [`crate::items::stations`].

/// Чанк 16×16 по X и Z
pub const CHUNK: usize = 16;
/// 124 слоя
pub const HEIGHT: usize = 124;
/// На столько поднято всё в мирах с глубокими пещерами
pub const DEPTH: i32 = 60;
pub const SEA_LEVEL: i32 = 24;
/// |x| и |z| не больше: дальше мира нет
pub const WORLD_LIMIT: i32 = 30000;
/// 31 — алмазная руда и магматическая порода у лавы
/// 32 — лежачие брёвна
/// 34 — саженцы
/// 35 — медведь и ковёр из его шкуры
/// 36 — генерация отдельных слоёв снега и их замена в одной клетке
pub const PROTOCOL: u32 = 36;
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// Секунд в игровых сутках
pub const DAY_LENGTH: f64 = 600.0;
/// Блоков в чанке
pub const CHUNK_VOLUME: usize = CHUNK * CHUNK * HEIGHT;

pub const DEFAULT_PORT: u16 = 25565;
/// До скольких блоков дотягивается игрок (сервер даёт запас)
pub const REACH: f64 = 5.0;
/// Тиков сервера в секунду
pub const TICK_RATE: f64 = 20.0;
pub const MAX_PLAYERS: usize = 16;
/// Символов в сообщении чата
pub const CHAT_MAX: usize = 100;
pub const NICK_MAX: usize = 16;
/// Толчок от кактуса, блоков/с
pub const CACTUS_KNOCKBACK: f64 = 4.0;

/// Размеры игрока: половина ширины, рост и глаза стоя и в приседе
pub const PLAYER_HALF_W: f64 = 0.3;
pub const PLAYER_HEIGHT: f64 = 1.8;
pub const CROUCH_HEIGHT: f64 = 1.5;
pub const PLAYER_EYE: f64 = 1.62;
pub const CROUCH_EYE: f64 = 1.27;
/// В приседе с края можно сойти, если падать не больше этого
pub const EDGE_DROP: f64 = 0.6;

pub fn body_height(crouch: bool) -> f64 {
    if crouch { CROUCH_HEIGHT } else { PLAYER_HEIGHT }
}

pub fn eye_height(crouch: bool) -> f64 {
    if crouch { CROUCH_EYE } else { PLAYER_EYE }
}

/// Скорости игрока, блоков/с: так двигается игра, сервер проверяет с запасом
pub mod speed {
    pub const WALK: f64 = 4.3;
    pub const SPRINT: f64 = 5.6;
    pub const SNEAK: f64 = 1.3;
    pub const SWIM: f64 = 2.6;
    /// Лава вязкая
    pub const LAVA: f64 = 1.15;
    pub const FLY: f64 = 11.0;
    pub const FLY_SPRINT: f64 = 22.0;
    pub const FLY_UP: f64 = 8.0;
    pub const FLY_UP_SPRINT: f64 = 14.0;
}

/// Высота воды: у источника на 1/9 ниже края клетки, у потоков — (8 − уровень) / 9
pub mod water {
    /// Растекание: шаг, мс; клеток за шаг; уровней; шагов вдогонку
    pub const TICK_MS: f64 = 250.0;
    pub const PER_TICK: usize = 400;
    pub const MAX_LEVEL: i32 = 7;
    pub const MAX_CATCHUP: i32 = 4;
    pub const SURFACE_DROP: f64 = 1.0 / 9.0;
    pub const FLOW_NUMERATOR: f64 = 8.0;
    pub const FLOW_DENOMINATOR: f64 = 9.0;
}

/// Родники и заброшенные шахты. Мир поделён на клетки: в клетке не больше одного родника (своя сетка) и одной
/// шахты (своя сетка). Изменение этих чисел меняет миры — без нужды не трогать.
/// Пары (a, b) — диапазон «от a до b включительно» (выбирается по хэшу клетки).
pub mod features {
    /// Блоков вокруг точки появления — без родников и шахт
    pub const SPAWN_CLEAR: f64 = 64.0;

    pub mod spring {
        pub const CELL: i32 = 96;
        pub const CHANCE: f64 = 0.5;
        pub const TRIES: i32 = 10;
        pub const SIZE: (i32, i32) = (3, 5);
        pub const DEPTH: (i32, i32) = (2, 3);
        pub const MAX_SLOPE: i32 = 3;
        pub const TREES: (i32, i32) = (2, 4);
    }

    pub mod mine {
        pub const CELL: i32 = 160;
        pub const CHANCE: f64 = 0.85;
        pub const TRIES: i32 = 14;
        pub const ENTRANCE: i32 = 6;
        pub const LENGTH: (i32, i32) = (20, 34);
        pub const MIN_LENGTH: i32 = 12;
        pub const BRANCHES: (i32, i32) = (1, 2);
        pub const BRANCH_LENGTH: (i32, i32) = (8, 14);
        pub const SUPPORT_EVERY: (i32, i32) = (4, 5);
        pub const SPRING_CHANCE: f64 = 0.4;
        pub const COAL_WALL: f64 = 0.07;
        pub const MIN_COVER: i32 = 2;
    }

    /// Угольные жилы в камне гор: шум выше порога
    pub mod coal {
        pub const SCALE: f64 = 9.0;
        pub const FLAT: f64 = 0.5;
        pub const THRESHOLD: f64 = 0.42;
    }
}

/// Горящий костёр светит на 12 блоков
pub const LIGHT_CAMPFIRE: u8 = 13;
/// Свет блоков — тёплый; ночью не гаснет, днём почти не виден
pub const BLOCK_LIGHT_COLOR: [f64; 3] = [1.0, 0.62, 0.3];
