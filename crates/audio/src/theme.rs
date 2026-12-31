//! Песня меню: длинная запись читается по ходу игры, а не целиком в память.

use std::collections::VecDeque;

use nanomp3::SliceReader;

/// Средняя громкость: рядом с шагами и щелчками музыка слышна, но не заглушает их
const LEVEL: f32 = 0.9;
/// Вступает и стихает столько секунд
const TURN: f32 = 3.0;

pub struct Theme {
    file: SliceReader<'static, f32>,
    /// Прочитано вперёд на время затихания: по этому запасу видно, что запись кончается
    ahead: VecDeque<[f32; 2]>,
    /// Файл прочитан до конца
    read: bool,
    /// Четыре соседних отсчёта и место между средними двумя
    near: [[f32; 2]; 4],
    at: f64,
    level: f32,
    going: bool,
}

impl Theme {
    pub fn new(song: &'static [u8]) -> Self {
        let file = SliceReader::new(song);
        Self { file, ahead: VecDeque::new(), read: false, near: [[0.0; 2]; 4], at: 0.0, level: 0.0, going: true }
    }

    /// Стихнуть и кончиться
    pub fn stop(&mut self) {
        self.going = false;
    }

    pub fn over(&self) -> bool {
        self.read && self.ahead.is_empty() || !self.going && self.level <= 0.0
    }

    /// Прочитать ещё немного вперёд, пока не накоплен запас: вступать потом легко
    pub fn prepare(&mut self) {
        for _ in 0..2 {
            self.more();
        }
    }

    /// Следующий кусок записи, если запас неполный
    fn more(&mut self) {
        if self.read || self.ahead.len() as f32 > TURN * self.file.sample_rate() as f32 {
            return;
        }
        let two = self.file.channels().is_none_or(|c| c.num() == 2);
        match self.file.read_frame() {
            Ok(Some(list)) if !list.is_empty() => {
                if two {
                    self.ahead.extend(list.as_chunks().0);
                } else {
                    self.ahead.extend(list.iter().map(|&v| [v; 2]));
                }
            }
            _ => self.read = true,
        }
    }

    /// Следующий отсчёт в частоте карты
    pub fn next(&mut self, rate: f32) -> [f32; 2] {
        let hz = self.file.sample_rate() as f32;
        let left = if self.read { self.ahead.len() as f32 / (TURN * hz) } else { 1.0 };
        let goal = if self.going { left.min(1.0) } else { 0.0 };
        let step = 1.0 / (TURN * rate);
        self.level = if self.level < goal { (self.level + step).min(goal) } else { (self.level - step).max(goal) };
        self.at += f64::from(hz) / f64::from(rate);
        while self.at >= 1.0 {
            self.at -= 1.0;
            self.more();
            self.near = [self.near[1], self.near[2], self.near[3], self.ahead.pop_front().unwrap_or_default()];
        }
        let (t, gain) = (self.at as f32, self.level * self.level * LEVEL);
        std::array::from_fn(|c| {
            let [a, b, d, e] = self.near.map(|s| s[c]);
            // Кривая через соседние отсчёты: при другой частоте карты звучит чище прямой
            let bend = (d - a) + t * ((2.0 * a - 5.0 * b + 4.0 * d - e) + t * (3.0 * (b - d) + e - a));
            (b + 0.5 * t * bend) * gain
        })
    }
}
