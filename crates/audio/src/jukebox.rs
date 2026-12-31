//! Музыка главного меню: тишина, песня, снова тишина. Проигрыватель один на все экраны меню. Время идёт отсчётами, как и
//! у смесителя, поэтому песни не сбиваются, когда игра занята.

use crate::theme::Theme;

/// Песни меню; здесь одна — «Still Here» автора
static SONGS: &[&[u8]] = &[include_bytes!("../data/menu.mp3")];
/// Меню открылось — столько тишины до первой песни, с
const FIRST: f64 = 10.0;
/// Между песнями тишина случайной длины: от и до, с
const REST: [f64; 2] = [60.0, 180.0];
/// За столько секунд до начала запись открывают и читают вперёд
const EARLY: f64 = 5.0;

pub struct Jukebox {
    songs: &'static [&'static [u8]],
    /// Меню на экране
    on: bool,
    /// Осталось тишины, с
    wait: Option<f64>,
    ready: Option<Theme>,
    playing: Option<Theme>,
    /// Что звучало последним
    last: Option<usize>,
}

impl Default for Jukebox {
    fn default() -> Self {
        Self::new(SONGS)
    }
}

impl Jukebox {
    fn new(songs: &'static [&'static [u8]]) -> Self {
        Self { songs, on: false, wait: None, ready: None, playing: None, last: None }
    }

    /// Меню открылось — отсчёт сначала; пошла загрузка мира — отсчёт отменён, песня стихает
    pub fn turn(&mut self, on: bool) {
        if on == self.on {
            return;
        }
        self.on = on;
        self.wait = on.then_some(FIRST);
        if !on {
            self.ready = None;
            self.playing.iter_mut().for_each(Theme::stop);
        }
    }

    /// Песня ещё слышна
    pub fn sounding(&self) -> bool {
        self.playing.is_some()
    }

    /// Раз в кусок звука: открыть следующую песню заранее
    pub fn prepare(&mut self, dice: &mut dyn FnMut() -> f64) {
        if self.wait.is_none_or(|w| w > EARLY) || self.songs.is_empty() {
            return;
        }
        if self.ready.is_none() {
            // Та же песня подряд не звучит, если есть другие
            let last = self.last.filter(|_| self.songs.len() > 1);
            let n = (dice() * (self.songs.len() - usize::from(last.is_some())) as f64) as usize;
            let n = n + usize::from(last.is_some_and(|l| n >= l));
            self.last = Some(n);
            self.ready = Some(Theme::new(self.songs[n]));
        }
        self.ready.iter_mut().for_each(Theme::prepare);
    }

    /// Следующий отсчёт
    pub fn next(&mut self, rate: f32, dice: &mut dyn FnMut() -> f64) -> [f32; 2] {
        if let Some(wait) = &mut self.wait {
            *wait -= 1.0 / f64::from(rate);
            // Прежняя песня должна дозатихнуть: две сразу не звучат
            if *wait <= 0.0 && self.playing.is_none() && self.ready.is_some() {
                self.playing = self.ready.take();
                self.wait = None;
            }
        }
        let Some(song) = &mut self.playing else { return [0.0; 2] };
        let out = song.next(rate);
        if song.over() {
            self.playing = None;
            if self.on && self.wait.is_none() {
                self.wait = Some(REST[0] + (REST[1] - REST[0]) * dice());
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f32 = 8000.0;

    struct Room {
        box_: Jukebox,
        random: dreamland_core::math::Mulberry32,
        /// Какой номер у песни, которая звучит, и когда она вступила
        started: Vec<(usize, f64)>,
        t: f64,
    }

    impl Room {
        fn new(songs: &'static [&'static [u8]]) -> Self {
            Self { box_: Jukebox::new(songs), random: dreamland_core::math::Mulberry32::new(7), started: Vec::new(), t: 0.0 }
        }

        /// Послушать столько секунд: сила звука в каждую десятую
        fn listen(&mut self, seconds: f64) -> Vec<f32> {
            let block = (RATE / 10.0) as usize;
            (0..(seconds * 10.0).round() as usize)
                .map(|_| {
                    let was = self.box_.sounding();
                    let mut dice = || self.random.next();
                    let mut sum = 0.0;
                    // Куски звука — по сотой секунды, как у колонок
                    for n in 0..block {
                        if n % (block / 10) == 0 {
                            self.box_.prepare(&mut dice);
                        }
                        let [l, r] = self.box_.next(RATE, &mut dice);
                        sum += l * l + r * r;
                    }
                    if !was && self.box_.sounding() {
                        self.started.push((self.box_.last.unwrap(), self.t));
                    }
                    self.t += 0.1;
                    (sum / block as f32).sqrt()
                })
                .collect()
        }
    }

    /// Десять секунд тишины, песня вступает и стихает плавно, потом пауза от минуты до трёх и та же песня снова
    #[test]
    fn silence_song_silence() {
        let mut room = Room::new(SONGS);
        assert!(room.listen(20.0).iter().all(|&v| v == 0.0), "меню ещё не открыто");
        room.box_.turn(true);
        room.t = 0.0;
        let mut loud = room.listen(9.9);
        assert!(loud.iter().all(|&v| v == 0.0));
        loud.extend(room.listen(300.0));
        let (_, first) = room.started[0];
        assert!((first - 10.0).abs() < 0.15, "{first}");
        // Вступление: громкость растёт около трёх секунд
        let part = |from: f64, to: f64| {
            let list = &loud[((first + from) * 10.0) as usize..((first + to) * 10.0) as usize];
            list.iter().sum::<f32>() / list.len() as f32
        };
        assert!(part(0.0, 0.5) < 0.15 * part(3.0, 8.0) && part(20.0, 60.0) > 0.01);
        assert!(!room.box_.sounding());
        let rest = room.box_.wait.unwrap();
        room.listen(rest - 0.3);
        assert_eq!(room.started.len(), 1);
        room.listen(0.6);
        assert_eq!(room.started.len(), 2);
    }

    /// Паузы случайные, от 60 до 180 с, и одна песня дважды подряд не звучит
    #[test]
    fn rests_and_no_repeats() {
        static SHORT: &[&[u8]] = &[&[], &[], &[]]; // пустые записи кончаются сразу
        let mut room = Room::new(SHORT);
        room.box_.turn(true);
        room.listen(10.2);
        let mut rests = Vec::new();
        for _ in 0..60 {
            let rest = room.box_.wait.unwrap();
            assert!((59.0..=180.0).contains(&rest), "{rest}");
            rests.push(rest);
            let last = room.box_.last;
            room.box_.wait = Some(0.3);
            room.listen(0.6);
            assert_ne!(room.box_.last, last);
        }
        let mean = rests.iter().sum::<f64>() / rests.len() as f64;
        assert!((100.0..140.0).contains(&mean), "{mean}");
    }

    /// Загрузка мира отменяет отсчёт и плавно гасит песню; возврат в меню начинает новые десять секунд
    #[test]
    fn worlds_stop_the_music() {
        let mut room = Room::new(SONGS);
        room.box_.turn(true);
        room.listen(6.0);
        room.box_.turn(false);
        assert!(room.listen(30.0).iter().all(|&v| v == 0.0), "отложенная песня всё равно заиграла");
        room.box_.turn(true);
        let from = room.t;
        room.listen(40.0);
        assert!((room.started[0].1 - from - 10.0).abs() < 0.15);
        assert!(room.box_.sounding());
        // Повторное «меню на экране» ничего не сбивает: переходы между разделами
        room.box_.turn(true);
        assert!(room.box_.wait.is_none() && room.listen(0.5).iter().any(|&v| v > 0.0));
        room.box_.turn(false);
        let fade = room.listen(4.0);
        assert!(fade[5] > 0.0 && fade[31..].iter().all(|&v| v == 0.0), "{fade:?}");
        // Мир тут же закрыли: прежняя песня стихает, новая ждёт свои десять секунд
        room.box_.turn(true);
        room.listen(12.0);
        room.box_.turn(false);
        room.box_.turn(true);
        let from = room.t;
        let count = room.started.len();
        room.listen(9.5);
        assert_eq!(room.started.len(), count);
        room.listen(1.0);
        assert!(room.started.len() == count + 1 && (room.started[count].1 - from - 10.0).abs() < 0.15);
    }
}
