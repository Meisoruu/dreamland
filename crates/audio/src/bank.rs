//! Записи: чтение WAV и MP3, пересчёт в частоту карты.

use std::f64::consts::PI;

static EFFECTS: &[u8] = include_bytes!("../data/effects.wav");
/// Шаги по снегу: `tools/make-snow-steps.mjs`. В банке идут сразу за остальными
static SNOW: &[u8] = include_bytes!("../data/snow.wav");
/// Ветер панелей меню: `tools/make-panel-wind.mjs`, следом за снегом
static PANEL: &[u8] = include_bytes!("../data/panel.wav");
static START: &[u8] = include_bytes!("../data/start.mp3");

/// Все эффекты подряд, один канал
pub struct Bank {
    pub rate: u32,
    pub data: Vec<i16>,
}

impl Bank {
    /// Банк в частоте карты. Около 0,1 с работы — не на главном потоке
    pub fn load(rate: u32) -> Self {
        let (from, pcm) = all();
        if from == rate {
            return Self { rate, data: pcm };
        }
        let pcm: Vec<f32> = pcm.into_iter().map(f32::from).collect();
        let data = resample(&pcm, from, rate).into_iter().map(|v| v.round().clamp(-32768.0, 32767.0) as i16).collect();
        Self { rate, data }
    }
}

/// Все записи подряд; частота у них одна
fn all() -> (u32, Vec<i16>) {
    let (rate, mut pcm) = wav(EFFECTS);
    pcm.extend(wav(SNOW).1);
    pcm.extend(wav(PANEL).1);
    (rate, pcm)
}

/// Моно, 16 бит
fn wav(b: &[u8]) -> (u32, Vec<i16>) {
    let word = |at: usize| u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]]);
    let (mut at, mut rate) = (12, 0);
    loop {
        let (name, size) = (&b[at..at + 4], word(at + 4) as usize);
        if name == b"fmt " {
            rate = word(at + 12);
        }
        if name == b"data" {
            let body = &b[at + 8..(at + 8 + size).min(b.len())];
            return (rate, body.as_chunks().0.iter().map(|&s| i16::from_le_bytes(s)).collect());
        }
        at += 8 + size + size % 2;
    }
}

/// Музыка: левый и правый каналы
pub struct Music {
    rate: u32,
    sides: [Vec<f32>; 2],
}

impl Music {
    pub fn load(name: &str) -> Option<Self> {
        let file = match name {
            "start" => START,
            _ => return None,
        };
        let song = nanomp3::decode_all::<f32>(file);
        let n = song.channels.map_or(1, |c| usize::from(c.num()));
        let side = |c: usize| song.samples.iter().skip(c.min(n - 1)).step_by(n).copied().collect();
        (!song.samples.is_empty()).then(|| Self { rate: song.sample_rate, sides: [side(0), side(1)] })
    }

    /// Та же запись в частоте карты
    pub fn at(&self, rate: u32) -> Song {
        Song { rate, sides: self.sides.each_ref().map(|s| resample(s, self.rate, rate)) }
    }
}

pub struct Song {
    pub rate: u32,
    pub sides: [Vec<f32>; 2],
}

/// Половина ширины фильтра и доля полосы, которую он оставляет: как у браузера
const HALF: usize = 16;
const BAND: f64 = 0.9;

/// Пересчёт частоты фильтром sinc с окном Блэкмана: линейная подгонка звучала бы глуше
pub fn resample(input: &[f32], from: u32, to: u32) -> Vec<f32> {
    if from == to || input.is_empty() {
        return input.to_vec();
    }
    let gcd = {
        let (mut a, mut b) = (from, to);
        while b != 0 {
            (a, b) = (b, a % b);
        }
        a
    };
    // На каждые `up` отсчётов на выходе приходится `down` на входе; фаз фильтра — `up`
    let (up, down) = ((to / gcd) as usize, (from / gcd) as usize);
    let squeeze = f64::min(1.0, f64::from(to) / f64::from(from));
    let half = (HALF as f64 / squeeze).ceil() as usize;
    let taps = (2 * half).next_multiple_of(8);
    let kernels: Vec<f32> = (0..up)
        .flat_map(|phase| {
            let shift = phase as f64 / up as f64;
            let row: Vec<f64> = (0..taps)
                .map(|i| {
                    let x = i as f64 - (half as f64 - 1.0) - shift;
                    let w = x / half as f64;
                    if w.abs() >= 1.0 {
                        return 0.0;
                    }
                    let window = 0.42 + 0.5 * (PI * w).cos() + 0.08 * (2.0 * PI * w).cos();
                    let k = PI * x * BAND * squeeze;
                    window * if k.abs() < 1e-9 { 1.0 } else { k.sin() / k }
                })
                .collect();
            let sum: f64 = row.iter().sum();
            row.into_iter().map(move |v| (v / sum) as f32)
        })
        .collect();
    let count = (input.len() as u64 * up as u64 / down as u64) as usize;
    let mut out = Vec::with_capacity(count);
    let mut edge = vec![0.0; taps];
    for n in 0..count {
        let at = n * down;
        let (whole, phase) = (at / up, at % up);
        let kernel = &kernels[phase * taps..][..taps];
        let first = whole as isize - (half as isize - 1);
        let part = if first >= 0 && first as usize + taps <= input.len() {
            &input[first as usize..][..taps]
        } else {
            for (i, v) in edge.iter_mut().enumerate() {
                *v = usize::try_from(first + i as isize).ok().and_then(|i| input.get(i)).copied().unwrap_or_default();
            }
            &edge
        };
        let mut sum = [0.0f32; 8];
        for (a, b) in part.as_chunks::<8>().0.iter().zip(kernel.as_chunks::<8>().0) {
            for i in 0..8 {
                sum[i] += a[i] * b[i];
            }
        }
        out.push(sum.iter().sum());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::palette::PALETTE;

    /// Отсчёты синуса и его сила после пересчёта
    fn tone(hz: f64, from: u32, to: u32) -> f64 {
        let n = from as usize;
        let input: Vec<f32> = (0..n).map(|i| (2.0 * PI * hz * i as f64 / f64::from(from)).sin() as f32).collect();
        let out = resample(&input, from, to);
        let mid = &out[out.len() / 4..out.len() * 3 / 4];
        (mid.iter().map(|&v| f64::from(v).powi(2)).sum::<f64>() / mid.len() as f64 * 2.0).sqrt()
    }

    #[test]
    fn tones_survive_the_change_of_rate() {
        for (hz, from, to) in [(440.0, 24000, 48000), (8000.0, 24000, 48000), (3000.0, 24000, 44100), (1000.0, 44100, 48000)] {
            assert!((tone(hz, from, to) - 1.0).abs() < 0.01, "{hz} Гц: {}", tone(hz, from, to));
        }
        // Выше половины новой частоты не остаётся ничего
        assert!(tone(11000.0, 48000, 16000) < 0.01);
    }

    #[test]
    fn every_take_fits_the_bank() {
        let (rate, pcm) = all();
        assert_eq!(rate, 24000);
        assert_eq!(PALETTE.len(), 114);
        assert!(PALETTE.is_sorted_by_key(|r| r.0));
        for (name, takes) in PALETTE {
            for &(start, long) in *takes {
                let part = &pcm[(start * 24000.0) as usize..((start + long) * 24000.0) as usize];
                assert!(part.iter().any(|v| v.unsigned_abs() > 300), "{name} молчит");
            }
        }
        let song = Music::load("start").unwrap().at(48000);
        assert!(song.sides[0].len() > 48000 && song.sides[0].len() == song.sides[1].len());
        assert!(Music::load("нет такой").is_none());
    }
}
