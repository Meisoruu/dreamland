//! Биомы: номер, название и чем место отличается в игре. Номера 0–5 — прежние (старые миры), новые — в конец

pub const OCEAN: u8 = 0;
pub const BEACH: u8 = 1;
pub const PLAINS: u8 = 2;
pub const FOREST: u8 = 3;
pub const DESERT: u8 = 4;
pub const HILLS: u8 = 5;
pub const SNOW: u8 = 6;
pub const SNOW_FOREST: u8 = 7;
pub const TAIGA: u8 = 8;
pub const BIRCH: u8 = 9;
pub const MEADOW: u8 = 10;
pub const SWAMP: u8 = 11;
pub const SAVANNA: u8 = 12;
pub const RED_DESERT: u8 = 13;
pub const LAKE: u8 = 14;
pub const SNOW_HILLS: u8 = 15;
pub const RIVER: u8 = 16;

pub struct Biome {
    pub name: &'static str,
    /// Чаща: свои ночные враги
    pub woods: bool,
    /// Днём поют птицы, ночью сверчки
    pub songs: bool,
    /// Вместо дождя идёт снег
    pub cold: bool,
    /// Пить хочется чаще
    pub dry: bool,
}

const fn biome(name: &'static str, woods: bool, songs: bool, cold: bool, dry: bool) -> Biome {
    Biome { name, woods, songs, cold, dry }
}

pub static BIOMES: [Biome; 17] = [
    biome("Океан", false, false, false, false),
    biome("Пляж", false, false, false, false),
    biome("Равнины", false, true, false, false),
    biome("Лес", true, true, false, false),
    biome("Пустыня", false, false, false, true),
    biome("Холмы", false, false, false, false),
    biome("Снежная равнина", false, false, true, false),
    biome("Снежный лес", true, false, true, false),
    biome("Тайга", true, true, false, false),
    biome("Берёзовая роща", true, true, false, false),
    biome("Цветущий луг", false, true, false, false),
    biome("Болото", true, true, false, false),
    biome("Саванна", false, true, false, false),
    biome("Красная пустыня", false, false, false, true),
    biome("Озеро", false, true, false, false),
    biome("Снежные горы", false, false, true, false),
    biome("Река", false, true, false, false),
];
