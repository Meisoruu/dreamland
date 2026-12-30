//! Корова на экране: какой клип идёт, поза и матрицы для видеокарты. Сама модель у всех коров одна.

use std::sync::LazyLock;

use dreamland_core::mobs::cow::{BOXES, COW, CowAnimation, Expression, JOINTS, Matrices, Playback, Pose, SCALE};
use dreamland_core::mobs::sheep::State;
use dreamland_core::mobs::sheep::clips::Clip;
use dreamland_core::mobs::sheep::rig::Hitbox;
use glam::{Affine3A, DAffine3, DQuat, DVec3};

/// Что выбрано отладкой вместо присланного сервером: только на этом экране
#[derive(Clone, Copy, Debug)]
pub struct Studio {
    pub anim: Option<CowAnimation>,
    pub face: Option<Expression>,
    /// Секунда клипа и во сколько раз быстрее времени он идёт; 0 — пауза
    pub at: f64,
    pub speed: f64,
    last: f64,
}

#[derive(Clone, Debug)]
pub struct Puppet {
    /// Что велел сервер: идёт и тогда, когда на экране другое
    play: Playback,
    /// Сервер знает клипы коровы; прежний говорит только овечьи
    pub known: bool,
    pub studio: Studio,
    /// Поза на экране
    pub pose: Pose,
    /// Места костей в системе модели
    pub bones: Matrices,
    /// Вершина исходной позы → вершина сейчас
    pub skin: Matrices,
    /// Клип Moo, который уже прозвучал
    mooed: f64,
}

/// Клип для коровы, о котором прежний сервер не сказал: по состоянию и клипу прежней игры
fn guess(state: usize, clip: Clip, running: bool) -> CowAnimation {
    let flees = state == State::Flee as usize;
    match clip {
        Clip::Hurt => CowAnimation::Hurt,
        Clip::Scared => CowAnimation::Scared,
        Clip::Jump | Clip::JoyHop => CowAnimation::Jump,
        Clip::Sleep => CowAnimation::Sleep,
        Clip::Wake => CowAnimation::WakeUp,
        Clip::Graze => CowAnimation::EatLoop,
        Clip::Yawn => CowAnimation::Moo,
        Clip::NoticePlayer => CowAnimation::Curious,
        Clip::Stretch => CowAnimation::ShakeBody,
        Clip::Crouch | Clip::Headbutt => CowAnimation::TailSwish,
        Clip::Death => CowAnimation::Death,
        Clip::PanicRun => CowAnimation::Run,
        Clip::Walk => CowAnimation::Walk,
        _ if flees => CowAnimation::Run,
        _ if running => CowAnimation::Walk,
        _ => CowAnimation::Idle,
    }
}

/// Номер клипа из сообщения: биты 16–20 признаков, с единицы. None — сервер старее
fn told(flags: i32) -> Option<CowAnimation> {
    let n = (flags >> 16 & 31) as usize;
    n.checked_sub(1).and_then(|n| CowAnimation::ALL.get(n).copied())
}

impl Puppet {
    pub fn new(flags: i32, state: usize, clip: Clip, start: f64, running: bool) -> Self {
        let still = [Affine3A::IDENTITY; JOINTS];
        let anim = told(flags).unwrap_or_else(|| guess(state, clip, running));
        Self {
            play: Playback::new(anim, start),
            known: told(flags).is_some(),
            studio: Studio { anim: None, face: None, at: 0.0, speed: 1.0, last: 0.0 },
            pose: COW.rest(),
            bones: still,
            skin: still,
            mooed: f64::NEG_INFINITY,
        }
    }

    /// Сервер сказал, чем она занята. Погибшую это уже не поднимет
    pub fn tell(&mut self, flags: i32, state: usize, clip: Clip, start: f64, running: bool, now: f64) {
        if self.play.anim() != CowAnimation::Death {
            self.known = told(flags).is_some();
            self.play.play(told(flags).unwrap_or_else(|| guess(state, clip, running)), start, now);
        }
    }

    /// Погибла в момент `when`: клип Death — последний
    pub fn die(&mut self, when: f64, now: f64) {
        (self.studio.anim, self.studio.face) = (None, None);
        self.play.play(CowAnimation::Death, when, now);
    }

    /// Отладка: клип только на этом экране; None — снова от сервера
    pub fn try_on(&mut self, anim: Option<CowAnimation>, now: f64) {
        (self.studio.anim, self.studio.at, self.studio.last) = (anim, 0.0, now);
    }

    /// Встать на соседний кадр и замереть
    pub fn frame_step(&mut self, by: i32, now: f64) {
        if self.studio.anim.is_none() {
            self.try_on(Some(self.play.anim()), now);
            self.studio.at = f64::from(self.play.anim().time(self.play.start(), now));
        }
        self.studio.speed = 0.0;
        let frames = self.anim().clip().times.len() as i32;
        self.studio.at = f64::from((self.frame(now) as i32 - 1 + by).rem_euclid(frames)) / 30.0;
    }

    /// Клип на экране
    pub fn anim(&self) -> CowAnimation {
        self.studio.anim.unwrap_or(self.play.anim())
    }

    /// Клип от сервера, даже если на экране другой
    pub fn sent(&self) -> CowAnimation {
        self.play.anim()
    }

    /// Кадр клипа на экране, с единицы — как в Blender
    pub fn frame(&self, now: f64) -> usize {
        let t = self.studio.anim.map_or_else(|| f64::from(self.play.anim().time(self.play.start(), now)), |_| self.studio.at);
        (t * 30.0 + 1e-3).floor() as usize + 1
    }

    /// Что на экране, словами: для отладки
    pub fn about(&self, now: f64) -> String {
        let (anim, frame) = (self.anim(), self.frame(now));
        let face = self.expression().map_or("два сразу или ни одного!", Expression::name);
        format!(
            "{} · кадр {frame} из {} · {:.2} с из {:.2}\nлицо: {face} · от сервера: {}",
            anim.name(),
            anim.clip().times.len(),
            (frame - 1) as f64 / 30.0,
            anim.duration(),
            self.sent().name()
        )
    }

    pub fn expression(&self) -> Option<Expression> {
        COW.expression(&self.pose)
    }

    pub fn lying(&self) -> bool {
        lies(self.play.anim())
    }

    /// Коробка, в которую целятся, — у взрослой, в системе зверя: по клипу на экране
    pub fn hitbox(&self) -> Hitbox {
        BOXES[usize::from(lies(self.anim()))]
    }

    /// Пора мычать: в клипе открылся рот. true — один раз за клип
    pub fn moos(&mut self, now: f64) -> bool {
        static OPENS: LazyLock<f64> = LazyLock::new(|| Expression::Yawn.starts(CowAnimation::Moo).unwrap_or(0.0));
        let start = self.play.start();
        let opens = self.play.anim() == CowAnimation::Moo && (self.mooed - start).abs() > 0.1 && now >= start + *OPENS;
        if opens {
            self.mooed = start;
        }
        // Увидели уже замолчавшую — вдогонку не мычит
        opens && now < start + *OPENS + 0.5
    }

    /// Поза и матрицы в момент `now`
    pub fn step(&mut self, now: f64) {
        self.play.step(now);
        self.pose = self.play.pose;
        let s = &mut self.studio;
        if let Some(anim) = s.anim {
            // Выбранный клип повторяется, даже если он разовый: его рассматривают
            s.at += (now - s.last) * s.speed;
            if s.speed > 0.0 && s.at > anim.duration() {
                s.at %= anim.duration();
            }
            s.last = now;
            COW.sample(anim.clip(), s.at as f32, &mut self.pose);
        }
        if let Some(face) = s.face {
            COW.wear(&mut self.pose, face);
        }
        COW.solve(&self.pose, &mut self.bones);
        COW.skin(&self.bones, &mut self.skin);
    }

    /// Скелет: от родителя к кости, в системе модели. Спрятанные кости — в тысячную размера — не видны
    pub fn sticks(&self) -> impl Iterator<Item = (DVec3, DVec3)> {
        let shown = |n: usize| self.pose[n].size.min_element() > 0.5;
        COW.joints.iter().enumerate().filter_map(move |(n, j)| {
            let from = j.parent.filter(|_| shown(n))?;
            Some((self.bones[from].translation.as_dvec3(), self.bones[n].translation.as_dvec3()))
        })
    }

    /// Не в кадре: клип идёт дальше, а переходить потом будет не из чего
    pub fn hide(&mut self) {
        self.play.cut();
    }
}

fn lies(anim: CowAnimation) -> bool {
    matches!(anim, CowAnimation::LieDown | CowAnimation::Sleep)
}

/// Место всей коровы. В файле она смотрит вдоль +Z, а звери игры при нулевом повороте — вдоль −Z: разворот на полкруга,
/// не отражение. Размер — один по всем осям
pub fn place(at: DVec3, yaw: f64, size: f64) -> DAffine3 {
    let turn = DQuat::from_rotation_y(yaw + std::f64::consts::PI);
    DAffine3::from_scale_rotation_translation(DVec3::splat(SCALE * size), turn, at)
}
