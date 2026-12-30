//! Топливо в горящем костре: сколько осталось, какая это доля и с какой силой он горит. Часы — у сервера, он хранит,
//! когда костёр погаснет; игроку приходит остаток.

use super::{Survival, add_fuel};
use crate::config::LIGHT_CAMPFIRE;

/// Догорающий костёр: такая доля от полного огня, света, искр и треска
pub const WEAK: f64 = 0.5;

/// Запас костра на сервере
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Fuel {
    /// Когда погаснет, мс по часам сервера
    pub until: f64,
    /// Самый большой запас с тех пор, как разожгли, с: от него считается доля
    pub full: f64,
}

impl Fuel {
    /// Подбросили на `seconds` секунд
    pub fn add(&mut self, now: f64, seconds: f64, cfg: &Survival) {
        self.until = add_fuel(self.until, now, seconds, cfg);
        self.full = self.full.max(self.burn(now).left);
    }

    pub fn burn(&self, now: f64) -> Burn {
        Burn { left: ((self.until - now) / 1000.0).max(0.0), full: self.full }
    }
}

/// Остаток, каким его видит игрок, с
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Burn {
    pub left: f64,
    pub full: f64,
}

impl Burn {
    /// Прошло `dt` секунд
    pub fn step(&mut self, dt: f64) {
        self.left = (self.left - dt).max(0.0);
    }

    /// Доля топлива, 0…1
    pub fn share(&self) -> f64 {
        if self.full > 0.0 { (self.left / self.full).clamp(0.0, 1.0) } else { 0.0 }
    }

    /// Минуты и секунды для часов: 0:00 — только когда всё сгорело
    pub fn clock(&self) -> [u32; 2] {
        let secs = self.left.ceil() as u32;
        [secs / 60, secs % 60]
    }
}

/// Сила огня по доле топлива: от [`WEAK`] до 1
pub fn strength(share: f64) -> f64 {
    WEAK + (1.0 - WEAK) * share.clamp(0.0, 1.0)
}

/// Уровень света костра. Это только картинка: враги и посевы на сервере считают костёр горящим в полную силу
pub fn light(share: f64) -> u8 {
    (f64::from(LIGHT_CAMPFIRE) * strength(share)).round() as u8
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::survival::SURVIVAL;

    #[test]
    fn counts_down_the_same_at_any_frame_rate() {
        let start = Burn { left: 90.0, full: 90.0 };
        for fps in [7.0, 60.0, 240.0] {
            let mut b = start;
            (0..(fps * 45.0) as usize).for_each(|_| b.step(1.0 / fps));
            assert!((b.left - 45.0).abs() < 1e-6, "{fps} кадров: {}", b.left);
            assert!((b.share() - 0.5).abs() < 1e-6);
            b.step(0.0);
            assert!((b.left - 45.0).abs() < 1e-6, "на паузе время стоит");
            b.step(1000.0);
            assert_eq!((b.left, b.share()), (0.0, 0.0), "меньше нуля не бывает");
        }
    }

    #[test]
    fn fuel_adds_up() {
        let (cfg, mut f) = (&SURVIVAL, Fuel::default());
        f.add(1000.0, 90.0, cfg);
        assert_eq!(f.burn(1000.0), Burn { left: 90.0, full: 90.0 });
        // Почти догорел, подбросили палку: времени стало больше, но костёр всё ещё слабый
        f.add(81_000.0, 15.0, cfg);
        assert_eq!(f.burn(81_000.0), Burn { left: 25.0, full: 90.0 });
        // Угля больше, чем было когда-либо: теперь доля — от нового запаса
        f.add(81_000.0, 180.0, cfg);
        assert_eq!(f.burn(81_000.0), Burn { left: 205.0, full: 205.0 });
        (0..9).for_each(|_| f.add(81_000.0, 180.0, cfg));
        assert_eq!(f.burn(81_000.0).left, cfg.fire.max_burn, "больше предела не набрать");
        assert_eq!(f.burn(9e9).left, 0.0);
    }

    #[test]
    fn clock_face() {
        let at = |left| Burn { left, full: 600.0 }.clock();
        assert_eq!(at(105.0), [1, 45]);
        assert_eq!(at(104.2), [1, 45], "неполная секунда ещё идёт");
        assert_eq!((at(600.0), at(60.0), at(59.0)), ([10, 0], [1, 0], [0, 59]));
        assert_eq!((at(0.3), at(0.0)), ([0, 1], [0, 0]));
    }

    #[test]
    fn a_dying_fire_is_weaker() {
        assert_eq!((strength(1.0), strength(0.0)), (1.0, WEAK));
        assert_eq!(light(1.0), LIGHT_CAMPFIRE);
        assert!((0..100).all(|i| light(f64::from(i) / 100.0) <= light(f64::from(i + 1) / 100.0)));
        assert_eq!(Burn { left: 5.0, full: 0.0 }.share(), 0.0);
    }
}
