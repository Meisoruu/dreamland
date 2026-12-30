//! Вода: растекается на семь клеток, ищет ближайшую яму, падает, заливает полублоки и костры. Клетки ждут в очереди,
//! за шаг обрабатывается не больше [`rules::PER_TICK`].

use std::collections::VecDeque;

use dreamland_core::blocks::home::variant;
use dreamland_core::blocks::shapes::Blocks;
use dreamland_core::blocks::{
    AIR, CAMPFIRE, CAMPFIRE_LIT, CAMPFIRE_WET, Id, WATER, WATER_FALLING, WATER_FLOW, is_water, is_water_source, tables,
    water_level,
};
use dreamland_core::config::{HEIGHT, WORLD_LIMIT, water as rules};
use dreamland_core::hash::FastSet;

use super::{Cell, Ground, Land, News, SIDES, known};
use crate::store::WorldStore;

/// Дальше стольких клеток яму не ищет
const SLOPE: u32 = 4;

#[derive(Default)]
pub struct Water {
    queue: VecDeque<Cell>,
    queued: FastSet<Cell>,
    /// Накопленное время, мс
    accum: f64,
}

/// Полный полублок или залитый костёр: источник воды
pub fn is_container(id: Id) -> bool {
    id == CAMPFIRE_WET || tables().home[id as usize].as_ref().is_some_and(|h| h.wet > 0)
}

/// Вода это смывает
pub fn is_washable(id: Id) -> bool {
    let t = tables();
    id == AIR
        || is_water(id)
        || id == CAMPFIRE
        || id == CAMPFIRE_LIT
        || t.home[id as usize].as_ref().is_some_and(|h| h.torch)
        || t.farm[id as usize].as_ref().is_some_and(|f| f.plant)
}

fn source(id: Option<Id>) -> bool {
    id.is_some_and(|id| is_water_source(id) || is_container(id))
}
/// Такая клетка в новом чанке течёт или может потечь
fn stirs(id: Id) -> bool {
    id == WATER_FALLING || WATER_FLOW.contains(&id) || is_container(id)
}

/// Порядок осмотра соседних чанков
const SIDE_ORDER: [(i32, i32); 4] = [(-1, 0), (1, 0), (0, -1), (0, 1)];

fn wet(id: Option<Id>) -> bool {
    id.is_some_and(|id| is_water(id) || is_container(id))
}
/// Полублок: Some(верхний ли)
fn slab(id: Id) -> Option<bool> {
    tables().home[id as usize].as_ref().filter(|h| h.slab).map(|h| h.up)
}
/// Сколько прошла вода от источника
fn steps(id: Id) -> i32 {
    if source(Some(id)) || id == WATER_FALLING { 0 } else { water_level(id) }
}
fn flowing(level: i32) -> Id {
    WATER_FLOW[(level - 1).clamp(0, 6) as usize]
}

/// Течёт ли вода из клетки a в соседнюю b, down — в ту, что снизу: полублоки закрывают половину клетки
fn open_face(a: Id, b: Id, down: bool) -> bool {
    let (x, y) = (slab(a), slab(b));
    if down { x != Some(false) && y != Some(true) } else { x.is_none() || y.is_none() || x == y }
}

fn can_enter(a: Id, b: Option<Id>, down: bool) -> bool {
    b.is_some_and(|b| (is_washable(b) || slab(b).is_some()) && open_face(a, b, down))
}

/// Есть ли под клеткой яма для воды
fn hole(w: &WorldStore, (x, y, z): Cell, b: Id) -> bool {
    y > 1 && can_enter(b, known(w, (x, y - 1, z)), true)
}

/// Какой вода должна быть в клетке, где сейчас b
fn desired(w: &WorldStore, (x, y, z): Cell, b: Id) -> Id {
    let (mut count, mut best) = (0, 8);
    for (dx, dz) in SIDES {
        let Some(n) = known(w, (x + dx, y, z + dz)).filter(|&n| wet(Some(n)) && open_face(b, n, false)) else { continue };
        count += i32::from(source(Some(n)));
        best = best.min(steps(n) + 1);
    }
    // Два источника рядом и опора — здесь тоже источник
    if count >= 2
        && let Some(below) = known(w, (x, y - 1, z))
        && (source(Some(below)) || (tables().solid[below as usize] != 0 && slab(below).is_none()))
    {
        return WATER;
    }
    if known(w, (x, y + 1, z)).is_some_and(|above| wet(Some(above)) && open_face(above, b, true)) {
        return WATER_FALLING;
    }
    if best <= rules::MAX_LEVEL { flowing(best) } else { AIR }
}

/// Сколько клеток от (x, z) до ближайшей ямы; from — откуда течёт
fn distance(w: &WorldStore, (x, y, z): Cell, from: (i32, i32)) -> u32 {
    let mut todo = vec![(x, z, 0)];
    let mut seen = vec![from, (x, z)];
    let mut i = 0;
    while let Some(&(a, c, d)) = todo.get(i) {
        i += 1;
        let Some(b) = known(w, (a, y, c)) else { continue };
        if hole(w, (a, y, c), b) {
            return d;
        }
        if d == SLOPE {
            continue;
        }
        for (dx, dz) in SIDES {
            let to = (a + dx, c + dz);
            let n = known(w, (to.0, y, to.1));
            if seen.contains(&to) || source(n) || !can_enter(b, n, false) {
                continue;
            }
            seen.push(to);
            todo.push((to.0, to.1, d + 1));
        }
    }
    u32::MAX
}

impl Water {
    pub fn pending(&self) -> usize {
        self.queue.len()
    }

    fn enqueue(&mut self, w: &WorldStore, cell @ (x, y, z): Cell) {
        let inside = (1..HEIGHT as i32).contains(&y) && x.abs() <= WORLD_LIMIT && z.abs() <= WORLD_LIMIT;
        if inside && w.is_chunk_loaded(x >> 4, z >> 4) && self.queued.insert(cell) {
            self.queue.push_back(cell);
        }
    }

    fn around(&mut self, w: &WorldStore, (x, y, z): Cell) {
        self.enqueue(w, (x, y, z));
        self.enqueue(w, (x, y - 1, z));
        self.enqueue(w, (x, y + 1, z));
        for (dx, dz) in SIDES {
            self.enqueue(w, (x + dx, y, z + dz));
        }
    }

    /// Вода открытого чанка: потоки продолжают течь, а озёра рядом с краем ждут соседний чанк
    pub fn load(&mut self, w: &WorldStore, cx: i32, cz: i32) {
        let data = w.chunk_now(cx, cz);
        let near = SIDE_ORDER.map(|(dx, dz)| w.chunk_here(cx + dx, cz + dz));
        for (i, &id) in data.iter().enumerate() {
            let (lx, lz) = (i & 15, (i >> 4) & 15);
            let (x, y, z) = (cx * 16 + lx as i32, (i >> 8) as i32, cz * 16 + lz as i32);
            if id != AIR && stirs(id) {
                self.around(w, (x, y, z));
            }
            if (1..15).contains(&lx) && (1..15).contains(&lz) {
                continue;
            }
            // Клетка соседа за краем: сдвиг её номера в его чанке
            let edges = [(lx == 0, 15), (lx == 15, -15), (lz == 0, 15 << 4), (lz == 15, -(15 << 4))];
            for ((edge, step), (side, (dx, dz))) in edges.into_iter().zip(near.iter().zip(SIDE_ORDER)) {
                if edge && side.as_ref().is_some_and(|c| wet(Some(c[(i as i32 + step) as usize]))) {
                    self.enqueue(w, (x + dx, y, z + dz));
                }
            }
        }
    }

    pub fn change(&mut self, w: &WorldStore, at @ (x, y, z): Cell, before: Id, after: Id) {
        let near = |dx: i32, dy: i32, dz: i32| wet(known(w, (x + dx, y + dy, z + dz)));
        if wet(Some(before))
            || wet(Some(after))
            || near(0, 1, 0)
            || near(0, -1, 0)
            || SIDES.iter().any(|&(dx, dz)| near(dx, 0, dz))
        {
            self.around(w, at);
        }
    }
}

pub(super) fn tick(g: &mut impl Ground, dt: f64) {
    g.land_mut().water.accum += dt.max(0.0) * 1000.0;
    for _ in 0..rules::MAX_CATCHUP {
        let water = &mut g.land_mut().water;
        if water.accum < rules::TICK_MS {
            return;
        }
        water.accum -= rules::TICK_MS;
        flow(g);
    }
    let water = &mut g.land_mut().water;
    water.accum = water.accum.min(rules::TICK_MS);
}

/// Один шаг воды
fn flow(g: &mut impl Ground) {
    let Land { world, water, .. } = g.land_mut();
    let count = water.queue.len().min(rules::PER_TICK);
    let list: Vec<Cell> = water.queue.drain(..count).collect();
    let tasks: Vec<(Cell, bool)> = list.iter().map(|&c| (c, wet(known(world, c)))).collect();
    for cell in &list {
        water.queued.remove(cell);
    }
    let mut changes = Vec::new();
    for (cell, _) in tasks.into_iter().filter(|t| t.1) {
        flow_from(g, cell, &mut changes);
    }
    if !changes.is_empty() {
        g.tell(News::Blocks(changes));
    }
}

fn pour(g: &mut impl Ground, cell: Cell, id: Id, changes: &mut Vec<(Cell, Id)>) {
    if known(&g.land().world, cell).is_some_and(|old| old != id) && g.simulate(cell.0, cell.1, cell.2, id) {
        changes.push((cell, id));
        let Land { world, water, .. } = g.land_mut();
        water.around(world, cell);
    }
}

/// Налить воду id в соседнюю клетку: полублок и костёр наполняются, остальное смывается
fn spill(g: &mut impl Ground, cell: Cell, id: Id, changes: &mut Vec<(Cell, Id)>) {
    let Some(target) = known(&g.land().world, cell) else { return };
    let dry = tables().home[target as usize].as_ref().filter(|h| h.slab && h.wet == 0);
    if let Some(h) = dry {
        if let Some(full) = variant(h.item, h.d, u8::from(h.up) + 2) {
            pour(g, cell, full, changes);
        }
    } else if target == CAMPFIRE || target == CAMPFIRE_LIT {
        pour(g, cell, CAMPFIRE_WET, changes);
    } else if !source(Some(target)) && is_washable(target) {
        pour(g, cell, id, changes);
    }
}

fn flow_from(g: &mut impl Ground, at @ (x, y, z): Cell, changes: &mut Vec<(Cell, Id)>) {
    let is_wet = |id: &Id| wet(Some(*id));
    let Some(mut b) = known(&g.land().world, at).filter(is_wet) else { return };
    if !source(Some(b)) {
        let n = desired(&g.land().world, at, b);
        if n != b {
            pour(g, at, n, changes);
            let Some(now) = known(&g.land().world, at).filter(is_wet) else { return };
            b = now;
        }
    }
    let under = (x, y - 1, z);
    let below = known(&g.land().world, under);
    if let Some(below) = below.filter(|&i| y > 1 && can_enter(b, Some(i), true) && !is_wet(&i)) {
        // Сначала вниз; вбок — только если вокруг хотя бы три источника
        spill(g, under, desired(&g.land().world, under, below), changes);
        let sources = SIDES.iter().filter(|&&(dx, dz)| source(known(&g.land().world, (x + dx, y, z + dz)))).count();
        if sources < 3 {
            return;
        }
    } else if !source(Some(b)) && hole(&g.land().world, at, b) {
        return;
    }
    let level = steps(b) + 1;
    if level > rules::MAX_LEVEL {
        return;
    }
    // Вбок — туда, откуда ближе всего до ямы; если ям нет — во все стороны
    let mut choices = Vec::with_capacity(4);
    for (dx, dz) in SIDES {
        let to = (x + dx, y, z + dz);
        let n = known(&g.land().world, to);
        if !source(n) && can_enter(b, n, false) {
            choices.push((to, distance(&g.land().world, to, (x, z))));
        }
    }
    let best = choices.iter().map(|c| c.1).min();
    for (to, d) in choices {
        if Some(d) == best && !wet(known(&g.land().world, to)) {
            spill(g, to, flowing(level), changes);
        }
    }
}
