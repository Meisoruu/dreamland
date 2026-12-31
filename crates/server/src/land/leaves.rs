//! Опадающая листва: срубили дерево — листья, рядом с которыми больше нет ни одного бревна, по одному осыпаются.
//! Лист держится, пока в [`REACH`] клетках от него есть бревно, поэтому соседние деревья целы, даже если кроны
//! срослись. Листья, поставленные игроком, не опадают.

use dreamland_core::blocks::{AIR, tables};
use dreamland_core::config::HEIGHT;

use super::{Cell, Ground, News, notify};
use crate::line::Line;

const REACH: i32 = 3;
/// Через сколько секунд падает лист: от и до
const FALL: (f64, f64) = (0.4, 5.0);
/// Между порциями: чанк перестраивается один раз на порцию
const EVERY: f64 = 0.2;

#[derive(Default)]
pub struct Leaves {
    time: f64,
    next: f64,
    /// Лист → когда упадёт
    due: Line<Cell, f64>,
}

fn cube((x, y, z): Cell, r: i32) -> impl Iterator<Item = Cell> {
    (y - r..=y + r).flat_map(move |y| (z - r..=z + r).flat_map(move |z| (x - r..=x + r).map(move |x| (x, y, z))))
}

fn is_log(g: &impl Ground, (x, y, z): Cell) -> bool {
    tables().log_kind[g.get(x, y, z) as usize] != 0
}

/// Свой лист дерева, дикого или выросшего из саженца, а не поставленный игроком
fn is_wild_leaf(g: &impl Ground, (x, y, z): Cell) -> bool {
    tables().leaf_kind[g.get(x, y, z) as usize] != 0 && (!g.changed(x, y, z) || g.land().grown.has((x, y, z)))
}

/// Бревно исчезло: листья, которые держались только на нём, скоро упадут
pub fn felled(g: &mut impl Ground, at: Cell) {
    // Все брёвна, до которых дотягивается хоть один лист рядом
    let logs: Vec<Cell> = cube(at, REACH * 2).filter(|&c| is_log(g, c)).collect();
    for leaf @ (x, y, z) in cube(at, REACH).filter(|c| (1..HEIGHT as i32).contains(&c.1)) {
        if g.land().leaves.due.contains(leaf) || !is_wild_leaf(g, leaf) {
            continue;
        }
        let near = |a: i32, b: i32| (a - b).abs() <= REACH;
        if logs.iter().any(|&(a, b, c)| near(a, x) && near(b, y) && near(c, z)) {
            continue;
        }
        let wait = FALL.0 + g.random().next() * (FALL.1 - FALL.0);
        let leaves = &mut g.land_mut().leaves;
        leaves.due.insert(leaf, leaves.time + wait);
    }
}

pub(super) fn tick(g: &mut impl Ground, dt: f64) {
    let leaves = &mut g.land_mut().leaves;
    leaves.time += dt;
    let now = leaves.time;
    if !leaves.due.is_empty() && now >= leaves.next {
        leaves.next = now + EVERY;
        shed(g, now);
    }
}

/// Мир закрывается: что ещё не упало, падает сразу — иначе висело бы в воздухе после загрузки
pub fn finish(g: &mut impl Ground) {
    shed(g, f64::INFINITY);
}

fn shed(g: &mut impl Ground, now: f64) {
    let mut fallen = Vec::new();
    for (at @ (x, y, z), _) in g.land_mut().leaves.due.take(usize::MAX, |&due| due <= now) {
        let leaf = g.get(x, y, z);
        // Могли поставить бревно обратно; предел изменений мира — лист остаётся
        if is_wild_leaf(g, at) && !cube(at, REACH).any(|c| is_log(g, c)) && g.set(x, y, z, AIR) {
            fallen.push((at, leaf));
        }
    }
    if fallen.is_empty() {
        return;
    }
    g.tell(News::Blocks(fallen.iter().map(|f| (f.0, AIR)).collect()));
    for ((x, y, z), leaf) in fallen {
        notify(g, x, y, z);
        g.tell(News::Broken((x, y, z), leaf));
    }
}
