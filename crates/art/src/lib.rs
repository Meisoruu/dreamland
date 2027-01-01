//! Картинки dreamland. Блоки, вещи и растения нарисованы в Blockbench, верх дёрна, песок и кромки между ними рисует код.
//! Чужих изображений нет

mod drawings;
pub mod front;
pub mod gear;
pub mod gif;
pub mod icons;
mod kit;
pub mod mobs;
pub mod models;
mod painted;
pub mod paper;
pub mod poop;
pub mod preview;
mod rug;
mod saplings;
pub mod shelf;
mod terrain;
pub mod vector;

use dreamland_core::blocks::TILE_NAMES;
use dreamland_core::mesh::edges::edges;
use kit::{Paint, Rand};

/// Сторона плитки в точках
pub const TILE_PX: usize = 32;
pub const TILE_BYTES: usize = TILE_PX * TILE_PX * 4;

/// Кисть плитки
fn brush(t: usize, rand: &Rand) -> Paint {
    let name = TILE_NAMES[t];
    if let Some(e) = edges().tiles.iter().find(|e| e.tile as usize == t) {
        return terrain::edge(e, rand);
    }
    if name.starts_with("free_") {
        return Box::new(|_, _| [0.0; 4]);
    }
    saplings::brush(name)
        .or_else(|| rug::brush(name))
        .or_else(|| painted::brush(name))
        .or_else(|| terrain::brush(name, rand))
        .unwrap_or_else(|| panic!("нет художника у плитки {name}"))
}

/// Число в байт так, как это делает Uint8ClampedArray: половина — к чётному
fn byte(v: f64) -> u8 {
    v.clamp(0.0, 255.0).round_ties_even() as u8
}

/// Точки плитки номер t: RGBA построчно
pub fn tile_pixels(t: usize) -> [u8; TILE_BYTES] {
    let mut paint = brush(t, &Rand::new(1000 + t as u32 * 7919));
    let mut out = [0; TILE_BYTES];
    for (i, pixel) in out.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        *pixel = paint((i % TILE_PX) as i32, (i / TILE_PX) as i32).map(byte);
    }
    out
}

/// Все плитки подряд. Рисуются на нескольких ядрах
pub fn all_tiles() -> Vec<u8> {
    let mut out = vec![0; TILE_BYTES * TILE_NAMES.len()];
    let workers = std::thread::available_parallelism().map_or(2, |n| n.get().min(8));
    let next = std::sync::atomic::AtomicUsize::new(0);
    let slots: Vec<std::sync::Mutex<&mut [u8]>> = out.chunks_mut(TILE_BYTES).map(std::sync::Mutex::new).collect();
    std::thread::scope(|s| {
        for _ in 0..workers {
            s.spawn(|| {
                loop {
                    let t = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some(slot) = slots.get(t) else { break };
                    slot.lock().unwrap().copy_from_slice(&tile_pixels(t));
                }
            });
        }
    });
    drop(slots);
    out
}
