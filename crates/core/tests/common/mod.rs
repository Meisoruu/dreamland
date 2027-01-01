//! Чтение эталонов и простой мир из клеток.
#![allow(dead_code)]

use std::collections::HashMap;
use std::io::Read;

use dreamland_core::blocks::Id;
use dreamland_core::blocks::shapes::{Blocks, World};
use serde_json::Value;

pub fn read(file: &str) -> Vec<u8> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../golden").join(file);
    let raw = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    if !file.ends_with(".gz") {
        return raw;
    }
    let mut out = Vec::new();
    flate2::read::GzDecoder::new(&raw[..]).read_to_end(&mut out).unwrap();
    out
}

/// Кристаллы из игры убраны, а в записях прежней игры попадаются среди случайных вещей. Вместо них — то, чего в ней
/// не было, чтобы стопки не смешались
pub const SWAPPED: [(&str, &str); 2] = [("crystal", "oak_sapling"), ("amethyst", "birch_sapling")];

pub fn json(file: &str) -> Value {
    let mut text = String::from_utf8(read(file)).unwrap();
    for (was, now) in SWAPPED {
        text = text.replace(was, now);
    }
    serde_json::from_str(&text).unwrap()
}

/// Числа f64 подряд
pub struct Numbers {
    list: Vec<f64>,
    pub at: usize,
}

impl Numbers {
    pub fn load(file: &str) -> Self {
        let list = read(file).as_chunks::<8>().0.iter().map(|&b| f64::from_le_bytes(b)).collect();
        Self { list, at: 0 }
    }

    pub fn next(&mut self) -> f64 {
        self.at += 1;
        self.list[self.at - 1]
    }

    pub fn take<const N: usize>(&mut self) -> [f64; N] {
        std::array::from_fn(|_| self.next())
    }

    /// Следующее число — точно такое
    pub fn same(&mut self, v: f64, what: &str) {
        let want = self.next();
        assert!(v == want, "{what}: {v}, а было {want} (число {})", self.at - 1);
    }

    pub fn close(&mut self, v: f64, eps: f64, what: &str) {
        let want = self.next();
        assert!((v - want).abs() <= eps, "{what}: {v}, а было {want} (число {})", self.at - 1);
    }

    pub fn done(&self) {
        assert_eq!(self.at, self.list.len(), "эталон прочитан не до конца");
    }
}

/// Мир из клеток; дальше края — чанки не загружены
#[derive(Default)]
pub struct Cells {
    pub map: HashMap<(i32, i32, i32), Id>,
    pub edge: Option<i32>,
}

impl Blocks for Cells {
    fn get(&self, x: i32, y: i32, z: i32) -> Id {
        self.map.get(&(x, y, z)).copied().unwrap_or(0)
    }

    fn loaded(&self, x: i32, y: i32, z: i32) -> Option<Id> {
        self.edge.is_none_or(|e| x.abs() <= e && z.abs() <= e).then(|| self.get(x, y, z))
    }
}

impl World for Cells {
    fn set(&mut self, x: i32, y: i32, z: i32, id: Id) -> bool {
        self.map.insert((x, y, z), id);
        true
    }

    fn set_many(&mut self, list: &[(i32, i32, i32, Id)]) -> bool {
        for &(x, y, z, id) in list {
            self.set(x, y, z, id);
        }
        true
    }

    fn changed(&self, x: i32, y: i32, z: i32) -> bool {
        self.map.contains_key(&(x, y, z))
    }
}

/// Одинаковы по значению: 30 и 30.0 — одно и то же, нет поля и null — тоже
pub fn alike(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(a), Value::Number(b)) => a.as_f64() == b.as_f64(),
        (Value::Array(a), Value::Array(b)) => a.len() == b.len() && a.iter().zip(b).all(|(a, b)| alike(a, b)),
        (Value::Object(a), Value::Object(b)) => {
            let covers = |a: &serde_json::Map<String, Value>, b: &serde_json::Map<String, Value>| {
                a.iter().all(|(k, v)| alike(v, b.get(k).unwrap_or(&Value::Null)))
            };
            covers(a, b) && covers(b, a)
        }
        _ => a == b,
    }
}
