//! Скелет из шахты: модель из отдельных костей и все его движения. Кости лежат грудой на полу, слетаются на свои места,
//! а после гибели рассыпаются. Размеры — в 1/16 блока, вперёд — +Z, правая рука — −X.

use std::f64::consts::{PI, TAU};
use std::sync::LazyLock;

use dreamland_core::math::Mulberry32;
use dreamland_core::mobs::enemies::{Species, State};
use glam::{DAffine3, DQuat, DVec3, EulerRot};
use serde_json::Value;

use super::foe::Moment;
use super::{Joint, cube, ease_to, sat, solve};

/// Бедро и голень одной длины
const LEG: f64 = 5.4;
const ANKLE: f64 = 0.9;
const HIP: f64 = 11.9;
/// Ускорение падения костей
const FALL: f64 = 380.0;
/// Плитка глаз: вокруг неё ореол
pub const EYE: u32 = 11;

/// Место кости в груде: середина x, z, высота над полом; повороты: по сторонам света, наклон, на бок. И когда при
/// сборке она срывается с пола и встаёт на место (доли подъёма)
struct Lying {
    name: &'static str,
    pile: [f64; 6],
    gather: [f64; 2],
}

const fn lying(name: &'static str, pile: [f64; 6], gather: [f64; 2]) -> Lying {
    Lying { name, pile, gather }
}

const LYING: [Lying; 18] = [
    lying("sword", [-6.0, 0.2, 1.9, -0.27, 1.57, 0.0], [0.57, 0.8]),
    lying("ribs", [-0.8, -2.8, 0.0, 0.45, -1.42, 0.12], [0.38, 0.55]),
    lying("pelvis", [4.6, -1.2, 0.0, -0.7, -0.9, 0.25], [0.28, 0.45]),
    lying("spine", [3.2, -6.0, 0.0, 1.1, 1.57, 0.3], [0.34, 0.5]),
    lying("skull", [0.4, 4.0, 0.0, 0.0, -0.14, 0.3], [0.62, 0.82]),
    lying("jaw", [-4.4, 5.4, 0.0, 0.75, 0.05, 0.0], [0.69, 0.87]),
    lying("thigh0", [-5.6, 0.4, 0.0, 0.3, 1.57, 0.4], [0.21, 0.38]),
    lying("thigh1", [5.6, 3.9, 0.0, -0.45, 1.57, 0.9], [0.24, 0.41]),
    lying("shin0", [-1.4, 7.8, 0.0, 1.45, 1.57, 0.2], [0.14, 0.31]),
    lying("shin1", [4.0, 0.6, 2.4, 0.95, 1.45, 0.7], [0.17, 0.34]),
    lying("foot0", [-7.0, -3.6, 0.0, 2.5, 0.0, 0.0], [0.09, 0.23]),
    lying("foot1", [7.4, -3.8, 0.0, -2.2, 0.0, 1.4], [0.11, 0.26]),
    lying("arm0", [-1.6, -1.6, 4.1, 1.05, 1.5, 0.0], [0.42, 0.59]),
    lying("arm1", [1.2, -4.4, 4.0, -0.6, 1.66, 0.0], [0.45, 0.62]),
    lying("fore0", [-4.4, -7.0, 0.0, 1.75, 1.57, 1.5], [0.49, 0.66]),
    lying("fore1", [6.4, 7.0, 0.0, 0.85, 1.57, 1.4], [0.52, 0.69]),
    lying("hand0", [-7.2, 4.0, 0.0, 0.6, 1.57, 0.0], [0.56, 0.72]),
    lying("hand1", [2.6, 8.6, 0.0, 2.6, 1.57, 0.0], [0.59, 0.75]),
];

/// В эти доли подъёма кости со стуком встают на место
pub static SNAPS: LazyLock<Vec<f64>> = LazyLock::new(|| {
    let mut out: Vec<f64> = LYING.iter().filter(|b| b.name != "sword").map(|b| b.gather[1]).collect();
    out.sort_by(f64::total_cmp);
    out
});

/// Коробка кости: плитка, середина, размер, светится ли
#[derive(Clone, Copy, Debug)]
struct Brick {
    tile: u32,
    mid: DVec3,
    size: DVec3,
    glow: bool,
}

struct Bone {
    name: String,
    parent: Option<usize>,
    at: [f64; 3],
    bricks: Vec<Brick>,
    /// У меча вместо коробок своя модель; это коробка вокруг неё
    around: Option<Brick>,
}

static MODEL: LazyLock<Vec<Bone>> = LazyLock::new(|| {
    let raw: Vec<Value> = serde_json::from_str(include_str!("skeleton.json")).expect("skeleton.json");
    let numbers = |v: &Value| -> Vec<f64> { v.as_array().into_iter().flatten().filter_map(Value::as_f64).collect() };
    let brick = |v: &Value| {
        let n = numbers(v);
        Brick {
            tile: n[0] as u32,
            mid: DVec3::new(n[1], n[2], n[3]),
            size: DVec3::new(n[4], n[5], n[6]),
            glow: n.get(7) == Some(&1.0),
        }
    };
    let name = |v: &Value| v.as_str().map(str::to_owned);
    let names: Vec<_> = raw.iter().map(|b| name(&b[0])).collect();
    raw.iter()
        .map(|b| Bone {
            name: name(&b[0]).unwrap_or_default(),
            parent: name(&b[1]).and_then(|p| names.iter().position(|n| n.as_ref() == Some(&p))),
            at: std::array::from_fn(|k| b[2][k].as_f64().unwrap_or(0.0)),
            bricks: b[3].as_array().into_iter().flatten().map(brick).collect(),
            around: Some(&b[4]).filter(|v| v.is_array()).map(brick),
        })
        .collect()
});

fn bone(name: &str) -> usize {
    MODEL.iter().position(|b| b.name == name).unwrap_or(0)
}

/// Номера суставов, которыми управляют движения
struct Names {
    pelvis: usize,
    spine: usize,
    ribs: usize,
    skull: usize,
    jaw: usize,
    /// Правая и левая: плечо, предплечье, кисть, бедро, голень, стопа
    limbs: [[usize; 6]; 2],
    sword: usize,
}

static AT: LazyLock<Names> = LazyLock::new(|| Names {
    pelvis: bone("pelvis"),
    spine: bone("spine"),
    ribs: bone("ribs"),
    skull: bone("skull"),
    jaw: bone("jaw"),
    limbs: ["0", "1"].map(|i| ["arm", "fore", "hand", "thigh", "shin", "foot"].map(|n| bone(&format!("{n}{i}")))),
    sword: bone("sword"),
});

/// Где кость на экране: место, поворот, размер
#[derive(Clone, Copy, Debug)]
struct Shown {
    at: DVec3,
    turn: DQuat,
    size: f64,
}

/// Коробка модели
#[derive(Clone, Copy, Debug)]
pub struct Part {
    bone: usize,
    shape: DAffine3,
    pub tile: u32,
    /// Светлота: у каждого скелета чуть своя
    pub light: f64,
    pub glow: bool,
}

#[derive(Clone, Debug)]
pub struct Rig {
    joints: Vec<Joint>,
    pub parts: Vec<Part>,
    pile: Vec<(DVec3, DQuat)>,
    /// Где кости были, когда он погиб
    fallen: Option<Vec<Shown>>,
    shown: Vec<Shown>,
    pub armed: bool,
    /// Куда смотрела груда
    lie: Option<f64>,
    /// Как ярко горят глаза
    pub glow: f64,
    reach: f64,
    stride: f64,
}

fn smooth(x: f64) -> f64 {
    let x = sat(x);
    x * x * (3.0 - 2.0 * x)
}

/// Как лежит кость: углы коробок касаются пола, а не уходят в него
fn lie(bricks: &[Brick], [x, z, lift, ry, rx, rz]: [f64; 6], random: &mut Mulberry32) -> (DVec3, DQuat) {
    let mut wild = |k: f64| (random.next() - 0.5) * k;
    let (rx, ry, rz) = (rx + wild(0.1), ry + wild(0.3), rz + wild(0.2));
    let q = DQuat::from_euler(EulerRot::YXZ, ry, rx, rz);
    let (mut lo, mut hi) = (DVec3::INFINITY, DVec3::NEG_INFINITY);
    for b in bricks {
        for i in 0..8 {
            let side = |bit: i32| if i & bit != 0 { 0.5 } else { -0.5 };
            let p = q * (b.mid + DVec3::new(side(1), side(2), side(4)) * b.size);
            (lo, hi) = (lo.min(p), hi.max(p));
        }
    }
    let mid = (lo + hi) / 2.0;
    (DVec3::new(x + wild(0.8) - mid.x, lift + 0.05 - lo.y, z + wild(0.8) - mid.z), q)
}

impl Rig {
    pub fn new(id: i64, armed: bool) -> Self {
        let mut random = Mulberry32::new((id * 7919 + 17) as u32);
        let mut rig = Self {
            joints: Vec::new(),
            parts: Vec::new(),
            pile: Vec::new(),
            fallen: None,
            shown: Vec::new(),
            armed,
            lie: None,
            glow: 0.0,
            reach: 0.0,
            stride: 0.0,
        };
        for (n, b) in MODEL.iter().enumerate().filter(|(_, b)| armed || b.name != "sword") {
            rig.joints.push(Joint::new(b.parent, b.at));
            for k in &b.bricks {
                // На рукояти пальцы сжаты
                let grip = armed && b.name == "hand0" && k.mid.y < -2.0;
                let shape = if grip {
                    let turn = DQuat::from_rotation_x(-0.96);
                    DAffine3::from_scale_rotation_translation(k.size, turn, DVec3::new(k.mid.x, -1.88, 0.85))
                } else {
                    cube(k.mid, k.size)
                };
                let light = if k.glow { 1.0 } else { 0.96 + (id % 5) as f64 * 0.04 };
                rig.parts.push(Part { bone: n, shape, tile: k.tile, light, glow: k.glow });
            }
            let place = LYING.iter().find(|l| l.name == b.name).map_or([0.0; 6], |l| l.pile);
            let around: Vec<Brick> = b.around.into_iter().collect();
            rig.pile.push(lie(if around.is_empty() { &b.bricks } else { &around }, place, &mut random));
        }
        rig.shown = rig.pile.iter().map(|&(at, turn)| Shown { at, turn, size: 1.0 }).collect();
        rig
    }

    /// Поставить кости. Возвращает место коробок по порядку `parts` и место меча
    pub fn pose(&mut self, m: &Moment, c: &Species) -> (Vec<DAffine3>, Option<DAffine3>) {
        let root =
            DAffine3::from_scale_rotation_translation(DVec3::splat((1.0 - m.fade) / 16.0), DQuat::from_rotation_y(m.yaw), m.at);
        match m.state {
            State::Bones => {
                self.lie = Some(m.yaw);
                self.glow = 0.0;
                self.shown = self.pile.iter().map(|&(at, turn)| Shown { at, turn, size: 1.0 }).collect();
            }
            State::Death => self.crumble(m.age, c),
            _ => {
                self.fallen = None;
                self.live(m, c);
            }
        }
        self.place(root)
    }

    /// Издали поза не пересчитывается: только место
    pub fn place(&self, root: DAffine3) -> (Vec<DAffine3>, Option<DAffine3>) {
        let bones: Vec<DAffine3> = self
            .shown
            .iter()
            .map(|s| root * DAffine3::from_scale_rotation_translation(DVec3::splat(s.size), s.turn, s.at))
            .collect();
        let blade = self.armed.then(|| bones[AT.sword]);
        (self.parts.iter().map(|p| bones[p.bone] * p.shape).collect(), blade)
    }

    fn live(&mut self, m: &Moment, c: &Species) {
        let (t, id) = (m.t, m.id as f64);
        let blend = 1.0 - (-m.dt * 14.0).exp();
        let rise = if m.state == State::Rise { sat(m.age / c.rise) } else { 1.0 };
        let rising = rise < 1.0;
        let hunts =
            rising || matches!(m.state, State::Alert | State::Chase | State::PrepareAttack | State::Attack | State::Recovery);
        let attack = m.state == State::Attack;
        let prep = match m.state {
            State::PrepareAttack => smooth(m.age / c.wind),
            State::Attack => 1.0 - smooth(m.age / c.contact),
            _ => 0.0,
        };
        let strike = if attack { smooth(m.age / c.contact) * smooth((c.attack - m.age) / (c.attack - c.contact)) } else { 0.0 };
        let flinch = sat(m.flash * 5.0);
        ease_to(&mut self.stride, sat(m.speed / c.run).powf(0.55), blend);
        ease_to(&mut self.reach, f64::from(u8::from(hunts)), blend);
        let (walk, reach, phase) = (self.stride, self.reach, m.phase);
        let amp = (walk * 2.0).min(1.0);
        let low = 1.0 - smooth((rise - 0.5) / 0.36); // пока не собрался, сидит на корточках
        let swing = phase.cos() * walk;
        let jerk = ((t * 1.3 + id).floor() * 12.9898).sin() * 0.5; // мёртвые двигаются рывками
        let breath = (t * 2.7 + id).sin();
        let set = |v: &mut f64, to: f64, fast: bool| ease_to(v, to, if fast { 1.0 } else { blend });

        let n = &*AT;
        let j = &mut self.joints;
        let pelvis = &mut j[n.pelvis];
        pelvis.at.x = 0.42 * phase.sin() * walk + 0.12 * breath;
        pelvis.at.y = HIP - 1.5 * amp - (2.0 * phase).cos() * 0.45 * amp - 6.2 * low - 1.1 * strike + 0.085 * breath;
        set(&mut pelvis.turn.y, phase.sin() * 0.1 * walk, false);
        let high = pelvis.at.y;
        let spine = &mut j[n.spine];
        let lean = 0.045 + 0.18 * walk + 0.08 * reach + 0.73 * low + 0.32 * strike - 0.21 * prep + 0.026 * breath;
        set(&mut spine.turn.x, lean, rising);
        set(&mut spine.turn.z, breath * 0.045 + phase.sin() * 0.084 * walk + 0.16 * prep - 0.11 * strike, false);
        let ribs = &mut j[n.ribs];
        set(&mut ribs.turn.x, 0.05 + 0.08 * reach + 0.55 * low - flinch * 0.42, rising);
        set(&mut ribs.turn.y, swing * -0.16 - prep * 0.5 + strike * 0.55, attack);
        let twist = ribs.turn.y;
        let skull = &mut j[n.skull];
        set(&mut skull.turn.x, -0.12 * reach - 0.55 * low - 0.1 * walk - flinch * 0.3 + 0.15 * prep, false);
        set(&mut skull.turn.y, if hunts { -0.8 * twist } else { jerk }, false);
        set(&mut skull.turn.z, 0.11 * (t * 1.9 + id).sin() + 0.21 * jerk + 0.24 * flinch, false);
        let chatter = if hunts { 0.115 * (t * 13.0 + id).sin().abs() } else { 0.0 };
        // Встав, лязгает челюстью
        let clack = if rising { 0.6 * (PI * sat((rise - 0.87) / 0.13)).sin() } else { 0.0 };
        set(&mut j[n.jaw].turn.x, 0.05 + 0.1 * reach + chatter + 0.45 * prep + clack, rising);

        for (i, [arm, fore, hand, thigh, shin, foot]) in n.limbs.into_iter().enumerate() {
            let cycle = (phase / TAU + i as f64 / 2.0).rem_euclid(1.0);
            let stance = cycle < 0.5; // стопа на полу едет назад ровно со скоростью тела
            let z = if stance { 0.25 - cycle } else { cycle - 0.75 } * c.stride * 16.0 * amp;
            let lift = if stance { 0.0 } else { ((cycle - 0.5) * TAU).sin() * walk * 2.4 };
            let side = if i > 0 { 1.0 } else { -1.0 };
            // Нога до точки пола; стопа остаётся ровной
            let y = high - 0.5 - ANKLE - lift;
            let bend = (y.hypot(z) / (2.0 * LEG)).min(1.0).acos();
            let a = z.atan2(y);
            j[thigh].turn.x = -a - bend;
            j[shin].turn.x = 2.0 * bend;
            j[foot].turn.x = a - bend + lift * 0.16;
            let back = side * -swing;
            // Левая рука балансирует, правая отводится для удара. Кисть смыкается на рукояти
            if i == 0 && self.armed {
                let pitch = -0.32 + back * 0.29 - 2.05 * prep - 1.31 * strike + flinch * 0.6;
                set(&mut j[arm].turn.x, pitch, attack);
                set(&mut j[arm].turn.z, -0.26 - 0.33 * prep + 0.35 * strike, attack);
                set(&mut j[fore].turn.x, -0.94 + 0.14 * prep + 0.69 * strike + back * 0.15, attack);
                set(&mut j[hand].turn.x, -0.11 + 0.32 * strike, attack);
            } else {
                let far = reach * if i > 0 { 0.52 } else { 0.75 };
                let blow = if i > 0 { -0.55 * prep + 0.64 * strike } else { 0.64 * prep - 1.13 * strike };
                set(&mut j[arm].turn.x, back * 0.72 - far - low * 0.48 + flinch * 0.6 + blow, attack);
                let sway = (t * 2.0 + i as f64 + id).sin();
                set(&mut j[arm].turn.z, side * (0.15 + 0.06 * sway + 0.26 * prep - 0.15 * strike), false);
                set(&mut j[fore].turn.x, -0.32 - 0.56 * far - 0.92 * prep + 0.52 * strike + back * 0.22, attack);
                set(&mut j[hand].turn.x, -0.08 - 0.24 * reach - 0.32 * prep + 0.33 * strike, attack);
            }
            set(&mut j[hand].turn.z, side * (0.08 + 0.18 * phase.sin() * walk), false);
        }
        let mut places: Vec<(DVec3, DQuat)> = solve(&self.joints, DAffine3::IDENTITY)
            .into_iter()
            .map(|a| {
                let (_, turn, at) = a.to_scale_rotation_translation();
                (at, turn)
            })
            .collect();
        if self.armed {
            // Клинок проходит по диагонали от правого плеча к цели в момент удара
            let cut = if attack { (PI * sat((m.age - c.contact) / (c.attack - c.contact))).sin() } else { 0.0 };
            places[n.sword].1 = DQuat::from_euler(
                EulerRot::YXZ,
                -0.53 - 0.13 * prep + 0.69 * strike + 0.38 * cut,
                0.76 - 1.22 * prep + 0.89 * strike + 0.78 * cut + swing * 0.14,
                -0.25 + 0.67 * strike,
            );
        }
        self.glow = if rising {
            smooth((rise - 0.02) / 0.1) * (1.25 + 0.36 * (t * 31.0).sin())
        } else {
            1.16 + 0.14 * (t * 5.3 + id).sin() + prep * 0.9
        };
        self.gather(&places, rise, t, self.lie.unwrap_or(m.yaw) - m.yaw);
    }

    /// Кости на своих местах; во время подъёма — на пути к ним с пола. Груда осталась лежать как лежала, хотя сам скелет
    /// уже поворачивается к игроку
    fn gather(&mut self, places: &[(DVec3, DQuat)], rise: f64, t: f64, turned: f64) {
        let spin = DQuat::from_rotation_y(turned);
        for (i, (&(p, q), shown)) in places.iter().zip(&mut self.shown).enumerate() {
            let [from, to] = LYING.iter().find(|l| l.name == MODEL[i].name).map_or([0.0, 0.1], |l| l.gather);
            let k = smooth((rise - from) / (to - from));
            *shown = Shown { at: p, turn: q, size: 1.0 };
            if k >= 1.0 {
                continue;
            }
            let (low, lay) = (spin * self.pile[i].0, spin * self.pile[i].1);
            shown.turn = lay.slerp(q, k);
            // Сначала груда дрожит, потом кости одна за другой взлетают по дуге
            let tremble = sat(rise / 0.09) * (1.0 - k);
            let (n, arc) = (i as f64, (PI * k).sin());
            shown.at = low.lerp(p, k)
                + DVec3::new(
                    0.22 * tremble * (t * 47.0 + n * 1.7).sin(),
                    arc * (4.5 + 0.2 * low.distance(p)) + 0.45 * tremble * (t * 34.0 + n * 2.4).sin().abs(),
                    arc * if i % 2 != 0 { 1.85 } else { -1.85 },
                );
        }
    }

    /// Гибель: связь пропала, кости осыпаются на пол, подскакивают и обращаются в прах
    fn crumble(&mut self, age: f64, c: &Species) {
        let from = self.fallen.get_or_insert_with(|| self.shown.clone());
        self.glow = sat(1.0 - age / 0.3);
        for (i, ((shown, was), &(low, lay))) in self.shown.iter_mut().zip(from).zip(&self.pile).enumerate() {
            let drop = (2.0 * (was.at.y - low.y).max(0.0) / FALL).sqrt().max(0.2);
            let late = age - 0.004 * was.at.y; // ноги подламываются первыми
            let (k, hop) = (sat(late / drop), sat((late - drop) / 0.24));
            let to = DVec3::new(low.x * 1.2, low.y, low.z * 1.2);
            let mut at = was.at.lerp(to, k);
            at.y = was.at.y + (to.y - was.at.y) * k * k + ((i % 3) as f64 + 4.4) * hop * (1.0 - hop);
            // Меч сервер уже выдал отдельным предметом
            let left = if i == AT.sword { 1.0 - age / 0.16 } else { (c.death - age - (i % 5) as f64 * 0.025) / 0.3 };
            let dust = sat(left);
            at.y *= dust;
            *shown = Shown { at, turn: was.turn.slerp(lay, k), size: dust };
        }
    }
}
