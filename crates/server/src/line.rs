//! Словарь, который помнит, кто за кем добавлен: очереди мира обходятся по порядку, а искать в них надо по клетке.

use std::collections::BTreeMap;
use std::hash::Hash;

use dreamland_core::hash::FastMap;

/// Клетка мира
pub type Cell = (i32, i32, i32);

pub struct Line<K, V> {
    places: FastMap<K, u64>,
    list: BTreeMap<u64, (K, V)>,
    next: u64,
}

impl<K, V> Default for Line<K, V> {
    fn default() -> Self {
        Self { places: FastMap::default(), list: BTreeMap::new(), next: 0 }
    }
}

impl<K: Hash + Eq + Copy, V> Line<K, V> {
    pub fn len(&self) -> usize {
        self.list.len()
    }
    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }
    pub fn contains(&self, key: K) -> bool {
        self.places.contains_key(&key)
    }
    /// Уже стоящий в очереди остаётся на своём месте
    pub fn insert(&mut self, key: K, value: V) {
        let next = &mut self.next;
        let place = *self.places.entry(key).or_insert_with(|| {
            *next += 1;
            *next
        });
        self.list.insert(place, (key, value));
    }
    pub fn remove(&mut self, key: K) -> Option<V> {
        let place = self.places.remove(&key)?;
        self.list.remove(&place).map(|e| e.1)
    }
    pub fn iter(&self) -> impl Iterator<Item = (K, &V)> {
        self.list.values().map(|(k, v)| (*k, v))
    }
    /// Вынуть по порядку подходящих, не больше max
    pub fn take(&mut self, max: usize, ready: impl Fn(&V) -> bool) -> Vec<(K, V)> {
        let places: Vec<u64> = self.list.iter().filter(|(_, (_, v))| ready(v)).map(|e| *e.0).take(max).collect();
        let mut out = Vec::with_capacity(places.len());
        for p in places {
            if let Some((k, v)) = self.list.remove(&p) {
                self.places.remove(&k);
                out.push((k, v));
            }
        }
        out
    }
}
