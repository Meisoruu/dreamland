//! Смеситель: какие звуки сейчас звучат и что уходит на колонки. Ни карты, ни часов здесь нет — время идёт отсчётами.

use std::collections::HashMap;
use std::f64::consts::{FRAC_PI_2, TAU};
use std::sync::Arc;
use std::sync::mpsc::Receiver;

use crate::bank::{Bank, Song};
use crate::jukebox::Jukebox;
use crate::palette;

/// Больше голосов сразу не звучит: обвал не перегрузит
const VOICES: usize = 12;
/// Из них погодных: остаётся место шагам, ударам и голосам
const WEATHER: usize = 7;
/// Один и тот же звук не чаще, с: иначе десяток одинаковых сливается в треск
const SAME_GAP: f64 = 0.035;
/// Звон в ушах: слышно, но не режет слух
const RING_LEVEL: f64 = 0.045;
/// Громкость доезжает плавно, с
const EASE: f64 = 0.02;

pub enum Cmd {
    /// Имя, громкость и сторона −1…1
    Play(&'static str, f64, f64),
    /// То же и во сколько раз быстрее записи: медленнее — ниже
    Rated(&'static str, f64, f64, f64),
    /// Звук самого меню: слышен и на паузе, пещера его не меняет
    Menu(&'static str, f64),
    /// Меч крутится столько секунд
    Spin(f64),
    StopSpin,
    Ring(f64),
    StopRing,
    Song(Arc<Song>),
    StopSong,
    /// Главное меню на экране: музыка сама держит паузы. Нет — плавно стихает
    Theme(bool),
    /// Громкость из настроек, 0…1
    Volume(f64),
    /// Громкость музыки и вертушки меча из настроек, 0…1
    Parts(f64, f64),
    /// Насколько глубоко под землёй и насколько просторно
    Cave(f64, f64),
    /// Пауза в своём мире: всё замирает на месте
    Hush(bool),
}

#[derive(Clone, Copy)]
enum Side {
    /// Без панорамы оба канала играют в полную силу
    Middle,
    At(f32, f32),
    /// Проход клинка из уха в ухо: откуда, куда
    Sweep(f64, f64),
}

fn sides(pan: f64) -> (f64, f64) {
    let x = (pan.clamp(-1.0, 1.0) + 1.0) / 2.0 * FRAC_PI_2;
    (x.cos(), x.sin())
}

struct Voice {
    /// Отсчёты банка: где сейчас и где конец
    at: f64,
    end: f64,
    rate: f64,
    /// Через столько отсчётов начнётся
    wait: u32,
    gain: f32,
    side: Side,
    /// Сыграно отсчётов
    age: u32,
    weather: bool,
    /// Второй взмах вертушки: голос на двоих один
    spare: bool,
    spin: bool,
    menu: bool,
    /// Вертушку оборвали: осталось отсчётов, громкость тает
    cut: Option<u32>,
    echo: Option<Box<Echo>>,
}

impl Voice {
    fn over(&self) -> bool {
        self.at >= self.end || self.cut == Some(0)
    }
}

/// Отзвук пещеры: глухая копия с двумя задержками
struct Echo {
    low: Filter,
    line: Vec<f32>,
    head: usize,
    /// Задержка в отсчётах и громкость
    taps: [(f64, f32); 2],
    /// Осталось звучать после конца звука
    tail: usize,
}

impl Echo {
    fn new(rate: f64, cave: f64, room: f64) -> Self {
        let taps = [1.0, 1.63].map(|k| ((0.039 + 0.14 * room) * k * rate, (cave * (0.08 + 0.19 * room) / k) as f32));
        let long = taps[1].0 as usize + 3;
        let low = Filter::lowpass(2600.0 - room * 1250.0, rate);
        // Затухание самого фильтра — ещё сотая секунды
        Self { low, line: vec![0.0; long], head: 0, taps, tail: long + rate as usize / 100 }
    }

    fn next(&mut self, input: f32) -> f32 {
        let n = self.line.len();
        self.line[self.head] = self.low.next(input);
        let out = self.taps.iter().map(|&(delay, gain)| {
            let whole = delay as usize;
            let part = (delay - whole as f64) as f32;
            let (a, b) = (self.line[(self.head + n - whole) % n], self.line[(self.head + n - whole - 1) % n]);
            (a + (b - a) * part) * gain
        });
        let out = out.sum();
        self.head = (self.head + 1) % n;
        out
    }
}

/// Фильтр низких частот, как `BiquadFilterNode` с добротностью 1 дБ
#[derive(Default)]
struct Filter {
    k: [f64; 5],
    x: [f64; 2],
    y: [f64; 2],
}

impl Filter {
    fn lowpass(hz: f64, rate: f64) -> Self {
        let mut f = Self::default();
        f.tune(hz, rate);
        f
    }

    fn tune(&mut self, hz: f64, rate: f64) {
        let w = TAU * (hz / rate).min(0.5);
        let alpha = w.sin() / (2.0 * 10f64.powf(1.0 / 20.0));
        let (c, a0) = (w.cos(), 1.0 + alpha);
        self.k = [(1.0 - c) / 2.0 / a0, (1.0 - c) / a0, (1.0 - c) / 2.0 / a0, -2.0 * c / a0, (1.0 - alpha) / a0];
    }

    fn next(&mut self, x: f32) -> f32 {
        let (x, k) = (f64::from(x), self.k);
        let y = k[0] * x + k[1] * self.x[0] + k[2] * self.x[1] - k[3] * self.y[0] - k[4] * self.y[1];
        self.x = [x, self.x[0]];
        self.y = [y, self.y[0]];
        y as f32
    }
}

/// Звон в ушах: тонкий свист тает, остальное слышно глухо и постепенно проясняется
struct Ring {
    seconds: f64,
    t: u64,
    low: [Filter; 2],
}

impl Ring {
    /// Плавно от `a` к `b` с постоянным отношением, пока `t` идёт от `from` до `to`
    fn ramp(t: f64, (from, a): (f64, f64), (to, b): (f64, f64)) -> f64 {
        a * (b / a).powf(((t - from) / (to - from)).clamp(0.0, 1.0))
    }

    fn level(&self, t: f64) -> f64 {
        let s = self.seconds;
        if t < 0.4 {
            Self::ramp(t, (0.0, 0.0001), (0.4, RING_LEVEL))
        } else if t < s * 0.35 {
            RING_LEVEL
        } else if t < s * 0.8 {
            Self::ramp(t, (s * 0.35, RING_LEVEL), (s * 0.8, RING_LEVEL * 0.3))
        } else {
            Self::ramp(t, (s * 0.8, RING_LEVEL * 0.3), (s, 0.0001))
        }
    }
}

pub struct Mixer {
    rate: u32,
    bank: Option<Arc<Bank>>,
    orders: Receiver<Cmd>,
    voices: Vec<Voice>,
    ring: Option<Ring>,
    song: Option<(Arc<Song>, usize)>,
    jukebox: Jukebox,
    hush: bool,
    volume: f64,
    /// Громкость сейчас и куда едет
    gain: f64,
    goal: f64,
    /// Музыка: громкость сейчас и куда едет
    song_gain: f64,
    song_goal: f64,
    spin_gain: f64,
    cave: f64,
    room: f64,
    /// Отсчётов сыграно
    now: u64,
    last_time: HashMap<&'static str, f64>,
    last_take: HashMap<&'static str, usize>,
    dice: Box<dyn FnMut() -> f64 + Send>,
}

fn loudness(volume: f64) -> f64 {
    let v = if volume.is_finite() { volume.clamp(0.0, 1.0) } else { 0.0 };
    v * v
}

impl Mixer {
    pub fn new(rate: u32, volume: f64, orders: Receiver<Cmd>, dice: Box<dyn FnMut() -> f64 + Send>) -> Self {
        let gain = loudness(volume);
        Self {
            rate,
            bank: None,
            orders,
            voices: Vec::with_capacity(32),
            ring: None,
            song: None,
            jukebox: Jukebox::default(),
            hush: false,
            volume,
            gain,
            goal: gain,
            song_gain: 1.0,
            song_goal: 1.0,
            spin_gain: 1.0,
            cave: 0.0,
            room: 0.0,
            now: 0,
            last_time: HashMap::new(),
            last_take: HashMap::new(),
            dice,
        }
    }

    pub fn rate(&self) -> u32 {
        self.rate
    }

    pub fn fill(&mut self, bank: Arc<Bank>) {
        self.bank = Some(bank);
    }

    /// Другая карта с другой частотой. Короткие звуки обрываются, музыка продолжается с того же места
    pub fn retune(&mut self, rate: u32) {
        let k = f64::from(rate) / f64::from(self.rate);
        self.rate = rate;
        self.voices.clear();
        self.bank = None;
        self.now = (self.now as f64 * k) as u64;
        if let Some(r) = &mut self.ring {
            r.t = (r.t as f64 * k) as u64;
        }
    }

    /// Та же музыка в новой частоте; до этого она ждёт
    pub fn resong(&mut self, song: Arc<Song>) {
        if let Some((old, at)) = &mut self.song {
            *at = (*at as f64 * f64::from(song.rate) / f64::from(old.rate)) as usize;
            *old = song;
        }
    }

    fn time(&self) -> f64 {
        self.now as f64 / f64::from(self.rate)
    }

    fn sounding(&self) -> usize {
        self.voices.iter().filter(|v| !v.spare && !v.over()).count()
    }

    fn obey(&mut self, cmd: Cmd) {
        match cmd {
            Cmd::Play(name, gain, side) => self.play(name, gain, side, 1.0),
            Cmd::Rated(name, gain, side, rate) => self.play(name, gain, side, rate),
            Cmd::Menu(name, gain) => {
                let (hush, cave) = (std::mem::take(&mut self.hush), std::mem::take(&mut self.cave));
                let before = self.voices.len();
                self.play(name, gain, 0.0, 1.0);
                self.voices[before..].iter_mut().for_each(|v| v.menu = true);
                (self.hush, self.cave) = (hush, cave);
            }
            Cmd::Parts(song, player) => (self.song_goal, self.spin_gain) = (loudness(song), loudness(player)),
            Cmd::Spin(seconds) => self.spin(seconds),
            Cmd::StopSpin => {
                let cut = f64::from(self.rate) * 0.03;
                self.voices.iter_mut().filter(|v| v.spin).for_each(|v| {
                    v.cut.get_or_insert(cut as u32);
                });
            }
            Cmd::Ring(seconds) if !self.hush && self.volume > 0.0 && self.ring.is_none() => {
                self.ring = Some(Ring { seconds, t: 0, low: Default::default() });
            }
            Cmd::Ring(_) => {}
            Cmd::StopRing => self.ring = None,
            Cmd::Song(song) => self.song = (self.volume > 0.0).then_some((song, 0)),
            Cmd::StopSong => self.song = None,
            Cmd::Theme(on) => self.jukebox.turn(on),
            Cmd::Volume(v) => (self.volume, self.goal) = (v, loudness(v)),
            Cmd::Cave(cave, room) => (self.cave, self.room) = (cave, room),
            Cmd::Hush(on) => self.hush = on,
        }
    }

    /// Дубль: место в банке, длина и скорость — чуть разная каждый раз. Тот же дубль подряд не звучит
    fn take(&mut self, name: &'static str, rate: f64) -> Option<(f64, f64, f64)> {
        let takes = palette::takes(name)?;
        let last = self.last_take.get(name).copied().filter(|_| takes.len() > 1);
        let mut i = ((self.dice)() * (takes.len() - usize::from(last.is_some())) as f64) as usize;
        i += usize::from(last.is_some_and(|l| i >= l));
        self.last_take.insert(name, i);
        let (start, long) = takes[i];
        let k = f64::from(self.rate);
        let at = (start * k).round();
        Some((at, at + long * k, rate * (0.98 + 0.04 * (self.dice)())))
    }

    fn play(&mut self, name: &'static str, mut gain: f64, side: f64, rate: f64) {
        let quiet = self.bank.is_none() || self.hush || gain <= 0.01 || self.volume <= 0.0;
        if quiet || self.sounding() >= VOICES || palette::takes(name).is_none() {
            return;
        }
        let weather = matches!(name, "wind" | "rain" | "rainWood");
        if weather && self.voices.iter().filter(|v| v.weather && !v.over()).count() >= WEATHER {
            return;
        }
        let t = self.time();
        if t - self.last_time.get(name).copied().unwrap_or(-1.0) < SAME_GAP {
            return;
        }
        self.last_time.insert(name, t);
        let starts = |list: &[&str]| list.iter().any(|s| name.starts_with(s));
        if starts(&["wind", "rain", "thunder", "bird", "cricket", "moo", "calf", "cluck", "chick", "bleat", "lamb"]) {
            gain *= 1.0 - 0.93 * self.cave;
        }
        let gain = gain * (0.91 + 0.09 * (self.dice)());
        let solid = ["step:", "hit:", "break:", "place:", "land", "dusk_", "rustle_", "crag_", "skeleton_"];
        let echo = (self.cave > 0.05 && starts(&solid)).then(|| Box::new(Echo::new(f64::from(self.rate), self.cave, self.room)));
        let Some((at, end, rate)) = self.take(name, rate) else { return };
        let side = if side == 0.0 {
            Side::Middle
        } else {
            let (l, r) = sides(side);
            Side::At(l as f32, r as f32)
        };
        let base = Voice {
            at,
            end,
            rate,
            wait: 0,
            gain: gain as f32,
            side,
            age: 0,
            weather,
            spare: false,
            spin: false,
            menu: false,
            cut: None,
            echo,
        };
        self.voices.push(base);
    }

    /// Два взмаха совпадают с проходами клинка
    fn spin(&mut self, seconds: f64) {
        if self.bank.is_none() || self.hush || self.volume <= 0.0 || self.sounding() >= VOICES {
            return;
        }
        let parts = [(0.27, 0.96, Side::Sweep(0.36, -0.36)), (0.51, 1.12, Side::Sweep(-0.36, 0.48))];
        for (i, (phase, speed, side)) in parts.into_iter().enumerate() {
            let Some((at, end, rate)) = self.take("swing", speed) else { return };
            let wait = (seconds * phase * f64::from(self.rate)).round() as u32;
            let spare = i == 0;
            self.voices.push(Voice {
                at,
                end,
                rate,
                wait,
                gain: self.spin_gain as f32,
                side,
                age: 0,
                weather: false,
                spare,
                spin: true,
                menu: false,
                cut: None,
                echo: None,
            });
        }
    }

    /// Следующий кусок звука: левый и правый отсчёты подряд
    pub fn fill_block(&mut self, out: &mut [[f32; 2]]) {
        while let Ok(cmd) = self.orders.try_recv() {
            self.obey(cmd);
        }
        out.fill([0.0; 2]);
        // На паузе мир замер, звучит только меню
        let hush = self.hush;
        if let Some(bank) = &self.bank {
            for v in self.voices.iter_mut().filter(|v| v.menu || !hush) {
                voice(v, &bank.data, f64::from(self.rate), out);
            }
            self.voices.retain(|v| !v.over() || v.echo.as_ref().is_some_and(|e| e.tail > 0));
        }
        let ease = 1.0 - (-1.0 / (f64::from(self.rate) * EASE)).exp();
        self.jukebox.prepare(&mut self.dice);
        // Песня мира ждёт, пока музыка меню дозатихнет
        let waits = hush || self.jukebox.sounding();
        let song = self.song.as_mut().filter(|s| s.0.rate == self.rate && !waits);
        let [left, right] = match &song {
            Some((song, at)) => song.sides.each_ref().map(|s| s.get(*at..).unwrap_or_default()),
            None => [&[][..]; 2],
        };
        for (i, o) in out.iter_mut().enumerate() {
            self.song_gain += (self.song_goal - self.song_gain) * ease;
            let gain = self.song_gain as f32;
            let [l, r] = self.jukebox.next(self.rate as f32, &mut self.dice);
            let side = |s: &[f32]| s.get(i).copied().unwrap_or_default();
            *o = [o[0] + (l + side(left)) * gain, o[1] + (r + side(right)) * gain];
        }
        if let Some((song, at)) = song {
            *at += out.len();
            if *at >= song.sides[0].len() {
                self.song = None;
            }
        }
        let rate = f64::from(self.rate);
        for (i, o) in out.iter_mut().enumerate() {
            self.gain += (self.goal - self.gain) * ease;
            let gain = self.gain as f32;
            *o = o.map(|v| v * gain);
            if let Some(r) = self.ring.as_mut().filter(|_| !hush) {
                let t = r.t as f64 / rate;
                if t >= r.seconds {
                    self.ring = None;
                    continue;
                }
                if i % 16 == 0 {
                    let hz = Ring::ramp(t, (r.seconds * 0.3, 380.0), (r.seconds, 18000.0));
                    r.low.iter_mut().for_each(|f| f.tune(hz, rate));
                }
                let tone: f64 =
                    [(4180.0, 1.0), (4193.0, 0.55), (6270.0, 0.16)].iter().map(|(hz, k)| (TAU * hz * t).sin() * k).sum();
                let tone = (tone * r.level(t) * self.gain) as f32;
                *o = [r.low[0].next(o[0]) + tone, r.low[1].next(o[1]) + tone];
                r.t += 1;
            }
        }
        for o in out.iter_mut() {
            *o = o.map(|v| v.clamp(-1.0, 1.0));
        }
        self.now += out.len() as u64;
    }
}

fn voice(v: &mut Voice, data: &[i16], rate: f64, out: &mut [[f32; 2]]) {
    const FULL: f32 = 1.0 / 32768.0;
    let sample = |i: usize| f32::from(data.get(i).copied().unwrap_or_default());
    let fade = (-1.0 / (rate * 0.005)).exp() as f32;
    for o in out {
        let mut bus = 0.0;
        if let Some(cut) = &mut v.cut {
            *cut = cut.saturating_sub(1);
            v.gain *= fade;
        }
        if v.over() {
            // Голос кончился, но отзвук ещё ходит
            let Some(e) = v.echo.as_mut().filter(|e| e.tail > 0) else { return };
            e.tail -= 1;
        } else if v.wait > 0 {
            v.wait -= 1;
            continue;
        } else {
            let i = v.at as usize;
            let (a, b) = (sample(i), sample(i + 1));
            bus = (a + (b - a) * (v.at - i as f64) as f32) * FULL * v.gain;
            let (l, r) = match v.side {
                Side::Middle => (1.0, 1.0),
                Side::At(l, r) => (l, r),
                Side::Sweep(from, to) => {
                    let (l, r) = sides(from + (to - from) * (f64::from(v.age) / rate / 0.16).min(1.0));
                    (l as f32, r as f32)
                }
            };
            *o = [o[0] + bus * l, o[1] + bus * r];
            v.at += v.rate;
            v.age += 1;
        }
        if let Some(e) = &mut v.echo {
            let far = e.next(bus);
            *o = [o[0] + far, o[1] + far];
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::Read;
    use std::sync::mpsc::{Sender, channel};

    use serde_json::Value;

    use super::*;
    use crate::bank::Music;

    fn mixer(rate: u32, volume: f64) -> (Mixer, Sender<Cmd>) {
        let (orders, inbox) = channel();
        let mut m = Mixer::new(rate, volume, inbox, Box::new(|| 0.5));
        m.fill(Arc::new(Bank::load(rate)));
        (m, orders)
    }

    /// Сила волны
    fn power(list: &[f64]) -> f64 {
        (list.iter().map(|v| v * v).sum::<f64>() / list.len() as f64).sqrt()
    }

    fn plain(text: &str) -> Vec<f64> {
        const LETTERS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let (mut bits, mut have, mut bytes) = (0u32, 0, Vec::new());
        for c in text.bytes().filter(|&c| c != b'=') {
            bits = bits << 6 | LETTERS.iter().position(|&l| l == c).unwrap() as u32;
            have += 6;
            if have >= 8 {
                have -= 8;
                bytes.push((bits >> have) as u8);
            }
        }
        bytes.as_chunks().0.iter().map(|&b| f64::from(i16::from_le_bytes(b)) / 32767.0).collect()
    }

    /// Музыку убавляет свой ползунок, а ветер меню слышен и на паузе
    #[test]
    fn parts_and_menu() {
        let loud = |cmds: Vec<Cmd>| {
            let (mut m, orders) = mixer(48000, 1.0);
            cmds.into_iter().for_each(|c| orders.send(c).unwrap());
            let mut out = vec![[0.0; 2]; 48000];
            m.fill_block(&mut out);
            power(&out[4800..].iter().map(|o| f64::from(o[0])).collect::<Vec<_>>())
        };
        let song = || Cmd::Song(Arc::new(Music::load("start").unwrap().at(48000)));
        let (full, half) = (loud(vec![song()]), loud(vec![Cmd::Parts(0.5, 1.0), song()]));
        assert!((half / full - 0.25).abs() < 0.03, "{half} {full}");
        assert!(loud(vec![Cmd::Parts(0.0, 1.0), song()]) < full * 0.01);
        assert_eq!(loud(vec![Cmd::Hush(true), Cmd::Play("wind", 1.0, 0.0)]), 0.0);
        assert!(loud(vec![Cmd::Hush(true), Cmd::Menu("panel", 1.0)]) > 0.005);
    }

    /// Музыка меню средней громкости, слушается ползунка и стихает, а песня мира вступает только после неё
    #[test]
    fn the_theme_plays_and_stops() {
        for rate in [48000, 44100] {
            let (mut m, orders) = mixer(rate, 0.7);
            orders.send(Cmd::Theme(true)).unwrap();
            let second = |m: &mut Mixer| {
                let mut all = Vec::new();
                for _ in 0..100 {
                    let mut out = vec![[0.0; 2]; rate as usize / 100];
                    m.fill_block(&mut out);
                    all.extend(out.iter().map(|o| f64::from(o[0])));
                }
                power(&all)
            };
            let loud: Vec<f64> = (0..120).map(|_| second(&mut m)).collect();
            assert!(loud[..10].iter().all(|&v| v == 0.0), "первые десять секунд — тишина");
            let mean = power(&loud[10..]);
            println!(
                "{rate}: {:.1} дБ, самая громкая секунда {:.1} дБ",
                20.0 * mean.log10(),
                20.0 * loud.iter().copied().fold(0.0, f64::max).log10()
            );
            assert!((0.01..0.06).contains(&mean), "{mean}");
            orders.send(Cmd::Parts(0.0, 1.0)).unwrap();
            second(&mut m);
            assert!(second(&mut m) < 1e-6);
            orders.send(Cmd::Parts(1.0, 1.0)).unwrap();
            orders.send(Cmd::Theme(false)).unwrap();
            orders.send(Cmd::Song(Arc::new(Music::load("start").unwrap().at(rate)))).unwrap();
            second(&mut m);
            second(&mut m);
            assert!(m.jukebox.sounding() && m.song.as_ref().is_some_and(|s| s.1 == 0), "песни наложились");
            second(&mut m);
            second(&mut m);
            assert!(!m.jukebox.sounding() && m.song.as_ref().is_some_and(|s| s.1 > 0));
        }
    }

    /// Те же действия в прежней игре дали те же отсчёты
    #[test]
    fn sounds_like_the_old_game() {
        let mut text = String::new();
        let file = include_bytes!("../../../golden/audio.json.gz");
        flate2::read::GzDecoder::new(&file[..]).read_to_string(&mut text).unwrap();
        let set: Value = serde_json::from_str(&text).unwrap();
        let mut bad = Vec::new();
        for (name, case) in set.as_object().unwrap() {
            let rate = case["rate"].as_u64().unwrap() as u32;
            let want = [0, 1].map(|c| plain(case["sides"][c].as_str().unwrap()));
            let (mut m, orders) = mixer(rate, case["volume"].as_f64().unwrap());
            let mut deeds = case["deeds"].as_array().unwrap().iter().peekable();
            let mut got: Vec<[f32; 2]> = Vec::new();
            let mut ring = false;
            while got.len() < want[0].len() {
                while let Some(d) = deeds.next_if(|d| (d[0].as_f64().unwrap() * f64::from(rate)).round() as usize <= got.len()) {
                    let n = |i: usize| d[i].as_f64().unwrap();
                    let cmd = match d[1].as_str().unwrap() {
                        "play" => {
                            let sound = palette::PALETTE.iter().find(|r| r.0 == d[2]).unwrap().0;
                            Cmd::Play(sound, n(3), n(4))
                        }
                        "cave" => Cmd::Cave(n(2), n(3)),
                        "spin" => Cmd::Spin(n(2)),
                        "ring" => {
                            ring = true;
                            Cmd::Ring(n(2))
                        }
                        "stop" if ring => Cmd::StopRing,
                        "stop" => Cmd::StopSpin,
                        "volume" => Cmd::Volume(n(2)),
                        _ => Cmd::Song(Arc::new(Music::load("start").unwrap().at(rate))),
                    };
                    orders.send(cmd).unwrap();
                }
                let mut block = [[0.0; 2]; 128];
                m.fill_block(&mut block);
                got.extend(block);
            }
            for c in 0..2 {
                let ours: Vec<f64> = got.iter().take(want[c].len()).map(|o| f64::from(o[c])).collect();
                let rest: Vec<f64> = ours.iter().zip(&want[c]).map(|(a, b)| a - b).collect();
                let off = power(&rest) / power(&want[c]);
                if off > 0.005 {
                    bad.push(format!("{name}/{c}: {off:.3}"));
                }
            }
        }
        assert!(bad.is_empty(), "{bad:?}");
    }
}
