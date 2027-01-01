//! Ведёт игрока в проверке FPS: прямо вперёд над землёй и деревьями, ни во что не упираясь.

use std::collections::HashMap;

use dreamland_core::blocks::shapes::Blocks;
use dreamland_core::blocks::tables;
use dreamland_core::config::{HEIGHT, speed};
use dreamland_core::math::{Point, floor};

/// На столько блоков вперёд смотрит
const AHEAD: i32 = 64;
/// Блоков над самой высокой землёй впереди, пока деревья там ещё не видны
const OVER_GROUND: f64 = 14.0;
/// Блоков над верхушкой, которую уже видно
const OVER_TOP: f64 = 4.0;
/// Отпустил клавишу — пролетит ещё столько
const STOP: f64 = 4.0;
/// Подъём считаем с запасом: скорость набирается не сразу
const CLIMB: f64 = speed::FLY_UP_SPRINT / speed::FLY_SPRINT * 0.7;

/// Что нажать в этом кадре
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Keys {
    pub forward: bool,
    pub up: bool,
    pub down: bool,
}

#[derive(Debug, Default)]
pub struct Pilot {
    /// Верх каждого просмотренного столбца: мир во время проверки не меняется
    tops: HashMap<[i32; 2], f64>,
}

impl Pilot {
    /// `ground` — высота земли там, где мир ещё не построен
    pub fn keys(&mut self, w: &impl Blocks, ground: impl Fn(i32, i32) -> i32, p: Point, yaw: f64) -> Keys {
        let (dx, dz) = (-yaw.sin(), -yaw.cos());
        let (mut want, mut clear) = (f64::MIN, true);
        for d in -1..=AHEAD {
            let far = f64::from(d);
            let (x, z) = (floor(p.x + dx * far), floor(p.z + dz * far));
            // Плечи шире одного столбца
            for (x, z) in (-1..=1).flat_map(|a| (-1..=1).map(move |b| (x + a, z + b))) {
                let top = match self.tops.get(&[x, z]) {
                    Some(&top) => top,
                    None => match top(w, x, z) {
                        Some(top) => *self.tops.entry([x, z]).or_insert(top),
                        None => {
                            // Непостроенный чанк — стена: перед ним ждём
                            clear &= far > STOP;
                            continue;
                        }
                    },
                };
                let safe = top + OVER_TOP;
                want = want.max(safe);
                // Не успеет подняться на ходу — сперва вверх, потом вперёд
                clear &= safe - p.y <= 1.0 + (far - STOP).max(0.0) * CLIMB;
            }
            if d % 8 == 0 {
                want = want.max(f64::from(ground(x, z)) + OVER_GROUND);
            }
        }
        Keys { forward: clear, up: want - p.y > 1.0, down: want - p.y < -3.0 }
    }
}

/// Верхняя грань самого высокого твёрдого блока или воды; None — чанка ещё нет
fn top(w: &impl Blocks, x: i32, z: i32) -> Option<f64> {
    let t = tables();
    for y in (0..HEIGHT as i32).rev() {
        let id = w.loaded(x, y, z)? as usize;
        if t.solid[id] != 0 || t.liquid[id] != 0 {
            return Some(f64::from(y + 1));
        }
    }
    Some(0.0)
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use dreamland_core::blocks::Id;
    use dreamland_core::config::CHUNK;
    use dreamland_core::physics::player::{Input, Player};
    use dreamland_core::world::block_index;
    use dreamland_core::world::generator::{Generator, Rules};

    use super::*;

    /// Мир проверки FPS, который строится вокруг игрока: дальше `radius` чанков ещё пусто
    struct Land {
        g: Generator,
        chunks: RefCell<HashMap<(i32, i32), Vec<Id>>>,
        center: (i32, i32),
        radius: i32,
    }

    impl Blocks for Land {
        fn get(&self, x: i32, y: i32, z: i32) -> Id {
            self.loaded(x, y, z).unwrap_or(0)
        }
        fn loaded(&self, x: i32, y: i32, z: i32) -> Option<Id> {
            let side = CHUNK as i32;
            let at = (x.div_euclid(side), z.div_euclid(side));
            if (at.0 - self.center.0).abs().max((at.1 - self.center.1).abs()) > self.radius {
                return None;
            }
            if !(0..HEIGHT as i32).contains(&y) {
                return Some(0);
            }
            let mut chunks = self.chunks.borrow_mut();
            let data = chunks.entry(at).or_insert_with(|| self.g.generate_chunk(at.0, at.1).data.to_vec());
            Some(data[block_index(x.rem_euclid(side), y, z.rem_euclid(side))])
        }
    }

    /// Набор высоты и 14 секунд полёта. Возвращает, сколько пролетел и сколько самое долгое стоял на месте, не поднимаясь
    fn flight(seed: i32, fps: f64, radius: i32, yaw: f64) -> (f64, f64) {
        let g = Generator::new(seed, Rules::NEW);
        let spawn = g.spawn_point();
        let mut w = Land { g, chunks: RefCell::default(), center: (0, 0), radius };
        let mut p = Player::default();
        (p.pos, p.yaw, p.fly_allowed) = (Point::new(spawn.x, spawn.y, spawn.z), yaw, true);
        let (mut pilot, from) = (Pilot::default(), p.pos);
        let (mut idle, mut longest) = (0.0_f64, 0.0_f64);
        let (mut k, mut left) = (0, None);
        while left != Some(0) {
            k += 1;
            assert!(left.is_some() || f64::from(k) < 8.0 * fps, "зерно {seed}: не набрал высоту за 8 с, {:?}", p.pos);
            w.center = (floor(p.pos.x) >> 4, floor(p.pos.z) >> 4);
            let keys = pilot.keys(&w, |x, z| w.g.column(x, z).h.max(w.g.sea), p.pos, p.yaw);
            left = left.map(|n: i32| n - 1).or_else(|| keys.forward.then_some((14.0 * fps) as i32));
            let was = p.pos;
            let input = Input {
                forward: f64::from(u8::from(keys.forward)),
                jump: keys.up,
                sneak: keys.down,
                sprint: keys.forward,
                strafe: 0.0,
            };
            p.fly = true;
            p.update(&w, 1.0 / fps, &input);
            assert!(!p.hit_wall, "зерно {seed}, {fps} FPS, кадр {k}: врезался, {:?}", p.pos);
            idle = if p.pos.distance(was) * fps < 2.0 { idle + 1.0 / fps } else { 0.0 };
            longest = longest.max(idle);
        }
        (p.pos.flat(from), longest)
    }

    /// Мир самой проверки (зерно 20) и ещё несколько: и на быстром, и на очень медленном компьютере, и когда построено совсем мало
    #[test]
    fn never_gets_stuck() {
        for (fps, radius) in [(240.0, 7), (60.0, 7), (60.0, 2), (12.0, 3)] {
            let (way, idle) = flight(20, fps, radius, 0.0);
            assert!(way > 270.0 && idle < 0.5, "{fps} FPS, {radius} чанков: пролетел {way}, стоял {idle} с");
        }
        for (seed, yaw) in [(1, 0.0), (7, 3.0), (12345, 4.5), (-5, 1.5)] {
            let (way, idle) = flight(seed, 60.0, 7, yaw);
            assert!(way > 240.0 && idle < 0.5, "зерно {seed}: пролетел {way}, стоял {idle} с");
        }
    }
}
