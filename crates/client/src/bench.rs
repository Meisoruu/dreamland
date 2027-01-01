//! Проверка FPS: ход, счёт кадров и текст отчёта — как в прежней игре, чтобы числа можно было ставить рядом.

use std::f64::consts::TAU;

use crate::binds::{Binds, Press};
use crate::pilot::{Keys, Pilot};
use crate::session::Session;

/// Не меньше столько ждём, пока мир успокоится, с
const SETTLE: f64 = 2.5;
/// Дольше чанки не ждём: на слабом компьютере очередь может не опустеть
const SETTLE_MAX: f64 = 25.0;
/// Полный оборот на месте
const LOOK: f64 = 8.0;
/// Дольше этого высоту не набираем, с
const RISE_MAX: f64 = 8.0;
/// Полёт на полной скорости: мир всё время достраивается
const FLY: f64 = 14.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Summary {
    pub frames: usize,
    pub fps: f64,
    /// FPS на худшем проценте кадров: по нему видно рывки, которых не видно в среднем
    pub low: f64,
    pub gap_max: f64,
    pub work: f64,
    pub work_max: f64,
}

fn mean(list: &[f64]) -> f64 {
    list.iter().sum::<f64>() / list.len().max(1) as f64
}

/// `gaps` — промежутки между кадрами, мс; `works` — сколько из них кадр готовила игра
pub fn summarize(gaps: &[f64], works: &[f64]) -> Option<Summary> {
    if gaps.is_empty() {
        return None;
    }
    let mut sorted = gaps.to_vec();
    sorted.sort_by(|a, b| b.total_cmp(a));
    let worst = &sorted[..gaps.len().div_ceil(100)];
    Some(Summary {
        frames: gaps.len(),
        fps: 1000.0 / mean(gaps),
        low: 1000.0 / mean(worst),
        gap_max: sorted[0],
        work: mean(works),
        work_max: works.iter().copied().fold(0.0, f64::max),
    })
}

/// Что значат числа — одной строкой
pub fn verdict(s: &Summary) -> &'static str {
    if s.fps < 30.0 {
        "Игре тяжело: уменьшите дальность прорисовки и качество графики."
    } else if s.low < 25.0 {
        "В среднем хорошо, но бывают рывки: попробуйте меньшую дальность прорисовки."
    } else if s.fps < 60.0 {
        "Играть можно. Для плавности снизьте качество графики или дальность."
    } else {
        "Игра идёт плавно."
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Settle,
    Look,
    /// Набирает высоту на месте: в счёт не идёт
    Rise,
    Fly,
    Done,
}

impl Stage {
    pub fn name(self) -> &'static str {
        match self {
            Self::Look => "Осмотр на месте",
            Self::Rise => "Набор высоты, не в счёт",
            _ => "Полёт, мир достраивается",
        }
    }
}

#[derive(Debug)]
pub struct Check {
    pub stage: Stage,
    t: f64,
    /// Осмотр и полёт: промежутки между кадрами и работа игры, мс
    samples: [(Vec<f64>, Vec<f64>); 2],
    calls: u32,
    triangles: u32,
    /// Полёт у сервера уже попросили
    asked: bool,
    /// Куда смотрел в начале осмотра
    from: Option<f64>,
    /// Поднялся, впереди свободно
    high: bool,
    pilot: Pilot,
}

impl Default for Check {
    fn default() -> Self {
        Self::new()
    }
}

impl Check {
    pub fn new() -> Self {
        Self {
            stage: Stage::Settle,
            t: 0.0,
            samples: Default::default(),
            calls: 0,
            triangles: 0,
            asked: false,
            from: None,
            high: false,
            pilot: Pilot::default(),
        }
    }

    /// Управление камерой в этом кадре — вместо клавиш и мыши
    pub fn steer(&mut self, s: &mut Session, binds: &mut Binds, dt: f64) {
        if !std::mem::replace(&mut self.asked, true) {
            s.command("/fly");
        }
        let p = &mut s.player;
        p.pitch = -0.12;
        if self.stage == Stage::Look {
            self.from.get_or_insert(p.yaw);
            p.yaw += dt * TAU / LOOK;
        }
        let mut hold = |code: &str, on: bool| {
            let press = Press { code, ctrl: true, alt: false, shift: true };
            if on { binds.down(&press) } else { binds.up(&press) }
        };
        if !matches!(self.stage, Stage::Rise | Stage::Fly) {
            for code in ["KeyW", "ControlLeft", "Space", "ShiftLeft"] {
                hold(code, false);
            }
            return;
        }
        p.fly = p.fly_allowed;
        p.pitch = -0.3;
        // Ровно полный оборот: путь каждый раз один и тот же, и числа можно сравнивать
        if let Some(from) = self.from.take() {
            p.yaw = from + TAU;
        }
        let g = &s.world.generator;
        // Пока сервер не разрешил полёт, стоим: пешком упёрся бы в первый же склон
        let Keys { forward, up, down } =
            if p.fly { self.pilot.keys(&s.world, |x, z| g.column(x, z).h.max(g.sea), p.pos, p.yaw) } else { Keys::default() };
        self.high |= forward;
        for (code, on) in [("KeyW", forward), ("ControlLeft", true), ("Space", up), ("ShiftLeft", down)] {
            hold(code, on);
        }
    }

    /// Кадр показан. `gap` — мс с прошлого кадра, `work` — сколько из них его готовила игра, `ready` — мир вокруг собран.
    /// Возвращает `true`, когда началась следующая часть
    pub fn frame(&mut self, gap: f64, work: f64, (calls, triangles): (u32, u32), ready: bool) -> bool {
        self.t += gap / 1000.0;
        let (samples, long) = match self.stage {
            Stage::Done => return false,
            Stage::Settle => {
                let go = self.t >= SETTLE && (ready || self.t >= SETTLE_MAX);
                if go {
                    (self.stage, self.t) = (Stage::Look, 0.0);
                }
                return go;
            }
            Stage::Rise => {
                let go = self.high || self.t >= RISE_MAX;
                if go {
                    (self.stage, self.t) = (Stage::Fly, 0.0);
                }
                return go;
            }
            Stage::Look => (&mut self.samples[0], LOOK),
            Stage::Fly => (&mut self.samples[1], FLY),
        };
        samples.0.push(gap);
        samples.1.push(work);
        self.calls = self.calls.max(calls);
        self.triangles = self.triangles.max(triangles);
        let over = self.t >= long;
        if over {
            (self.stage, self.t) = (if self.stage == Stage::Look { Stage::Rise } else { Stage::Done }, 0.0);
        }
        over
    }

    /// Сколько секунд осталось; пока мир собирается — неизвестно
    pub fn left(&self) -> Option<f64> {
        match self.stage {
            Stage::Settle => None,
            Stage::Look => Some(LOOK - self.t + FLY),
            Stage::Rise => Some(FLY),
            Stage::Fly => Some(FLY - self.t),
            Stage::Done => Some(0.0),
        }
    }

    /// Осмотр, полёт
    pub fn parts(&self) -> [Option<Summary>; 2] {
        self.samples.each_ref().map(|(gaps, works)| summarize(gaps, works))
    }

    pub fn total(&self) -> Option<Summary> {
        let [look, fly] = &self.samples;
        summarize(&[&look.0[..], &fly.0[..]].concat(), &[&look.1[..], &fly.1[..]].concat())
    }

    /// `about` — строки «название: значение» о компьютере и настройках
    pub fn report(&self, about: &[(&str, String)]) -> String {
        let line = |s: Option<Summary>| {
            s.map_or("кадров нет".into(), |s| {
                format!(
                    "средний {:.0} FPS, худший 1% кадров {:.0} FPS, самый долгий кадр {:.1} мс, игра готовит кадр {:.1} мс (худший {:.1}), кадров {}",
                    s.fps, s.low, s.gap_max, s.work, s.work_max, s.frames
                )
            })
        };
        let mut text = format!("--- проверка FPS ---\nВсего: {}\n", line(self.total()));
        for (stage, (gaps, works)) in [Stage::Look, Stage::Fly].into_iter().zip(&self.samples) {
            text += &format!("{}: {}\n", stage.name(), line(summarize(gaps, works)));
        }
        text += &format!("Больше всего за кадр: draw calls {}, треугольников {}\n", self.calls, self.triangles);
        for (name, value) in about {
            text += &format!("{name}: {value}\n");
        }
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn worst_percent_shows_stutter() {
        let mut gaps = vec![10.0; 198];
        gaps.extend([110.0, 90.0]);
        let s = summarize(&gaps, &[4.0; 200]).unwrap();
        assert!((s.fps - 200.0 / 2.18).abs() < 1e-6);
        assert_eq!((s.low, s.gap_max, s.work), (10.0, 110.0, 4.0), "два худших кадра, в среднем 100 мс");
        assert_eq!(summarize(&[], &[]), None);
        let say = |fps, low| verdict(&Summary { fps, low, ..s });
        assert!(say(20.0, 15.0).contains("тяжело"));
        assert!(say(90.0, 12.0).contains("рывки"));
        assert!(say(140.0, 70.0).contains("плавно"));
    }

    #[test]
    fn waits_looks_around_flies() {
        let mut check = Check::new();
        let stats = (300, 9000);
        let mut run = |sec: f64, gap: f64, ready| {
            let mut stages = Vec::new();
            let mut t = 0.0;
            while t < sec * 1000.0 {
                if check.frame(gap, 5.0, stats, ready) {
                    stages.push(check.stage);
                }
                t += gap;
            }
            stages
        };
        assert_eq!(run(5.0, 20.0, false), []);
        assert_eq!(run(0.02, 20.0, true), [Stage::Look]);
        assert_eq!(run(LOOK + 0.04, 20.0, true), [Stage::Rise]); // с запасом на сложение дробей
        assert_eq!(run(RISE_MAX, 20.0, true), [Stage::Fly], "не взлетел — всё равно меряет");
        assert_eq!(run(FLY + 3.0, 10.0, true), [Stage::Done]);
        let text = check.report(&[("Видеокарта", "Тест".into())]);
        assert!(
            text.contains("Осмотр на месте: средний 50 FPS") && text.contains("мир достраивается: средний 100 FPS"),
            "{text}"
        );
        assert!(text.contains("Видеокарта: Тест"));

        let mut slow = Check::new(); // мир не успевает — всё равно начинает
        while slow.stage == Stage::Settle {
            slow.frame(100.0, 5.0, stats, false);
        }
        assert!((0.0..0.2).contains(&slow.t));
    }
}
