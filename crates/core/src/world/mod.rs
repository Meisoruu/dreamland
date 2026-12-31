//! Мир по зерну: чанк зависит только от seed и координат, соседние чанки для него не нужны.
//! Каждый клиент и сервер строят мир сами, поэтому совпадать должен каждый блок — это проверяют отпечатки.

pub mod biomes;
pub mod caves;
pub mod generator;
pub mod land;
pub mod places;
pub mod search;
pub mod terrain;
pub mod trees;

pub use generator::{Chunk, Features, Generator, Rules, Spawn};

use crate::blocks::Id;
use crate::config::CHUNK_VOLUME;

/// Блоки чанка: слои по Y, внутри — Z, затем X
pub type Blocks = [Id; CHUNK_VOLUME];

/// Индекс блока в массиве чанка
#[inline(always)]
pub const fn block_index(x: i32, y: i32, z: i32) -> usize {
    ((y << 8) | (z << 4) | x) as usize
}

pub fn empty_blocks() -> Box<Blocks> {
    vec![0; CHUNK_VOLUME].into_boxed_slice().try_into().unwrap()
}

/// Столбец мира: высота поверхности, биом и из чего сложен верх
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Column {
    pub h: i32,
    /// Ровно по климату: подпись, звуки, погода
    pub biome: u8,
    pub top: Id,
    pub filler: Id,
    pub depth: i32,
    /// Меньше 0 — дно океана, вода там морская
    pub cont: f64,
    /// С рваной границей: земля, деревья, трава (в старых мирах — то же, что biome)
    pub kind: u8,
    /// Внутри цветные прослойки
    pub layers: bool,
    /// Вода сверху замёрзла
    pub ice: bool,
    pub temp: f64,
}
