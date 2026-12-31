//! Деревья, выросшие из саженцев. Их листва записана в изменениях мира, как и поставленная игроком, а опадать должна,
//! как у дикого дерева. Поэтому помним каждое дерево — место, породу и его число — и по ним узнаём его листья.

use dreamland_core::blocks::{Id, tables};
use dreamland_core::hash::FastMap;
use dreamland_core::world::trees::{Wood, grow_wood};
use serde_json::{Value, json};
use std::collections::BTreeMap;

use super::Cell;

/// Порядок пород — номера в сохранении
const WOODS: [Wood; 6] = [Wood::Oak, Wood::Birch, Wood::Spruce, Wood::Snowy, Wood::Acacia, Wood::Willow];

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Tree {
    pub at: Cell,
    pub wood: Wood,
    /// От него зависит форма: одинаковых деревьев не бывает
    pub shape: i32,
}

impl Tree {
    /// Все блоки дерева, каждый один раз: где ствол и лист сошлись — ствол
    pub fn cells(&self) -> Vec<(Cell, Id)> {
        let (x, y, z) = self.at;
        let mut out = BTreeMap::new();
        grow_wood(self.wood, x, z, self.shape, &mut |dx, dy, dz, id| {
            let slot = out.entry((x + dx, y + dy, z + dz)).or_insert(id);
            if tables().log_kind[id as usize] != 0 {
                *slot = id;
            }
        });
        out.into_iter().collect()
    }
}

fn is_leaf(id: Id) -> bool {
    tables().leaf_kind[id as usize] != 0
}

#[derive(Default)]
pub struct Grown {
    /// Дерево и сколько листьев на нём осталось
    trees: BTreeMap<u32, (Tree, usize)>,
    leaves: FastMap<Cell, u32>,
    last: u32,
}

impl Grown {
    /// Выросло: `leaves` — листья, которым нашлось место
    pub fn add(&mut self, tree: Tree, leaves: impl IntoIterator<Item = Cell>) {
        self.last += 1;
        let mut count = 0;
        for at in leaves {
            count += usize::from(self.leaves.insert(at, self.last).is_none());
        }
        self.trees.insert(self.last, (tree, count));
    }

    pub fn has(&self, at: Cell) -> bool {
        self.leaves.contains_key(&at)
    }

    /// Листа не стало. Облетевшее дерево забываем
    pub fn change(&mut self, at: Cell, was: Id, id: Id) {
        if !is_leaf(was) || is_leaf(id) {
            return;
        }
        let Some(n) = self.leaves.remove(&at) else { return };
        if let Some((_, count)) = self.trees.get_mut(&n) {
            *count = count.saturating_sub(1);
            if *count == 0 {
                self.trees.remove(&n);
            }
        }
    }

    pub fn load(saved: Option<&Value>) -> Self {
        let mut out = Self::default();
        for v in saved.and_then(Value::as_array).into_iter().flatten() {
            let n = |i: usize| v[i].as_i64().and_then(|n| i32::try_from(n).ok());
            if let (Some(x), Some(y), Some(z), Some(wood), Some(shape)) = (n(0), n(1), n(2), n(3), n(4))
                && let Some(&wood) = usize::try_from(wood).ok().and_then(|i| WOODS.get(i))
            {
                let tree = Tree { at: (x, y, z), wood, shape };
                out.add(tree, tree.cells().into_iter().filter(|c| is_leaf(c.1)).map(|c| c.0));
            }
        }
        out
    }

    pub fn save(&self) -> Value {
        let wood = |w| WOODS.iter().position(|&k| k == w).unwrap_or(0);
        self.trees.values().map(|(t, _)| json!([t.at.0, t.at.1, t.at.2, wood(t.wood), t.shape])).collect()
    }
}
