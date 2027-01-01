//! Файл региона: изменения блоков в квадрате 32×32 чанка поверх созданного мира.
//!
//! `KBRG`, версия (1 байт), число имён P (1), число записей N (4), в версии 2 — P целиком (2), P раз длина и имя блока,
//! N раз чанк в регионе (2), индекс блока (2), номер имени (1, в версии 2 — 2), в конце CRC32 всего, что выше (4).
//! Числа little-endian. Блоки записаны именами: номера можно менять, миры не пострадают.

use dreamland_core::blocks::{AIR, BEDROCK, Id, tables};
use dreamland_core::config::CHUNK_VOLUME;
use indexmap::IndexSet;

/// Чанков по стороне региона
pub const REGION: i32 = 32;
const MAGIC: &[u8; 4] = b"KBRG";
/// Блоки, которых в игре больше нет: в старых мирах на их месте воздух
const REMOVED: [&str; 10] =
    ["cap", "ruby_cap", "stem", "crown", "stalagmite", "stalactite", "dripstone", "mycelium", "crystal", "amethyst"];

/// Чанк в регионе (`z · 32 + x`), индекс блока, блок
pub type Entry = (u16, u16, Id);

pub fn file_name(rx: i32, rz: i32) -> String {
    format!("r.{rx}.{rz}.bin")
}

/// Координаты региона из имени файла
pub fn parse_name(name: &str) -> Option<(i32, i32)> {
    let (x, z) = name.strip_prefix("r.")?.strip_suffix(".bin")?.split_once('.')?;
    let number = |s: &str| {
        let digits = s.strip_prefix('-').unwrap_or(s);
        let good = (1..=4).contains(&digits.len()) && digits.bytes().all(|b| b.is_ascii_digit());
        if good { s.parse().ok() } else { None }
    };
    Some((number(x)?, number(z)?))
}

const CRC: [u32; 256] = {
    let mut t = [0; 256];
    let mut n = 0;
    while n < 256 {
        let (mut c, mut k) = (n as u32, 0);
        while k < 8 {
            c = if c & 1 != 0 { 0xedb8_8320 ^ (c >> 1) } else { c >> 1 };
            k += 1;
        }
        t[n] = c;
        n += 1;
    }
    t
};

pub fn crc32(bytes: &[u8]) -> u32 {
    !bytes.iter().fold(!0, |c, &b| CRC[((c ^ u32::from(b)) & 255) as usize] ^ (c >> 8))
}

pub fn encode(entries: &[Entry]) -> Vec<u8> {
    let mut palette: IndexSet<Id> = IndexSet::new();
    let index: Vec<usize> = entries.iter().map(|e| palette.insert_full(e.2).0).collect();
    let wide = palette.len() > 255;
    let mut out = Vec::with_capacity(16 + palette.len() * 12 + entries.len() * 6);
    out.extend(MAGIC);
    out.extend([if wide { 2 } else { 1 }, palette.len() as u8]);
    out.extend((entries.len() as u32).to_le_bytes());
    if wide {
        out.extend((palette.len() as u16).to_le_bytes());
    }
    for &id in &palette {
        let name = &tables().blocks[id as usize].name;
        out.push(name.len() as u8);
        out.extend(name.as_bytes());
    }
    for (&(chunk, block, _), &i) in entries.iter().zip(&index) {
        out.extend(chunk.to_le_bytes());
        out.extend(block.to_le_bytes());
        if wide {
            out.extend((i as u16).to_le_bytes());
        } else {
            out.push(i as u8);
        }
    }
    out.extend(crc32(&out).to_le_bytes());
    out
}

pub fn decode(buf: &[u8]) -> Result<Vec<Entry>, String> {
    if buf.len() < 14 {
        return Err("файл региона слишком короткий".into());
    }
    if !buf.starts_with(MAGIC) {
        return Err("это не файл региона".into());
    }
    let wide = match buf[4] {
        1 => false,
        2 => true,
        v => return Err(format!("неизвестная версия формата региона: {v}")),
    };
    let short = |o: usize| u16::from_le_bytes([buf[o], buf[o + 1]]);
    let long = |o: usize| u32::from_le_bytes([buf[o], buf[o + 1], buf[o + 2], buf[o + 3]]);
    let end = buf.len() - 4;
    if crc32(&buf[..end]) != long(end) {
        return Err("контрольная сумма не сходится (файл повреждён)".into());
    }
    let (count, mut o) = if wide { (short(10) as usize, 12) } else { (buf[5] as usize, 10) };
    let mut ids = Vec::with_capacity(count);
    for _ in 0..count {
        if o >= end {
            return Err("обрыв в палитре".into());
        }
        let next = o + 1 + buf[o] as usize;
        let name = String::from_utf8_lossy(&buf[o + 1..next.min(buf.len())]);
        o = next;
        let id = if REMOVED.contains(&&*name) { Some(AIR) } else { tables().id(&name) };
        ids.push(id.filter(|&id| id != BEDROCK).ok_or_else(|| format!("неизвестный блок в регионе: {name}"))?);
    }
    let size = if wide { 6 } else { 5 };
    if (long(6) as usize).checked_mul(size).and_then(|n| n.checked_add(o)) != Some(end) {
        return Err("длина файла не совпадает с числом записей".into());
    }
    buf[o..end]
        .chunks_exact(size)
        .map(|e| {
            let two = |i: usize| u16::from_le_bytes([e[i], e[i + 1]]);
            let (chunk, block) = (two(0), two(2));
            let i = if wide { two(4) as usize } else { e[4] as usize };
            let good = i32::from(chunk) < REGION * REGION && (256..CHUNK_VOLUME).contains(&(block as usize));
            match ids.get(i) {
                Some(&id) if good => Ok((chunk, block, id)),
                _ => Err("запись вне допустимых границ".into()),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use dreamland_core::blocks::{GRANITE, OBSIDIAN, STONE};

    /// Мир, где стояли убранные кристаллы, открывается: на их месте воздух, остальное цело
    #[test]
    fn crystals_of_old_worlds_turn_into_air() {
        let mut file = encode(&[(0, 300, GRANITE), (0, 301, OBSIDIAN), (1, 302, STONE)]);
        for (now, was) in [(b"granite".as_slice(), b"crystal".as_slice()), (b"obsidian", b"amethyst")] {
            let at = file.windows(now.len()).position(|w| w == now).unwrap();
            file[at..][..was.len()].copy_from_slice(was);
        }
        let end = file.len() - 4;
        let sum = crc32(&file[..end]);
        file[end..].copy_from_slice(&sum.to_le_bytes());
        assert_eq!(decode(&file).unwrap(), [(0, 300, AIR), (0, 301, AIR), (1, 302, STONE)]);
    }
}
