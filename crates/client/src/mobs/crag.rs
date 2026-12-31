//! Камнеспин: движения и приёмы. Стопы стоят на земле, руки достают до неё при ударе, погибший рассыпается на плиты.
//! Размеры — в 1/16 блока, вперёд — +Z, правая рука — −X.

use std::f64::consts::{PI, TAU};
use std::sync::LazyLock;

use dreamland_core::mobs::enemies::{Blow, Species, State};
use glam::{DAffine3, DMat3, DQuat, DVec3, EulerRot};

use super::foe::Moment;
use super::model::{self, Bone, Part};
use super::{cube, sat, smooth};

static MODEL: LazyLock<Vec<Bone>> = LazyLock::new(|| model::read(include_str!("crag.json")));

struct Names {
    hips: usize,
    chest: usize,
    head: usize,
    /// Правая и левая: плечо, кулак, бедро, стопа
    limbs: [[usize; 4]; 2],
}

static AT: LazyLock<Names> = LazyLock::new(|| {
    let bone = |name: &str| model::bone(&MODEL, name);
    Names {
        hips: bone("hips"),
        chest: bone("chest"),
        head: bone("head"),
        limbs: ["0", "1"].map(|i| ["arm", "fist", "leg", "foot"].map(|n| bone(&format!("{n}{i}")))),
    }
});

/// Плита, на которую он рассыпался: откуда падает, куда откатится, на какой высоте ляжет
#[derive(Clone, Copy, Debug)]
struct Slab {
    at: DVec3,
    turn: DQuat,
    roll: DVec3,
    floor: f64,
}

#[derive(Clone, Debug)]
pub struct Rig {
    joints: Vec<(DVec3, DQuat)>,
    pub parts: Vec<Part>,
    slabs: Option<Vec<Slab>>,
    /// Где суставы относительно ног
    shown: Vec<DAffine3>,
    /// Как ярко горят ядро и глаза
    pub glow: f64,
    stride: f64,
}

impl Rig {
    pub fn new(id: i64) -> Self {
        let light = 0.94 + (id % 4) as f64 * 0.04;
        let parts = MODEL.iter().enumerate().flat_map(|(bone, b)| {
            b.bricks.iter().map(move |k| Part {
                bone,
                shape: cube(k.mid, k.size),
                tile: k.tile,
                light: if k.glow { 1.0 } else { light },
                glow: k.glow,
            })
        });
        let joints = MODEL.iter().map(|b| (DVec3::from_array(b.at), DQuat::IDENTITY)).collect();
        let mut rig = Self { joints, parts: parts.collect(), slabs: None, shown: Vec::new(), glow: 1.0, stride: 0.0 };
        rig.solve();
        rig
    }

    #[cfg(test)]
    pub fn fist(&self, side: usize) -> usize {
        AT.limbs[side][1]
    }

    fn solve(&mut self) {
        self.shown.clear();
        for (b, &(at, turn)) in MODEL.iter().zip(&self.joints) {
            let base = b.parent.map_or(DAffine3::IDENTITY, |p| self.shown[p]);
            self.shown.push(base * DAffine3::from_rotation_translation(turn, at));
        }
    }

    /// Место каждой коробки в мире, по порядку `parts`
    pub fn pose(&mut self, m: &Moment, c: &Species) -> Vec<DAffine3> {
        if m.state == State::Death {
            self.crumble(m.age, c);
        } else {
            self.slabs = None;
            self.live(m, c);
            self.solve();
        }
        self.place(m.root())
    }

    /// Издали поза не пересчитывается: только место
    pub fn place(&self, root: DAffine3) -> Vec<DAffine3> {
        self.parts.iter().map(|p| root * self.shown[p.bone] * p.shape).collect()
    }

    /// Плиты падают порознь, начиная ровно с последней позы
    fn crumble(&mut self, age: f64, c: &Species) {
        let slabs = self.slabs.get_or_insert_with(|| {
            let fall = |(i, (b, a)): (usize, (&Bone, &DAffine3))| {
                let (_, turn, at) = a.to_scale_rotation_translation();
                let corners = b.bricks.iter().flat_map(|k| {
                    (0..8).map(move |n| {
                        let side = |bit: i32| if n & bit != 0 { 0.5 } else { -0.5 };
                        (turn * (k.mid + DVec3::new(side(1), side(2), side(4)) * k.size)).y
                    })
                });
                let i = i as f64;
                let roll = DVec3::new((i * 4.1).sin(), 0.0, (i * 3.5).cos()) * 6.0;
                Slab { at, turn, roll, floor: -corners.fold(f64::INFINITY, f64::min) }
            };
            MODEL.iter().zip(&self.shown).enumerate().map(fall).collect()
        });
        self.glow = 1.0 - smooth(age / 0.34);
        let size = 1.0 - smooth((age - 0.66) / (c.death - 0.66));
        for (shown, s) in self.shown.iter_mut().zip(slabs) {
            let drop = (s.at.y - s.floor).max(0.0);
            let end = (drop / 75.0).sqrt();
            let mut at = s.at + s.roll * smooth(age / 0.63);
            at.y = (s.at.y - drop.min(age * age * 75.0) + (PI * sat((age - end) / 0.17)).sin()) * size;
            *shown = DAffine3::from_scale_rotation_translation(DVec3::splat(size), s.turn, at);
        }
    }

    fn live(&mut self, m: &Moment, c: &Species) {
        let (t, id) = (m.t, m.id as f64);
        let blow = m.blow.unwrap_or(Blow::Slam);
        let a = blow.rules();
        let (wind, attack, rest) = (m.state == State::PrepareAttack, m.state == State::Attack, m.state == State::Recovery);
        let (ram, sweep) = (blow == Blow::Rush, blow == Blow::Sweep);
        let contact = if ram { 0.12 } else { a.contact };
        let load = if wind {
            smooth(m.age / a.wind)
        } else if attack {
            1.0 - smooth(m.age / contact)
        } else {
            0.0
        };
        let swing = if attack {
            smooth(m.age / contact)
        } else if rest {
            1.0 - smooth(m.age / (a.recover * 0.82))
        } else {
            0.0
        };
        let follow = match (sweep, attack) {
            (true, true) => smooth((m.age - contact) / (a.attack - contact)),
            (true, false) if rest => swing,
            _ => 0.0,
        };
        let shock = if attack && !ram { (PI * sat((m.age - contact) / 0.18)).sin() } else { 0.0 };
        let breath = (t * 1.95 + id).sin();
        let recoil = sat(m.flash * 5.0) * if attack || wind { 0.15 } else { 1.0 };
        super::ease_to(&mut self.stride, sat(m.speed / c.run), 1.0 - (-m.dt * 13.0).exp());
        let walk = self.stride;
        let step = m.phase.sin() * walk;
        let slam = if sweep || ram { 0.0 } else { swing };
        let (lean, turn) = if ram {
            (0.41 * load + 0.61 * swing, 0.39 * (load + swing))
        } else if sweep {
            (-0.12 * load + 0.32 * swing, -0.78 * load + 0.64 * swing + 0.27 * follow)
        } else {
            (-0.29 * load + 0.84 * slam, 0.0)
        };
        self.glow = 1.02 + breath * 0.12 + load * 1.65 + swing * 0.5 + shock;

        let (n, j) = (&*AT, &mut self.joints);
        let high = 12.0 - 0.85 * step.abs() - 1.15 * load - 3.18 * slam - 0.76 * swing + shock * 0.55;
        let hips = DVec3::new(0.84 * step, high, 0.0);
        j[n.hips].0 = hips;
        j[n.chest].0.y = 3.0 + breath * 0.25;
        let bow = 0.045 + lean + walk * 0.08 - recoil * 0.28;
        j[n.chest].1 = DQuat::from_euler(EulerRot::YXZ, turn - step * 0.14, bow, 0.08 * step - recoil * 0.11);
        let look = if m.hunts { 0.0 } else { 0.29 * (t + id).sin() };
        let nod = -lean * 0.71 + 0.055 * breath - recoil * 0.2;
        j[n.head].1 = DQuat::from_euler(EulerRot::XYZ, nod, -turn * 0.71 + look, -0.06 * step);
        for (i, [arm, fist, leg, foot]) in n.limbs.into_iter().enumerate() {
            let (right, side) = (i == 0, if i == 0 { -1.0 } else { 1.0 });
            // Полшага стопа стоит на земле, затем переносится вперёд. Голень уходит внутрь бедра, когда он приседает
            let cycle = (m.phase / TAU + i as f64 * 0.5) % 1.0;
            let stride = c.stride * 16.0 * (walk * 2.0).min(1.0);
            let z = if cycle < 0.5 { 0.25 - cycle } else { cycle - 0.75 } * stride;
            let rise = if cycle > 0.5 { ((cycle - 0.5) * TAU).sin() * 2.97 * walk } else { 0.0 };
            let bend = -z.atan2(9.0) * 0.63;
            j[leg].1 = DQuat::from_rotation_x(bend);
            j[foot].1 = DQuat::from_rotation_x(-bend);
            j[foot].0 = DMat3::from_rotation_x(-bend) * DVec3::new(-hips.x, 4.5 + rise - high, z + 0.25);
            let (mut pitch, mut spread, mut elbow, mut yaw) = (-0.09 + side * step * 0.39, 0.075, -0.17, 0.0);
            let reach = if sweep && right { 3.75 * swing - 2.0 * follow } else { 0.0 };
            j[arm].0.z = MODEL[arm].at[2] + reach;
            if ram {
                pitch += if right { -0.06 * load - 1.54 * swing } else { 0.46 * (load + swing) };
                elbow -= if right { 0.67 } else { 0.24 } * (load + swing);
            } else if sweep {
                // Правая рука идёт по дуге поперёк корпуса, левая уравновешивает удар
                pitch += if right { -1.04 * load - 1.23 * swing } else { -0.58 * load + 0.49 * swing };
                if right {
                    yaw = -0.64 * load + 0.11 * swing + 0.49 * follow;
                    elbow -= 0.7 * load;
                    spread += 0.33 * load;
                }
            } else {
                pitch -= 1.91 * load + 1.31 * slam;
                elbow -= 0.46 * load;
                spread += 0.22 * load;
            }
            j[arm].1 = DQuat::from_euler(EulerRot::YZX, yaw, side * spread, pitch);
            j[fist].1 = DQuat::from_rotation_x(elbow + shock * 0.11);
        }
    }
}
