//! Саженцы: сколько ждать, когда хватает места и что вырастает.

use dreamland_core::blocks::saplings::{is_sapling, wood};
use dreamland_core::blocks::shapes::Blocks;
use dreamland_core::blocks::{AIR, Id, tables};
use dreamland_core::js;
use dreamland_core::protocol::Cell;
use indexmap::IndexMap;
use serde_json::{Value, json};

use super::{Game, cell_key, down, parse_cell, soft};
use crate::land::{Ground, News, Tree};

/// Растёт столько секунд по часам фермы: от и до. Во сне они идут быстрее
const GROW: (f64, f64) = (300.0, 600.0);
/// На столько приближает рост одно удобрение
const FERTILIZER: f64 = 200.0;
/// Не хватило места — проверить снова через столько
const RETRY: f64 = 15.0;
/// Сколько форм дерева примерить за раз
const SHAPES: usize = 4;

/// Саженец → когда вырастет
#[derive(Default)]
pub struct Saplings {
    due: IndexMap<Cell, f64>,
}

impl Saplings {
    pub fn load(saved: &Value) -> Self {
        let list = saved.as_array().into_iter().flatten();
        Self { due: list.filter_map(|e| Some((parse_cell(e[0].as_str()?)?, e[1].as_f64()?))).collect() }
    }

    pub fn save(&self) -> Value {
        self.due.iter().map(|(&p, &at)| json!([cell_key(p), js::num(at)])).collect()
    }
}

impl Game {
    pub(super) fn sapling_changed(&mut self, p: Cell, was: Id, id: Id) {
        if is_sapling(id) {
            let at = self.farm.clock + GROW.0 + self.random.next() * (GROW.1 - GROW.0);
            self.saplings.due.insert(p, at);
        } else if is_sapling(was) {
            self.saplings.due.swap_remove(&p);
        }
    }

    pub(super) fn tick_saplings(&mut self) {
        let clock = self.farm.clock;
        let ready: Vec<Cell> = self.saplings.due.iter().filter(|e| *e.1 <= clock).map(|e| *e.0).collect();
        for p in ready {
            // Чанк никто не видит — вырастет, когда вернутся
            if self.is_chunk_loaded(p[0] >> 4, p[2] >> 4) && !self.sprout(p) {
                self.saplings.due.insert(p, clock + RETRY);
            }
        }
    }

    /// Удобрили. false — это не саженец
    pub(super) fn feed_sapling(&mut self, p: Cell) -> bool {
        if !is_sapling(self.block(p)) {
            return false;
        }
        let clock = self.farm.clock;
        *self.saplings.due.entry(p).or_insert(clock + GROW.1) -= FERTILIZER;
        true
    }

    /// Дерево вместо саженца. false — нет места: стволу и ветвям нужен простор, а листья обходят чужие блоки
    fn sprout(&mut self, p: Cell) -> bool {
        let Some(wood) = wood(self.block(p), self.block(down(p))) else {
            self.saplings.due.swap_remove(&p);
            return true;
        };
        // Саженец и покров не могут занимать одну клетку. Смотрим на снег рядом.
        use dreamland_core::world::trees::Wood;
        let [x, y, z] = p;
        let wood = if matches!(wood, Wood::Spruce)
            && [(1, 0), (-1, 0), (0, 1), (0, -1)]
                .iter()
                .any(|&(dx, dz)| dreamland_core::blocks::land::snow_depth(self.block([x + dx, y, z + dz])).is_some())
        {
            Wood::Snowy
        } else {
            wood
        };
        let t = tables();
        for _ in 0..SHAPES {
            let shape = (self.random.next() * f64::from(i32::MAX)) as i32;
            let tree = Tree { at: (p[0], p[1], p[2]), wood, shape };
            let (mut list, mut fits) = (Vec::new(), true);
            for ((x, y, z), id) in tree.cells() {
                let cell = [x, y, z];
                let now = self.block(cell);
                let taken = !soft(cell) || self.in_the_way(cell, id) || self.enemy_in(cell);
                if t.log_kind[id as usize] == 0 {
                    if now == AIR && !taken {
                        list.push((cell, id));
                    }
                    continue;
                }
                let i = now as usize;
                let gives_way = now == AIR
                    || t.leaf_kind[i] != 0
                    || t.farm[i].as_ref().is_some_and(|f| f.plant)
                    || dreamland_core::blocks::land::snow_depth(now).is_some();
                if taken || !gives_way {
                    fits = false;
                    break;
                }
                list.push((cell, id));
            }
            if !fits || !self.put_many(&list) {
                continue;
            }
            let leaves = list.iter().filter(|c| t.leaf_kind[c.1 as usize] != 0).map(|&([x, y, z], _)| (x, y, z));
            self.land.grown.add(tree, leaves);
            self.dirty();
            self.tell(News::Blocks(list.iter().map(|&([x, y, z], id)| ((x, y, z), id)).collect()));
            self.farm_fx(p, "grow");
            return true;
        }
        false
    }
}
