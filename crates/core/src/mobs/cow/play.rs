//! Проигрывание клипов коровы. Поза — только от общего времени: кадров в секунду может быть сколько угодно, а у всех
//! игроков корова в один и тот же миг стоит одинаково.

use super::model::{COW, CowAnimation, Local, Pose};

/// За столько секунд поза переходит в другую, если клипы сами не сошлись
pub const FADE: f64 = 0.2;
/// Позы сошлись: перехода не нужно. Швы Eat_Start → Eat_Loop, LieDown → Sleep и подобные автор свёл сам
const NEAR: (f32, f32, f32) = (0.04, 3.0, 0.04);

impl CowAnimation {
    /// Что идёт следом за разовым клипом само; None — держит последнюю позу и ждёт
    pub fn next(self) -> Option<Self> {
        match self {
            Self::EatStart => Some(Self::EatLoop),
            Self::LieDown => Some(Self::Sleep),
            Self::Hurt => Some(Self::Scared),
            Self::Scared => Some(Self::Run),
            Self::Jump | Self::Death => None,
            a if a.looped() => None,
            _ => Some(Self::Idle),
        }
    }

    /// Какой клип идёт в момент `now` и когда он начался, если `self` начался в `start`: разовый, доиграв, уступает
    /// следующему. По этому правилу живут и сервер, и клиенты — поэтому швы не ждут сообщений по сети
    pub fn settled(self, start: f64, now: f64) -> (Self, f64) {
        let (mut anim, mut start) = (self, start);
        while let Some(next) = anim.next().filter(|_| now >= start + anim.duration()) {
            start += anim.duration();
            anim = next;
        }
        (anim, start)
    }

    /// Секунда клипа в момент `now`
    pub fn time(self, start: f64, now: f64) -> f32 {
        let (t, all) = ((now - start).max(0.0), self.duration());
        (if self.looped() { t % all } else { t.min(all) }) as f32
    }
}

fn near(a: &Local, b: &Local) -> bool {
    a.at.distance(b.at) < NEAR.0
        && a.turn.angle_between(b.turn).to_degrees() < NEAR.1
        && (a.size - b.size).abs().max_element() < NEAR.2
}

/// Что играет одна корова. Модель и клипы у всех общие, своё — только это
#[derive(Clone, Debug)]
pub struct Playback {
    anim: CowAnimation,
    start: f64,
    /// Поза, из которой переходим, и с какого момента
    from: Pose,
    fade: Option<f64>,
    pub pose: Pose,
}

impl Playback {
    pub fn new(anim: CowAnimation, start: f64) -> Self {
        let rest = COW.rest();
        Self { anim, start, from: rest, fade: None, pose: rest }
    }

    pub fn anim(&self) -> CowAnimation {
        self.anim
    }

    pub fn start(&self) -> f64 {
        self.start
    }

    /// Переходит ли сейчас из одной позы в другую
    pub fn fading(&self) -> bool {
        self.fade.is_some()
    }

    /// Включить клип, начавшийся в `start`. Тот же самый заново не начинается
    pub fn play(&mut self, anim: CowAnimation, start: f64, now: f64) {
        let (anim, start) = anim.settled(start, now);
        // По сети время идёт сотыми долями секунды. Следующий клип игра включила сама, но начало у всех одно — серверное
        if anim == self.anim && (start - self.start).abs() < 0.02 {
            self.start = start;
            return;
        }
        self.sample(now);
        self.from = self.pose;
        (self.anim, self.start) = (anim, start);
        COW.sample(anim.clip(), anim.time(start, now), &mut self.pose);
        let met = |((a, b), j): ((&Local, &Local), &super::model::Joint)| j.discrete || near(a, b);
        self.fade = if self.from.iter().zip(&self.pose).zip(&COW.joints).all(met) { None } else { Some(now) };
    }

    /// Поза в момент `now`
    pub fn step(&mut self, now: f64) {
        let (anim, start) = self.anim.settled(self.start, now);
        if anim != self.anim {
            self.play(anim, start, now);
        }
        self.sample(now);
    }

    /// Не показывали — и переходить не из чего
    pub fn cut(&mut self) {
        self.fade = None;
    }

    fn sample(&mut self, now: f64) {
        COW.sample(self.anim.clip(), self.anim.time(self.start, now), &mut self.pose);
        let Some(since) = self.fade else { return };
        let k = ((now - since) / FADE).clamp(0.0, 1.0);
        if k >= 1.0 {
            self.fade = None;
            return;
        }
        let k = (k * k * (3.0 - 2.0 * k)) as f32;
        for ((to, from), joint) in self.pose.iter_mut().zip(&self.from).zip(&COW.joints) {
            // Лицо меняется разом, как в исходнике: двух масок не видно ни на миг
            if !joint.discrete {
                *to = from.toward(to, k);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::faces::Expression;
    use super::*;

    /// Все клипы на разной частоте кадров: в одно и то же время — одна и та же поза, и длится клип одинаково
    #[test]
    fn cow_clips_do_not_depend_on_frame_rate() {
        for anim in CowAnimation::ALL {
            let run = |fps: u32| {
                let mut p = Playback::new(anim, 100.0);
                // Полсекунды шага — чтобы проверка попадала на кадры при любой частоте
                let frames = (anim.duration() * 2.0).ceil() as u32 * fps / 2;
                let mut out = Vec::new();
                for i in 0..=frames {
                    p.step(100.0 + f64::from(i) / f64::from(fps));
                    if i % (fps / 2) == 0 {
                        out.push((p.anim(), p.pose));
                    }
                }
                out
            };
            let base = run(30);
            for fps in [60, 144, 240] {
                for (a, b) in base.iter().zip(&run(fps)) {
                    assert_eq!(a.0, b.0, "{anim:?} при {fps} к/с");
                    // Переход между клипами начинается на первом кадре после шва — он и отличается
                    if a.0 == anim {
                        assert!(a.1.iter().zip(&b.1).all(|(a, b)| a == b), "{anim:?} при {fps} к/с");
                    }
                }
            }
        }
    }

    #[test]
    fn cow_seams_made_in_blender_need_no_fade() {
        use CowAnimation as A;
        let seam = |a: A, b: A| {
            let mut p = Playback::new(a, 0.0);
            let end = a.duration();
            p.step(end - 1e-6);
            p.play(b, end, end);
            p.fading()
        };
        for (a, b) in [(A::EatStart, A::EatLoop), (A::EatLoop, A::EatEnd), (A::LieDown, A::Sleep), (A::Sleep, A::WakeUp)] {
            assert!(!seam(a, b), "{a:?} → {b:?}");
        }
        for a in [A::EatEnd, A::WakeUp, A::Moo, A::Curious, A::LickNose, A::ShakeBody, A::TailSwish, A::IdleLookAround, A::Jump] {
            assert!(!seam(a, A::Idle), "{a:?} → Idle");
            // Встаёт она лёжа, а дожёвывает с опущенной головой: с Idle эти двое не начинаются
            assert_eq!(seam(A::Idle, a), matches!(a, A::EatEnd | A::WakeUp), "Idle → {a:?}");
        }
        assert!(!seam(A::Hurt, A::Scared) && seam(A::Scared, A::Run) && seam(A::EatEnd, A::Chew));
    }

    /// Циклы замыкаются: последняя поза — та же, что первая
    #[test]
    fn cow_loops_are_closed() {
        for anim in CowAnimation::ALL.into_iter().filter(|a| a.looped()) {
            let (mut a, mut b) = (COW.rest(), COW.rest());
            COW.sample(anim.clip(), 0.0, &mut a);
            COW.sample(anim.clip(), anim.clip().duration, &mut b);
            for (i, (a, b)) in a.iter().zip(&b).enumerate() {
                let off = a.at.distance(b.at).max(a.turn.angle_between(b.turn)).max(a.size.distance(b.size));
                assert!(off < 2e-3, "{anim:?}, {}: {off}", COW.joints[i].name);
            }
        }
    }

    /// Переходы между любыми клипами: лицо всегда одно, и оно — от нового клипа; тело не прыгает
    #[test]
    fn cow_has_one_face_even_between_clips() {
        for a in CowAnimation::ALL {
            for b in CowAnimation::ALL.into_iter().filter(|&b| b != a) {
                let mut p = Playback::new(a, 0.0);
                p.step(0.31);
                let before = p.pose;
                p.play(b, 0.31, 0.31);
                p.step(0.31);
                for ((x, y), j) in before.iter().zip(&p.pose).zip(&COW.joints) {
                    assert!(j.discrete || near(x, y), "{a:?} → {b:?}: {} прыгнула", j.name);
                }
                for i in 0..30 {
                    p.step(0.31 + f64::from(i) * 0.01);
                    let mut pure = COW.rest();
                    COW.sample(p.anim().clip(), p.anim().time(p.start(), 0.31 + f64::from(i) * 0.01), &mut pure);
                    let face = COW.expression(&p.pose);
                    assert!(face.is_some() && face == COW.expression(&pure), "{a:?} → {b:?}");
                    assert_eq!(COW.pupils(&p.pose), COW.pupils(&pure));
                }
                assert!(!p.fading(), "{a:?} → {b:?}: переход не кончился");
            }
        }
    }

    #[test]
    fn every_cow_face_is_shown_by_its_clip() {
        for e in Expression::ALL {
            let (anim, frame) = e.sample();
            let mut pose = COW.rest();
            COW.sample(anim.clip(), ((frame - 1) as f64 / 30.0) as f32, &mut pose);
            assert_eq!(COW.expression(&pose), Some(e));
            assert!(e.starts(anim).is_some());
            // То же лицо поверх чужого клипа: одно, со своими зрачками
            let pupils = COW.pupils(&pose);
            COW.sample(CowAnimation::Run.clip(), 0.1, &mut pose);
            COW.wear(&mut pose, e);
            assert_eq!((COW.expression(&pose), COW.pupils(&pose)), (Some(e), pupils));
        }
    }

    /// Один игрок дождался шва сам, другой узнал о новом клипе от сервера: начало у них одно, и поза одна
    #[test]
    fn cow_starts_where_the_server_said() {
        use CowAnimation as A;
        let (mut early, mut late) = (Playback::new(A::TailSwish, 10.0), Playback::new(A::TailSwish, 10.0));
        let (end, now) = (10.0 + A::TailSwish.duration(), 11.4);
        let told = (end * 100.0).round() / 100.0;
        assert!(told != end, "шов попал ровно на сотую — проверка пустая");
        early.step(end + 0.01);
        assert_eq!(early.anim(), A::Idle);
        for p in [&mut early, &mut late] {
            p.play(A::Idle, told, now);
            p.step(now);
            p.step(now + 1.0);
        }
        assert_eq!(early.start(), late.start());
        assert!(early.pose == late.pose);
    }

    /// Две коровы в разное время играют каждая своё
    #[test]
    fn cows_play_apart() {
        let (mut a, mut b) = (Playback::new(CowAnimation::Walk, 0.0), Playback::new(CowAnimation::Idle, 0.4));
        a.step(1.0);
        let was = a.pose;
        b.play(CowAnimation::Death, 1.0, 1.0);
        b.step(1.5);
        a.step(1.0);
        assert!(was == a.pose && a.anim() == CowAnimation::Walk && b.anim() == CowAnimation::Death);
        // Смерть — навсегда: клип держит последнюю позу
        b.step(500.0);
        let last = b.pose;
        b.step(900.0);
        assert!(b.anim() == CowAnimation::Death && last == b.pose);
    }
}
