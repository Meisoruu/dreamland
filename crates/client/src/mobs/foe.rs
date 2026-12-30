//! Сумрачник, Шорох и Камнеспин: суставы, коробки на них и движения. Перёд — +Z, размеры — в 1/16 блока.

use std::f64::consts::{PI, TAU};

use dreamland_core::mobs::enemies::{Kind, Species, State};
use glam::{DAffine3, DQuat, DVec3, EulerRot};

use super::{Joint, cube, ease_to, sat, solve};
use crate::light::Rgb;
use crate::props::hex;

/// Что происходит с врагом в этом кадре
#[derive(Clone, Copy, Debug)]
pub struct Moment {
    pub id: i64,
    pub at: DVec3,
    pub yaw: f64,
    pub state: State,
    /// Сколько уже в этом состоянии, с
    pub age: f64,
    pub flash: f64,
    pub fade: f64,
    /// Есть за кем гнаться
    pub hunts: bool,
    pub dt: f64,
    /// Время показа, с
    pub t: f64,
    /// Скорость по земле
    pub speed: f64,
    /// Фаза шага: полный круг — два шага
    pub phase: f64,
}

/// Коробка модели
#[derive(Clone, Copy, Debug)]
pub struct Part {
    joint: usize,
    shape: DAffine3,
    pub color: Rgb,
    pub glow: bool,
}

const BODY: usize = 0;
const HEAD: usize = 1;

#[derive(Clone, Debug)]
pub struct Rig {
    joints: Vec<Joint>,
    pub parts: Vec<Part>,
    arms: Vec<usize>,
    legs: Vec<usize>,
    tails: Vec<usize>,
    ears: Vec<usize>,
    hip: f64,
    cat: bool,
    rock: bool,
    stride: f64,
    /// Время показа, когда погиб
    died: Option<f64>,
}

struct Builder {
    rig: Rig,
    tint: f64,
}

impl Builder {
    fn joint(&mut self, parent: usize, at: [f64; 3]) -> usize {
        self.rig.joints.push(Joint::new(Some(parent), at));
        self.rig.joints.len() - 1
    }

    fn put(&mut self, joint: usize, color: u32, [x, y, z, w, h, d]: [f64; 6], glow: bool) {
        let k = if glow { 1.0 } else { self.tint };
        let shape = cube(DVec3::new(x, y, z), DVec3::new(w, h, d));
        self.rig.parts.push(Part { joint, shape, color: hex(color).map(|c| c * k), glow });
    }

    fn cube(&mut self, joint: usize, color: u32, place: [f64; 6]) {
        self.put(joint, color, place, false);
    }

    fn glow(&mut self, joint: usize, color: u32, place: [f64; 6]) {
        self.put(joint, color, place, true);
    }
}

const SIDES: [f64; 2] = [-1.0, 1.0];

impl Rig {
    pub fn new(kind: Kind, id: i64) -> Self {
        let (cat, rock) = (kind == Kind::Rustle, kind == Kind::Crag);
        let (hip, neck) = match kind {
            Kind::Rustle => (6.0, [0.0, 2.0, 8.0]),
            Kind::Crag => (12.0, [0.0, 17.0, 6.0]),
            _ => (11.0, [0.0, 14.0, 3.0]),
        };
        let none = Vec::new;
        let rig = Self {
            joints: vec![Joint::new(None, [0.0, hip, 0.0]), Joint::new(Some(BODY), neck)],
            parts: none(),
            arms: Vec::new(),
            legs: Vec::new(),
            tails: Vec::new(),
            ears: Vec::new(),
            hip,
            cat,
            rock,
            stride: 0.0,
            died: None,
        };
        let mut b = Builder { rig, tint: 0.93 + (id % 5) as f64 * 0.045 };
        match kind {
            Kind::Rustle => rustle(&mut b),
            Kind::Crag => crag(&mut b, id),
            _ => dusk(&mut b, id),
        }
        b.rig
    }

    /// Место каждой коробки в мире, по порядку `parts`
    pub fn pose(&mut self, m: &Moment, c: &Species) -> Vec<DAffine3> {
        let (cat, rock, hip) = (self.cat, self.rock, self.hip);
        let id = m.id as f64;
        // Погибший не дышит, не смотрит по сторонам и не машет хвостом: для тела время остановилось
        let t = if m.state == State::Death { *self.died.get_or_insert(m.t) } else { m.t };
        let breath = (t * if cat { 3.8 } else { [2.4, 1.7][usize::from(rock)] } + id).sin();
        let blend = 1.0 - (-m.dt * if rock { 8.0 } else { 15.0 }).exp();
        ease_to(&mut self.stride, sat(m.speed / c.run).powf(0.55), blend);
        let walk = self.stride;
        let step = m.phase.sin() * walk;
        let attack = m.state == State::Attack;
        let prep = match m.state {
            State::PrepareAttack => sat(m.age / c.wind),
            State::Attack => 1.0 - sat(m.age / c.contact),
            _ => 0.0,
        };
        let strike = if attack { sat(m.age / c.contact) * sat((c.attack - m.age) / (c.attack - c.contact)) } else { 0.0 };
        let death = if m.state == State::Death { sat(m.age / 0.66).powi(2) } else { 0.0 };
        let alert = f64::from(u8::from(m.state == State::Alert));
        let flinch = sat(m.flash * 5.0);
        let sink = death * if cat { 0.19 } else { [0.26, 0.47][usize::from(rock)] };
        let root = DAffine3::from_scale_rotation_translation(
            DVec3::splat((1.0 - m.fade) / 16.0),
            DQuat::from_euler(EulerRot::YXZ, m.yaw, 0.0, death * 1.55),
            m.at + DVec3::Y * sink,
        );

        let j = &mut self.joints;
        let body = &mut j[BODY];
        let lift = step.abs() * if cat { 0.85 } else { 1.15 };
        ease_to(&mut body.at.y, hip + 0.24 * breath + lift - if cat { 2.65 } else { 1.1 } * prep, blend);
        let lean = if cat { 0.0 } else { [0.18, 0.04][usize::from(rock)] };
        let gallop = if cat { (m.phase * 2.0).sin() * walk * 0.12 } else { 0.0 };
        let bow = strike * if rock { 0.65 } else { 0.27 };
        ease_to(&mut body.turn.x, lean + bow - flinch * 0.36 + gallop - prep * 0.12, blend);
        ease_to(&mut body.turn.z, step * if rock { 0.115 } else { 0.055 }, blend);
        let twist = if rock || cat { 0.0 } else { prep * 0.62 - strike * 0.55 };
        ease_to(&mut body.turn.y, step * 0.1 + twist, blend);
        let body = *body;
        let head = &mut j[HEAD];
        ease_to(&mut head.turn.x, -0.08 + breath * 0.045 - alert * 0.24 + prep * 0.23, blend);
        let look = if m.hunts { -0.5 * body.turn.y } else { (t * 1.42 + id).sin() * 0.42 };
        ease_to(&mut head.turn.y, look, blend);

        for (i, &n) in self.legs.iter().enumerate() {
            let first = if cat { i == 0 || i == 3 } else { i == 0 };
            // Стопа на полу едет назад на полшага и поднимается только на обратном пути
            let cycle = ((m.phase + if first { 0.0 } else { PI }) / TAU) % 1.0;
            let stance = cycle < 0.5;
            let sweep = if stance { cycle - 0.25 } else { 0.75 - cycle } * c.stride * 16.0 * (walk * 2.0).min(1.0);
            let lift = if stance { 0.0 } else { ((cycle - 0.5) * TAU).sin() * walk * if cat { 2.0 } else { 1.6 } };
            let angle = (sweep / hip).clamp(-0.89, 0.89).asin();
            let leg = &mut j[n];
            leg.turn.x = -body.turn.x + angle - if cat { strike * 0.65 } else { 0.0 };
            leg.at.y = hip * angle.cos() - body.at.y + lift - leg.at.x * body.turn.z + leg.at.z * body.turn.x;
        }
        for (i, &n) in self.arms.iter().enumerate() {
            let side = if i > 0 { 1.0 } else { -1.0 };
            let swing = (m.phase - 0.37).sin() * walk * side;
            let aim = match (rock, i) {
                (true, _) => -2.95 * prep - 0.18 * strike,
                (_, 0) => prep * 0.6,
                _ => -0.55 * prep - 1.95 * strike,
            };
            let pitch = -0.21 + swing * if rock { 0.27 } else { 0.62 } + aim + flinch * 0.46;
            let arm = &mut j[n];
            ease_to(&mut arm.turn.x, pitch, if attack { 1.0 } else { blend });
            ease_to(&mut arm.turn.z, side * (0.08 + 0.035 * breath + prep * if rock { 0.14 } else { 0.41 }), blend);
        }
        for (i, &n) in self.tails.iter().enumerate() {
            let k = i as f64;
            let tail = &mut j[n];
            ease_to(&mut tail.turn.y, 0.27 * (t * 3.0 - k * 0.68).sin() + 0.12 * step, blend);
            let droop = if i > 0 { -0.09 } else { 0.28 };
            ease_to(&mut tail.turn.x, 0.19 * (m.phase - k * 0.5).sin() * walk + droop + 0.16 * prep, blend);
        }
        for (i, &n) in self.ears.iter().enumerate() {
            let ear = &mut j[n];
            ease_to(&mut ear.turn.x, -0.25 - 0.74 * prep + alert * 0.25, blend);
            ear.turn.z = if i > 0 { -0.24 } else { 0.24 } + breath * 0.05;
        }
        self.place(root)
    }

    /// Издали поза не пересчитывается: только место
    pub fn place(&self, root: DAffine3) -> Vec<DAffine3> {
        let places = solve(&self.joints, root);
        self.parts.iter().map(|p| places[p.joint] * p.shape).collect()
    }
}

fn rustle(b: &mut Builder) {
    b.cube(BODY, 0x39_3142, [0.0, 1.0, 0.0, 7.0, 6.0, 15.0]);
    b.cube(BODY, 0x59_4553, [0.0, 0.4, 5.0, 8.0, 6.0, 6.0]);
    b.cube(BODY, 0x25_2232, [0.0, 3.0, -1.0, 5.0, 3.0, 13.0]);
    b.cube(BODY, 0x85_6555, [0.0, -1.0, 7.0, 4.0, 3.0, 3.0]);
    b.cube(HEAD, 0x49_3b48, [0.0, 0.0, 1.0, 7.0, 5.0, 6.0]);
    b.cube(HEAD, 0x8f_6958, [0.0, -1.0, 5.0, 4.0, 2.5, 4.0]);
    b.cube(HEAD, 0x1c_1624, [0.0, -0.4, 7.0, 3.0, 1.5, 1.0]);
    b.cube(HEAD, 0x30_2433, [0.0, -2.2, 5.0, 3.6, 0.7, 3.0]);
    for s in SIDES {
        let ear = b.joint(HEAD, [s * 2.4, 2.0, 0.0]);
        b.rig.ears.push(ear);
        b.cube(ear, 0x28_2332, [0.0, 1.0, 0.0, 2.0, 3.0, 2.0]);
        b.cube(ear, 0xad_6854, [0.0, 0.9, 1.0, 1.0, 1.8, 0.2]);
        b.cube(HEAD, 0x1b_1522, [s * 2.0, 0.4, 4.0, 2.6, 1.8, 0.5]);
        b.glow(HEAD, 0xff_a52b, [s * 2.0, 0.45, 4.35, 1.7, 0.85, 0.25]);
        b.cube(HEAD, 0xff_df99, [s * 1.4, -2.4, 5.9, 0.55, 1.0, 0.65]);
        b.cube(HEAD, 0x79_5560, [s * 3.5, -1.0, 1.0, 1.3, 2.8, 3.0]);
        for end in SIDES {
            let leg = b.joint(BODY, [s * 2.45, 0.0, end * 5.0]);
            b.rig.legs.push(leg);
            b.cube(leg, 0x49_3748, [0.0, -1.0, 0.0, 2.6, 4.0, if end < 0.0 { 4.0 } else { 2.6 }]);
            b.cube(leg, 0x27_212d, [0.0, -4.0, -0.4, 1.65, 3.0, 1.7]);
            b.cube(leg, if end == s { 0xb1_8361 } else { 0x67_4c4a }, [0.0, -5.35, 0.25, 2.2, 1.3, 3.0]);
        }
    }
    let mut parent = BODY;
    for i in 0..4 {
        parent = b.joint(parent, if i == 0 { [0.0, 2.0, -7.0] } else { [0.0, 0.0, -4.0] });
        b.rig.tails.push(parent);
        let thick = 3.0 - f64::from(i) * 0.35;
        let color = [0x2a_2436, 0x58_4053, 0x2a_2436, 0xc2_8b62][i as usize];
        b.cube(parent, color, [0.0, 0.0, -2.0, thick, thick, 4.35]);
    }
}

fn crag(b: &mut Builder, id: i64) {
    b.cube(BODY, 0x39_3b41, [0.0, 10.0, 0.0, 16.0, 20.0, 12.0]);
    b.cube(BODY, 0x51_5758, [0.0, 14.0, -3.0, 19.0, 17.0, 12.0]);
    for i in 0..3 {
        for s in SIDES {
            let y = 4.0 + f64::from(i) * 6.0;
            b.cube(BODY, [0x73_7277, 0x8b_867e, 0x71_6e68][i as usize], [s * 4.5, y, -1.0, 8.4, 5.5, 15.0]);
            b.cube(BODY, 0x56_5960, [s * 5.0, y + 1.0, -9.0, 9.0, 6.0, 4.0]);
            let seam = s * if i == 1 { -1.0 } else { 1.0 };
            let wide = f64::from(u8::from(i == 0));
            b.glow(BODY, 0xe4_9350, [seam * (2.0 + wide), y + 0.5, 6.6, 0.55, 3.0, 0.36]);
            b.glow(BODY, 0xc3_6232, [seam * (3.0 + wide), y - 0.8, 6.6, 2.5, 0.5, 0.36]);
            b.glow(BODY, 0xf1_8941, [seam * (4.0 + wide), y - 1.8, 6.6, 0.5, 2.3, 0.36]);
        }
    }
    b.cube(HEAD, 0x37_383c, [0.0, 0.0, 1.0, 12.0, 9.0, 7.0]);
    b.cube(HEAD, 0x97_9083, [0.0, 4.0, 1.0, 14.0, 4.0, 9.0]);
    b.cube(HEAD, 0x77_6d62, [0.0, -3.5, 3.0, 10.0, 4.0, 5.0]);
    for s in SIDES {
        b.glow(HEAD, 0xff_b45c, [s * 3.0, 0.3, 4.6, 3.2, 1.05, 0.6]);
        b.cube(HEAD, 0x56_514e, [s * 6.0, -1.0, 2.0, 2.5, 6.0, 6.0]);
        let a = b.joint(BODY, [s * 13.0, 17.0, 0.0]);
        b.rig.arms.push(a);
        b.cube(a, 0x49_4847, [0.0, -7.0, 0.0, 7.0, 17.0, 8.0]);
        b.cube(a, if s < 0.0 { 0x94_9184 } else { 0x77_7c77 }, [0.0, 1.0, 0.0, 10.0, 9.0, 13.0]);
        b.cube(a, 0xb0_a48d, [0.0, 6.0, 0.0, 8.0, 2.0, 9.0]);
        b.cube(a, 0x67_696b, [0.0, -12.0, 0.0, 9.0, 10.0, 10.0]);
        b.glow(a, 0xd0_6d34, [0.0, -6.5, 0.0, 7.6, 0.55, 8.5]);
        for j in [-1.0, 0.0, 1.0] {
            b.cube(a, 0x8a_8379, [j * 2.9, -17.0, 2.0, 2.6, 5.0, 7.0]);
        }
        let leg = b.joint(BODY, [s * 5.0, 0.0, 0.0]);
        b.rig.legs.push(leg);
        b.cube(leg, 0x49_494a, [0.0, -5.0, 0.0, 7.0, 11.0, 8.0]);
        b.cube(leg, 0x78_7268, [0.0, -9.0, 1.0, 9.0, 6.0, 11.0]);
    }
    b.cube(BODY, 0x9a_957d, [if id % 2 != 0 { 5.0 } else { -5.0 }, 23.0, -6.0, 5.0, 5.0, 5.0]);
}

fn dusk(b: &mut Builder, id: i64) {
    b.cube(BODY, 0x44_5262, [0.0, 5.0, 0.0, 8.0, 12.0, 6.0]);
    b.cube(BODY, 0x58_697a, [0.0, 10.0, -1.0, 11.0, 7.0, 7.0]);
    b.cube(BODY, 0x31_394d, [0.0, 11.0, -4.0, 8.0, 7.0, 4.0]);
    b.cube(BODY, 0x30_3748, [0.0, 0.0, 0.0, 9.0, 4.0, 7.0]);
    b.cube(HEAD, 0x58_6b80, [0.0, 1.0, 0.0, 9.0, 9.0, 8.0]);
    b.cube(HEAD, 0x36_455b, [0.0, 4.0, -1.0, 10.0, 4.0, 8.0]);
    b.cube(HEAD, 0x29_3044, [0.0, 1.5, 4.0, 8.0, 2.8, 0.5]);
    b.cube(HEAD, 0x45_5469, [0.0, -2.0, 3.0, 6.0, 3.0, 3.0]);
    b.cube(HEAD, 0x22_293b, [0.0, -1.4, 4.6, 4.0, 0.6, 0.3]);
    for s in SIDES {
        b.glow(HEAD, 0xff_eeb0, [s * 2.2, 1.5, 4.4, 2.0, 1.0, 0.35]);
        b.cube(HEAD, 0x73_8691, [s * 3.0, -0.4, 4.0, 1.5, 1.0, 0.5]);
        let a = b.joint(BODY, [s * 6.7, 11.0, 0.0]);
        b.rig.arms.push(a);
        b.cube(a, 0x46_5469, [0.0, -4.0, 0.0, 3.6, 11.0, 4.0]);
        b.cube(a, if s > 0.0 { 0x64_7582 } else { 0x51_6775 }, [0.0, -12.0, 0.8, 3.8, 8.0, 4.4]);
        b.cube(a, 0x34_4158, [0.0, -16.0, 1.3, 4.0, 4.0, 4.0]);
        for i in [-1.0, 0.0, 1.0] {
            b.cube(a, 0x83_9491, [i * 1.4, -18.0, 2.0, 1.0, if i == 0.0 { 3.0 } else { 2.0 }, 1.5]);
        }
        let leg = b.joint(BODY, [s * 2.5, 0.0, 0.0]);
        b.rig.legs.push(leg);
        b.cube(leg, 0x39_4658, [0.0, -4.0, 0.0, 4.0, 10.0, 4.0]);
        b.cube(leg, 0x27_3042, [0.0, -9.0, 1.0, 4.3, 4.0, 6.0]);
        for j in 0..3 {
            let k = f64::from(j);
            b.cube(BODY, if j == 1 { 0x89_7283 } else { 0x77_9194 }, [s * (1.0 + k), 10.0 - k * 1.8, 3.1, 2.0, 1.0, 0.6]);
        }
    }
    let odd = id % 2 != 0;
    let arm = b.rig.arms[usize::from(odd)];
    b.cube(arm, 0x95_8061, [0.0, -10.0, 0.8, 4.2, 1.3, 4.7]);
    b.cube(HEAD, 0x82_9692, [if odd { 2.0 } else { -2.0 }, 5.0, 3.0, 1.0, 2.0, 0.6]);
}
