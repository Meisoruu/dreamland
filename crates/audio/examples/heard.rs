//! Список звуков сценки → запись, чтобы послушать: `heard <список.json> <кадров в секунду> <секунд> <куда.wav>`.

use std::sync::{Arc, mpsc};

use dreamland_audio::Cmd;
use dreamland_audio::bank::Bank;
use dreamland_audio::mixer::Mixer;
use dreamland_audio::palette::PALETTE;

const RATE: u32 = 48_000;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let list: Vec<(f64, String, f64, f64)> = serde_json::from_slice(&std::fs::read(&args[0]).expect("список")).expect("разбор");
    let (fps, seconds): (f64, f64) = (args[1].parse().expect("кадры"), args[2].parse().expect("секунды"));
    let (say, orders) = mpsc::channel();
    let mut seed = 7_u32;
    let dice = move || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        f64::from(seed) / 4_294_967_296.0
    };
    let mut mixer = Mixer::new(RATE, 0.7, orders, Box::new(dice));
    mixer.fill(Arc::new(Bank::load(RATE)));
    let mut wav: Vec<u8> = Vec::new();
    let total = (seconds * f64::from(RATE)) as u32 * 4;
    wav.extend(b"RIFF");
    wav.extend((36 + total).to_le_bytes());
    wav.extend(b"WAVEfmt ");
    for half in [16_u16, 0, 1, 2] {
        wav.extend(half.to_le_bytes());
    }
    wav.extend(RATE.to_le_bytes());
    wav.extend((RATE * 4).to_le_bytes());
    wav.extend([4, 0, 16, 0]);
    wav.extend(b"data");
    wav.extend(total.to_le_bytes());
    let (mut next, mut block) = (0, vec![[0.0_f32; 2]; 480]);
    for k in 0..(seconds * 100.0) as usize {
        while let Some((frame, name, gain, side)) = list.get(next).filter(|e| e.0 / fps <= k as f64 / 100.0) {
            let cmd = match (PALETTE.iter().find(|p| p.0 == name), name.as_str()) {
                (Some(p), _) => Some(Cmd::Play(p.0, *gain, *side)),
                (None, "звон") => Some(Cmd::Ring(*gain)),
                (None, "меч крутится") => Some(Cmd::Spin(*gain)),
                _ => None,
            };
            cmd.into_iter().for_each(|c| say.send(c).unwrap_or_else(|_| panic!("смеситель пропал на кадре {frame}")));
            next += 1;
        }
        mixer.fill_block(&mut block);
        for v in block.iter().flatten() {
            wav.extend(((v * 32_767.0) as i16).to_le_bytes());
        }
    }
    std::fs::write(&args[3], wav).expect("запись");
}
