//! Картинки dreamland рисует код: чужих изображений нет. Плитки совпадают с прежней игрой до точки

mod base;
mod caves;
mod drawings;
mod farm;
mod flowers;
pub mod front;
pub mod gear;
pub mod gif;
pub mod icons;
mod kit;
mod land;
pub mod mobs;
pub mod models;
pub mod paper;
pub mod preview;
mod props;
mod saplings;
pub mod shelf;
mod sprites;
mod terrain;
pub mod vector;

use dreamland_core::blocks::TILE_NAMES;
use dreamland_core::mesh::edges::edges;
use kit::{Paint, Rand};

/// Сторона плитки в точках
pub const TILE_PX: usize = 32;
pub const TILE_BYTES: usize = TILE_PX * TILE_PX * 4;

/// Кисть плитки и её родная сетка: старые рисунки — 16×16, природные блоки — 32×32
fn brush(t: usize, rand: &Rand) -> (usize, Paint) {
    let name = TILE_NAMES[t];
    if let Some(e) = edges().tiles.iter().find(|e| e.tile as usize == t) {
        return (32, terrain::edge(e, rand));
    }
    if let Some(paint) = saplings::brush(name) {
        return (32, paint);
    }
    // Поздние рисунки заменяют ранние с тем же именем
    for kit in [land::brush, props::brush, flowers::brush, caves::brush, farm::brush, base::brush] {
        if let Some(paint) = kit(name, rand) {
            let fine = matches!(name, "birch_leaves" | "acacia_leaves" | "wild_tuft" | "wild_rush" | "wild_fern" | "wild_bush");
            return (if fine { 32 } else { 16 }, paint);
        }
    }
    let paint = terrain::brush(name, rand).unwrap_or_else(|| panic!("нет художника у плитки {name}"));
    (32, paint)
}

/// Число в байт так, как это делает Uint8ClampedArray: половина — к чётному
fn byte(v: f64) -> u8 {
    v.clamp(0.0, 255.0).round_ties_even() as u8
}

/// Точки плитки номер t: RGBA построчно
pub fn tile_pixels(t: usize) -> [u8; TILE_BYTES] {
    let (size, mut paint) = brush(t, &Rand::new(1000 + t as u32 * 7919));
    let scale = TILE_PX / size;
    let mut out = [0; TILE_BYTES];
    // Один вызов на исходную точку: случайные числа идут в прежнем порядке
    for y in 0..size {
        for x in 0..size {
            let pixel = paint(x as i32, y as i32).map(byte);
            for j in 0..scale {
                for i in 0..scale {
                    let at = ((y * scale + j) * TILE_PX + x * scale + i) * 4;
                    out[at..at + 4].copy_from_slice(&pixel);
                }
            }
        }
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
