//! Цветы и луговые растения

use crate::kit::{CLEAR, Paint, Rand, ink};
use crate::sprites::{HEAD_INK, HEADS};
use crate::terrain::{berry_bush, fern, tuft};

/// Цветок со стеблем и парой листьев; small — в горшке
fn flower(head: usize, small: bool) -> Paint {
    let (name, head) = HEADS[head];
    let height = match name {
        _ if small => 10,
        "sunflower" => 16,
        "poppy" => 12,
        _ => 11,
    };
    let (rows, width) = if small { (5, 7) } else { (head.len() as i32, 9) };
    Box::new(move |x, y| {
        let (h, u) = (15 - y, x - 8);
        let mut key = b'.';
        if h >= height - rows && h < height && u.abs() <= width >> 1 {
            let row = (height - 1 - h) * head.len() as i32 / rows;
            key = head[row as usize].as_bytes()[((u + (width >> 1)) * 9 / width) as usize];
        } else if h < height - rows {
            if u == 0 {
                key = if h % 3 != 0 { b'g' } else { b'G' };
            }
            if name == "sunflower" && u == -1 {
                key = b'G';
            }
            let v = h - i32::from(u > 0) - (f64::from(u.abs()) * 0.6).floor() as i32;
            if u != 0 && u.abs() <= if small { 2 } else { 3 } && (0..=1).contains(&v) {
                key = if v != 0 { b's' } else { b'g' };
            }
        }
        if key == b'.' { CLEAR } else { ink(HEAD_INK, key) }
    })
}

pub fn brush(name: &str, rand: &Rand) -> Option<Paint> {
    let head = |name: &str| HEADS.iter().position(|h| h.0 == name);
    if let Some(i) = name.strip_prefix("bloom_").and_then(head) {
        return Some(flower(i, false));
    }
    if let Some(i) = name.strip_prefix("pot_").and_then(head) {
        return Some(flower(i, true));
    }
    Some(match name {
        "wild_tuft" => tuft(rand, 19.0),
        "wild_rush" => tuft(rand, 31.0),
        "wild_fern" => fern(rand),
        "wild_bush" => berry_bush(rand),
        _ => return None,
    })
}
