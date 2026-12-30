//! Настройки прежней игры. Они лежат в хранилище Chromium — LevelDB в `Local Storage\leveldb`. Файлы читаются в память
//! целиком и никогда не меняются; дальше новая игра живёт своим `settings.json`.

use std::collections::HashMap;
use std::path::Path;

use dreamland_core::protocol::parse_json;
use serde_json::{Map, Value, json};

/// Кусок журнала LevelDB
const BLOCK: usize = 32 * 1024;
const MAGIC: u64 = 0xdb47_7524_8b80_fb57;
/// Больше не бывает: хранилище браузера ограничено десятью мегабайтами
const LARGEST: usize = 64 << 20;
/// Перед именем ключа: адрес страницы прежней игры, конец строки и «дальше — Latin-1»
const HEAD: &[u8] = b"_app://game\x00\x01kubomir-pc.";

/// Последнее, что записано под ключом: номер записи и значение; `None` — удалено
type Newest = HashMap<Vec<u8>, (u64, Option<Vec<u8>>)>;

/// Число переменной длины: по 7 бит
fn varint(b: &mut &[u8]) -> Option<usize> {
    let mut out = 0u64;
    for shift in (0..64).step_by(7) {
        let (&first, rest) = b.split_first()?;
        *b = rest;
        out |= u64::from(first & 127) << shift;
        if first < 128 {
            return usize::try_from(out).ok();
        }
    }
    None
}

fn take<'a>(b: &mut &'a [u8], n: usize) -> Option<&'a [u8]> {
    let (head, rest) = b.split_at_checked(n)?;
    *b = rest;
    Some(head)
}

fn long(b: &[u8]) -> Option<u64> {
    Some(u64::from_le_bytes(b.get(..8)?.try_into().ok()?))
}

fn keep(all: &mut Newest, key: &[u8], number: u64, value: Option<&[u8]>) {
    if !key.starts_with(HEAD) || all.get(key).is_some_and(|old| old.0 > number) {
        return;
    }
    all.insert(key.to_vec(), (number, value.map(<[u8]>::to_vec)));
}

/// Пачка изменений: номер первого, сколько их и они сами
fn batch(mut b: &[u8], all: &mut Newest) -> Option<()> {
    let first = long(take(&mut b, 8)?)?;
    let count = u32::from_le_bytes(take(&mut b, 4)?.try_into().ok()?);
    for n in 0..u64::from(count) {
        let kind = take(&mut b, 1)?[0];
        let size = varint(&mut b)?;
        let key = take(&mut b, size)?;
        let value = match kind {
            0 => None,
            1 => {
                let size = varint(&mut b)?;
                Some(take(&mut b, size)?)
            }
            _ => return None,
        };
        keep(all, key, first + n, value);
    }
    Some(())
}

/// Журнал: записи порезаны на куски по 32 КиБ. Недописанный хвост — обычное дело, он просто не считается
fn log_file(file: &[u8], all: &mut Newest) {
    let mut whole = Vec::new();
    for block in file.chunks(BLOCK) {
        let mut b = block;
        while b.len() >= 7 {
            let size = usize::from(u16::from_le_bytes([b[4], b[5]]));
            let kind = b[6];
            let Some(part) = b.get(7..7 + size) else { break };
            b = &b[7 + size..];
            match kind {
                // Целая, начало, середина, конец
                1 | 2 => whole = part.to_vec(),
                3 | 4 => whole.extend_from_slice(part),
                _ => break,
            }
            if matches!(kind, 1 | 4) {
                let _ = batch(&whole, all);
            }
        }
    }
}

/// Snappy: куски как есть и повторы уже распакованного
fn unpack(mut b: &[u8]) -> Option<Vec<u8>> {
    let size = varint(&mut b).filter(|&n| n <= LARGEST)?;
    let mut out = Vec::with_capacity(size);
    let number = |b: &[u8]| b.iter().rev().fold(0usize, |n, &v| n << 8 | usize::from(v));
    while let Some((&tag, rest)) = b.split_first() {
        b = rest;
        let high = usize::from(tag >> 2);
        let (len, back) = match tag & 3 {
            0 => {
                let len = if high < 60 { high } else { number(take(&mut b, high - 59)?) } + 1;
                out.extend_from_slice(take(&mut b, len)?);
                continue;
            }
            1 => ((high & 7) + 4, (high >> 3) << 8 | usize::from(take(&mut b, 1)?[0])),
            2 => (high + 1, number(take(&mut b, 2)?)),
            _ => (high + 1, number(take(&mut b, 4)?)),
        };
        let from = out.len().checked_sub(back).filter(|_| back > 0)?;
        if out.len() + len > size {
            return None;
        }
        for i in from..from + len {
            out.push(out[i]);
        }
    }
    (out.len() == size).then_some(out)
}

/// Блок таблицы: ключи записаны отличиями от предыдущего
fn block(file: &[u8], at: usize, size: usize, mut each: impl FnMut(&[u8], &[u8])) -> Option<()> {
    let raw = file.get(at..at.checked_add(size)?)?;
    let data = match *file.get(at + size)? {
        0 => raw.to_vec(),
        1 => unpack(raw)?,
        _ => return None,
    };
    let marks = u32::from_le_bytes(data.last_chunk::<4>().copied()?) as usize;
    let mut b = data.get(..data.len().checked_sub(marks.checked_mul(4)?.checked_add(4)?)?)?;
    let mut key = Vec::new();
    while !b.is_empty() {
        let (same, new, size) = (varint(&mut b)?, varint(&mut b)?, varint(&mut b)?);
        key.truncate(same);
        key.extend_from_slice(take(&mut b, new)?);
        each(&key, take(&mut b, size)?);
    }
    Some(())
}

/// Готовая таблица `.ldb`: в конце — где оглавление, в нём — где блоки
fn table_file(file: &[u8], all: &mut Newest) -> Option<()> {
    let mut foot = file.last_chunk::<48>()?.as_slice();
    if long(&foot[40..])? != MAGIC {
        return None;
    }
    let _ = (varint(&mut foot)?, varint(&mut foot)?);
    let (at, size) = (varint(&mut foot)?, varint(&mut foot)?);
    let mut blocks = Vec::new();
    block(file, at, size, |_, mut place| {
        if let (Some(at), Some(size)) = (varint(&mut place), varint(&mut place)) {
            blocks.push((at, size));
        }
    })?;
    for (at, size) in blocks {
        block(file, at, size, |key, value| {
            // После ключа — вид записи и её номер
            let Some((key, tail)) = key.split_last_chunk::<8>() else { return };
            let tail = u64::from_le_bytes(*tail);
            keep(all, key, tail >> 8, (tail & 255 == 1).then_some(value));
        })?;
    }
    Some(())
}

/// Строка хранилища: первый байт — чем записана
fn words(value: &[u8]) -> Option<String> {
    let (&how, rest) = value.split_first()?;
    match how {
        1 => Some(rest.iter().map(|&b| char::from(b)).collect()),
        0 => Some(String::from_utf16_lossy(&rest.as_chunks::<2>().0.iter().map(|&c| u16::from_le_bytes(c)).collect::<Vec<_>>())),
        _ => None,
    }
}

fn found(all: &Newest) -> Map<String, Value> {
    let mut out = Map::new();
    for name in ["settings", "recent", "resume"] {
        let value = all.get(&[HEAD, name.as_bytes(), b".v1"].concat()).and_then(|v| v.1.as_deref());
        if let Some(v) = value.and_then(words).as_deref().and_then(parse_json) {
            out.insert(name.into(), v);
        }
    }
    out
}

/// Настройки, недавние серверы и ключи возвращения — в том виде, в каком их хранит `settings.json`. `Ok(None)` —
/// прежней игры здесь не было
pub fn read(data: &Path) -> Result<Option<Value>, String> {
    let folder = data.join("Local Storage").join("leveldb");
    let Ok(list) = std::fs::read_dir(&folder) else { return Ok(None) };
    let mut all = Newest::new();
    let mut broken = 0;
    for file in list.flatten().map(|f| f.path()) {
        let kind = file.extension().and_then(|e| e.to_str()).unwrap_or_default();
        if !matches!(kind, "log" | "ldb" | "sst") {
            continue;
        }
        let bytes = std::fs::read(&file).map_err(|e| e.to_string())?;
        if kind == "log" {
            log_file(&bytes, &mut all);
        } else if table_file(&bytes, &mut all).is_none() {
            broken += 1;
        }
    }
    let out = found(&all);
    match (out.is_empty(), broken) {
        (true, 0) => Ok(None),
        (true, n) => Err(format!("не прочитаны таблицы: {n}")),
        _ => Ok(Some(json!(out))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Хранилища, которые записал сам Electron (golden/port/old-store.mjs): только журнал и сжатая таблица
    #[test]
    fn written_by_the_old_game() {
        let packed = include_bytes!("../../../golden/old-store.json.gz");
        let cases: Value = serde_json::from_reader(flate2::read::GzDecoder::new(&packed[..])).unwrap();
        for case in cases.as_array().unwrap() {
            let mut all = Newest::new();
            for f in case["files"].as_array().unwrap() {
                let bytes = dreamland_core::base64::decode(f[1].as_str().unwrap()).unwrap();
                if f[0].as_str().unwrap().ends_with(".log") {
                    log_file(&bytes, &mut all);
                } else {
                    table_file(&bytes, &mut all).unwrap();
                    assert!(table_file(&bytes[..bytes.len() - 9], &mut all).is_none());
                }
                for n in (0..bytes.len()).step_by(97) {
                    log_file(&bytes[..n], &mut all); // обрывы не роняют
                }
            }
            let got = found(&all);
            for (name, want) in case["want"].as_object().unwrap() {
                assert_eq!(got.get(name).unwrap_or(&Value::Null), want, "{} {name}", case["name"]);
            }
        }
    }

    #[test]
    fn snappy() {
        // «абв» как есть и повтор с перекрытием
        assert_eq!(unpack(b"\x0a\x08abc\x0d\x03").unwrap(), b"abcabcabca");
        assert_eq!(unpack(b"\x0a\x08abc\x0d\x04"), None);
        assert_eq!(unpack(b""), None);
    }
}
