//! Свет на руке, предметах и существах — такой же, как у блоков рядом: небо и ближайший источник с его оттенком.
//! Светящийся предмет в руке сам освещает всё вокруг игрока.

use dreamland_core::blocks::emission::emit_color;
use dreamland_core::blocks::shapes::Blocks;
use dreamland_core::blocks::{Id, LAVA, tables};
use dreamland_core::config::BLOCK_LIGHT_COLOR;
use dreamland_core::items::{Item, gear};
use dreamland_core::math::{Point, exp, floor, pow};
use dreamland_core::sky::light_brightness;

use crate::world::World;

pub type Rgb = [f64; 3];

/// Свет догоняет новую клетку примерно за 0,3 с
const RATE: f64 = 7.0;
/// Светящийся предмет — на столько ниже глаз
const HAND: f64 = 0.35;
/// Предмет с таким уровнем света и ярче сам виден полностью, слабее — тусклее
const FULL_GLOW: f64 = 10.0;
/// Сколько ближайших светящихся предметов освещают мир и на сколько уровней слабеет их свет за блок
pub const HELD_LIGHTS: usize = 4;
pub const HELD_DROP: f64 = 2.0;
const LIGHT_MAX: f64 = 14.0;

/// Яркость уровня света блоков: ночью не гаснет
pub fn block_brightness(level: f64) -> f64 {
    if level > 0.0 { pow(level.min(LIGHT_MAX) / LIGHT_MAX, 1.6) } else { 0.0 }
}

/// Чем светит предмет: блок (факел, кристалл) или лава из ведра
fn glow_block(item: Item) -> Id {
    if item.name() == "lava_bucket" { LAVA } else { item.block().unwrap_or(0) }
}

/// Уровень света предмета и его цвет; у каски — свои
pub fn glow(item: Option<Item>) -> (f64, Rgb) {
    let Some(item) = item else { return (0.0, BLOCK_LIGHT_COLOR) };
    if let Some(g) = gear::of(item) {
        return g.light.map_or((0.0, BLOCK_LIGHT_COLOR), |(level, color)| (f64::from(level), color));
    }
    let block = glow_block(item);
    (f64::from(tables().emit[block as usize]), emit_color(block))
}

/// Что светит ярче: предмет в руке или каска на голове
pub fn brightest(held: Option<Item>, lamp: Option<Item>) -> Option<Item> {
    if glow(lamp).0 > glow(held).0 { lamp } else { held }
}

/// По каждому цвету не темнее, чем `color · k`
pub fn brighten(c: &mut Rgb, color: Rgb, k: f64) {
    if k > 0.0 {
        for (c, l) in c.iter_mut().zip(color) {
            *c = c.max(l * k);
        }
    }
}

/// Цвет предмета при свете `light`: светящийся виден и в темноте
pub fn item_light(light: Rgb, item: Option<Item>) -> Rgb {
    let own = (glow(item).0 / FULL_GLOW).min(1.0);
    light.map(|c| c.max(own))
}

/// Блок, от которого в клетку пришёл свет: уровни растут в сторону источника
fn source(w: &World, mut c: [i32; 3]) -> Option<Id> {
    const SIDES: [[i32; 3]; 6] = [[1, 0, 0], [-1, 0, 0], [0, 1, 0], [0, -1, 0], [0, 0, 1], [0, 0, -1]];
    let mut level = w.block_light(c[0], c[1], c[2]);
    while level > 0 {
        let block = w.get(c[0], c[1], c[2]);
        if tables().emit[block as usize] >= level {
            return Some(block);
        }
        let mut next = None;
        for s in SIDES {
            let l = w.block_light(c[0] + s[0], c[1] + s[1], c[2] + s[2]);
            if l > level {
                (level, next) = (l, Some(s));
            }
        }
        let s = next?;
        c = std::array::from_fn(|i| c[i] + s[i]);
    }
    None
}

/// Свет дня: оттенок, яркость неба по уровням и мерцание огня
#[derive(Clone, Copy, Debug)]
pub struct Day {
    pub tint: Rgb,
    pub level: f64,
    pub flicker: f64,
}

/// Свет от предмета в руке: плавно загорается, гаснет и движется вместе с игроком
#[derive(Clone, Copy, Debug)]
pub struct Glow {
    pub level: f64,
    pub color: Rgb,
    pub at: Point,
}

impl Default for Glow {
    fn default() -> Self {
        Self { level: 0.0, color: [1.0; 3], at: Point::default() }
    }
}

fn toward(from: Rgb, to: Rgb, k: f64) -> Rgb {
    std::array::from_fn(|i| from[i] + (to[i] - from[i]) * k)
}

impl Glow {
    pub fn update(&mut self, dt: f64, item: Option<Item>, at: Point) {
        let ((level, color), k) = (glow(item), 1.0 - exp(-dt * RATE));
        if level > 0.0 {
            self.color = toward(self.color, color, if self.level > 0.0 { k } else { 1.0 });
        }
        self.level += (level - self.level) * k;
        if (level - self.level).abs() < 0.05 {
            self.level = level;
        }
        self.at = at;
    }

    /// Добавить этот свет к цвету места
    pub fn shine(&self, c: &mut Rgb, at: Point, flicker: f64) {
        if self.level > 0.0 {
            brighten(c, self.color, block_brightness(self.level - HELD_DROP * at.distance(self.at)) * flicker);
        }
    }
}

/// Свет места: небо × оттенок суток или огонь — что ярче
pub fn at(w: &World, day: &Day, glows: &[Glow], p: Point) -> Rgb {
    let (x, y, z) = (floor(p.x), floor(p.y), floor(p.z));
    let k = light_brightness(f64::from(w.light(x, y, z)), day.level);
    let mut c = day.tint.map(|c| c * k);
    brighten(&mut c, BLOCK_LIGHT_COLOR, block_brightness(f64::from(w.block_light(x, y, z))) * day.flicker);
    for g in glows {
        g.shine(&mut c, p, day.flicker);
    }
    c
}

/// Свет на руке, предмете и своей модели
#[derive(Clone, Debug, Default)]
pub struct HandLight {
    pub color: Rgb,
    pub glow: Glow,
    /// Уровни неба и блоков; None — ещё не считали, сразу на место
    levels: Option<[f64; 2]>,
    tint: Rgb,
}

impl HandLight {
    /// `eye` — глаза игрока, `others` — светящиеся предметы в руках у других
    pub fn update(&mut self, dt: f64, w: &World, day: &Day, eye: Point, item: Option<Item>, others: &[Glow]) {
        self.glow.update(dt, item, Point::new(eye.x, eye.y - HAND, eye.z));
        let cell = [floor(eye.x), floor(eye.y), floor(eye.z)];
        let k = 1.0 - exp(-dt * RATE);
        // Рука — у границы двух клеток, где стоит игрок: кристалл или магма на полу ярче освещают нижнюю
        let block = |c: [i32; 3]| f64::from(w.block_light(c[0], c[1], c[2]));
        let low = [cell[0], cell[1] - 1, cell[2]];
        let near = if block(low) > block(cell) { low } else { cell };
        let want = [f64::from(w.light(cell[0], cell[1], cell[2])), block(near)];
        let was = self.levels.unwrap_or(want);
        if want[1] > 0.0 {
            let color = emit_color(source(w, near).unwrap_or(0));
            self.tint = toward(self.tint, color, if was[1] > 0.1 && self.levels.is_some() { k } else { 1.0 });
        }
        let now = [was[0] + (want[0] - was[0]) * k, was[1] + (want[1] - was[1]) * k];
        self.levels = Some(now);
        let sky = light_brightness(now[0], day.level);
        self.color = day.tint.map(|c| c * sky);
        brighten(&mut self.color, self.tint, block_brightness(now[1]) * day.flicker);
        for g in others {
            g.shine(&mut self.color, eye, day.flicker);
        }
        brighten(&mut self.color, self.glow.color, block_brightness(self.glow.level) * day.flicker);
    }
}
