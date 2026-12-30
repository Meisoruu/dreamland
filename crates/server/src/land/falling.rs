//! Блоки без опоры: песок и гравий падают (в воде тонут), кактус ломается по цепочке вверх, корешки отваливаются.
//! Кактус на песке растёт до трёх блоков. Проверки идут очередью, не больше [`BUDGET`] за шаг.

use std::collections::VecDeque;

use dreamland_core::blocks::roots::{held, is_roots};
use dreamland_core::blocks::{AIR, CACTUS, Id, falls, tables};
use dreamland_core::config::HEIGHT;
use dreamland_core::hash::FastSet;

use super::{Cell, Ground, News};
use crate::line::Line;

const BUDGET: usize = 64;
/// Через сколько мс вырастет кактус: от и до
const GROW: (f64, f64) = (40_000.0, 120_000.0);
const MAX_CACTUS: i32 = 3;
/// Не больше стольких кактусов растёт за шаг
const GROW_BUDGET: usize = 16;
const AROUND: [Cell; 5] = [(0, -1, 0), (1, 0, 0), (-1, 0, 0), (0, 0, 1), (0, 0, -1)];

#[derive(Default)]
pub struct Falling {
    queue: VecDeque<Cell>,
    queued: FastSet<Cell>,
    /// Верхушка кактуса → когда вырасти
    growth: Line<Cell, f64>,
    /// Чанки, где кактусы уже искали
    scanned: FastSet<(i32, i32)>,
}

impl Falling {
    fn enqueue(&mut self, cell: Cell) {
        if (1..HEIGHT as i32).contains(&cell.1) && self.queued.insert(cell) {
            self.queue.push_back(cell);
        }
    }
}

fn liquid(id: Id) -> bool {
    tables().liquid[id as usize] != 0
}

/// Блок изменился: проверить его, соседа сверху и корешки вокруг
pub fn notify(g: &mut impl Ground, x: i32, y: i32, z: i32) {
    let falling = &mut g.land_mut().falling;
    falling.enqueue((x, y, z));
    falling.enqueue((x, y + 1, z));
    for (dx, dy, dz) in AROUND {
        let near = (x + dx, y + dy, z + dz);
        if near.1 > 0 && is_roots(g.get(near.0, near.1, near.2)) {
            g.land_mut().falling.enqueue(near);
        }
    }
}

pub(super) fn tick(g: &mut impl Ground, now: f64) {
    for _ in 0..BUDGET {
        let falling = &mut g.land_mut().falling;
        let Some(cell) = falling.queue.pop_front() else { break };
        falling.queued.remove(&cell);
        check(g, cell, now);
    }
    for ((x, y, z), _) in g.land_mut().falling.growth.take(GROW_BUDGET, |&due| due <= now) {
        let h = cactus_height(g, x, y, z);
        let free = g.get(x, y, z) == CACTUS && g.get(x, y + 1, z) == AIR;
        if free && (1..MAX_CACTUS).contains(&h) && g.set(x, y + 1, z, CACTUS) {
            g.tell(News::Block((x, y + 1, z), CACTUS));
            watch_top(g, x, y + 1, z, now);
        }
    }
}

/// Блок сломался сам
fn crumble(g: &mut impl Ground, (x, y, z): Cell, id: Id) -> bool {
    if !g.set(x, y, z, AIR) {
        return false;
    }
    g.tell(News::Block((x, y, z), AIR));
    g.tell(News::Broken((x, y, z), id));
    true
}

fn check(g: &mut impl Ground, (x, y, z): Cell, now: f64) {
    let (id, below) = (g.get(x, y, z), g.get(x, y - 1, z));
    let empty = |id: Id| id == AIR || liquid(id);
    if falls(id) && empty(below) {
        let mut to = y - 1;
        while to > 0 && empty(g.get(x, to - 1, z)) {
            to -= 1;
        }
        // Падающий блок проходит сквозь воду: сверху она затечёт на его место
        let above = g.get(x, y + 1, z);
        let left = if liquid(above) { above } else { AIR };
        // Обе клетки или ни одной: иначе блок пропал бы или удвоился
        if g.set_many(&[(x, y, z, left), (x, to, z, id)]) {
            g.tell(News::Fall { from: (x, y, z), to, id, left });
            notify(g, x, y, z);
        }
    } else if is_roots(id) {
        if !held(id, |x, y, z| g.get(x, y, z), x, y, z) && crumble(g, (x, y, z), id) {
            notify(g, x, y, z);
        }
    } else if id == CACTUS {
        if tables().sand_kind[below as usize] != 0 || below == CACTUS {
            watch_top(g, x, y, z, now);
        } else if crumble(g, (x, y, z), CACTUS) {
            g.land_mut().falling.enqueue((x, y + 1, z));
        }
    }
}

/// Высота кактуса, если это его верхушка и стоит он на песке; иначе 0
fn cactus_height(g: &impl Ground, x: i32, y: i32, z: i32) -> i32 {
    let h = (0..=y).take_while(|h| g.get(x, y - h, z) == CACTUS).count() as i32;
    if tables().sand_kind[g.get(x, y - h, z) as usize] != 0 { h } else { 0 }
}

fn watch_top(g: &mut impl Ground, x: i32, y: i32, z: i32, now: f64) {
    if g.get(x, y + 1, z) != AIR {
        return;
    }
    let h = cactus_height(g, x, y, z);
    if (1..MAX_CACTUS).contains(&h) && y + 1 < HEIGHT as i32 && !g.land().falling.growth.contains((x, y, z)) {
        let due = now + GROW.0 + g.random().next() * (GROW.1 - GROW.0);
        g.land_mut().falling.growth.insert((x, y, z), due);
    }
}

/// Найти кактусы созданного чанка: для чанков рядом с игроками
pub fn scan(g: &mut impl Ground, cx: i32, cz: i32, now: f64) {
    let scanned = &mut g.land_mut().falling.scanned;
    if scanned.contains(&(cx, cz)) {
        return;
    }
    if scanned.len() > 20_000 {
        scanned.clear();
    }
    scanned.insert((cx, cz));
    let chunk = g.land().world.chunk(cx, cz);
    for i in (0..chunk.data.len() as i32).filter(|&i| chunk.data[i as usize] == CACTUS) {
        watch_top(g, cx * 16 + (i & 15), i >> 8, cz * 16 + ((i >> 4) & 15), now);
    }
}
