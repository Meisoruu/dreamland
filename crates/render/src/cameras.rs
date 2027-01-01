//! Две лишние камеры кадра: от солнца — для теней и снизу из-под воды — для отражения. Каждая — ещё один проход по
//! миру, поэтому они работают по очереди, через кадр. Матрица у них своя: пропущенный кадр ничего не сдвигает.

use dreamland_core::math::smoothstep;
use glam::{DVec3, Mat4, Vec3, Vec4};

use crate::frame::{Quality, View, rows};

/// Половина стороны карты теней, блоков
const REACH: f64 = 24.0;
/// Солнце смотрит на игрока с такого расстояния и видит от ближней до дальней плоскости
const AWAY: f64 = 80.0;
const DEPTH: [f64; 2] = [0.1, 160.0];
/// Ниже солнце теней не даёт: карта растянулась бы на полмира
const LOW_SUN: f64 = 0.04;
/// Игрок ушёл от прошлого снимка дальше — ждать очереди нельзя
const FAR: f64 = 2.0;
/// Солнце сдвинулось на столько, радиан — тени пора обновить: за это время край уходит меньше чем на точку карты
const TURNED: f64 = 1.2e-3;
/// Срез отражения чуть ниже воды, иначе у берега щель
const BELOW: f64 = 0.01;

/// Камера, которая сняла свою картинку раньше: точка мира → место на той картинке
#[derive(Clone, Copy, Debug)]
struct Shot {
    eye: DVec3,
    matrix: Mat4,
}

impl Shot {
    /// То же для точек, отсчитанных от глаза `eye`
    fn from(&self, eye: DVec3) -> Mat4 {
        self.matrix * Mat4::from_translation((eye - self.eye).as_vec3())
    }
}

/// Коробка целиком за одной из сторон картинки — её не видно. `center` — от глаза камеры
fn outside(m: &Mat4, center: Vec3, half: Vec3) -> bool {
    let [x, y, z, w] = [m.row(0), m.row(1), m.row(2), m.row(3)];
    let away = |side: Vec4| side.dot(center.extend(1.0)) + side.truncate().abs().dot(half) < 0.0;
    away(w + x) || away(w - x) || away(w + y) || away(w - y) || away(z) || away(w - z)
}

/// Что снять в этом кадре: камера и что она видит
#[derive(Clone, Copy, Debug)]
pub struct Camera {
    shot: Shot,
    pub eye: DVec3,
}

impl Camera {
    /// Видит ли камера коробку; `center` — в мире
    pub fn sees(&self, center: DVec3, half: Vec3) -> bool {
        !outside(&self.shot.matrix, (center - self.shot.eye).as_vec3(), half)
    }
}

#[derive(Clone, Copy, Debug)]
struct Sun {
    shot: Shot,
    dir: DVec3,
    epoch: u32,
}

#[derive(Clone, Copy, Debug)]
struct Mirror {
    shot: Shot,
    height: f64,
}

/// Чем заняты лишние камеры
#[derive(Debug, Default)]
pub struct Cameras {
    turn: bool,
    sun: Option<Sun>,
    mirror: Option<Mirror>,
    /// Какие из них снимают в этом кадре
    pub sun_now: bool,
    pub mirror_now: Option<View>,
}

fn sun_shot(eye: DVec3, dir: DVec3, size: u32) -> Shot {
    let x = DVec3::Y.cross(dir).normalize();
    let y = dir.cross(x);
    let step = 2.0 * REACH / f64::from(size);
    // Сетка карты закреплена в мире: при ходьбе края теней не дрожат
    let row = |a: DVec3| ((a / REACH).as_vec3()).extend((((-a.dot(eye) / step).round() * step + a.dot(eye)) / REACH) as f32);
    let [near, far] = DEPTH;
    let z = (dir / (far - near)).as_vec3().extend((1.0 - (AWAY - near) / (far - near)) as f32);
    Shot { eye, matrix: rows([row(x), row(y), z, Vec4::W]) }
}

/// Взгляд из-под воды, отражённый от неё, и матрица, у которой ближняя плоскость лежит на воде
fn mirror_shot(v: &View, height: f64, aspect: f32) -> Option<(View, Shot)> {
    let eye = DVec3::new(v.eye.x, 2.0 * height - v.eye.y, v.eye.z);
    let under = View { eye, pitch: -v.pitch, roll: -v.roll, ..v.clone() };
    let [right, up, ahead] = under.axes(aspect);
    let top = ahead.y + right.y.abs() + up.y.abs();
    if top <= 1e-4 {
        return None; // смотрим вверх: воды в кадре нет
    }
    let m = under.matrix(aspect);
    // Глубина — 1 на воде и убывает вверх; наклон такой, чтобы в кадре она не ушла ниже нуля
    let k = 1.0 / top;
    let w = m.row(3);
    let z = w - Vec4::new(0.0, k, 0.0, -k * (height - BELOW - eye.y) as f32);
    Some((under, Shot { eye, matrix: rows([m.row(0), m.row(1), z, w]) }))
}

impl Cameras {
    /// Картинки камер заменены — снимать заново
    pub fn forget(&mut self) {
        (self.sun, self.mirror) = (None, None);
    }

    /// Решить, что снимать в этом кадре. `water` — высота воды, которую отражать; `epoch` меняется вместе с чанками
    pub fn plan(&mut self, v: &View, q: &Quality, water: Option<f64>, epoch: u32, aspect: f32) -> [Option<Camera>; 2] {
        self.turn = !self.turn;
        let near = |s: &Shot, eye: DVec3| s.eye.distance_squared(eye) < FAR * FAR;
        let dir = DVec3::from(v.sky.sun);
        if q.shadow == 0 || dir.y <= LOW_SUN {
            self.sun = None;
        }
        let still = |s: &Sun| s.shot.eye.distance_squared(v.eye) < 1e-6 && s.dir.dot(dir) > (TURNED).cos() && s.epoch == epoch;
        self.sun_now = q.shadow > 0
            && dir.y > LOW_SUN
            && self.sun.as_ref().is_none_or(|s| !near(&s.shot, v.eye) || (self.turn && !still(s)));
        if self.sun_now {
            self.sun = Some(Sun { shot: sun_shot(v.eye, dir, q.shadow), dir, epoch });
        }
        self.mirror_now = None;
        match water.filter(|_| q.mirror > 0 && !v.under && !v.lava) {
            None => self.mirror = None,
            Some(height) => {
                let under = DVec3::new(v.eye.x, 2.0 * height - v.eye.y, v.eye.z);
                if self.turn && self.mirror.as_ref().is_some_and(|m| near(&m.shot, under)) {
                    // не его очередь
                } else if let Some((view, shot)) = mirror_shot(v, height, aspect) {
                    self.mirror = Some(Mirror { shot, height });
                    self.mirror_now = Some(view);
                } else {
                    self.mirror = None;
                }
            }
        }
        let sun = self.sun.filter(|_| self.sun_now).map(|s| Camera { shot: s.shot, eye: v.eye + s.dir * AWAY });
        let mirror = self.mirror.filter(|_| self.mirror_now.is_some()).map(|m| Camera { shot: m.shot, eye: m.shot.eye });
        [sun, mirror]
    }

    /// Матрица и сила теней для точек, отсчитанных от `eye`
    pub fn shade(&self, eye: DVec3, v: &View) -> Option<(Mat4, f32)> {
        let s = self.sun.as_ref()?;
        Some((s.shot.from(eye), (smoothstep(LOW_SUN, 0.23, v.sky.sun[1]) * v.sky.sun_visible) as f32))
    }

    /// Матрица отражения и высота воды от глаза
    pub fn mirror(&self, eye: DVec3) -> Option<(Mat4, f32)> {
        let m = self.mirror.as_ref()?;
        Some((m.shot.from(eye), (m.height - eye.y) as f32))
    }
}

/// Точка карты теней, блоков
pub fn texel(size: u32) -> f32 {
    (2.0 * REACH / f64::from(size.max(1))) as f32
}

#[cfg(test)]
mod tests {
    use super::*;
    use dreamland_core::sky::Sky;

    fn view(eye: DVec3, pitch: f64) -> View {
        View {
            eye,
            yaw: 0.7,
            pitch,
            roll: 0.05,
            fov: 70.0,
            sky: Sky::new(0.18, 0.2),
            time: 0.0,
            sway_time: 0.0,
            wind: [0.0; 2],
            under: false,
            lava: false,
            fog: [50.0, 100.0],
            haze: 1.0,
            sea: 60.0,
            wisps: false,
            swim: 0.0,
        }
    }

    fn place(m: &Mat4, p: Vec3) -> Vec3 {
        let q = *m * p.extend(1.0);
        q.truncate() / q.w
    }

    #[test]
    fn sun_map_is_fixed_to_the_world() {
        let dir = DVec3::from(view(DVec3::ZERO, 0.0).sky.sun);
        let world = DVec3::new(1003.2, 71.4, -2010.6);
        let at = |eye: DVec3| place(&sun_shot(eye, dir, 2048).from(eye), (world - eye).as_vec3());
        let (a, b) = (at(DVec3::new(1000.0, 70.0, -2000.0)), at(DVec3::new(1003.37, 70.21, -2001.9)));
        // Сдвиг глаза — целое число точек карты
        let moved = ((a - b) * 1024.0).truncate();
        assert!((moved - moved.round()).abs().max_element() < 0.02, "{moved}");
        // Ближе к солнцу — больше глубина
        let up = |k: f64| place(&sun_shot(world, dir, 2048).matrix, (dir * k).as_vec3());
        assert!(up(5.0).z > up(0.0).z && up(79.0).z < 1.0 && up(-79.0).z > 0.0);
        assert!((up(5.0).truncate() - up(0.0).truncate()).length() < 1e-4, "вдоль лучей место одно и то же");
    }

    #[test]
    fn mirror_shows_the_world_upside_down() {
        let v = view(DVec3::new(10.0, 66.0, 20.0), -0.3);
        let (under, shot) = mirror_shot(&v, 60.9, 1.6).unwrap();
        // Точка на берегу и её отражение в воде попадают на одну высоту поверхности
        let shore = v.eye + v.ahead() * 20.0 * DVec3::new(1.0, 0.0, 1.0);
        let seen = |y: f64| place(&shot.matrix, (DVec3::new(shore.x, y, shore.z) - under.eye).as_vec3());
        assert!(seen(61.5).z < 1.0 && seen(61.5).z > 0.0);
        assert!(seen(60.5).z > 1.0, "ниже воды в отражение не попадает");
        assert!(seen(61.5).z > seen(64.0).z, "глубина убывает вверх от воды");
        let far = place(&shot.matrix, (under.ahead() * 5000.0).as_vec3());
        assert!(far.z >= 0.0, "далёкое не срезано: {far}");
        assert!(mirror_shot(&view(v.eye, 1.2), 60.9, 1.6).is_none(), "смотрим в небо");
    }

    #[test]
    fn cameras_take_turns() {
        let mut c = Cameras::default();
        let mut v = view(DVec3::new(0.0, 70.0, 0.0), -0.2);
        let mut step = |c: &mut Cameras, dx: f64, epoch| {
            v.eye.x += dx;
            c.plan(&v, &Quality::HIGH, Some(62.9), epoch, 1.6).map(|x| x.is_some())
        };
        assert_eq!(step(&mut c, 0.0, 0), [true, true], "сначала снимают обе");
        let walk: Vec<_> = (0..4).map(|_| step(&mut c, 0.1, 0)).collect();
        assert!(walk.windows(2).all(|w| w[0] != w[1] && w[0][0] != w[0][1]), "потом по очереди: {walk:?}");
        assert_eq!(step(&mut c, 5.0, 0), [true, true], "игрок прыгнул далеко");
        let stay: Vec<_> = (0..4).map(|_| step(&mut c, 0.0, 0)[0]).collect();
        assert_eq!(stay, [false; 4], "стоим, солнце на месте — тени те же");
        assert_eq!((0..2).filter(|_| step(&mut c, 0.0, 1)[0]).count(), 1, "изменился блок");
        assert_eq!(c.plan(&v, &Quality::LOW, Some(62.9), 1, 1.6).map(|x| x.is_some()), [false; 2]);
        assert!(c.shade(v.eye, &v).is_none() && c.mirror(v.eye).is_none());
    }
}
