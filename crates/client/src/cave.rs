//! Глубоко под землёй: туман ближе и темнее, оттенок — от климата пещеры, в воздухе пылинки и капли, слышен отзвук.

use dreamland_core::blocks::shapes::Blocks;
use dreamland_core::blocks::{AIR, ROOTS, SPRING_WATER, is_lava, is_water, tables};
use dreamland_core::math::{Mulberry32, Point, exp, floor};
use dreamland_core::sky::Sky;

use crate::session::Cue;
use crate::world::World;

/// Оттенок тумана по климату пещеры: сырая, глинистая, каменная, обычная, огненная, глубокая. Линейные цвета
const TINTS: [u32; 6] = [0x152a20, 0x24192f, 0x191c21, 0x242328, 0x39180d, 0x101321];
/// Раз в столько секунд осматриваемся
const EVERY: f64 = 0.27;
const MOTES: usize = 32;
/// Дальше пылинки не живут
const FAR: f64 = 14.0;

/// Пылинка, искра или капля
#[derive(Clone, Copy, Debug)]
pub struct Mote {
    pub at: Point,
    pub color: u32,
    /// Скорость вверх; капли падают
    pub rise: f64,
    pub life: f64,
    /// Капля разбилась: последний кадр — лужица
    pub splash: bool,
}

#[derive(Debug, Default)]
pub struct Cave {
    /// Насколько глубоко: 0 — под небом, 1 — в толще
    pub fade: f64,
    target: f64,
    /// Насколько просторно вокруг
    pub room: f64,
    zone: usize,
    cool: f64,
    timer: f64,
    pub motes: Vec<Mote>,
}

impl Cave {
    fn look(&mut self, w: &World, [x, y, z]: [i32; 3], random: &mut Mulberry32, cues: &mut Vec<Cue>) {
        const AXES: [[i32; 3]; 6] = [[1, 0, 0], [-1, 0, 0], [0, 0, 1], [0, 0, -1], [0, 1, 0], [0, -1, 0]];
        let g = &w.generator;
        let Some(zone) = g.cave_climate(x, y, z) else {
            self.target = 0.0;
            return;
        };
        self.zone = usize::from(zone).min(TINTS.len() - 1);
        let deep = (f64::from(g.column(x, z).h - y) / 7.0).clamp(0.0, 1.0);
        self.target = deep * (1.0 - f64::from(w.light(x, y, z)) / 14.0);
        if self.target == 0.0 {
            return;
        }
        let empty = |a: [i32; 3], j: i32| w.get(x + j * a[0], y + j * a[1], z + j * a[2]) == AIR;
        let size: usize = AXES.iter().map(|&a| (1..=16).take_while(|&j| empty(a, j)).count()).sum();
        self.room = size as f64 / 96.0;
        let mut sound = if self.room > 0.4 { "cavern" } else { "airPop" };
        let mut pan = 0.0;
        for _ in 0..38 {
            let mut near = |n: i32| (random.next() * f64::from(n)) as i32 - n / 2;
            let [u, v, t] = [x + near(13), y + near(9), z + near(13)];
            if w.get(u, v, t) != AIR {
                continue;
            }
            let (roof, ground) = (w.get(u, v + 1, t), w.get(u, v - 1, t));
            let (mut color, mut rise) = (0x847c70, 0.035);
            if is_lava(ground) {
                (color, rise, sound) = (0xff821b, 1.2, "boil");
            } else if roof == ROOTS {
                (color, rise, sound) = (0x88bfef, -3.0, "airPop");
            } else if is_water(ground) {
                sound = if ground == SPRING_WATER { "cascade" } else { "water" };
            } else if tables().log_kind[roof as usize] != 0 {
                sound = "timber";
            } else if self.zone == 1 {
                color = 0x9878be;
            } else if self.zone == 0 && random.next() < 0.15 {
                color = 0xa5ce5c;
            } else if tables().solid[roof as usize] != 0 && random.next() < 0.03 {
                (color, rise, sound) = (0x634e3a, -4.0, "break:stone");
            } else if random.next() < 0.9 {
                continue;
            }
            pan = f64::from(u - x) / 7.0;
            if self.motes.len() < MOTES {
                let at = Point::new(f64::from(u) + 0.5, f64::from(v) + 0.5, f64::from(t) + 0.5);
                self.motes.push(Mote { at, color, rise, life: 2.0, splash: false });
            }
        }
        if self.cool <= 0.0 {
            cues.push(Cue::World(sound, 0.12 + self.room * 0.28, pan));
            self.cool = 4.0 + random.next() * 11.0;
        }
    }

    /// Вода встретилась с лавой
    pub fn steam(&mut self, [x, y, z]: [i32; 3], random: &mut Mulberry32) {
        for _ in 0..5 {
            if self.motes.len() < MOTES {
                let at = Point::new(f64::from(x) + random.next(), f64::from(y) + 1.0, f64::from(z) + random.next());
                self.motes.push(Mote { at, color: 0xadaba5, rise: 1.0 + random.next(), life: 0.8, splash: false });
            }
        }
    }

    /// Каждый кадр; `eye` — камера
    pub fn update(&mut self, dt: f64, w: &World, eye: Point, random: &mut Mulberry32, cues: &mut Vec<Cue>) {
        self.cool -= dt;
        self.timer -= dt;
        if self.timer <= 0.0 {
            self.timer = EVERY;
            self.look(w, [floor(eye.x), floor(eye.y), floor(eye.z)], random, cues);
        }
        self.fade += (self.target - self.fade) * (1.0 - exp(-dt * 2.0));
        self.motes.retain_mut(|m| {
            m.life -= dt;
            if m.splash || m.life <= 0.0 || (m.at.x - eye.x).abs() > FAR {
                return false;
            }
            m.at.y += m.rise * dt;
            m.splash = w.get(floor(m.at.x), floor(m.at.y), floor(m.at.z)) != AIR;
            !m.splash || m.rise < 0.0
        });
    }

    /// Небо у горизонта становится цветом темноты
    pub fn shade(&self, sky: &mut Sky) {
        let k = self.fade * 0.99;
        let tint = [16, 8, 0].map(|s| {
            let c = f64::from(TINTS[self.zone] >> s & 255) / 255.0;
            if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
        });
        for color in [&mut sky.zenith, &mut sky.horizon] {
            for (c, t) in color.iter_mut().zip(tint) {
                *c += (t - *c) * k;
            }
        }
        sky.sun_visible *= 1.0 - self.fade;
    }

    /// Во сколько раз ближе туман: где начинается и где закрывает всё
    pub fn fog(&self) -> [f64; 2] {
        [1.0 - 0.85 * self.fade, 1.0 - 0.55 * self.fade]
    }
}
