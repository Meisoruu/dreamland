//! Грубая карта построек в полосе облаков: сколько твёрдых блоков в каждой клетке. По ней игроки раздвигают облака
//! вокруг построек — сами они далёких чанков не знают. Строится по чанкам при первом обращении и нигде не хранится.

use dreamland_core::blocks::shapes::Blocks;
use dreamland_core::blocks::{Id, tables};
use dreamland_core::config::CHUNK;
use dreamland_core::hash::{FastMap, FastSet};
use dreamland_core::sky::clouds::{OBST_CELL, OBST_Y};
use indexmap::IndexSet;

/// Клеток по стороне чанка
const PER: i32 = CHUNK as i32 / OBST_CELL;

pub struct Obstacles {
    /// На сколько поднят мир
    offset: i32,
    /// Только ненулевые
    cells: FastMap<(i32, i32), i32>,
    ready: FastSet<(i32, i32)>,
    dirty: IndexSet<(i32, i32)>,
}

fn solid(id: Id) -> i32 {
    i32::from(tables().solid[id as usize])
}

impl Obstacles {
    pub fn new(offset: i32) -> Self {
        Self { offset, cells: FastMap::default(), ready: FastSet::default(), dirty: IndexSet::new() }
    }

    fn count(&self, w: &(impl Blocks + ?Sized), ox: i32, oz: i32) -> i32 {
        let mut n = 0;
        for y in OBST_Y.0..=OBST_Y.1 {
            for z in oz * OBST_CELL..(oz + 1) * OBST_CELL {
                for x in ox * OBST_CELL..(ox + 1) * OBST_CELL {
                    n += solid(w.get(x, y + self.offset, z));
                }
            }
        }
        n
    }

    fn cells_of(cx: i32, cz: i32) -> impl Iterator<Item = (i32, i32)> {
        (0..PER * PER).map(move |k| (cx * PER + k / PER, cz * PER + k % PER))
    }

    fn ensure(&mut self, w: &(impl Blocks + ?Sized), cx: i32, cz: i32) {
        if !self.ready.insert((cx, cz)) {
            return;
        }
        for (ox, oz) in Self::cells_of(cx, cz) {
            let n = self.count(w, ox, oz);
            if n != 0 {
                self.cells.insert((ox, oz), n);
            }
        }
    }

    /// Клетки чанка для игрока: место и число, без пустых
    pub fn chunk(&mut self, w: &(impl Blocks + ?Sized), cx: i32, cz: i32) -> Vec<[i32; 3]> {
        self.ensure(w, cx, cz);
        Self::cells_of(cx, cz).filter_map(|(x, z)| self.cells.get(&(x, z)).map(|&n| [x, z, n])).collect()
    }

    pub fn get(&mut self, w: &(impl Blocks + ?Sized), ox: i32, oz: i32) -> i32 {
        self.ensure(w, ox.div_euclid(PER), oz.div_euclid(PER));
        self.cells.get(&(ox, oz)).copied().unwrap_or(0)
    }

    /// Блок изменился. Чанк ещё не считали — посчитаем потом, уже с изменением
    pub fn change(&mut self, x: i32, y: i32, z: i32, before: Id, after: Id) {
        let delta = solid(after) - solid(before);
        if !(OBST_Y.0..=OBST_Y.1).contains(&(y - self.offset)) || delta == 0 {
            return;
        }
        let cell = (x.div_euclid(OBST_CELL), z.div_euclid(OBST_CELL));
        if !self.ready.contains(&(cell.0.div_euclid(PER), cell.1.div_euclid(PER))) {
            return;
        }
        let n = (self.cells.get(&cell).copied().unwrap_or(0) + delta).max(0);
        if n != 0 {
            self.cells.insert(cell, n);
        } else {
            self.cells.remove(&cell);
        }
        self.dirty.insert(cell);
    }

    /// Изменившиеся с прошлого раза; 0 — препятствия больше нет
    pub fn take_dirty(&mut self) -> Vec<[i32; 3]> {
        let number = |c: &(i32, i32)| self.cells.get(c).copied().unwrap_or(0);
        let out = self.dirty.iter().map(|c| [c.0, c.1, number(c)]).collect();
        self.dirty.clear();
        out
    }
}
