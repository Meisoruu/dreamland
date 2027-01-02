//! Живой дёрн: земля рядом с ним зарастает, а накрытый блоком он сам становится землёй.
//!
//! Меняется только то, чего касались игроки: клетка, которую меняли, или та, над которой меняли. Голая земля,
//! созданная вместе с миром, остаётся как была. Поэтому очередь не сохраняется: её восстанавливают изменения чанка.

use dreamland_core::blocks::shapes::{Blocks, World};
use dreamland_core::blocks::{DIRT, GRASS, Id, SPRING_WATER, WATER, WATER_FALLING, is_lava, tables};
use dreamland_core::config::HEIGHT;
use dreamland_core::math::Mulberry32;

use super::{Cell, Ground, News, known};
use crate::line::Line;
use crate::store::WorldStore;

/// Через сколько секунд накрытый дёрн становится землёй: от и до
const FADE: (f64, f64) = (30.0, 60.0);
/// Через сколько секунд зарастает земля рядом с дёрном
const GROW: (f64, f64) = (30.0, 90.0);
/// Между порциями и сколько клеток в порции: чанк перестраивается один раз на порцию
const EVERY: f64 = 0.5;
const PORTION: usize = 256;
/// Насколько выше и ниже себя земля находит дёрн
const ABOVE: i32 = 3;
const BELOW: i32 = 1;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Fate {
    Fade,
    Grow,
}

pub struct Turf {
    time: f64,
    next: f64,
    /// Своя случайность: общая остаётся такой же, как в прежней игре
    random: Mulberry32,
    /// Клетка → что с ней станет и когда
    due: Line<Cell, (Fate, f64)>,
}

impl Default for Turf {
    fn default() -> Self {
        Self { time: 0.0, next: 0.0, random: Mulberry32::new(7), due: Line::default() }
    }
}

fn is_turf(id: Id) -> bool {
    static KINDS: std::sync::OnceLock<Vec<Id>> = std::sync::OnceLock::new();
    let kinds = KINDS.get_or_init(|| {
        let more = ["snowy_grass", "podzol", "dry_grass", "bog_grass"].map(|name| tables().id(name).expect("такой блок есть"));
        [vec![GRASS], more.to_vec()].concat()
    });
    kinds.contains(&id)
}

/// Под таким блоком трава не живёт: полный блок, полублок или ступени на земле, грядка, глубокая вода, лава
fn covers(id: Id) -> bool {
    let (t, i) = (tables(), id as usize);
    t.opaque[i] != 0
        || matches!(id, WATER | SPRING_WATER | WATER_FALLING)
        || is_lava(id)
        || t.home[i].as_ref().is_some_and(|h| (h.slab || h.stairs) && !h.up)
        || t.farm[i].as_ref().is_some_and(|f| f.soil)
}

/// Дёрн, от которого может зарасти эта земля
fn sources(w: &WorldStore, (x, y, z): Cell) -> Vec<Id> {
    let mut out = Vec::new();
    for dy in -BELOW..=ABOVE {
        for (dx, dz) in (-1..=1).flat_map(|dx| (-1..=1).map(move |dz| (dx, dz))).filter(|&d| d != (0, 0)) {
            let at = (x + dx, y + dy, z + dz);
            if let Some(id) = known(w, at).filter(|&id| is_turf(id))
                && known(w, (at.0, at.1 + 1, at.2)).is_some_and(|up| !covers(up))
            {
                out.push(id);
            }
        }
    }
    out
}

/// Что должно случиться с клеткой, если всё останется как есть
fn fate(w: &WorldStore, at @ (x, y, z): Cell) -> Option<Fate> {
    if !(1..HEIGHT as i32).contains(&y) {
        return None;
    }
    let id = known(w, at)?;
    if id != DIRT && !is_turf(id) || !(w.changed(x, y, z) || w.changed(x, y + 1, z)) {
        return None;
    }
    let covered = covers(known(w, (x, y + 1, z))?);
    match (id == DIRT, covered) {
        (false, true) => Some(Fate::Fade),
        (true, false) if !sources(w, at).is_empty() => Some(Fate::Grow),
        _ => None,
    }
}

impl Turf {
    /// Поставить в очередь, убрать из неё или оставить ждать дальше
    fn look(&mut self, w: &WorldStore, at: Cell) {
        let was = self.due.remove(at);
        let Some(fate) = fate(w, at) else { return };
        let due = was.filter(|w| w.0 == fate).unwrap_or_else(|| {
            let (from, to) = if fate == Fate::Fade { FADE } else { GROW };
            (fate, self.time + from + self.random.next() * (to - from))
        });
        self.due.insert(at, due);
    }

    pub fn change(&mut self, w: &WorldStore, (x, y, z): Cell, was: Id, id: Id) {
        self.look(w, (x, y, z));
        self.look(w, (x, y - 1, z));
        // Появился, пропал, накрыт или открыт дёрн — земля вокруг начинает или перестаёт зарастать
        let below = covers(was) != covers(id) && known(w, (x, y - 1, z)).is_some_and(is_turf);
        for (turf, y) in [(is_turf(was) != is_turf(id), y), (below, y - 1)] {
            if !turf {
                continue;
            }
            for dy in -ABOVE..=BELOW {
                for (dx, dz) in (-1..=1).flat_map(|dx| (-1..=1).map(move |dz| (dx, dz))).filter(|&d| d != (0, 0)) {
                    let at = (x + dx, y + dy, z + dz);
                    if known(w, at) == Some(DIRT) {
                        self.look(w, at);
                    }
                }
            }
        }
    }

    /// Чанк показали игроку: всё, что в нём и у его края меняли, снова ждёт своего срока
    pub fn load(&mut self, w: &WorldStore, cx: i32, cz: i32) {
        for (dx, dz) in (-1..=1).flat_map(|dx| (-1..=1).map(move |dz| (dx, dz))) {
            let (cx, cz) = (cx + dx, cz + dz);
            if !w.is_chunk_loaded(cx, cz) {
                continue;
            }
            let edge = |d: i32, l: i32| d == 0 || l == if d > 0 { 0 } else { 15 };
            for i in w.changed_cells(cx, cz) {
                let i = i32::from(i);
                let (lx, lz) = (i & 15, i >> 4 & 15);
                if edge(dx, lx) && edge(dz, lz) {
                    let (x, y, z) = (cx * 16 + lx, i >> 8, cz * 16 + lz);
                    self.look(w, (x, y, z));
                    self.look(w, (x, y - 1, z));
                }
            }
        }
    }

    fn ready(&mut self, dt: f64) -> Vec<(Cell, (Fate, f64))> {
        self.time += dt;
        let now = self.time;
        if self.due.is_empty() || now < self.next {
            return Vec::new();
        }
        self.next = now + EVERY;
        self.due.take(PORTION, |d| d.1 <= now)
    }
}

pub(super) fn tick(g: &mut impl Ground, dt: f64) {
    let mut done = Vec::new();
    for (at @ (x, y, z), (was, _)) in g.land_mut().turf.ready(dt) {
        let land = g.land_mut();
        if fate(&land.world, at) != Some(was) {
            continue; // чанк ушёл из памяти: когда вернётся, встанет в очередь снова
        }
        let id = match was {
            Fate::Fade => DIRT,
            Fate::Grow => {
                let near = sources(&land.world, at);
                let turf = near[(land.turf.random.next() * near.len() as f64) as usize];
                dreamland_core::blocks::land::turf_under(turf, land.world.get(x, y + 1, z))
            }
        };
        if g.set(x, y, z, id) {
            done.push((at, id));
        }
    }
    if !done.is_empty() {
        g.tell(News::Blocks(done));
    }
}
