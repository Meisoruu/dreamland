//! Качество графики. «Авто» начинает с высокого и только понижает: качество, которое то растёт, то падает, раздражает.

/// Замеры идут раз в секунду: сперва даём игре разогреться
const WARM_UP: u32 = 4;
/// Сколько замеров решают в первый раз и потом
const FIRST: usize = 5;
const AGAIN: usize = 12;
/// К чему стремимся, если предела в настройках нет
const GOAL: f64 = 60.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    Low,
    Medium,
    High,
}

impl Level {
    pub fn name(self) -> &'static str {
        match self {
            Self::Low => "низкая",
            Self::Medium => "средняя",
            Self::High => "высокая",
        }
    }
}

#[derive(Debug)]
struct Auto {
    level: Level,
    seconds: u32,
    samples: Vec<f64>,
    need: usize,
}

#[derive(Debug, Default)]
pub struct Graphics {
    auto: Option<Auto>,
    mode: String,
    /// Карта встроена в процессор: «Авто» начинает со среднего и может дойти до низкого
    weak: bool,
}

impl Graphics {
    pub fn card(&mut self, weak: bool) {
        if self.weak != weak {
            *self = Self { weak, ..Self::default() };
        }
    }

    /// Уровень, который действует сейчас. `mode` — из настроек
    pub fn level(&mut self, mode: &str) -> Level {
        if self.mode != mode {
            self.mode = mode.into();
            let level = if self.weak { Level::Medium } else { Level::High };
            self.auto = (mode == "auto").then(|| Auto { level, seconds: 0, samples: Vec::new(), need: FIRST });
        }
        match (&self.auto, mode) {
            (Some(a), _) => a.level,
            (_, "high") => Level::High,
            (_, "medium") => Level::Medium,
            _ => Level::Low,
        }
    }

    pub fn describe(&self) -> String {
        match &self.auto {
            Some(a) => format!("{} (авто)", a.level.name()),
            None => match self.mode.as_str() {
                "high" => Level::High.name().into(),
                "medium" => Level::Medium.name().into(),
                _ => Level::Low.name().into(),
            },
        }
    }

    /// Раз в секунду: сколько кадров было. `calm` — идёт обычная игра, замеру можно верить. true — уровень понизился
    pub fn tick(&mut self, fps: f64, limit: u32, calm: bool) -> bool {
        let Some(a) = &mut self.auto else { return false };
        if !calm {
            a.samples.clear();
            return false;
        }
        a.seconds += 1;
        if a.seconds <= WARM_UP {
            return false;
        }
        a.samples.push(fps);
        if a.samples.len() < a.need {
            return false;
        }
        let mean = a.samples.iter().sum::<f64>() / a.samples.len() as f64;
        a.samples.clear();
        a.need = AGAIN;
        let goal = if limit == 0 { GOAL } else { f64::from(limit).min(GOAL) };
        let lowest = if self.weak { Level::Low } else { Level::Medium };
        if mean >= goal * 0.9 || a.level <= lowest {
            return false;
        }
        let was = a.level;
        let next = if was == Level::High { Level::Medium } else { Level::Low };
        (a.level, a.need) = (next, FIRST);
        log::info!("Графика «Авто»: {mean:.0} FPS на уровне «{}» — ставлю «{}»", was.name(), a.level.name());
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_only_goes_down() {
        let mut g = Graphics::default();
        assert_eq!(g.level("auto"), Level::High);
        let run = |g: &mut Graphics, fps, n| (0..n).filter(|_| g.tick(fps, 60, true)).count();
        assert_eq!(run(&mut g, 20.0, WARM_UP + 4), 0, "первые секунды не в счёт");
        assert_eq!((run(&mut g, 60.0, 1), g.level("auto")), (1, Level::Medium), "в среднем 28 из 60");
        assert_eq!((run(&mut g, 5.0, 40), g.level("auto")), (0, Level::Medium), "ниже средней на компьютере не опускаемся");
        assert_eq!((run(&mut g, 300.0, 40), g.level("auto")), (0, Level::Medium), "и не поднимаемся");
        assert_eq!(g.describe(), "средняя (авто)");
        assert_eq!((g.level("low"), g.describe()), (Level::Low, "низкая".into()));
        assert_eq!(
            (g.level("auto"), run(&mut g, 55.0, 60)),
            (Level::High, 0),
            "выбрали снова — начинаем с высокой; 55 из 60 хватает"
        );
        assert_eq!((g.level("auto"), g.tick(1.0, 30, false)), (Level::High, false));
        let slow = (0..60).filter(|_| g.tick(28.0, 30, true)).count();
        assert_eq!((slow, g.level("auto")), (0, Level::High), "предел 30 — и 28 хорошо");

        g.card(true);
        assert_eq!((g.level("auto"), run(&mut g, 60.0, 40)), (Level::Medium, 0), "встроенная начинает со средней");
        assert_eq!((run(&mut g, 20.0, 60), g.level("auto")), (1, Level::Low));
    }
}
