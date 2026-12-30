//! Небо и свет по времени суток: всё зависит от высоты солнца h = sin(2π·phase), где phase 0 — восход, 0.25 — полдень,
//! 0.5 — закат, 0.75 — полночь. Цвета — в sRGB, как на экране; в линейные их переводит шейдер.
//! Функцию цвета неба повторяет `crates/render/src/shaders/common.wgsl`: туман вдали того же цвета, что небо за ним.

pub mod cloud_grid;
pub mod clouds;

use std::f64::consts::TAU;

use crate::math::smoothstep as smooth;

pub type Rgb = [f64; 3];

const fn hex(n: u32) -> Rgb {
    [(n >> 16 & 255) as f64 / 255.0, (n >> 8 & 255) as f64 / 255.0, (n & 255) as f64 / 255.0]
}

fn mix(a: Rgb, b: Rgb, t: f64) -> Rgb {
    std::array::from_fn(|k| a[k] + (b[k] - a[k]) * t)
}

/// Палитра: небо в зените и у горизонта, зарево вокруг солнца, свет мира (множитель цвета блоков) и диск солнца
#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub zenith: Rgb,
    pub horizon: Rgb,
    pub glow: Rgb,
    pub light: Rgb,
    pub sun: Rgb,
}

const fn key(h: f64, zenith: u32, horizon: u32, glow: u32, light: Rgb, sun: u32) -> (f64, Palette) {
    (h, Palette { zenith: hex(zenith), horizon: hex(horizon), glow: hex(glow), light, sun: hex(sun) })
}

static KEYS: [(f64, Palette); 7] = [
    key(-1.0, 0x040816, 0x0c1428, 0x000000, [0.2, 0.22, 0.32], 0xff8040),
    key(-0.4, 0x060c20, 0x111a33, 0x000000, [0.2, 0.22, 0.32], 0xff8040),
    key(-0.16, 0x1a2448, 0x4a4064, 0x5a2c38, [0.36, 0.34, 0.44], 0xff8040),
    key(0.03, 0x3c5c96, 0xeea47a, 0xff8a4c, [0.84, 0.68, 0.56], 0xffb070),
    key(0.22, 0x5689cf, 0xf2cfae, 0xd88a50, [0.96, 0.9, 0.8], 0xffe2a8),
    key(0.48, 0x4d8be0, 0xa9d3ef, 0x6a5a40, [1.0, 1.0, 0.97], 0xfff4d6),
    key(1.0, 0x3f7fdc, 0x9ccdf0, 0x504838, [1.0, 1.0, 1.0], 0xfff8e8),
];
const GRAY_OVERCAST: Rgb = hex(0x9aa3ad);

/// Палитра при высоте солнца h: между опорными точками — плавно
pub fn palette(h: f64) -> Palette {
    let h = h.clamp(-1.0, 1.0);
    let i = KEYS[1..KEYS.len() - 1].iter().take_while(|k| h > k.0).count();
    let ((from, a), (to, b)) = (&KEYS[i], &KEYS[i + 1]);
    let t = smooth(*from, *to, h);
    Palette {
        zenith: mix(a.zenith, b.zenith, t),
        horizon: mix(a.horizon, b.horizon, t),
        glow: mix(a.glow, b.glow, t),
        light: mix(a.light, b.light, t),
        sun: mix(a.sun, b.sun, t),
    }
}

/// Восход на +X, закат на −X
pub fn sun_direction(phase: f64) -> Rgb {
    let (y, x) = (phase * TAU).sin_cos();
    let l = (x * x + y * y + 0.0625).sqrt();
    [x / l, y / l, 0.25 / l]
}

#[derive(Clone, Copy, Debug)]
pub struct Sky {
    /// Высота солнца −1…1
    pub h: f64,
    pub sun: Rgb,
    /// Свет открытого неба в уровнях: ночью 3, днём 14
    pub level: f64,
    pub zenith: Rgb,
    pub horizon: Rgb,
    pub glow: Rgb,
    pub light: Rgb,
    pub sun_color: Rgb,
    pub sun_visible: f64,
    pub moon_visible: f64,
    pub stars: f64,
    /// Закат и рассвет — теплее
    pub warm: f64,
    /// Ночь — холоднее
    pub cool: f64,
}

impl Sky {
    /// `cover` — облачность 0…1: в пасмурную погоду небо серее, свет тусклее
    pub fn new(phase: f64, cover: f64) -> Self {
        let sun = sun_direction(phase);
        let h = (phase * TAU).sin();
        let p = palette(h);
        let over = smooth(0.45, 1.0, cover);
        let day = smooth(-0.15, 0.3, h);
        let gray = GRAY_OVERCAST.map(|c| c * (0.25 + 0.75 * day));
        let dusk = smooth(-0.8, 0.8, -sun[0]);
        let twilight = smooth(-0.24, 0.0, h) * smooth(0.38, 0.04, h);
        let zenith = mix(p.zenith, mix(hex(0x495fa9), hex(0x302e77), dusk), twilight);
        let horizon = mix(p.horizon, mix(hex(0xffbc90), hex(0xff784c), dusk), twilight);
        Self {
            h,
            sun,
            level: sky_level(h),
            zenith: mix(zenith, gray, over * 0.55),
            horizon: mix(horizon, gray, over * 0.45),
            glow: p.glow.map(|c| c * (1.0 - over * 0.7)),
            light: p.light.map(|c| c * (1.0 - over * 0.15)),
            sun_color: p.sun,
            sun_visible: smooth(-0.12, 0.02, h) * (1.0 - over * 0.6),
            moon_visible: smooth(0.12, -0.02, h) * (1.0 - over * 0.6),
            stars: (1.0 - smooth(-0.25, 0.02, h)) * (1.0 - over * 0.8),
            warm: smooth(0.45, 0.02, h.abs()) * smooth(-0.2, 0.0, h) * (1.0 - over * 0.5),
            cool: 1.0 - smooth(-0.3, 0.05, h),
        }
    }

    /// Цвет неба (sRGB) в направлении `d`. Ниже горизонта — как на горизонте
    pub fn color_at(&self, d: Rgb) -> Rgb {
        let e = d[1].max(0.0);
        let up = 1.0 - (1.0 - e * smooth(0.0, 0.055, e)).powi(3);
        let band = smooth(0.38, 0.06, self.sun[1].abs()) * 4.0 * up * (1.0 - up);
        let mut c = mix(self.horizon, self.zenith, up);
        c[1] *= 1.0 - 0.27 * band;
        let to_sun = (d[0] * self.sun[0] + d[1] * self.sun[1] + d[2] * self.sun[2]).max(0.0);
        let g = (to_sun.powi(18) * 0.55 + to_sun * to_sun * 0.14) * (1.0 - e).powi(2);
        std::array::from_fn(|k| (c[k] + self.glow[k] * g).min(1.0))
    }

    /// Оттенок света без яркости: яркость даёт уровень, цвет — время суток
    pub fn tint(&self) -> Rgb {
        let most = self.light.iter().fold(1e-6, |m, &c| f64::max(m, c));
        self.light.map(|c| c / most)
    }
}

/// Цвет облаков (sRGB): на закате розовеют, в пасмурную погоду темнеют
pub fn cloud_color(phase: f64, cover: f64) -> Rgb {
    const TINT: Rgb = [1.0, 0.72, 0.6];
    let h = (phase * TAU).sin();
    let light = palette(h).light;
    let warm = smooth(0.35, 0.0, h.abs()) * smooth(-0.35, -0.05, h) * 0.55;
    let dark = 1.0 - 0.35 * smooth(0.6, 1.0, cover);
    std::array::from_fn(|k| ((0.04 + light[k]).min(1.0) * (1.0 - warm) + TINT[k] * warm * light[k].max(0.6)) * dark)
}

const LIGHT_MAX: f64 = 14.0;
const NIGHT_LEVEL: f64 = 3.0;

pub fn sky_level(h: f64) -> f64 {
    NIGHT_LEVEL + (LIGHT_MAX - NIGHT_LEVEL) * smooth(-0.15, 0.3, h)
}

/// Каким уровень света клетки стал сейчас
pub fn effective_level(level: f64, sky: f64) -> f64 {
    (level - (LIGHT_MAX - sky)).max(1.0)
}

/// Яркость клетки с дневным уровнем `level`, когда небо даёт `sky`. Глубоко под землёй — темнее
pub fn light_brightness(level: f64, sky: f64) -> f64 {
    let e = effective_level(level, sky);
    let depth = 0.45 + 0.55 * ((level - 2.0) / 7.0).clamp(0.0, 1.0);
    (0.03 + 0.97 * (e.min(LIGHT_MAX) / LIGHT_MAX).powf(1.1)) * depth
}

/// Мерцание костров, 0.92…1.0 — общее на все
pub fn campfire_flicker(t: f64) -> f64 {
    0.96 + 0.04 * (0.5 * (t * 7.3).sin() + 0.3 * (t * 13.1 + 1.7).sin() + 0.2 * (t * 3.1 + 0.4).sin())
}
