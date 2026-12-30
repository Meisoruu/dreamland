//! Груды костей в заброшенных шахтах: где лежат и какие уже разбиты. Места случайные, но от зерна мира, поэтому при
//! каждом запуске те же. Разбитые запоминаются в level.json (поле bones).

use std::rc::Rc;

use dreamland_core::blocks::{AIR, STONE, tables};
use dreamland_core::config::features::mine::CELL;
use dreamland_core::hash::{FastBuild, FastMap};
use dreamland_core::math::{Mulberry32, Point, atan2, hash2, hypot2};
use dreamland_core::mobs::enemies::skeletons as S;
use dreamland_core::world::block_index;
use dreamland_core::world::generator::Generator;
use dreamland_core::world::places::{Place, Plan};
use indexmap::{IndexMap, IndexSet};
use serde_json::Value;

const MAX_SAVED: usize = 4000;
/// На сколько клеток вперёд проверять, что череп смотрит не в стену
const LOOK: i32 = 6;
const SIDES: [(i32, i32); 4] = [(0, 1), (1, 0), (0, -1), (-1, 0)];

/// Место груды — первая клетка над полом
pub type Key = [i32; 3];

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Pile {
    pub key: Key,
    pub at: Point,
    pub yaw: f64,
}

/// Пол шахты по её плану: клетка → высота первой клетки над полом и пустая ли она. С рельсами или факелом клетка
/// проходима и просматривается, но кости туда не кладём
fn ground(mine: &Plan) -> IndexMap<(i32, i32), (i32, bool), FastBuild> {
    let t = tables();
    let mut chunks: FastMap<(i32, i32), FastMap<usize, u16>> = FastMap::default();
    let mut out = IndexMap::default();
    for &(x, z) in &mine.walk {
        let chunk = (x >> 4, z >> 4);
        let cells = chunks.entry(chunk).or_insert_with(|| {
            let list = mine.chunks.get(&chunk).map_or(&[][..], |p| &p.list);
            list.iter().map(|&(i, id, _)| (i as usize, id)).collect()
        });
        let at = |y: i32| cells.get(&block_index(x & 15, y, z & 15)).copied().unwrap_or(STONE);
        let solid = |y: i32| t.solid[at(y) as usize] != 0;
        // Боковой штрек может спускаться под главный, поэтому пол ищем снизу
        if let Some(y) = (mine.y - 6..=mine.y + 1).find(|&y| !solid(y) && !solid(y + 1) && solid(y - 1)) {
            out.insert((x, z), (y, at(y) == AIR && at(y + 1) == AIR));
        }
    }
    out
}

/// Груды костей одной шахты
pub fn piles(seed: i32, mine: &Plan) -> Vec<Pile> {
    let mut random = Mulberry32::from_hash(hash2(mine.x, mine.z, seed ^ 0xb0e5));
    let plan = ground(mine);
    let mut cells: Vec<Key> = plan
        .iter()
        .filter(|&(&(x, z), &(_, empty))| empty && hypot2(f64::from(x - mine.x), f64::from(z - mine.z)) >= S::ENTRANCE)
        .map(|(&(x, z), &(y, _))| [x, y, z])
        .collect();
    for i in (1..cells.len()).rev() {
        cells.swap(i, random.below(i as i32 + 1) as usize);
    }
    let count = (S::COUNT.0 + random.below(S::COUNT.1 - S::COUNT.0 + 1)) as usize;
    let mut list: Vec<Pile> = Vec::new();
    for key @ [x, y, z] in cells {
        if list.len() >= count {
            break;
        }
        let (px, pz) = (f64::from(x), f64::from(z));
        if list.iter().any(|q| hypot2(q.at.x - px - 0.5, q.at.z - pz - 0.5) < S::APART) {
            continue;
        }
        // Череп смотрит туда, где впереди есть место; если таких сторон несколько — в случайную
        let views = SIDES.map(|(dx, dz)| {
            let open = |n: i32| {
                let floor = plan.get(&(x + dx * (n + 1), z + dz * (n + 1)));
                floor.is_some_and(|f| (f.0 - y).abs() <= n + 1)
            };
            (dx, dz, (0..LOOK).take_while(|&n| open(n)).count() as i32)
        });
        let best = views.iter().map(|v| v.2).max().unwrap_or(0);
        let open: Vec<_> = views.iter().filter(|v| v.2 >= best.min(LOOK - 1)).collect();
        let (dx, dz, _) = *open[random.below(open.len() as i32) as usize];
        if best < 3 {
            continue; // тесный угол: оттуда груда никого не увидит
        }
        let yaw = atan2(f64::from(dx), f64::from(dz)) + (random.next() - 0.5) * 0.7;
        list.push(Pile { key, at: Point::new(px + 0.5, f64::from(y), pz + 0.5), yaw });
    }
    list
}

#[derive(Default)]
pub struct Skeletons {
    /// Разбитые груды, по порядку
    slain: IndexSet<Key>,
    mines: FastMap<(i32, i32), Rc<Vec<Pile>>>,
}

impl Skeletons {
    /// Целые груды не дальше r от точки
    pub fn near(&mut self, generator: &Generator, p: Point, r: f64) -> Vec<Pile> {
        let cell = |v: f64| (v / f64::from(CELL)).floor() as i32;
        let mut out = Vec::new();
        for i in cell(p.x - r)..=cell(p.x + r) {
            for j in cell(p.z - r)..=cell(p.z + r) {
                let Some(mine) = generator.plan_at(Place::Mine, i * CELL, j * CELL) else { continue };
                let list = self.mines.entry((mine.x, mine.z)).or_insert_with(|| Rc::new(piles(generator.seed, &mine)));
                out.extend(list.iter().filter(|q| !self.slain.contains(&q.key) && p.distance(q.at) < r));
            }
        }
        out
    }

    pub fn kill(&mut self, key: Key) {
        self.slain.insert(key);
    }

    pub fn save(&self) -> Value {
        let from = self.slain.len().saturating_sub(MAX_SAVED);
        self.slain.iter().skip(from).map(|[x, y, z]| Value::from(format!("{x},{y},{z}"))).collect()
    }

    pub fn load(&mut self, saved: &Value) {
        let list = saved.as_array().map_or(&[][..], Vec::as_slice);
        for key in list[list.len().saturating_sub(MAX_SAVED)..].iter().filter_map(Value::as_str) {
            let mut parts = key.split(',').zip([(true, 5), (false, 3), (true, 5)]).map(|(s, (minus, max))| {
                let digits = s.strip_prefix('-').filter(|_| minus).unwrap_or(s);
                let good = (1..=max).contains(&digits.len()) && digits.bytes().all(|b| b.is_ascii_digit());
                if good { s.parse::<i32>().ok() } else { None }
            });
            let cell = [parts.next().flatten(), parts.next().flatten(), parts.next().flatten()];
            if let ([Some(x), Some(y), Some(z)], 2) = (cell, key.matches(',').count()) {
                self.slain.insert([x, y, z]);
            }
        }
    }
}
