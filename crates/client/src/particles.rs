//! Частицы: пыль, травинки, пламя, дым, пар, искры, пыльца, листья, светлячки. Картинки 8×8 всегда лицом к камере.
//! Мест в запасе твёрдое число: лишняя частица занимает место самой старой.

use std::f64::consts::TAU;

use dreamland_core::math::{Mulberry32, Point, floor};
use glam::{DAffine3, DQuat, DVec3};

use crate::light::Rgb;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Dust,
    Grass,
    Bang,
    Z,
    Sweat,
    Star,
    Hit,
    Flame,
    Smoke,
    Steam,
    Bubble,
    Drop,
    Spark,
    Pollen,
    Leaf,
    Firefly,
}

/// Как живёт частица одного вида
struct Look {
    name: &'static str,
    /// Номер картинки, сколько кадров и кадров в секунду (0 — случайный на всю жизнь)
    sprite: u32,
    frames: u32,
    fps: f64,
    /// Жизнь, с; размер, блоки; разлёт и подъём, блоков/с: от и до
    life: [f64; 2],
    size: [f64; 2],
    speed: [f64; 2],
    up: [f64; 2],
    gravity: f64,
    drag: f64,
    /// Темнеет в тени
    lit: bool,
    /// Растёт к концу жизни; меньше нуля — сжимается
    grow: f64,
    pop: bool,
    sway: f64,
    spin: f64,
    /// «!!» — рядом, не друг в друге
    spread: f64,
    /// Разброс места появления
    jitter: f64,
    /// Ярче белого: на высокой графике вокруг ореол
    glow: f64,
    flicker: f64,
    /// Сносит ветром
    drift: f64,
    /// Плавает вверх-вниз; гаснет в стене и у самых глаз
    bob: f64,
    flutter: bool,
    pulse: bool,
}

const PLAIN: Look = Look {
    name: "",
    sprite: 0,
    frames: 0,
    fps: 0.0,
    life: [1.0; 2],
    size: [0.1; 2],
    speed: [0.0; 2],
    up: [0.0; 2],
    gravity: 0.0,
    drag: 0.0,
    lit: false,
    grow: 0.0,
    pop: false,
    sway: 0.0,
    spin: 0.0,
    spread: 0.0,
    jitter: 0.0,
    glow: 0.0,
    flicker: 0.0,
    drift: 0.0,
    bob: 0.0,
    flutter: false,
    pulse: false,
};

const LOOKS: [Look; 16] = [
    Look {
        name: "dust",
        life: [0.45, 0.8],
        size: [0.12, 0.2],
        speed: [0.3, 0.8],
        up: [0.2, 0.6],
        gravity: -0.4,
        drag: 3.0,
        lit: true,
        grow: 0.7,
        ..PLAIN
    },
    Look {
        name: "grass",
        sprite: 1,
        life: [0.6, 0.9],
        size: [0.09, 0.13],
        speed: [0.4, 0.9],
        up: [0.8, 1.5],
        gravity: 6.0,
        drag: 1.0,
        lit: true,
        ..PLAIN
    },
    Look { name: "bang", sprite: 2, life: [0.9; 2], size: [0.3; 2], up: [0.5; 2], drag: 5.0, pop: true, spread: 0.2, ..PLAIN },
    Look {
        name: "z",
        sprite: 3,
        life: [1.6, 2.0],
        size: [0.16, 0.24],
        speed: [0.04, 0.12],
        up: [0.3, 0.45],
        drag: 0.3,
        sway: 0.25,
        grow: 0.6,
        ..PLAIN
    },
    Look {
        name: "sweat",
        sprite: 4,
        life: [0.45, 0.65],
        size: [0.09, 0.12],
        speed: [0.6, 1.1],
        up: [1.0, 1.6],
        gravity: 7.0,
        drag: 0.5,
        lit: true,
        ..PLAIN
    },
    Look {
        name: "star",
        sprite: 5,
        life: [0.35, 0.5],
        size: [0.11, 0.17],
        speed: [1.2, 2.2],
        up: [0.6, 1.3],
        gravity: 2.0,
        drag: 3.0,
        spin: 9.0,
        ..PLAIN
    },
    Look {
        name: "hit",
        sprite: 6,
        life: [0.3, 0.45],
        size: [0.16, 0.24],
        speed: [1.6, 2.6],
        up: [0.3, 0.9],
        drag: 5.0,
        pop: true,
        ..PLAIN
    },
    // Пламя светится само, дым и пар — по свету места
    Look {
        name: "flame",
        sprite: 7,
        frames: 3,
        fps: 10.0,
        life: [0.4, 0.7],
        size: [0.2, 0.3],
        speed: [0.02, 0.1],
        up: [0.35, 0.7],
        gravity: -1.4,
        drag: 2.5,
        glow: 1.5,
        flicker: 0.3,
        grow: -0.5,
        sway: 0.2,
        jitter: 0.17,
        ..PLAIN
    },
    Look {
        name: "smoke",
        sprite: 10,
        frames: 2,
        life: [2.2, 3.4],
        size: [0.16, 0.24],
        speed: [0.02, 0.08],
        up: [0.5, 0.75],
        gravity: -0.06,
        drag: 0.5,
        lit: true,
        grow: 1.9,
        sway: 0.15,
        drift: 0.4,
        jitter: 0.12,
        ..PLAIN
    },
    Look {
        name: "steam",
        sprite: 12,
        life: [0.6, 1.0],
        size: [0.12, 0.17],
        speed: [0.04, 0.16],
        up: [0.7, 1.1],
        gravity: -0.3,
        drag: 1.2,
        lit: true,
        grow: 1.2,
        sway: 0.2,
        jitter: 0.08,
        ..PLAIN
    },
    Look {
        name: "bubble",
        sprite: 13,
        life: [0.7, 1.2],
        size: [0.09, 0.13],
        speed: [0.05, 0.25],
        up: [0.35, 0.7],
        gravity: -0.2,
        drag: 1.5,
        pop: true,
        sway: 0.3,
        jitter: 0.3,
        ..PLAIN
    },
    Look {
        name: "drop",
        sprite: 14,
        life: [0.45, 0.75],
        size: [0.07, 0.1],
        speed: [0.5, 1.3],
        up: [1.2, 2.4],
        gravity: 14.0,
        drag: 0.4,
        lit: true,
        jitter: 0.1,
        ..PLAIN
    },
    Look {
        name: "spark",
        sprite: 15,
        life: [0.5, 0.9],
        size: [0.05, 0.08],
        speed: [0.15, 0.5],
        up: [1.3, 2.3],
        gravity: -0.4,
        drag: 1.4,
        glow: 1.7,
        flicker: 0.5,
        sway: 0.5,
        jitter: 0.14,
        ..PLAIN
    },
    Look {
        name: "pollen",
        sprite: 16,
        life: [3.0, 5.0],
        size: [0.065, 0.12],
        speed: [0.03, 0.15],
        up: [0.05, 0.18],
        lit: true,
        glow: 1.2,
        drift: 0.35,
        sway: 0.12,
        bob: 0.16,
        ..PLAIN
    },
    Look {
        name: "leaf",
        sprite: 17,
        life: [6.0, 9.0],
        size: [0.14, 0.24],
        speed: [0.15, 0.36],
        up: [-1.1, -0.72],
        lit: true,
        drift: 0.26,
        sway: 0.86,
        bob: 0.42,
        flutter: true,
        spin: 2.0,
        ..PLAIN
    },
    Look {
        name: "firefly",
        sprite: 18,
        life: [4.0, 7.0],
        size: [0.105, 0.16],
        speed: [0.16, 0.38],
        up: [0.0, 0.09],
        glow: 3.2,
        pulse: true,
        sway: 0.24,
        bob: 0.38,
        ..PLAIN
    },
];

impl Kind {
    pub const ALL: [Self; 16] = [
        Self::Dust,
        Self::Grass,
        Self::Bang,
        Self::Z,
        Self::Sweat,
        Self::Star,
        Self::Hit,
        Self::Flame,
        Self::Smoke,
        Self::Steam,
        Self::Bubble,
        Self::Drop,
        Self::Spark,
        Self::Pollen,
        Self::Leaf,
        Self::Firefly,
    ];

    pub fn find(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.look().name == name)
    }

    fn look(self) -> &'static Look {
        &LOOKS[self as usize]
    }
}

#[derive(Clone, Copy, Debug)]
struct Mote {
    kind: Kind,
    at: DVec3,
    speed: DVec3,
    age: f64,
    life: f64,
    size: f64,
    /// Своя фаза: поворот, покачивание, мерцание
    phase: f64,
}

/// Картинка частицы в этом кадре
#[derive(Clone, Copy, Debug)]
pub struct Sprite {
    pub place: DAffine3,
    pub color: Rgb,
    pub tile: u32,
}

#[derive(Debug)]
pub struct Pool {
    list: Vec<Option<Mote>>,
    next: usize,
    /// Ветер, блоков/с по X и Z
    pub wind: [f64; 2],
    pub sprites: Vec<Sprite>,
}

impl Pool {
    pub fn new(max: usize) -> Self {
        Self { list: vec![None; max], next: 0, wind: [0.0; 2], sprites: Vec::new() }
    }

    pub fn clear(&mut self) {
        self.list.fill(None);
        self.sprites.clear();
    }

    pub fn emit(&mut self, kind: Kind, p: Point, n: u32, random: &mut Mulberry32) {
        let k = kind.look();
        for j in 0..n {
            let mut pick = |[a, b]: [f64; 2]| a + random.next() * (b - a);
            let (turn, speed) = (pick([0.0, TAU]), pick(k.speed));
            let mut near = || if k.jitter > 0.0 { pick([-1.0, 1.0]) * k.jitter } else { 0.0 };
            let (dx, dz) = (near(), near());
            let off = (f64::from(j) - f64::from(n - 1) / 2.0) * k.spread;
            let up = pick(k.up);
            self.list[self.next] = Some(Mote {
                kind,
                at: DVec3::new(p.x + off + dx, p.y, p.z + dz),
                speed: DVec3::new(turn.cos() * speed, up, turn.sin() * speed),
                age: 0.0,
                life: pick(k.life),
                size: pick(k.size),
                phase: pick([0.0, 157.0 / 25.0]),
            });
            self.next = (self.next + 1) % self.list.len();
        }
    }

    /// Движение и картинки лицом к камере; `light` — свет места, `wall` — стена или вода
    pub fn update(
        &mut self,
        dt: f64,
        (eye, turn): (Point, DQuat),
        light: impl Fn(Point) -> Rgb,
        wall: impl Fn([i32; 3]) -> bool,
    ) {
        self.sprites.clear();
        let eye = DVec3::new(eye.x, eye.y, eye.z);
        for slot in &mut self.list {
            let Some(m) = slot else { continue };
            let k = m.kind.look();
            m.age += dt;
            if m.age >= m.life {
                *slot = None;
                continue;
            }
            let drag = (1.0 - k.drag * dt).max(0.0);
            m.speed *= drag;
            m.speed.y -= k.gravity * dt;
            m.at += m.speed * dt;
            m.at.x += (m.age * 4.0 + m.phase).sin() * k.sway * dt + self.wind[0] * k.drift * dt;
            m.at.z += self.wind[1] * k.drift * dt;
            // К концу жизни сжимается — вместо прозрачности
            let part = m.age / m.life;
            let mut size = m.size * (1.0 + k.grow * part);
            let mut pulse = 0.0;
            if k.bob > 0.0 {
                let phase = m.age * (2.0 + m.phase * 0.15) + m.phase;
                pulse = phase.sin();
                m.at.y += pulse * k.bob * dt;
                m.at.z += (phase * 0.7).cos() * k.bob * dt;
                if wall(m.at.to_array().map(floor)) {
                    *slot = None;
                    continue;
                }
                size *= 1.0f64.min(m.age * 3.0).min(eye.distance(m.at));
                if k.pulse {
                    size *= 0.72 + 0.28 * pulse;
                }
            }
            if k.pop && part < 0.15 {
                size *= 0.6 + 0.4 * (part / 0.15) * 1.25;
            }
            if part > 0.75 {
                size *= 1.0 - (part - 0.75) / 0.25;
            }
            let face = if k.spin > 0.0 { turn * DQuat::from_rotation_z(m.phase + m.age * k.spin) } else { turn };
            let wide = if k.flutter { size * (0.3 + 0.7 * (m.age * 3.0 + m.phase).cos().abs()) } else { size };
            let mut color = if k.lit { light(Point::new(m.at.x, m.at.y, m.at.z)) } else { [1.0; 3] };
            if k.glow > 0.0 {
                let beat = if k.pulse {
                    0.56 + 0.44 * pulse
                } else {
                    1.0 - k.flicker * (0.5 + 0.5 * (m.age * 23.0 + m.phase * 7.0).sin())
                };
                color = color.map(|c| c * k.glow * beat);
            }
            let step = if k.fps > 0.0 { m.age * k.fps + m.phase } else { m.phase * 3.0 };
            let tile = k.sprite + if k.frames > 0 { step as u32 % k.frames } else { 0 };
            let place = DAffine3::from_scale_rotation_translation(DVec3::new(wide, size, size), face, m.at);
            self.sprites.push(Sprite { place, color, tile });
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::Value;

    use super::*;
    use crate::mobs::tests::{golden, matrix, near};

    /// Та же случайность — те же частицы, что в прежней игре
    #[test]
    fn same_as_the_old_ones() {
        let g = golden();
        let g = &g["particles"];
        let names: Vec<&str> = Kind::ALL.iter().map(|k| k.look().name).collect();
        assert_eq!(serde_json::json!(names), g["kinds"]);
        let mut random = Mulberry32::new(80);
        let mut pool = Pool::new(64);
        pool.wind = [3.0, -2.0];
        let turn = DQuat::from_euler(glam::EulerRot::YXZ, 0.7, -0.3, 0.0);
        for (n, step) in g["steps"].as_array().unwrap().iter().enumerate() {
            for p in step[1].as_array().unwrap() {
                let f = |k: usize| p[k].as_f64().unwrap();
                let kind = Kind::find(p[0].as_str().unwrap()).unwrap();
                pool.emit(kind, Point::new(f(1), f(2), f(3)), f(4) as u32, &mut random);
            }
            let wall = |[x, y, _]: [i32; 3]| y < -2 || x > 12;
            pool.update(step[0].as_f64().unwrap(), (Point::new(1.0, 2.0, 3.0), turn), |_| [0.5, 0.6, 0.7], wall);
            assert_eq!(pool.sprites.len() as u64, step[2].as_u64().unwrap(), "кадр {n}");
            let Some(list) = step.get(3).and_then(Value::as_array) else { continue };
            for (s, want) in pool.sprites.iter().zip(list) {
                let want: Vec<f64> = want.as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
                matrix(&s.place, &want, 3.0, &format!("кадр {n}"));
                near(&s.color, &want[12..15], 3.0, "цвет");
                assert_eq!(f64::from(s.tile), want[15], "картинка, кадр {n}");
            }
        }
    }
}
