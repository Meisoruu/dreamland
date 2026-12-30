//! Анимации мобов данными — общее для любых мобов (сейчас — овца).
//!
//! Клип — дорожки частей (сдвиг в пикселях модели, поворот в градусах, масштаб) и события на кадрах.
//! Слои: базовый (всё тело) и верхние с маской частей: заменяют части или добавляются к ним. Клип с full_body на
//! базовом слое на время приглушает верхние. При смене клипа прежний доигрывает и уходит за fade секунд.
//! Время клипа: t = (clock − start) × rate, где clock — общее игровое время. Поэтому у всех игроков моб в одной и
//! той же фазе, кости по сети не ходят. Случайность событий — тоже от номера моба и начала клипа.
//! Пружины: вторичное движение частей (уши, хвост) от ускорения «источника» (голова, туловище).

use serde_json::Value;

use crate::math::{cos, pow, round};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ease {
    Linear,
    Step,
    In,
    Out,
    InOut,
    Sine,
    /// С перелётом за конечное значение
    OutBack,
    /// С замахом назад
    InBack,
}

const EASES: [(&str, Ease); 8] = [
    ("linear", Ease::Linear),
    ("step", Ease::Step),
    ("in", Ease::In),
    ("out", Ease::Out),
    ("inOut", Ease::InOut),
    ("sine", Ease::Sine),
    ("outBack", Ease::OutBack),
    ("inBack", Ease::InBack),
];

impl Ease {
    pub fn at(self, x: f64) -> f64 {
        match self {
            Self::Linear => x,
            Self::Step => 0.0,
            Self::In => x * x,
            Self::Out => 1.0 - (1.0 - x) * (1.0 - x),
            Self::InOut if x < 0.5 => 4.0 * x * x * x,
            Self::InOut => 1.0 - pow(-2.0 * x + 2.0, 3.0) / 2.0,
            Self::Sine => 0.5 - 0.5 * cos(std::f64::consts::PI * x),
            Self::OutBack => 1.0 + 2.70158 * pow(x - 1.0, 3.0) + 1.70158 * pow(x - 1.0, 2.0),
            Self::InBack => 2.70158 * x * x * x - 1.70158 * x * x,
        }
    }
}

/// На часть: позиция (3), поворот (3), масштаб (3)
const STRIDE: usize = 9;
const IDENTITY: [f32; STRIDE] = [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0];

#[derive(Clone, Debug)]
struct Channel {
    part: usize,
    /// 0 — позиция, 1 — поворот, 2 — масштаб
    kind: usize,
    times: Vec<f32>,
    values: Vec<[f32; 3]>,
    eases: Vec<Ease>,
}

/// Что происходит на кадре клипа
#[derive(Clone, PartialEq, Debug)]
pub enum Action {
    Face {
        face: String,
        dur: f64,
    },
    Particles {
        kind: String,
        part: usize,
        at: [f64; 3],
        n: u32,
    },
    /// near — слышно не дальше стольких блоков
    Sound {
        name: String,
        gain: f64,
        near: f64,
    },
}

#[derive(Clone, PartialEq, Debug)]
pub struct Event {
    pub t: f64,
    pub action: Action,
    once: bool,
    chance: Option<f64>,
    index: i32,
}

#[derive(Clone, Debug)]
pub struct Clip {
    pub name: String,
    pub looped: bool,
    /// У цикла с «входом»: до этого места играет один раз, дальше — по кругу
    pub loop_from: f64,
    pub duration: f64,
    /// Скорость шага, для которой клип сделан, блоков/с; 0 — не шаг
    pub speed_ref: f64,
    layer: String,
    upper: Option<usize>,
    full_body: bool,
    /// Вес поворота головы к цели
    look: f64,
    channels: Vec<Channel>,
    parts: Vec<bool>,
    pub events: Vec<Event>,
}

#[derive(Clone, Debug)]
pub struct Clips {
    pub list: Vec<Clip>,
}

impl Clips {
    /// Из данных: { имя: клип }. Ошибка — что именно не так
    pub fn parse(defs: &Value, parts: &[&str]) -> Result<Self, String> {
        let defs = defs.as_object().ok_or("нужен объект с клипами")?;
        let mut list = Vec::new();
        for (name, d) in defs {
            list.push(clip(name, d, defs, parts).map_err(|e| format!("Клип «{name}»: {e}"))?);
        }
        Ok(Self { list })
    }

    pub fn find(&self, name: &str) -> Option<usize> {
        self.list.iter().position(|c| c.name == name)
    }
}

fn clip(name: &str, d: &Value, all: &serde_json::Map<String, Value>, parts: &[&str]) -> Result<Clip, String> {
    let number = |v: &Value, or: f64| v.as_f64().unwrap_or(or);
    let duration = number(&d["duration"], 0.0);
    if duration <= 0.0 {
        return Err("нужна длительность".into());
    }
    let part = |v: &Value| parts.iter().position(|p| v == p).ok_or_else(|| format!("нет части {v}"));
    let triple = |v: &Value| -> [f64; 3] { std::array::from_fn(|i| number(&v[i], 0.0)) };
    let (mut channels, mut used) = (Vec::new(), vec![false; parts.len()]);
    for track in d["tracks"].as_array().into_iter().flatten() {
        let part = part(&track[0])?;
        let kind = ["pos", "rot", "scl"].iter().position(|k| track[1] == *k);
        let kind = kind.ok_or_else(|| format!("дорожка {} (есть pos, rot, scl)", track[1]))?;
        let mut keys: Vec<&Value> = track[2].as_array().into_iter().flatten().collect();
        if keys.is_empty() {
            return Err(format!("{track}: нет ключей"));
        }
        keys.sort_by(|a, b| number(&a[0], 0.0).total_cmp(&number(&b[0], 0.0)));
        let mut c = Channel { part, kind, times: Vec::new(), values: Vec::new(), eases: Vec::new() };
        for key in keys {
            let t = number(&key[0], -1.0);
            if !(0.0..=duration + 1e-6).contains(&t) {
                return Err(format!("время {t} вне 0…{duration}"));
            }
            let ease = key.get(2).map_or(Ok(Ease::Linear), |e| {
                EASES.iter().find(|x| e == x.0).map(|x| x.1).ok_or_else(|| format!("нет перехода {e}"))
            })?;
            let turn = if kind == 1 { std::f64::consts::PI / 180.0 } else { 1.0 };
            c.times.push(t as f32);
            c.values.push(triple(&key[1]).map(|v| (v * turn) as f32));
            c.eases.push(ease);
        }
        channels.push(c);
        used[part] = true;
    }
    let looped = d["loop"] == true;
    let loop_from = if looped { number(&d["loopFrom"], 0.0) } else { 0.0 };
    if !(0.0..duration).contains(&loop_from) {
        return Err(format!("вход {loop_from} вне 0…{duration}"));
    }
    let mut events = Vec::new();
    for (index, e) in d["events"].as_array().into_iter().flatten().enumerate() {
        let t = number(&e["t"], -1.0);
        if !(0.0..=duration).contains(&t) {
            return Err(format!("событие в {t} вне клипа"));
        }
        let text = |key: &str| e[key].as_str().unwrap_or_default().to_owned();
        let action = match e["type"].as_str() {
            Some("face") => Action::Face { face: text("face"), dur: number(&e["dur"], 0.0) },
            Some("particles") => Action::Particles {
                kind: text("kind"),
                part: part(&e["part"])?,
                at: triple(&e["at"]),
                n: number(&e["n"], 1.0) as u32,
            },
            Some("sound") => Action::Sound { name: text("name"), gain: number(&e["gain"], 1.0), near: number(&e["near"], 0.0) },
            _ => return Err(format!("неизвестное событие {e}")),
        };
        events.push(Event { t, action, once: e["once"] == true, chance: e["chance"].as_f64(), index: index as i32 });
    }
    events.sort_by(|a, b| a.t.total_cmp(&b.t));
    let upper = match d["upper"].as_str() {
        None => None,
        Some(u) => Some(all.keys().position(|k| k == u).ok_or_else(|| format!("нет верхнего клипа «{u}»"))?),
    };
    Ok(Clip {
        name: name.to_owned(),
        looped,
        loop_from,
        duration,
        speed_ref: number(&d["speedRef"], 0.0),
        layer: d["layer"].as_str().unwrap_or("base").to_owned(),
        upper,
        full_body: d["fullBody"] == true,
        look: number(&d["look"], 1.0),
        channels,
        parts: used,
        events,
    })
}

impl Clip {
    /// Время внутри клипа
    pub fn time(&self, start: f64, rate: f64, clock: f64) -> f64 {
        let t = (clock - start) * rate;
        if !self.looped {
            return if t < 0.0 { 0.0 } else { t.min(self.duration) };
        }
        if self.loop_from > 0.0 && t < self.loop_from {
            return if t < 0.0 { 0.0 } else { t };
        }
        let round = self.duration - self.loop_from;
        self.loop_from + ((t - self.loop_from) % round + round) % round
    }

    /// Значения в момент t (части без дорожек не трогаются)
    fn sample(&self, t: f64, buf: &mut [f32]) {
        for c in &self.channels {
            let out = &mut buf[c.part * STRIDE + c.kind * 3..][..3];
            let last = c.times.len() - 1;
            if t <= f64::from(c.times[0]) {
                out.copy_from_slice(&c.values[0]);
                continue;
            }
            let k = c.times.iter().rposition(|&k| f64::from(k) <= t).unwrap_or(0);
            if k == last {
                out.copy_from_slice(&c.values[last]);
                continue;
            }
            let (a, b) = (f64::from(c.times[k]), f64::from(c.times[k + 1]));
            let x = c.eases[k].at(if b > a { (t - a) / (b - a) } else { 1.0 });
            for (i, out) in out.iter_mut().enumerate() {
                let (a, b) = (f64::from(c.values[k][i]), f64::from(c.values[k + 1][i]));
                *out = (a + (b - a) * x) as f32;
            }
        }
    }
}

/// «Случайное» 0…1 по набору целых: одинаково у всех клиентов
pub fn hash01(a: i32, b: i32, c: i32, d: i32) -> f64 {
    let m = |v: i32, k: u32| (v as u32).wrapping_mul(k);
    let mut h = m(a, 0x9e37_79b1) ^ m(b, 0x85eb_ca77) ^ m(c, 0xc2b2_ae3d) ^ m(d, 0x27d4_eb2f);
    h = (h ^ (h >> 15)).wrapping_mul(0x2c1b_3c6d);
    h = (h ^ (h >> 12)).wrapping_mul(0x297a_2d39);
    f64::from(h ^ (h >> 15)) / 4_294_967_296.0
}

/// Слой: какие части он меняет и прибавляется ли к нижним
#[derive(Clone, Copy, Debug)]
pub struct Layer {
    pub name: &'static str,
    pub additive: bool,
    pub mask: Option<&'static [&'static str]>,
}

/// Часть отстаёт от источника: жёсткость, затухание, отклик на ускорения (ax, ay, az, поворот), предел
#[derive(Clone, Copy, Debug)]
pub struct Spring {
    pub part: &'static str,
    pub axis: usize,
    pub src: &'static str,
    pub k: f64,
    pub damp: f64,
    pub gain: [f64; 4],
    pub limit: f64,
}

/// Поза части: сдвиг от пивота, поворот (радианы, порядок YXZ), масштаб
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Joint {
    pub pos: [f64; 3],
    pub rot: [f64; 3],
    pub scl: [f64; 3],
}

impl Default for Joint {
    fn default() -> Self {
        Self { pos: [0.0; 3], rot: [0.0; 3], scl: [1.0; 3] }
    }
}

#[derive(Clone, Copy, Debug)]
struct Playing {
    clip: Option<usize>,
    start: f64,
    rate: f64,
    prev: Option<usize>,
    prev_start: f64,
    prev_rate: f64,
    switched: f64,
    /// До какого момента события уже сработали
    seen: Option<f64>,
}

/// Состояние моба
#[derive(Clone, Debug)]
pub struct State {
    pub id: i32,
    layers: Vec<Playing>,
    spring: Vec<[f32; 2]>,
}

impl State {
    /// Какой клип играет каждый слой
    pub fn clips(&self) -> impl Iterator<Item = Option<usize>> {
        self.layers.iter().map(|l| l.clip)
    }
}

struct LayerData {
    name: &'static str,
    additive: bool,
    mask: Vec<bool>,
}

struct SpringData {
    part: usize,
    src: usize,
    def: Spring,
}

pub struct Animator {
    parts: usize,
    pub clips: Clips,
    fade: f64,
    max_event_gap: f64,
    layers: Vec<LayerData>,
    /// Части-источники пружин
    pub sources: Vec<usize>,
    springs: Vec<SpringData>,
    /// Рабочие буферы: по одному на слой и один для уходящего клипа
    buf: Vec<Vec<f32>>,
    has: Vec<Vec<bool>>,
    tmp: Vec<f32>,
    /// Вес поворота головы к цели — из базового клипа (после evaluate)
    pub look: f64,
    pub upper_weight: f64,
}

impl Animator {
    pub fn new(parts: &[&'static str], clips: Clips, layers: &[Layer], springs: &[Spring]) -> Self {
        let index = |name: &str| parts.iter().position(|p| *p == name).expect("нет такой части");
        let mut sources = Vec::new();
        for s in springs {
            let src = index(s.src);
            if !sources.contains(&src) {
                sources.push(src);
            }
        }
        Self {
            parts: parts.len(),
            fade: 0.15,
            max_event_gap: 0.5,
            layers: layers
                .iter()
                .map(|l| LayerData {
                    name: l.name,
                    additive: l.additive,
                    mask: parts.iter().map(|p| l.mask.is_none_or(|m| m.contains(p))).collect(),
                })
                .collect(),
            springs: springs
                .iter()
                .map(|&def| SpringData {
                    part: index(def.part),
                    src: sources.iter().position(|&s| s == index(def.src)).unwrap_or(0),
                    def,
                })
                .collect(),
            sources,
            buf: vec![IDENTITY.repeat(parts.len()); layers.len()],
            has: vec![vec![false; parts.len()]; layers.len()],
            tmp: IDENTITY.repeat(parts.len()),
            clips,
            look: 1.0,
            upper_weight: 1.0,
        }
    }

    pub fn state(&self, id: i32) -> State {
        let empty = Playing {
            clip: None,
            start: 0.0,
            rate: 1.0,
            prev: None,
            prev_start: 0.0,
            prev_rate: 1.0,
            switched: -1e9,
            seen: None,
        };
        State { id, layers: vec![empty; self.layers.len()], spring: vec![[0.0; 2]; self.springs.len()] }
    }

    /// Поставить клип на его слой; клип базового слоя ставит и свой верхний — с тем же началом и скоростью (хвост —
    /// в такт шагам). fade_at — когда начать переход по общему времени: передать всем одно и то же — и переход у
    /// всех одинаков
    pub fn play(&self, st: &mut State, clip: usize, start: f64, rate: f64, clock: f64, fade_at: f64) {
        for index in [Some(clip), self.clips.list[clip].upper].into_iter().flatten() {
            let layer = self.layers.iter().position(|l| l.name == self.clips.list[index].layer).unwrap_or(0);
            let l = &mut st.layers[layer];
            if l.clip == Some(index) && l.start == start && l.rate == rate {
                continue;
            }
            if l.clip.is_some() {
                // Переход от того, что сейчас на экране (если прежний ещё не ушёл — от него и остаёмся)
                if clock - l.switched >= self.fade || l.prev.is_none() {
                    (l.prev, l.prev_start, l.prev_rate) = (l.clip, l.start, l.rate);
                }
                l.switched = fade_at;
            }
            (l.clip, l.start, l.rate, l.seen) = (Some(index), start, rate, None);
        }
    }

    /// Поза в момент clock. Сработавшие события клипов добавляются в events; None — события не нужны (далёкий моб)
    pub fn evaluate(&mut self, st: &mut State, clock: f64, pose: &mut [Joint], mut events: Option<&mut Vec<Event>>) {
        let (mut full, mut look) = (0.0, 1.0);
        for (li, l) in st.layers.iter_mut().enumerate() {
            let (buf, has) = (&mut self.buf[li], &mut self.has[li]);
            reset(buf);
            has.fill(false);
            let Some(index) = l.clip else { continue };
            let c = &self.clips.list[index];
            c.sample(c.time(l.start, l.rate, clock), buf);
            has.copy_from_slice(&c.parts);
            let mut w = 1.0;
            if l.prev.is_some() {
                w = (clock - l.switched) / self.fade;
                if w >= 1.0 {
                    w = 1.0;
                    l.prev = None;
                } else if w < 0.0 {
                    w = 0.0; // переход ещё не начался — прежний клип
                }
            }
            let on = |c: &Clip| f64::from(u8::from(c.full_body));
            if let Some(p) = l.prev.map(|p| &self.clips.list[p]) {
                reset(&mut self.tmp);
                p.sample(p.time(l.prev_start, l.prev_rate, clock), &mut self.tmp);
                has.iter_mut().zip(&p.parts).for_each(|(h, p)| *h |= p);
                for (b, t) in buf.iter_mut().zip(&self.tmp) {
                    let t = f64::from(*t);
                    *b = (t + (f64::from(*b) - t) * w) as f32;
                }
                if li == 0 {
                    full = on(p) * (1.0 - w) + on(c) * w;
                    look = p.look * (1.0 - w) + c.look * w;
                }
            } else if li == 0 {
                (full, look) = (on(c), c.look);
            }
            if let Some(out) = events.as_deref_mut() {
                fire(st.id, l, c, clock, self.max_event_gap, out);
            }
        }
        // Слои → поза: базовый целиком, верхние по маске (приглушены, пока базовый клип — на всё тело)
        self.look = look;
        self.upper_weight = 1.0 - full;
        let u = self.upper_weight;
        for (p, q) in pose.iter_mut().enumerate().take(self.parts) {
            let at = p * STRIDE;
            let mut v: [f64; STRIDE] = std::array::from_fn(|i| f64::from(self.buf[0][at + i]));
            for (li, l) in self.layers.iter().enumerate().skip(1) {
                if !l.mask[p] || !self.has[li][p] {
                    continue;
                }
                for (i, v) in v.iter_mut().enumerate() {
                    let b = f64::from(self.buf[li][at + i]);
                    if !l.additive {
                        *v += (b - *v) * u;
                    } else if i < 6 {
                        *v += b * u;
                    } else {
                        *v *= 1.0 + (b - 1.0) * u;
                    }
                }
            }
            *q = Joint { pos: [v[0], v[1], v[2]], rot: [v[3], v[4], v[5]], scl: [v[6], v[7], v[8]] };
        }
    }

    /// Шаг пружин. acc — на каждый источник: ax, ay, az (блоки/с², система моба) и поворот (рад/с)
    pub fn spring_step(&self, st: &mut State, dt: f64, acc: &[[f32; 4]]) {
        let steps = (dt * 60.0).ceil().clamp(1.0, 8.0);
        let h = dt / steps;
        for (s, state) in self.springs.iter().zip(&mut st.spring) {
            let g = s.def.gain;
            let a = acc[s.src].map(f64::from);
            let drive = g[0] * a[0] + g[1] * a[1] + g[2] * a[2] + g[3] * a[3];
            let [mut x, mut v] = state.map(f64::from);
            for _ in 0..steps as i32 {
                v += (-s.def.k * x - s.def.damp * v + drive) * h;
                x += v * h;
                if x.abs() > s.def.limit {
                    x = s.def.limit.copysign(x);
                    v = 0.0;
                }
            }
            *state = [x as f32, v as f32];
        }
    }

    /// Прибавить пружины к позе
    pub fn spring_apply(&self, st: &State, pose: &mut [Joint]) {
        for (s, [x, _]) in self.springs.iter().zip(&st.spring) {
            pose[s.part].rot[s.def.axis] += f64::from(*x);
        }
    }

    pub fn spring_reset(&self, st: &mut State) {
        st.spring.fill([0.0; 2]);
    }
}

fn reset(buf: &mut [f32]) {
    buf.as_chunks_mut::<STRIDE>().0.iter_mut().for_each(|b| b.copy_from_slice(&IDENTITY));
}

/// События клипа между прошлым и нынешним моментом (с учётом повторов цикла)
fn fire(id: i32, l: &mut Playing, c: &Clip, clock: f64, max_gap: f64, out: &mut Vec<Event>) {
    let t1 = (clock - l.start) * l.rate;
    let seen = l.seen.replace(t1);
    if c.events.is_empty() {
        return;
    }
    // Только что начался — с начала
    let t0 = seen.unwrap_or(if t1 > 0.25 { t1 } else { t1.min(0.0) - 1e-6 });
    if t1 - t0 > max_gap || t1 <= t0 {
        return; // большой скачок (моб был далеко) — без залпа
    }
    // Цикл: события входа — один раз, остальные — каждый круг
    let (from, span) = (c.loop_from, c.duration - c.loop_from);
    let turn = |t: f64| if c.looped { ((t - from) / span).floor().max(0.0) as i32 } else { 0 };
    for k in turn(t0)..=turn(t1) {
        for e in &c.events {
            if k > 0 && (e.once || (c.looped && e.t < from)) {
                continue;
            }
            let t = if c.looped && e.t >= from { from + f64::from(k) * span + (e.t - from) } else { e.t };
            if t <= t0 || t > t1 {
                continue;
            }
            if e.chance.is_some_and(|p| hash01(id, round(l.start * 100.0) as i64 as i32, k, e.index) >= p) {
                continue;
            }
            out.push(e.clone());
        }
    }
}

impl Event {
    /// Место события в клипе, как в файле
    pub fn index(&self) -> i32 {
        self.index
    }
}
