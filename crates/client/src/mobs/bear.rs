//! Медведь: модель и восемь движений — из Blockbench, записаны ключами; как он приседает, лежит отдельно, в
//! `bear-squat.json` (те же ключи). Здесь только выбор движения и переходы между ними.
//! Размеры — в 1/16 блока, вперёд — +Z.

use std::f64::consts::TAU;
use std::sync::LazyLock;

use dreamland_core::mobs::enemies::{Blow, Species, State, rules as R};
use glam::{DAffine3, DQuat, DVec3, EulerRot};
use serde_json::Value;

use super::foe::Moment;
use super::model::{self, Bone, Part};
use super::{cube, sat};

static MODEL: LazyLock<Vec<Bone>> = LazyLock::new(|| model::read(include_str!("bear.json")));
static CLIPS: LazyLock<Vec<Clip>> =
    LazyLock::new(|| [include_str!("bear-clips.json"), include_str!("bear-squat.json")].into_iter().flat_map(read).collect());

/// Другое движение вступает за десятую долю секунды
const BLEND: f64 = 10.0;
/// Погибший исчезает за столько секунд до конца
const VANISH: f64 = 0.35;

/// Кадр, x, y, z, плавно ли проходит через этот ключ
type Key = [f64; 5];
/// Сустав: сдвиг, поворот в градусах, размер
type Bend = [f64; 9];
const REST: Bend = [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0];

struct Clip {
    name: String,
    fps: f64,
    frames: f64,
    /// Сустав, с какого числа в [`Bend`], ключи
    tracks: Vec<(usize, usize, Vec<Key>)>,
}

fn read(text: &str) -> Vec<Clip> {
    let raw: Vec<(String, f64, f64, Vec<(String, String, Vec<Key>)>)> =
        serde_json::from_str::<Value>(text).and_then(serde_json::from_value).expect("движения медведя");
    let channel = |name: &str| ["position", "rotation", "scale"].iter().position(|n| *n == name).expect("что двигает ключ") * 3;
    raw.into_iter()
        .map(|(name, fps, frames, tracks)| Clip {
            name,
            fps,
            frames,
            tracks: tracks.into_iter().map(|(bone, kind, keys)| (model::bone(&MODEL, &bone), channel(&kind), keys)).collect(),
        })
        .collect()
}

fn clip(name: &str) -> usize {
    CLIPS.iter().position(|c| c.name == name).unwrap_or_else(|| panic!("нет движения {name}"))
}

/// Значение дорожки в кадре: прямая между ключами или кривая Катмулла — Рома, как в Blockbench
fn sample(keys: &[Key], frame: f64) -> [f64; 3] {
    let hi = keys.partition_point(|k| k[0] <= frame).clamp(1, keys.len().max(2) - 1).min(keys.len() - 1);
    let lo = hi.saturating_sub(1);
    let (a, b) = (keys[lo], keys[hi]);
    let t = if hi == lo { 0.0 } else { sat((frame - a[0]) / (b[0] - a[0])) };
    let (before, after) = (keys[lo.saturating_sub(1)], *keys.get(hi + 1).unwrap_or(&b));
    std::array::from_fn(|i| {
        let i = i + 1;
        let delta = b[i] - a[i];
        if a[4] == 0.0 && b[4] == 0.0 {
            return a[i] + delta * t;
        }
        let (left, right) = ((b[i] - before[i]) * 0.5, (after[i] - a[i]) * 0.5);
        a[i] + t * (left + t * (3.0 * delta - 2.0 * left - right + t * (left + right - 2.0 * delta)))
    })
}

#[derive(Clone, Debug)]
pub struct Rig {
    pub parts: Vec<Part>,
    /// Какое движение идёт и насколько уже вступило
    clip: Option<usize>,
    blend: f64,
    now: Vec<Bend>,
    /// Поза, из которой перешёл: прерванный замах не обрывается
    was: Vec<Bend>,
    /// Где суставы относительно ног
    shown: Vec<DAffine3>,
}

impl Rig {
    pub fn new(id: i64) -> Self {
        let light = 0.94 + id.rem_euclid(4) as f64 * 0.04;
        let parts = MODEL.iter().enumerate().flat_map(|(bone, b)| {
            b.bricks.iter().map(move |k| Part {
                bone,
                shape: cube(k.mid, k.size),
                tile: k.tile,
                light: if k.glow { 1.0 } else { light },
                glow: k.glow,
            })
        });
        let rest = vec![REST; MODEL.len()];
        let mut rig = Self { parts: parts.collect(), clip: None, blend: 1.0, now: rest.clone(), was: rest, shown: Vec::new() };
        rig.solve();
        rig
    }

    fn solve(&mut self) {
        self.shown.clear();
        for (b, v) in MODEL.iter().zip(&self.now) {
            let base = b.parent.map_or(DAffine3::IDENTITY, |p| self.shown[p]);
            let [x, y, z] = [v[3], v[4], v[5]].map(f64::to_radians);
            self.shown.push(
                base * DAffine3::from_scale_rotation_translation(
                    DVec3::new(v[6], v[7], v[8]),
                    DQuat::from_euler(EulerRot::ZYX, z, y, x),
                    DVec3::from_array(b.at) + DVec3::new(v[0], v[1], v[2]),
                ),
            );
        }
    }

    /// Место каждой коробки в мире, по порядку `parts`
    pub fn pose(&mut self, m: &Moment, c: &Species) -> Vec<DAffine3> {
        let (to, frame) = play(m, c);
        if self.clip != Some(to) {
            self.was.clone_from(&self.now);
            self.blend = if self.clip.is_some() { 0.0 } else { 1.0 };
            self.clip = Some(to);
        }
        self.blend = (self.blend + m.dt * BLEND).min(1.0);
        self.now.fill(REST);
        for (bone, from, keys) in &CLIPS[to].tracks {
            self.now[*bone][*from..from + 3].copy_from_slice(&sample(keys, frame));
        }
        if self.blend < 1.0 {
            for (now, was) in self.now.iter_mut().zip(&self.was) {
                for (n, w) in now.iter_mut().zip(was) {
                    *n = w + (*n - w) * self.blend;
                }
            }
        }
        self.solve();
        let left = if m.state == State::Death { sat((c.death - m.age) / VANISH) } else { 1.0 };
        self.place(m.root() * DAffine3::from_scale(DVec3::splat(left)))
    }

    /// Издали поза не пересчитывается: только место
    pub fn place(&self, root: DAffine3) -> Vec<DAffine3> {
        self.parts.iter().map(|p| root * self.shown[p.bone] * p.shape).collect()
    }
}

/// Какое движение и какой его кадр показать
fn play(m: &Moment, c: &Species) -> (usize, f64) {
    let whole = |name: &str, seconds: f64| {
        let n = clip(name);
        (n, CLIPS[n].frames * m.age / seconds)
    };
    match m.state {
        State::Alert => whole("roar", c.alert.unwrap_or(1.0)),
        State::PrepareAttack | State::Attack | State::Recovery => {
            // Кадр, в котором лапа или зубы достают, приходится ровно на удар сервера; после него движение доигрывает
            let blow = m.blow.unwrap_or(Blow::Swipe);
            let (name, contact) = if blow == Blow::Bite { ("bite", 12.0) } else { ("swipe", 16.0) };
            let (n, a) = (clip(name), blow.rules());
            let passed = match m.state {
                State::PrepareAttack => 0.0,
                State::Attack => a.wind,
                _ => a.wind + a.attack,
            } + m.age;
            let hit = a.wind + a.contact;
            let follow = a.attack + a.recover - a.contact;
            let frame = if passed <= hit {
                contact * passed / hit
            } else {
                contact + (CLIPS[n].frames - contact) * (passed - hit) / follow
            };
            (n, frame)
        }
        State::Death => {
            let n = clip("death");
            (n, m.age * CLIPS[n].fps)
        }
        State::Hurt => whole("hurt", c.hurt),
        State::Squat => whole("squat", R::SQUAT.1),
        _ if m.speed > 0.12 => {
            let n = clip(if c.walking.is_some_and(|w| m.speed < w.0) { "walk" } else { "run" });
            (n, CLIPS[n].frames * (m.phase / TAU % 1.0))
        }
        _ => {
            let n = clip("idle");
            (n, (m.t + m.id as f64 * 0.73) * CLIPS[n].fps % CLIPS[n].frames)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tracks_pass_through_their_keys() {
        for c in CLIPS.iter() {
            assert!(!c.tracks.is_empty() && c.frames > 0.0);
            for (_, _, keys) in &c.tracks {
                for k in keys {
                    let got = sample(keys, k[0]);
                    assert!((0..3).all(|i| (got[i] - k[i + 1]).abs() < 1e-9), "{}: ключ {}", c.name, k[0]);
                }
                let last = keys[keys.len() - 1];
                let end = sample(keys, 1e4);
                assert!((0..3).all(|i| (end[i] - last[i + 1]).abs() < 1e-9), "{}: после конца поза держится", c.name);
            }
        }
    }
}
