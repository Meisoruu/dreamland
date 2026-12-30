//! Скин: проверка картинки PNG 64×64 до того, как её кто-то раскодирует. По сети идёт строкой base64.

use crate::base64;

pub const MAX_BYTES: usize = 24 * 1024;
pub const MAX_CHARS: usize = MAX_BYTES.div_ceil(3) * 4;
/// Подпись PNG и начало IHDR
const HEAD: [u8; 16] = [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 13, b'I', b'H', b'D', b'R'];

/// Размер картинки из заголовка PNG или None, если это не PNG
pub fn png_size(bytes: &[u8]) -> Option<(u32, u32)> {
    let sizes = bytes.strip_prefix(&HEAD)?.get(..8)?;
    let at = |i: usize| u32::from_be_bytes([sizes[i], sizes[i + 1], sizes[i + 2], sizes[i + 3]]);
    Some((at(0), at(4)))
}

/// base64 с PNG 64×64 внутри
pub fn is_skin(text: &str) -> bool {
    text.len() <= MAX_CHARS && text.len() >= 64 && base64::decode(text).is_some_and(|bytes| png_size(&bytes) == Some((64, 64)))
}

/// Тонкие руки («Алекс»): два крайних столбца правой руки пустые. data — RGBA 64×64
pub fn is_slim(data: &[u8]) -> bool {
    (20..32).all(|y| [54, 55].iter().all(|x| data[(y * 64 + x) * 4 + 3] == 0))
}
