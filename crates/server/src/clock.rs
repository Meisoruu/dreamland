//! Игровые часы: идут, только пока мир не на паузе.

/// Время — в миллисекундах; настоящее время подсказывает тот, кто зовёт
#[derive(Clone, Copy, Debug, Default)]
pub struct Clock {
    last: f64,
    time: f64,
    paused: bool,
    /// Первый шаг после паузы ничего не добавляет: пауза в игру не входит
    skip: bool,
}

impl Clock {
    pub fn new(real: f64) -> Self {
        Self { last: real, ..Self::default() }
    }
    pub fn now(&self) -> f64 {
        self.time
    }
    pub fn paused(&self) -> bool {
        self.paused
    }
    pub fn reset(&mut self, real: f64) {
        self.last = real;
        self.skip = false;
    }
    /// Сколько секунд прошло в игре. Часы компьютера перевели назад — нисколько
    pub fn step(&mut self, real: f64) -> f64 {
        let dt = if self.paused || self.skip { 0.0 } else { (real - self.last).max(0.0) };
        self.skip = false;
        self.last = real;
        self.time += dt;
        dt / 1000.0
    }
    pub fn pause(&mut self, on: bool, real: f64) {
        self.last = real;
        self.skip |= self.paused && !on;
        self.paused = on;
    }
}
