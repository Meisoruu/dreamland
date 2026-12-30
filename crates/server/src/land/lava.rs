//! Лава: течёт медленно и недалеко, с водой каменеет, поджигает дерево и шерсть рядом с собой.

use dreamland_core::blocks::roots::ROOTS;
use dreamland_core::blocks::{
    AIR, BEDROCK, COBBLESTONE, Id, LAVA, LAVA_FALLING, LAVA_FLOW, OBSIDIAN, PLANKS, RAIL, RAIL_X, STONE, WEB, WOOL, is_lava,
    is_water, lava_amount, tables,
};
use dreamland_core::config::{HEIGHT, WORLD_LIMIT};

use super::{Cell, Ground, Land, News, SIDES, known, notify};
use crate::line::Line;
use crate::store::WorldStore;

/// Через сколько секунд лава делает следующий шаг
const STEP: f64 = 1.5;
/// Сколько клеток за один шаг мира
const PER_TICK: usize = 48;
/// Дерево рядом с лавой сгорает через столько секунд; горит не больше стольких клеток сразу
const BURN: f64 = 5.2;
const MAX_EMBERS: usize = 128;
/// Дальше стольких клеток яму не ищет
const SLOPE: u32 = 2;
/// Вниз, вбок, вверх
const DIRS: [(i32, i32, i32); 6] = [(0, -1, 0), (1, 0, 0), (-1, 0, 0), (0, 0, 1), (0, 0, -1), (0, 1, 0)];

#[derive(Default)]
pub struct Lava {
    /// Клетка → когда ей делать шаг
    queue: Line<Cell, f64>,
    /// Что горит → от какой лавы и когда сгорит
    embers: Line<Cell, (Cell, f64)>,
    time: f64,
}

fn beside((x, y, z): Cell, (dx, dy, dz): (i32, i32, i32)) -> Cell {
    (x + dx, y + dy, z + dz)
}

fn get(w: &WorldStore, cell @ (x, y, z): Cell) -> Option<Id> {
    if y < 1 {
        return Some(BEDROCK);
    }
    if y < HEIGHT as i32 && (x.abs() > WORLD_LIMIT || z.abs() > WORLD_LIMIT) {
        return None;
    }
    known(w, cell)
}
fn lava(id: Option<Id>) -> bool {
    id.is_some_and(is_lava)
}
fn water(id: Option<Id>) -> bool {
    id.is_some_and(is_water)
}
fn amount(id: Option<Id>) -> i32 {
    id.map_or(0, lava_amount)
}
fn burns(id: Option<Id>) -> bool {
    let t = tables();
    id.is_some_and(|id| id == PLANKS || id == WOOL || t.log_kind[id as usize] == 1 || t.leaf_kind[id as usize] == 1)
}
/// Лава это сжигает и занимает место
fn replaceable(id: Option<Id>) -> bool {
    let t = tables();
    id.is_some_and(|id| {
        id == AIR
            || t.farm[id as usize].as_ref().is_some_and(|f| f.plant)
            || t.home[id as usize].as_ref().is_some_and(|h| h.torch)
            || ROOTS.contains(&id)
            || [RAIL, RAIL_X, WEB].contains(&id)
    })
}

fn hole(w: &WorldStore, (x, y, z): Cell) -> bool {
    let below = get(w, (x, y - 1, z));
    y > 1 && (lava(below) || water(below) || replaceable(below))
}

/// Сверху или сбоку вода: лава каменеет. Вода снизу не считается — в неё лава падает
fn touches_water(w: &WorldStore, cell: Cell) -> bool {
    DIRS[1..].iter().any(|&d| water(get(w, beside(cell, d))))
}

/// Какой лава должна быть в клетке
fn desired(w: &WorldStore, (x, y, z): Cell) -> Id {
    if lava(get(w, (x, y + 1, z))) {
        return LAVA_FALLING;
    }
    match SIDES.iter().map(|&(dx, dz)| amount(get(w, (x + dx, y, z + dz)))).max().unwrap_or(0) - 2 {
        n if n <= 0 => AIR,
        n => LAVA_FLOW[((6 - n) / 2).clamp(0, 2) as usize],
    }
}

fn distance(w: &WorldStore, (x, y, z): Cell, from: (i32, i32)) -> u32 {
    let mut todo = vec![(x, z, 0)];
    let mut seen = vec![from, (x, z)];
    let mut i = 0;
    while let Some(&(a, c, d)) = todo.get(i) {
        i += 1;
        if hole(w, (a, y, c)) {
            return d;
        }
        if d == SLOPE {
            continue;
        }
        for (dx, dz) in SIDES {
            let to = (a + dx, c + dz);
            let id = get(w, (to.0, y, to.1));
            if seen.contains(&to) || id == Some(LAVA) || !(lava(id) || water(id) || replaceable(id)) {
                continue;
            }
            seen.push(to);
            todo.push((to.0, to.1, d + 1));
        }
    }
    u32::MAX
}

impl Lava {
    pub fn pending(&self) -> usize {
        self.queue.len()
    }

    fn add(&mut self, w: &WorldStore, cell @ (_, y, _): Cell) {
        if (1..HEIGHT as i32).contains(&y) && lava(get(w, cell)) && !self.queue.contains(cell) {
            self.queue.insert(cell, self.time + STEP);
        }
    }

    pub fn change(&mut self, w: &WorldStore, at: Cell, after: Id) {
        if is_lava(after) {
            self.add(w, at);
        } else {
            self.queue.remove(at);
        }
        for d in DIRS {
            self.add(w, beside(at, d));
        }
        // Каменеет сразу, не дожидаясь своего шага
        for cell in std::iter::once(at).chain(DIRS.map(|d| beside(at, d))) {
            if lava(get(w, cell)) && touches_water(w, cell) {
                self.queue.insert(cell, self.time);
            }
        }
        if !is_lava(after) && !burns(Some(after)) {
            return;
        }
        for d in DIRS {
            let (wood, from) = if is_lava(after) { (beside(at, d), at) } else { (at, beside(at, d)) };
            if self.embers.len() < MAX_EMBERS && !self.embers.contains(wood) && lava(get(w, from)) && burns(get(w, wood)) {
                self.embers.insert(wood, (from, self.time + BURN));
            }
        }
    }

    /// Лава открытого чанка и по его краям течёт дальше
    pub fn load(&mut self, w: &WorldStore, cx: i32, cz: i32) {
        let near = [-1, 0, 1].map(|dx| [-1, 0, 1].map(|dz| w.chunk_here(cx + dx, cz + dz)));
        let far = |v: i32| v.abs() > WORLD_LIMIT;
        for y in 1..HEIGHT as i32 {
            for dx in -1..=16 {
                for dz in -1..=16 {
                    let Some(chunk) = &near[((dx >> 4) + 1) as usize][((dz >> 4) + 1) as usize] else { continue };
                    let id = chunk[(y << 8 | (dz & 15) << 4 | dx & 15) as usize];
                    let (x, z) = (cx * 16 + dx, cz * 16 + dz);
                    if is_lava(id) && !far(x) && !far(z) {
                        self.change(w, (x, y, z), id);
                    }
                }
            }
        }
    }
}

fn melt(g: &mut impl Ground, cell @ (x, y, z): Cell, id: Id) -> bool {
    if y < 1 || get(&g.land().world, cell).is_none_or(|old| old == id) || !g.simulate(x, y, z, id) {
        return false;
    }
    g.tell(News::Block(cell, id));
    notify(g, x, y, z);
    // Проверка соседей могла открыть чанк за краем: лава в нём тоже просыпается
    let Land { world, lava, .. } = g.land_mut();
    lava.change(world, cell, id);
    true
}

pub(super) fn tick(g: &mut impl Ground, dt: f64) {
    let fire = &mut g.land_mut().lava;
    fire.time += dt.max(0.0);
    let now = fire.time;
    for (wood, (from, _)) in fire.embers.take(usize::MAX, |e| e.1 <= now) {
        if lava(get(&g.land().world, from)) && burns(get(&g.land().world, wood)) {
            melt(g, wood, AIR);
        }
    }
    for (cell, _) in g.land_mut().lava.queue.take(PER_TICK, |&due| due <= now + 1e-9) {
        creep(g, cell);
    }
}

/// Шаг одной клетки лавы
fn creep(g: &mut impl Ground, at @ (x, y, z): Cell) {
    let Some(mut id) = get(&g.land().world, at).filter(|&id| is_lava(id)) else { return };
    if touches_water(&g.land().world, at) {
        melt(g, at, if id == LAVA { OBSIDIAN } else { COBBLESTONE });
        return;
    }
    if id != LAVA {
        let want = desired(&g.land().world, at);
        // Соседний чанк не открыт: вдруг лава течёт оттуда
        let unknown = DIRS[1..].iter().any(|&d| get(&g.land().world, beside(at, d)).is_none());
        if unknown && lava_amount(want) < lava_amount(id) {
            return;
        }
        if want != id {
            // Прибывает лава чаще всего медленнее, чем убывает
            let slow =
                id != LAVA_FALLING && want != LAVA_FALLING && lava_amount(want) > lava_amount(id) && g.random().next() >= 0.25;
            if !melt(g, at, want) {
                return;
            }
            id = want;
            if is_lava(id) {
                let lava = &mut g.land_mut().lava;
                lava.queue.insert(at, lava.time + STEP * if slow { 4.0 } else { 1.0 });
            }
        }
        if !is_lava(id) {
            return;
        }
    }
    let below = get(&g.land().world, (x, y - 1, z));
    if y > 1 && (replaceable(below) || water(below)) {
        melt(g, (x, y - 1, z), if water(below) { STONE } else { LAVA_FALLING });
        let full = |&&(dx, dz): &&(i32, i32)| get(&g.land().world, (x + dx, y, z + dz)) == Some(LAVA);
        if SIDES.iter().filter(full).count() < 3 {
            return;
        }
    } else if id != LAVA && hole(&g.land().world, at) {
        return;
    }
    if lava_amount(id) <= 2 {
        return;
    }
    let mut choices = Vec::with_capacity(4);
    for (dx, dz) in SIDES {
        let to = (x + dx, y, z + dz);
        let target = get(&g.land().world, to);
        // Уже текущая лава участвует в выборе склона, но новой её не заменить
        if target != Some(LAVA) && (replaceable(target) || lava(target) || water(target)) {
            choices.push((to, distance(&g.land().world, to, (x, z)), desired(&g.land().world, to)));
        }
    }
    let best = choices.iter().map(|c| c.1).min();
    for (to, d, next) in choices {
        if Some(d) == best && is_lava(next) && replaceable(get(&g.land().world, to)) {
            melt(g, to, next);
        }
    }
}
