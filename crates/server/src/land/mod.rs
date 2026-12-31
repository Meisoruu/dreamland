//! Живая земля: всё, что происходит с блоками само, — вода, лава, сыпучие блоки, кактусы, листва, дёрн.
//!
//! Правила живут здесь, а мир меняет тот, кто за ним присматривает ([`Ground`]): игра на сервере узнаёт о каждом
//! изменении сразу, посреди шага воды или лавы. От порядка зависит, куда потечёт вода, поэтому он тот же, что в
//! прежней игре.

mod falling;
mod grown;
mod lava;
mod leaves;
mod turf;
mod water;

use dreamland_core::blocks::shapes::World;
use dreamland_core::blocks::{AIR, BEDROCK, Id};
use dreamland_core::config::HEIGHT;
use dreamland_core::math::Mulberry32;

pub use crate::line::Cell;
use crate::obstacles::Obstacles;
use crate::store::WorldStore;
pub use falling::{notify, scan};
pub use grown::{Grown, Tree};
pub use leaves::{felled, finish};
pub use water::is_washable;

/// Стороны по горизонтали: порядок — часть правил
const SIDES: [(i32, i32); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];

/// Что рассказать игрокам и что уронить
#[derive(Clone, PartialEq, Debug)]
pub enum News {
    Block(Cell, Id),
    /// Сразу много: вода, листва
    Blocks(Vec<(Cell, Id)>),
    /// Блок упал: откуда, до какой высоты, какой, что осталось на его месте
    Fall {
        from: Cell,
        to: i32,
        id: Id,
        left: Id,
    },
    /// Сломался сам (кактус, корешки, лист): на этом месте остаётся то, что из него выпадает
    Broken(Cell, Id),
}

pub struct Land {
    pub world: WorldStore,
    pub obstacles: Obstacles,
    water: water::Water,
    lava: lava::Lava,
    falling: falling::Falling,
    leaves: leaves::Leaves,
    turf: turf::Turf,
    /// Деревья из саженцев
    pub grown: Grown,
    /// Дёрн не меняется, саженцы не выпадают, как в прежней игре. Нужно лишь для сверки с ней
    pub old_rules: bool,
}

/// Кто присматривает за миром. Каждое изменение блока его `set` и `simulate` проводят через [`Land::replace`] и
/// [`Land::changed`], а между ними говорят о нём остальным
pub trait Ground: World {
    fn land(&self) -> &Land;
    fn land_mut(&mut self) -> &mut Land;
    fn random(&mut self) -> &mut Mulberry32;
    fn tell(&mut self, news: News);
}

impl Land {
    pub fn new(world: WorldStore) -> Self {
        Self {
            obstacles: Obstacles::new(world.generator.offset),
            grown: Grown::load(world.level.get("woods")),
            world,
            water: water::Water::default(),
            lava: lava::Lava::default(),
            falling: falling::Falling::default(),
            leaves: leaves::Leaves::default(),
            turf: turf::Turf::default(),
            old_rules: false,
        }
    }

    /// Записать блок. Ответ — что было; None — не записан: край мира или предел изменений
    pub fn replace(&mut self, (x, y, z): Cell, id: Id, simulation: bool) -> Option<Id> {
        self.world.replace(x, y, z, id, simulation)
    }

    /// Блок изменился: лава, вода и карта построек
    pub fn changed(&mut self, at @ (x, y, z): Cell, was: Id, id: Id) {
        self.obstacles.change(x, y, z, was, id);
        self.lava.change(&self.world, at, id);
        self.water.change(&self.world, at, was, id);
        self.turf.change(&self.world, at, was, id);
        self.grown.change(at, was, id);
    }

    /// Чанк показали игроку: вода и лава в нём текут дальше
    pub fn load(&mut self, cx: i32, cz: i32) {
        self.water.load(&self.world, cx, cz);
        self.lava.load(&self.world, cx, cz);
        self.turf.load(&self.world, cx, cz);
    }

    /// Сколько клеток ещё ждут своей очереди: вода и лава
    pub fn pending(&self) -> (usize, usize) {
        (self.water.pending(), self.lava.pending())
    }
}

/// Шаг: now — время игры, мс
pub fn tick(g: &mut impl Ground, now: f64, dt: f64) {
    falling::tick(g, now);
    leaves::tick(g, dt);
    water::tick(g, dt);
    lava::tick(g, dt);
    if !g.land().old_rules {
        turf::tick(g, dt);
    }
}

/// Блок, если его чанк в памяти: вода и лава сами чанков не создают
fn known(w: &WorldStore, (x, y, z): Cell) -> Option<Id> {
    use dreamland_core::blocks::shapes::Blocks;
    if y < 0 {
        Some(BEDROCK)
    } else if y >= HEIGHT as i32 {
        Some(AIR)
    } else if w.is_chunk_loaded(x >> 4, z >> 4) {
        w.loaded(x, y, z)
    } else {
        None
    }
}
