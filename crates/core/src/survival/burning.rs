//! Горение игрока: контакт с пламенем наносит периодический урон и продлевает горение, вода тушит сразу.

use super::Fire;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Burning {
    /// Сколько ещё гореть, с
    pub remaining: f64,
    pub contact_time: f64,
    pub damage_time: f64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Burn {
    pub hits: Vec<i32>,
    pub burning: bool,
    /// Только что потушен водой
    pub extinguished: bool,
}

impl Burning {
    /// Вспыхнуть от первого же касания: следующий шаг сразу обожжёт и подожжёт. Кто уже горит, тому без разницы
    pub fn ignite(&mut self, cfg: &Fire) {
        if self.remaining <= 0.0 {
            self.contact_time = cfg.contact_every;
        }
    }

    pub fn step(&mut self, dt: f64, touching: bool, wet: bool, cfg: &Fire) -> Burn {
        let dt = if dt.is_finite() { dt.max(0.0) } else { 0.0 };
        let mut hits = Vec::new();
        let was = self.remaining > 0.0;
        self.remaining = self.remaining.min(cfg.burn_seconds); // надел панцирь — пламя сразу гаснет
        if wet {
            *self = Self::default();
            return Burn { hits, burning: false, extinguished: was };
        }
        if touching {
            self.contact_time += dt;
            while self.contact_time >= cfg.contact_every {
                self.contact_time -= cfg.contact_every;
                hits.push(cfg.contact_damage);
                self.remaining = cfg.burn_seconds;
            }
        } else {
            self.contact_time = 0.0;
        }
        if self.remaining > 0.0 {
            self.remaining = (self.remaining - dt).max(0.0);
            self.damage_time += dt;
            while self.damage_time >= cfg.burn_every && self.remaining > 0.0 {
                self.damage_time -= cfg.burn_every;
                hits.push(cfg.burn_damage);
            }
            if self.remaining == 0.0 {
                self.damage_time = 0.0;
            }
        }
        Burn { hits, burning: self.remaining > 0.0, extinguished: false }
    }
}
