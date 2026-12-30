//! Погасший фонарь: висит на кольце под блоком. Точка рисунка — 1/16 блока, обе плитки нарисованы «на месте»

use super::{Builder, LANTERN, ModelBox};

const BOXES: [[i32; 6]; 9] = [
    [7, 13, 7, 9, 16, 9],   // кольцо
    [6, 12, 6, 10, 13, 10], // шапка
    [4, 11, 4, 12, 12, 12], // крышка
    [5, 5, 5, 11, 11, 11],  // стекло
    [4, 5, 4, 5, 11, 5],    // стойки
    [11, 5, 4, 12, 11, 5],
    [4, 5, 11, 5, 11, 12],
    [11, 5, 11, 12, 11, 12],
    [4, 3, 4, 12, 5, 12], // дно
];

pub fn install(b: &mut Builder) {
    let tiles = ["lantern", "lantern", "lantern_top", "lantern_top", "lantern", "lantern"].map(|t| b.tile(t));
    b.models[LANTERN as usize] = BOXES
        .iter()
        .map(|v| ModelBox { bounds: v.map(f64::from), tiles, motion: 0, farm_uv: false, block_uv: Some([0.0; 3]) })
        .collect();
}
