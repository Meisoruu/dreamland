//! Живые облака: ветер, облачность и плотность облака в точке.
//!
//! Ничего не копится по шагам: одно и то же зерно, время и постройки дают одинаковые облака у всех игроков.
//! Хост может задать ветер и облачность командой — тогда меняется состояние, а облака не прыгают.

use std::f64::consts::PI;

use serde_json::{Value, json};

use crate::config::DAY_LENGTH;
use crate::js;
use crate::math::{Mulberry32, Simplex2, atan2, clamp, cos, exp, hypot2, round, sin, smoothstep};

/// Низ слоя облаков и наибольшая толщина облака
pub const CLOUD_Y: i32 = 57;
pub const CLOUD_THICK: i32 = 4;
/// Клетка карты построек, блоков; полоса высот, где постройка мешает облакам
pub const OBST_CELL: i32 = 4;
pub const OBST_Y: (i32, i32) = (CLOUD_Y - 3, 63);
/// Столько твёрдых блоков в клетке — полное препятствие: столб через всю полосу уже стена
pub const OBST_FULL: f64 = 8.0;
/// Просвет за постройкой по ветру, блоков
const WAKE: f64 = 40.0;
/// Облачность, заданная хостом, наступает плавно, с
const COVER_FADE: f64 = 20.0;
/// Блоков/с
pub const WIND_MAX: f64 = 20.0;

/// Облачность словами (/clouds)
pub const COVER_PRESETS: [(&str, f64); 4] = [("ясно", 0.06), ("мало", 0.3), ("много", 0.62), ("пасмурно", 0.92)];
/// Ветер (/wind), как в прогнозе погоды: «северный» дует с севера, облака плывут на юг. Север — к −Z
pub const WIND_DIRS: [(&str, [f64; 2]); 4] = [("N", [0.0, 1.0]), ("E", [-1.0, 0.0]), ("S", [0.0, -1.0]), ("W", [1.0, 0.0])];

/// Время мира без скачка через полночь
pub fn world_clock(day: i64, time: f64) -> f64 {
    day as f64 * DAY_LENGTH + time
}

/// Ветер: смещение облаков в момент t0; дальше — свой ветер погоды или постоянный (vx, vz)
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Wind {
    pub fixed: bool,
    pub t0: f64,
    pub ox: f64,
    pub oz: f64,
    pub vx: f64,
    pub vz: f64,
}

/// Облачность: from — какой была в момент t0
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Cover {
    pub fixed: bool,
    pub t0: f64,
    pub from: Option<f64>,
    pub value: f64,
}

/// Состояние неба: сохраняется в мире и рассылается игрокам
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Sky {
    pub wind: Wind,
    pub cover: Cover,
}

impl Default for Sky {
    fn default() -> Self {
        Self { wind: Wind::default(), cover: Cover { fixed: false, t0: 0.0, from: None, value: 0.5 } }
    }
}

impl Sky {
    /// Из сохранения или по сети; негодное — по умолчанию
    pub fn load(raw: &Value) -> Self {
        let (w, c) = (&raw["wind"], &raw["cover"]);
        let num = |v: &Value| v.as_f64().unwrap_or(0.0);
        let fixed = w["mode"] == "fixed";
        let speed = |v: &Value| if fixed { clamp(num(v), -WIND_MAX, WIND_MAX) } else { 0.0 };
        Self {
            wind: Wind {
                fixed,
                t0: num(&w["t0"]),
                ox: num(&w["ox"]),
                oz: num(&w["oz"]),
                vx: speed(&w["vx"]),
                vz: speed(&w["vz"]),
            },
            cover: Cover {
                fixed: c["mode"] == "fixed",
                t0: num(&c["t0"]),
                from: c["from"].as_f64().map(|v| clamp(v, 0.0, 1.0)),
                value: clamp(c["value"].as_f64().unwrap_or(0.5), 0.0, 1.0),
            },
        }
    }

    pub fn save(&self) -> Value {
        let (w, c) = (&self.wind, &self.cover);
        let mode = |fixed| if fixed { "fixed" } else { "auto" };
        json!({
            "wind": {
                "mode": mode(w.fixed), "t0": js::num(w.t0), "ox": js::num(w.ox), "oz": js::num(w.oz),
                "vx": js::num(w.vx), "vz": js::num(w.vz),
            },
            "cover": {
                "mode": mode(c.fixed), "t0": js::num(c.t0), "from": c.from.map_or(Value::Null, js::num),
                "value": js::num(c.value),
            },
        })
    }
}

struct Gust {
    amp: f64,
    w: f64,
    ph: f64,
}

/// Погода мира по зерну: постоянный ветер, два вращающихся порыва и облачность, которая гуляет минутами
pub struct Weather {
    base: [f64; 2],
    gusts: [Gust; 2],
    phase: [f64; 2],
}

impl Weather {
    pub fn new(seed: i32) -> Self {
        let mut r = Mulberry32::new((seed ^ 0x51c1d) as u32);
        let a = r.next() * PI * 2.0;
        let s = 2.5 + r.next() * 2.5;
        let mut gust = |amp: (f64, f64), period: (f64, f64)| Gust {
            amp: amp.0 + r.next() * amp.1,
            w: PI * 2.0 / (period.0 + r.next() * period.1),
            ph: r.next() * PI * 2.0,
        };
        let gusts = [gust((1.2, 1.0), (70.0, 50.0)), gust((0.5, 0.6), (25.0, 20.0))];
        Self { base: [cos(a) * s, sin(a) * s], gusts, phase: [r.next() * PI * 2.0, r.next() * PI * 2.0] }
    }

    /// Куда унесло облака от начала времён
    fn drift(&self, t: f64) -> [f64; 2] {
        let mut out = [self.base[0] * t, self.base[1] * t];
        for g in &self.gusts {
            out[0] += (g.amp / g.w) * (sin(g.w * t + g.ph) - sin(g.ph));
            out[1] += (g.amp / g.w) * (cos(g.ph) - cos(g.w * t + g.ph));
        }
        out
    }

    fn own_cover(&self, t: f64) -> f64 {
        let wave = |period: f64, ph: f64| sin(PI * 2.0 * t / period + ph);
        clamp(0.5 + 0.28 * wave(900.0, self.phase[0]) + 0.12 * wave(240.0, self.phase[1]), 0.08, 0.9)
    }

    /// Смещение облаков к моменту t
    pub fn offset(&self, sky: &Sky, t: f64) -> [f64; 2] {
        let w = &sky.wind;
        if w.fixed {
            return [w.ox + w.vx * (t - w.t0), w.oz + w.vz * (t - w.t0)];
        }
        let (a, b) = (self.drift(t), self.drift(w.t0));
        [w.ox + a[0] - b[0], w.oz + a[1] - b[1]]
    }

    pub fn wind(&self, sky: &Sky, t: f64) -> [f64; 2] {
        if sky.wind.fixed {
            return [sky.wind.vx, sky.wind.vz];
        }
        let mut out = self.base;
        for g in &self.gusts {
            out[0] += g.amp * cos(g.w * t + g.ph);
            out[1] += g.amp * sin(g.w * t + g.ph);
        }
        out
    }

    pub fn cover(&self, sky: &Sky, t: f64) -> f64 {
        let c = &sky.cover;
        let target = if c.fixed { c.value } else { self.own_cover(t) };
        match c.from {
            Some(from) if t - c.t0 < COVER_FADE => from + (target - from) * smoothstep(0.0, COVER_FADE, t - c.t0),
            _ => target,
        }
    }

    /// Команда /wind: None — свой ветер погоды. Облака в момент t остаются на месте
    pub fn set_wind(&self, sky: &Sky, t: f64, wind: Option<[f64; 2]>) -> Sky {
        let [ox, oz] = self.offset(sky, t);
        let v = wind.unwrap_or_default().map(|v| clamp(v, -WIND_MAX, WIND_MAX));
        Sky { wind: Wind { fixed: wind.is_some(), t0: t, ox, oz, vx: v[0], vz: v[1] }, ..*sky }
    }

    /// Команда /clouds: None — своя облачность, иначе 0…1. Переход плавный
    pub fn set_cover(&self, sky: &Sky, t: f64, value: Option<f64>) -> Sky {
        let from = Some(self.cover(sky, t));
        let value_now = value.map_or(0.5, |v| clamp(v, 0.0, 1.0));
        Sky { cover: Cover { fixed: value.is_some(), t0: t, from, value: value_now }, ..*sky }
    }
}

/// Небо в один момент: считается раз на кадр облаков
#[derive(Clone, Copy, Debug, Default)]
pub struct Frame {
    pub t: f64,
    pub ox: f64,
    pub oz: f64,
    /// Куда дует, длина 1
    pub dx: f64,
    pub dz: f64,
    pub windy: bool,
    pub cover: f64,
    /// Порог шума: чем больше облачность, тем он ниже
    pub threshold: f64,
}

/// Игрок на высоте облаков раздвигает их
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Pusher {
    pub x: f64,
    pub z: f64,
    pub r: f64,
    pub s: f64,
}

pub struct CloudField {
    pub weather: Weather,
    shape: Simplex2,
    /// Медленно переливается поверх формы
    slow: Simplex2,
}

impl CloudField {
    pub fn new(seed: i32) -> Self {
        let noise = |salt: i32| Simplex2::new(&mut Mulberry32::new((seed ^ salt) as u32));
        Self { weather: Weather::new(seed), shape: noise(0xc10d5), slow: noise(0x7a11) }
    }

    pub fn frame(&self, sky: &Sky, t: f64) -> Frame {
        let [ox, oz] = self.weather.offset(sky, t);
        let [wx, wz] = self.weather.wind(sky, t);
        let cover = self.weather.cover(sky, t);
        let len = hypot2(wx, wz);
        let by = if len == 0.0 { 1.0 } else { len };
        Frame { t, ox, oz, dx: wx / by, dz: wz / by, windy: len > 0.05, cover, threshold: 0.62 - cover * 1.2 }
    }

    /// Плотность без построек и игроков
    fn base(&self, x: f64, z: f64, f: &Frame) -> f64 {
        let (u, v) = ((x - f.ox) / 96.0, (z - f.oz) / 96.0);
        let mut n = 0.65 * self.shape.at(u, v) + 0.25 * self.shape.at(u * 2.3 + 17.1, v * 2.3 - 5.7);
        // Второй слой едет чуть медленнее основного — форма медленно меняется
        n += 0.22 * self.slow.at((x - f.ox * 0.85) / 48.0 + f.t * 0.004, (z - f.oz * 0.85) / 48.0);
        smoothstep(f.threshold - 0.14, f.threshold + 0.14, n)
    }

    /// Плотность 0…1 в точке. obstacle — размытая карта построек в полосе облаков, 0…1
    pub fn density(&self, x: f64, z: f64, f: &Frame, obstacle: Option<impl Fn(f64, f64) -> f64>, pushers: &[Pusher]) -> f64 {
        let mut d = self.base(x, z, f);
        if let Some(obstacle) = obstacle {
            // Сквозь постройку облако не проходит, за ней по ветру — просвет, а по бокам гуще: облако обтекает стену
            let near = obstacle(x, z);
            let (mut wake, mut side) = (0.0_f64, 0.0_f64);
            if f.windy {
                for s in (2..=WAKE as i32).step_by(2).map(f64::from) {
                    let o = obstacle(x - f.dx * s, z - f.dz * s);
                    if o > 0.02 {
                        wake = wake.max(smoothstep(0.1, 0.6, o) * (1.0 - smoothstep(WAKE * 0.55, WAKE, s)));
                    }
                }
                let (px, pz) = (-f.dz, f.dx); // поперёк ветра
                for s in [5.0, 9.0] {
                    for a in [0.0, 6.0] {
                        side = side
                            .max(obstacle(x + px * s - f.dx * a, z + pz * s - f.dz * a))
                            .max(obstacle(x - px * s - f.dx * a, z - pz * s - f.dz * a));
                    }
                }
            }
            let free = (1.0 - near) * (1.0 - wake);
            d *= free;
            if side > 0.02 && free > 0.02 {
                d = d.max(0.85 * side * free * self.base(x - f.dx * 8.0, z - f.dz * 8.0, f));
            }
        }
        for p in pushers {
            let q = ((x - p.x).powi(2) + (z - p.z).powi(2)) / (p.r * p.r);
            if q < 9.0 {
                d *= 1.0 - p.s * exp(-q);
            }
        }
        clamp(d, 0.0, 1.0)
    }
}

/// Направление ветра словами — откуда дует
pub fn wind_name(vx: f64, vz: f64) -> &'static str {
    if hypot2(vx, vz) < 0.05 {
        return "штиль";
    }
    let a = atan2(-vz, -vx);
    let names =
        ["восточный", "юго-восточный", "южный", "юго-западный", "западный", "северо-западный", "северный", "северо-восточный"];
    names[((round(a / (PI / 4.0)) + 8.0) % 8.0) as usize]
}
