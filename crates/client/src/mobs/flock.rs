//! Овцы: поза из клипов, пружины ушей и хвоста, лицо и события клипа — пыль, травинки, голос.

use dreamland_core::math::Point;
use dreamland_core::mobs::anim::{Animator, Event, State};
use dreamland_core::mobs::sheep::clips::{CLIPS, Clip};
use dreamland_core::mobs::sheep::faces::Show;
use dreamland_core::mobs::sheep::rig::{self, BODY, HEAD, PARTS, PX, Placed, WOOL};
use glam::{DAffine3, DMat3, DVec3};

use crate::creatures::Beast;
use crate::figure::{at, turn_to};
use crate::light::Rgb;

/// Ближе — поза каждый кадр и пружины; до второго — через кадр; дальше — раз в четыре
const NEAR: f64 = 16.0;
const MIDDLE: f64 = 32.0;
/// Частицы и звуки клипов — не дальше
const EVENTS: f64 = 32.0;
/// Переход к новому клипу — через столько после его начала: запас на доставку
const FADE_DELAY: f64 = 0.15;
/// Источников пружин: голова и туловище
const SOURCES: usize = 2;
const SHORN: Rgb = [1.0, 0.63, 0.52];

/// Поза овцы и то, из чего она складывается
#[derive(Clone, Debug)]
pub struct Body {
    anim: State,
    pub show: Show,
    parts: [Placed; PARTS.len()],
    posed: bool,
    /// Прошло с пересчёта позы, с
    waited: f64,
    look: f64,
    accel: [[f32; 4]; SOURCES],
    /// Где были источники пружин и с какой скоростью
    was: Option<([DVec3; SOURCES], [DVec3; SOURCES], f64)>,
}

impl Body {
    pub fn new(animator: &Animator, id: i32) -> Self {
        Self {
            anim: animator.state(id),
            show: Show::default(),
            parts: [Placed { turn: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0], at: [0.0; 3], scl: [1.0; 3] }; PARTS.len()],
            posed: false,
            waited: 0.0,
            look: 1.0,
            accel: [[0.0; 4]; SOURCES],
            was: None,
        }
    }

    /// Клип от сервера; темп шага — от скорости
    pub fn play(&mut self, animator: &Animator, clip: usize, start: f64, speed: f64, clock: f64) {
        let of = CLIPS.list[clip].speed_ref;
        let rate = if of > 0.0 && speed > 0.0 { speed / of } else { 1.0 };
        animator.play(&mut self.anim, clip, start, rate, clock, start + FADE_DELAY);
    }

    /// Клип, выбранный отладкой
    pub fn try_on(&mut self, animator: &Animator, clip: usize, clock: f64) {
        animator.play(&mut self.anim, clip, clock, 1.0, clock, clock);
    }

    /// Что играет: всё тело, верхний слой
    pub fn clips(&self) -> [Option<usize>; 2] {
        let mut list = self.anim.clips();
        [list.next().flatten(), list.next().flatten()]
    }

    /// Погибла в этот момент: заваливается на бок у всех одинаково
    pub fn die(&mut self, animator: &Animator, when: f64, clock: f64) {
        animator.play(&mut self.anim, Clip::Death as usize, when, 1.0, clock, when);
    }

    /// Не в кадре: пружины начнут заново
    pub fn hide(&mut self) {
        self.was = None;
    }

    /// Поза в этом кадре, если пора. `turn` — номер кадра и овцы: дальние считаются по очереди
    #[expect(clippy::too_many_arguments, reason = "всё это — состояние одной овцы в одном кадре")]
    pub fn step(
        &mut self,
        animator: &mut Animator,
        clock: f64,
        dt: f64,
        far: f64,
        turn: i64,
        place: (DVec3, f64),
        head: [f64; 2],
    ) -> Vec<Event> {
        self.waited += dt;
        let every = if far < NEAR { 1 } else { [4, 2][usize::from(far < MIDDLE)] };
        let mut events = Vec::new();
        if self.posed && turn % every != 0 {
            return events;
        }
        let mut pose = rig::Pose::default();
        animator.evaluate(&mut self.anim, clock, &mut pose, (far < EVENTS).then_some(&mut events));
        // Голова — к игроку, насколько клип разрешает
        self.look += (animator.look - self.look) * (self.waited * 6.0).min(1.0);
        pose[HEAD].rot[1] += head[0] * self.look;
        pose[HEAD].rot[0] += head[1] * self.look;
        if far < NEAR {
            self.track(animator, place);
            animator.spring_step(&mut self.anim, self.waited.min(0.1), &self.accel);
            animator.spring_apply(&self.anim, &mut pose);
        } else {
            animator.spring_reset(&mut self.anim);
        }
        self.parts = rig::solve(&pose);
        (self.waited, self.posed) = (0.0, true);
        events
    }

    /// Пивот части в мире
    pub fn pivot(&self, part: usize, (foot, yaw): (DVec3, f64), off: [f64; 3]) -> Point {
        let p = (DVec3::from_array(self.parts[part].at) + DVec3::from_array(off)) * PX;
        let w = foot + DMat3::from_rotation_y(yaw) * p;
        Point::new(w.x, w.y, w.z)
    }

    /// Ускорения источников пружин в системе овцы — по тому, как они двигались с прошлого пересчёта
    fn track(&mut self, animator: &Animator, (foot, yaw): (DVec3, f64)) {
        let dt = self.waited.max(1.0 / 240.0);
        let turn = DMat3::from_rotation_y(yaw);
        let now: [DVec3; SOURCES] =
            std::array::from_fn(|k| foot + turn * (DVec3::from_array(self.parts[animator.sources[k]].at) * PX));
        let mut speed = [DVec3::ZERO; SOURCES];
        if let Some((from, was, last)) = self.was {
            let spin = turn_to(last, yaw) / dt;
            for k in 0..SOURCES {
                speed[k] = turn.transpose() * ((now[k] - from[k]) / dt);
                let push = (speed[k] - was[k]) / dt;
                let f = (dt * 15.0).min(1.0); // без дрожи от неровного шага кадров
                for (a, to) in self.accel[k].iter_mut().zip([push.x, push.y, push.z, spin]) {
                    *a += ((to - f64::from(*a)) * f) as f32;
                }
            }
        } else {
            self.accel = [[0.0; 4]; SOURCES];
        }
        self.was = Some((now, speed, yaw));
    }
}

/// Части овцы в мире: номер части, место и цвет
pub fn draw(b: &Beast, light: Rgb, tint: [f64; 3], mut put: impl FnMut(usize, DAffine3, Rgb)) {
    let young = 1.0 - 0.47 * f64::from(b.young) / 15.0;
    let root = DAffine3::from_scale_rotation_translation(DVec3::splat(young), glam::DQuat::from_rotation_y(b.yaw), at(b.at))
        * DAffine3::from_scale(DVec3::splat(PX));
    let light: Rgb = std::array::from_fn(|k| light[k] * tint[k]);
    for (i, p) in b.body.parts.iter().enumerate() {
        if matches!(PARTS[i].shape, rig::Shape::None) || (i == WOOL && b.sheared && !b.growing) {
            continue;
        }
        let m = &p.turn;
        let turn = DMat3::from_cols_array(&[m[0], m[3], m[6], m[1], m[4], m[7], m[2], m[5], m[8]]);
        let mut size = DVec3::from_array(p.scl);
        if i == WOOL && b.sheared {
            size *= DVec3::new(0.92, 0.94, 0.94);
        }
        if i == HEAD && b.young > 0 {
            size *= 1.12;
        }
        let place = root * DAffine3::from_mat3_translation(turn * DMat3::from_diagonal(size), DVec3::from_array(p.at));
        let shorn = b.sheared && i == BODY;
        put(i, place, if shorn { std::array::from_fn(|k| light[k] * SHORN[k]) } else { light });
    }
}
