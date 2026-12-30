//! Деревья мира: каждое — набор блоков вокруг основания и целиком зависит от seed и своих координат, поэтому
//! соседние чанки рисуют одно и то же дерево, а лишнее просто обрезают по своему краю.
//! Крона не шире MARGIN от ствола, и от любого листа до бревна не больше трёх клеток: на этом держится листопад.

use super::biomes::{FOREST, HILLS, PLAINS};
use crate::blocks::{self as b, Id};
use crate::math::{Mulberry32, hash2};

/// Кроны деревьев соседних чанков залезают на 3 блока
pub const MARGIN: i32 = 3;

const LIMBS: [(i32, i32); 4] = [(1, 0), (0, 1), (-1, 0), (0, -1)];

/// Породы деревьев новых миров
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Wood {
    Oak,
    Birch,
    Spruce,
    /// Ель под снегом
    Snowy,
    Acacia,
    Willow,
}

impl Wood {
    /// Бревно и листва породы — для деревьев у родника
    pub fn blocks(self) -> (Id, Id) {
        match self {
            Wood::Oak => (b::LOG, b::LEAVES),
            Wood::Birch => (b::BIRCH_LOG, b::BIRCH_LEAVES),
            Wood::Spruce => (b::SPRUCE_LOG, b::SPRUCE_LEAVES),
            Wood::Snowy => (b::SPRUCE_LOG, b::SNOWY_LEAVES),
            Wood::Acacia => (b::ACACIA_LOG, b::ACACIA_LEAVES),
            Wood::Willow => (b::LOG, b::WILLOW_LEAVES),
        }
    }
}

/// Круглый слой листвы радиуса radius с неровным краем
fn disk(rnd: &mut Mulberry32, cx: i32, y: i32, cz: i32, radius: f64, mut leaf: impl FnMut(i32, i32, i32)) {
    let r = radius.ceil() as i32;
    for i in -r..=r {
        for j in -r..=r {
            if (cx + i).abs() > MARGIN || (cz + j).abs() > MARGIN {
                continue;
            }
            let edge = radius + 0.42 * (rnd.next() - 0.5);
            if f64::from(i * i + j * j) <= edge * edge {
                leaf(cx + i, y, cz + j);
            }
        }
    }
}

fn tree_random(x: i32, z: i32, seed: i32) -> Mulberry32 {
    Mulberry32::from_hash(hash2(x, z, seed ^ 0x71a4d))
}

/// Обыкновенное дерево и «ёлка» из той же листвы. `pines` — доля ёлок (нет — по биому).
/// Возвращает высоту верхнего листа
pub fn grow_tree(x: i32, z: i32, seed: i32, biome: u8, pines: Option<f64>, put: &mut impl FnMut(i32, i32, i32, Id)) -> i32 {
    let mut rnd = tree_random(x, z, seed);
    let share = pines.unwrap_or(match biome {
        HILLS => 0.84,
        FOREST => 0.26,
        _ => 0.04,
    });
    let pine = rnd.next() < share;
    let spreading = !pine && rnd.next() < if biome == PLAINS { 0.76 } else { 0.38 };
    let h = if pine {
        7
    } else if spreading {
        4
    } else {
        5
    } + rnd.below(3);
    let turn = rnd.below(4);
    let mut highest = h;
    for y in 0..=h {
        put(0, y, 0, b::LOG);
    }
    let mut leaf = |dx: i32, y: i32, dz: i32, put: &mut dyn FnMut(i32, i32, i32, Id)| {
        highest = highest.max(y);
        put(dx, y, dz, b::LEAVES);
    };
    if pine {
        // Три мутовки, между ними узкие просветы, над стволом острая вершина
        for tier in 0..3 {
            let y = h - 5 + tier * 2;
            if tier < 2 {
                for (dx, dz) in LIMBS {
                    put(dx, y, dz, b::LOG);
                }
            }
            disk(&mut rnd, 0, y, 0, 2.8 - f64::from(tier) * 0.55, |x, y, z| leaf(x, y, z, put));
            disk(&mut rnd, 0, y + 1, 0, 1.72 - f64::from(tier) * 0.21, |x, y, z| leaf(x, y, z, put));
        }
        disk(&mut rnd, 0, h + 1, 0, 1.24, |x, y, z| leaf(x, y, z, put));
        leaf(0, h + 2, 0, put);
    } else {
        // Ветви соединены гранями, у каждой своя шапка листьев
        for k in 0..4 {
            let (dx, dz) = LIMBS[((turn + k) % 4) as usize];
            let y = h - 2 + (k % 2);
            let length = if spreading || k == 0 { 2 } else { 1 };
            put(dx, y, dz, b::LOG);
            put(dx, y + 1, dz, b::LOG);
            if length == 2 {
                put(dx * 2, y + 1, dz * 2, b::LOG);
            }
            let bend = if rnd.next() < 0.5 { 0 } else { 1 };
            let (p, q) = (dx * length - dz * bend, dz * length + dx * bend);
            disk(&mut rnd, p, y + 1, q, 1.4, |x, y, z| leaf(x, y, z, put));
            disk(&mut rnd, p, y + 2, q, if spreading { 1.8 } else { 1.5 }, |x, y, z| leaf(x, y, z, put));
            disk(&mut rnd, p, y + 3, q, 1.12, |x, y, z| leaf(x, y, z, put));
        }
        disk(&mut rnd, 0, h, 0, 2.45, |x, y, z| leaf(x, y, z, put));
        disk(&mut rnd, 0, h + 1, 0, if spreading { 1.8 } else { 2.5 }, |x, y, z| leaf(x, y, z, put));
        disk(&mut rnd, 0, h + 2, 0, if spreading { 1.03 } else { 1.84 }, |x, y, z| leaf(x, y, z, put));
        if !spreading {
            disk(&mut rnd, 0, h + 3, 0, 1.04, |x, y, z| leaf(x, y, z, put));
        }
    }
    highest
}

/// Крона растущего дерева: брёвна ставятся сразу, листья — в конце, каждый один раз
struct Crown<'a, P> {
    rnd: Mulberry32,
    put: &'a mut P,
    log: Id,
    highest: i32,
    leaves: Vec<[i32; 3]>,
    /// По слою на высоту: 8×8 клеток, по биту на лист
    has: [u64; 32],
}

impl<P: FnMut(i32, i32, i32, Id)> Crown<'_, P> {
    fn bit(dx: i32, dz: i32) -> u64 {
        1 << ((dz + 3) * 8 + dx + 3)
    }
    fn log(&mut self, dx: i32, y: i32, dz: i32) {
        self.highest = self.highest.max(y);
        (self.put)(dx, y, dz, self.log);
    }
    fn leaf(&mut self, dx: i32, y: i32, dz: i32) {
        let (row, bit) = (&mut self.has[y as usize], Self::bit(dx, dz));
        if *row & bit == 0 {
            *row |= bit;
            self.leaves.push([dx, y, dz]);
        }
    }
    fn disk(&mut self, cx: i32, y: i32, cz: i32, radius: f64) {
        let mut rnd = self.rnd.clone();
        disk(&mut rnd, cx, y, cz, radius, |x, y, z| self.leaf(x, y, z));
        self.rnd = rnd;
    }

    /// Стройная берёза: высокий белый ствол, крона узкая и прозрачная
    fn birch(&mut self) {
        let h = 6 + self.rnd.below(3);
        for y in 0..=h {
            self.log(0, y, 0);
        }
        self.disk(0, h - 3, 0, 1.5);
        self.disk(0, h - 2, 0, 2.3);
        self.disk(0, h - 1, 0, 2.2);
        self.disk(0, h, 0, 1.7);
        self.disk(0, h + 1, 0, 1.2);
        if self.rnd.next() < 0.5 {
            self.leaf(0, h + 2, 0);
        }
    }

    /// Ель: ярусы сверху вниз всё шире, под каждым просвет
    fn spruce(&mut self) {
        let h = 8 + self.rnd.below(5);
        let bare = 1 + self.rnd.below(2);
        for y in 0..=h {
            self.log(0, y, 0);
        }
        self.leaf(0, h + 2, 0);
        self.disk(0, h + 1, 0, 1.05);
        let mut wide = 1.6f64;
        let mut r = wide;
        for y in (bare + 1..=h).rev() {
            self.disk(0, y, 0, r);
            if r == wide {
                r = (wide - 1.0).max(1.25);
            } else {
                wide = (wide + 0.55).min(3.0);
                r = wide;
            }
        }
    }

    /// Акация: ствол с изломом и две плоские кроны-зонта на разной высоте
    fn acacia(&mut self) {
        let h = 4 + self.rnd.below(2);
        let (dx, dz) = LIMBS[self.rnd.below(4) as usize];
        for y in 0..h {
            self.log(0, y, 0);
        }
        for y in h - 1..=h + 1 {
            self.log(dx, y, dz);
        }
        self.disk(dx, h + 2, dz, 2.95);
        self.disk(dx, h + 3, dz, 1.7);
        self.log(-dx, h - 2, -dz);
        self.log(-dx, h - 1, -dz);
        self.log(-dx * 2, h - 1, -dz * 2);
        self.disk(-dx * 2, h, -dz * 2, 1.75);
    }

    /// Ива: широкий купол, с краёв до самой земли свисают ветви
    fn willow(&mut self) {
        let h = 5 + self.rnd.below(2);
        for y in 0..=h {
            self.log(0, y, 0);
        }
        for (dx, dz) in LIMBS {
            self.log(dx, h - 1, dz);
        }
        self.disk(0, h - 1, 0, 2.5);
        self.disk(0, h, 0, 3.3);
        self.disk(0, h + 1, 0, 2.6);
        self.disk(0, h + 2, 0, 1.4);
        for i in -3..=3 {
            for j in -3..=3 {
                let d = i * i + j * j;
                if !(5..=11).contains(&d) || self.rnd.next() > 0.62 {
                    continue;
                }
                let end = h - 2 - (self.rnd.next() * 3.6).floor() as i32;
                for y in (end.max(1)..h).rev() {
                    self.leaf(i, y, j);
                }
            }
        }
    }
}

/// Дерево породы wood. put(dx, dy, dz, id) → высота верхнего блока
pub fn grow_wood(wood: Wood, x: i32, z: i32, seed: i32, put: &mut impl FnMut(i32, i32, i32, Id)) -> i32 {
    if wood == Wood::Oak {
        let biome = if hash2(x, z, seed ^ 0x19f) < 0.5 { PLAINS } else { FOREST };
        return grow_tree(x, z, seed, biome, Some(0.0), put);
    }
    let (log, cover) = wood.blocks();
    let rnd = tree_random(x, z, seed);
    let mut crown = Crown { rnd, put, log, highest: 0, leaves: Vec::with_capacity(160), has: [0; 32] };
    match wood {
        Wood::Birch => crown.birch(),
        Wood::Spruce | Wood::Snowy => crown.spruce(),
        Wood::Acacia => crown.acacia(),
        Wood::Willow | Wood::Oak => crown.willow(),
    }
    let Crown { put, mut highest, leaves, has, .. } = crown;
    for [dx, y, dz] in leaves {
        highest = highest.max(y);
        // Снег — там, где над веткой открыто
        let bare = wood == Wood::Snowy && has[y as usize + 1] & 1 << ((dz + 3) * 8 + dx + 3) != 0;
        put(dx, y, dz, if bare { b::SPRUCE_LEAVES } else { cover });
    }
    highest
}
