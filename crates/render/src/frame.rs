//! Откуда и при каком небе смотрим — и те же данные в том виде, в каком их ждут шейдеры.

use dreamland_core::config::{BLOCK_LIGHT_COLOR, CHUNK};
use dreamland_core::sky::{Sky, campfire_flicker, light_brightness};
use glam::{DVec3, Mat4, Vec3, Vec4};

/// Ближе этого не видно ничего
pub const NEAR: f32 = 0.1;
/// Сколько светящихся предметов в руках освещают мир разом
pub const GLOWS: usize = 4;
const UNDERWATER: [f64; 3] = [0x1d as f64 / 255.0, 0x4f as f64 / 255.0, 0x8c as f64 / 255.0];

/// Из чего складывается уровень графики
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quality {
    /// Точек по стороне карты теней; 0 — теней нет
    pub shadow: u32,
    /// Ширина отражения; 0 — отражается только небо
    pub mirror: u32,
    /// Отсчётов затенения в щелях
    pub ao: u32,
    /// Свечение ярких мест
    pub bloom: f32,
    /// Плёночная кривая, цвета по времени суток, виньетка
    pub finish: bool,
    /// Листва качается
    pub sway: bool,
    /// Мир рисуется мельче экрана во столько раз, 0,5…1
    pub scale: f32,
}

impl Quality {
    pub const LOW: Self = Self { shadow: 0, mirror: 0, ao: 0, bloom: 0.0, finish: false, sway: false, scale: 1.0 };
    pub const MEDIUM: Self = Self { shadow: 1024, mirror: 384, ao: 10, bloom: 0.0, finish: true, sway: true, scale: 1.0 };
    pub const HIGH: Self = Self { shadow: 2048, mirror: 768, ao: 20, bloom: 0.32, finish: true, sway: true, scale: 1.0 };
}

/// Откуда и при каком небе смотрим
#[derive(Clone, Debug)]
pub struct View {
    pub eye: DVec3,
    pub yaw: f64,
    pub pitch: f64,
    /// Наклон головы: от удара и в воде
    pub roll: f64,
    /// Угол обзора по вертикали, градусы
    pub fov: f64,
    pub sky: Sky,
    pub time: f64,
    pub sway_time: f64,
    /// Ветер, блоков в секунду
    pub wind: [f64; 2],
    pub under: bool,
    /// Камера в лаве: видно на шаг вперёд
    pub lava: bool,
    /// Где туман начинается и где закрывает всё
    pub fog: [f64; 2],
    /// Дымка вдали: 1 — обычная, в пещере её нет
    pub haze: f64,
    /// Уровень воды в этом мире
    pub sea: f64,
    /// Перистые полосы высоко в небе
    pub wisps: bool,
    /// Картинка плывёт: 0 — нет, 1 — вовсю
    pub swim: f64,
}

impl View {
    pub fn ahead(&self) -> DVec3 {
        let (s, c) = self.yaw.sin_cos();
        let (up, flat) = self.pitch.sin_cos();
        DVec3::new(-s * flat, up, -c * flat)
    }

    /// Вправо и вверх — до края картинки на расстоянии 1 от глаза, и вперёд
    pub(crate) fn axes(&self, aspect: f32) -> [Vec3; 3] {
        let ahead = self.ahead().as_vec3();
        let flat = DVec3::new(self.yaw.cos(), 0.0, -self.yaw.sin()).as_vec3();
        let top = flat.cross(ahead);
        let (s, c) = (self.roll as f32).sin_cos();
        let tan = (self.fov.to_radians() / 2.0).tan() as f32;
        [(flat * c + top * s) * tan * aspect, (top * c - flat * s) * tan, ahead]
    }

    /// Точка от глаза → картинка. Дальней плоскости нет: глубина — NEAR, делённая на расстояние
    pub(crate) fn matrix(&self, aspect: f32) -> Mat4 {
        let [right, up, ahead] = self.axes(aspect);
        rows([
            (right / right.length_squared()).extend(0.0),
            (up / up.length_squared()).extend(0.0),
            Vec4::W * NEAR,
            ahead.extend(0.0),
        ])
    }

    /// Четыре стороны поля зрения — плоскости через глаз, нормаль внутрь
    pub fn sides(&self, aspect: f32) -> [Vec3; 4] {
        let [right, up, ahead] = self.axes(aspect);
        let (x, y) = (right / right.length_squared(), up / up.length_squared());
        [ahead + x, ahead - x, ahead + y, ahead - y]
    }
}

pub(crate) fn rows(rows: [Vec4; 4]) -> Mat4 {
    Mat4::from_cols_array_2d(&rows.map(Into::into)).transpose()
}

/// Светящийся предмет в чьей-то руке
#[derive(Clone, Copy, Debug)]
pub struct Glow {
    pub at: DVec3,
    /// Уровень света, как у блоков
    pub level: f64,
    pub color: [f64; 3],
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct FrameData {
    pub view_proj: [f32; 16],
    right: [f32; 3],
    time: f32,
    up: [f32; 3],
    sway_time: f32,
    ahead: [f32; 3],
    under: f32,
    eye: [f32; 3],
    fog_near: f32,
    zenith: [f32; 3],
    fog_far: f32,
    horizon: [f32; 3],
    haze: f32,
    glow: [f32; 3],
    low_fog: f32,
    sun: [f32; 3],
    low_y: f32,
    sun_color: [f32; 3],
    sun_visible: f32,
    light: [f32; 3],
    sky_level: f32,
    under_color: [f32; 3],
    moon_visible: f32,
    block_color: [f32; 3],
    flicker: f32,
    chunk: [i32; 2],
    pub wind: [f32; 2],
    size: [f32; 2],
    warm: f32,
    cool: f32,
    pub sun_matrix: [f32; 16],
    pub mirror_matrix: [f32; 16],
    held: [[f32; 4]; GLOWS],
    held_color: [[f32; 4]; GLOWS],
    screen: [f32; 2],
    tan: [f32; 2],
    pub shade: f32,
    pub sun_texel: f32,
    pub mirror_y: f32,
    stars: f32,
    dots: f32,
    wisps: f32,
    ao: f32,
    finish: f32,
    bloom: f32,
    pub flutter: f32,
    lava: f32,
    swim: f32,
}

fn narrow(c: [f64; 3]) -> [f32; 3] {
    c.map(|v| v as f32)
}

fn part(on: bool) -> f32 {
    if on { 1.0 } else { 0.0 }
}

/// Куда рисуем: мир — в свою картинку, она — на экран; `dots` — точек экрана на точку интерфейса
#[derive(Clone, Copy, Debug)]
pub(crate) struct Sizes {
    pub world: (u32, u32),
    pub screen: (u32, u32),
    pub dots: f32,
}

impl FrameData {
    pub fn new(v: &View, q: &Quality, glows: &[Glow], sizes: Sizes) -> Self {
        let wide = |(w, h): (u32, u32)| [w as f32, h as f32];
        let (size, screen) = (wide(sizes.world), wide(sizes.screen));
        let aspect = screen[0] / screen[1];
        let [right, up, ahead] = v.axes(aspect);
        let chunk = [v.eye.x, v.eye.z].map(|c| (c / CHUNK as f64).floor());
        let s = &v.sky;
        let light = s.tint();
        let open = light_brightness(14.0, s.level);
        let flicker = campfire_flicker(v.time);
        let speed = v.wind[0].hypot(v.wind[1]);
        let amp = if q.sway { 0.02 + 0.05 * (speed / 12.0).min(1.0) } else { 0.0 };
        let held = |n: usize| glows.get(n).filter(|g| g.level > 0.0);
        Self {
            view_proj: v.matrix(aspect).to_cols_array(),
            right: right.into(),
            time: v.time as f32,
            up: up.into(),
            sway_time: v.sway_time as f32,
            ahead: ahead.into(),
            under: part(v.under || v.lava),
            eye: [v.eye.x - chunk[0] * CHUNK as f64, v.eye.y, v.eye.z - chunk[1] * CHUNK as f64].map(|c| c as f32),
            fog_near: match (v.lava, v.under) {
                (true, _) => -1.1,
                (_, true) => 1.0,
                _ => v.fog[0] as f32,
            },
            zenith: narrow(s.zenith),
            fog_far: match (v.lava, v.under) {
                (true, _) => 2.4,
                (_, true) => 18.0,
                _ => v.fog[1] as f32,
            },
            horizon: narrow(s.horizon),
            haze: if v.under || v.lava { 0.0 } else { (0.54 * (1.0 - s.cool * 0.8) * (1.0 - s.warm * 0.45) * v.haze) as f32 },
            glow: narrow(s.glow),
            low_fog: (0.1 + 0.14 * s.warm + 0.06 * s.cool) as f32,
            sun: narrow(s.sun),
            low_y: v.sea as f32 + 2.0,
            sun_color: narrow(s.sun_color),
            sun_visible: s.sun_visible as f32,
            light: narrow(light),
            sky_level: s.level as f32,
            under_color: std::array::from_fn(|k| (srgb_to_linear(UNDERWATER[k]) * light[k] * open) as f32),
            moon_visible: s.moon_visible as f32,
            block_color: narrow(BLOCK_LIGHT_COLOR.map(|c| c * flicker)),
            flicker: flicker as f32,
            chunk: chunk.map(|c| c as i32),
            wind: if speed > 0.01 { v.wind.map(|w| (w / speed * amp) as f32) } else { [(amp * 0.7) as f32; 2] },
            size,
            warm: s.warm as f32,
            cool: s.cool as f32,
            sun_matrix: [0.0; 16],
            mirror_matrix: [0.0; 16],
            held: std::array::from_fn(|n| held(n).map_or([0.0; 4], |g| (g.at - v.eye).as_vec3().extend(g.level as f32).into())),
            held_color: std::array::from_fn(|n| {
                held(n).map_or([0.0; 4], |g| Vec3::from(narrow(g.color.map(|c| c * flicker))).extend(0.0).into())
            }),
            screen,
            tan: [right.length(), up.length()],
            shade: 0.0,
            sun_texel: 0.0,
            mirror_y: -1e6,
            stars: if s.stars > 0.005 { s.stars as f32 } else { 0.0 },
            dots: sizes.dots * size[1] / screen[1],
            wisps: part(v.wisps),
            ao: if v.lava { 0.0 } else { q.ao as f32 },
            finish: part(q.finish),
            bloom: q.bloom,
            flutter: 1.0,
            lava: part(v.lava),
            swim: v.swim as f32,
        }
    }
}

impl FrameData {
    /// Тот же кадр через другую матрицу
    pub fn through(&self, view_proj: [f32; 16]) -> Self {
        Self { view_proj, ..*self }
    }

    pub fn fog(&self) -> [f32; 2] {
        [self.fog_near, self.fog_far]
    }
}

fn srgb_to_linear(c: f64) -> f64 {
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}
