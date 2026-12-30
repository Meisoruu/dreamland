//! Просмотрщик коровы: `dreamland --cow`. Любой клип и лицо, пауза, кадр за кадром, скорость, вид с любой стороны,
//! скелет, оси, коробка — и рядом тот же кадр из Blender, если известна папка с исходниками автора. Поза, матрицы и
//! шейдер — те же, что в игре.

use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use dreamland_art::gif::Gif;
use dreamland_art::shelf::Picture;
use dreamland_core::mobs::cow::{COW, CowAnimation, Expression, SCALE};
use dreamland_core::mobs::sheep::clips::Clip;
use glam::{DMat3, DVec3, DVec4, EulerRot, Mat4, Vec4};

use crate::debug::{Flow, cow_controls};
use crate::mobs::cow::Puppet;
use crate::ui::{Area, Look, To, Ui, font, id, rgb, rgba};

/// Ширина панели справа
const PANEL: f32 = 384.0;
/// Глубина съёмки, блоков: корова — посередине
const DEEP: f64 = 40.0;
/// Фон снимков автора
const PAPER: u32 = 0xff_e6d9;
/// Камера «Cow • Portrait» из Cow.blend: место, назад по взгляду, ширина кадра
const AUTHOR: ([f64; 3], [f64; 3], f64) =
    ([5.32, -7.21, 3.0], [0.593_442_261_219_024_7, -0.780_844_986_438_751_2, 0.195_211_023_092_269_9], 3.5);

/// Точка из Blender → блоки игры: корова стоит в нуле и смотрит вдоль −Z
fn from_blender([x, y, z]: [f64; 3]) -> DVec3 {
    DVec3::new(-x, z, y)
}

/// Откуда снят каждый GIF автора: поворот и наклон от портрета, градусы, ширина кадра и сдвиг вправо и вверх, блоки.
/// В GIF камера не записана — подобрана по очертаниям первого кадра. Нужна только здесь, чтобы кадры стояли рядом
fn shot(anim: CowAnimation) -> [f64; 5] {
    use CowAnimation as A;
    match anim {
        A::Idle => [4.0, 1.0, 2.13, 0.09, -0.06],
        A::Sleep => [4.0, 1.0, 2.21, -0.05, -0.28],
        A::ShakeBody => [4.0, 1.0, 2.09, 0.03, -0.035],
        A::EatStart => [24.0, 1.0, 2.74, -0.11, -0.04],
        A::EatLoop => [24.0, 1.0, 2.76, -0.12, -0.16],
        A::EatEnd => [24.0, 1.0, 2.72, -0.13, -0.035],
        A::WakeUp => [24.0, 3.0, 2.42, -0.04, -0.04],
        A::LieDown => [22.0, 3.0, 2.32, -0.04, 0.01],
        A::Walk => [24.0, 0.0, 2.29, 0.12, -0.05],
        A::Run => [24.0, 0.0, 2.44, 0.16, 0.015],
        A::Jump => [24.0, 0.0, 2.48, 0.15, 0.17],
        A::TailSwish => [90.0, 0.0, 2.54, 0.26, -0.02],
        A::Death => [-4.0, 12.0, 2.26, 0.09, -0.18],
        A::Scared => [-15.0, 1.0, 2.06, 0.005, 0.02],
        A::Curious | A::LickNose | A::Hurt | A::Chew | A::Moo | A::IdleLookAround => [-15.0, 1.0, 1.79, -0.06, -0.01],
    }
}

fn like_author(anim: CowAnimation, face: bool) -> Option<Camera> {
    if face {
        let head = COW.joint("Head").map(|n| COW.joints[n].inverse_bind.inverse().translation.as_dvec3())?;
        let to = DVec3::new(-head.x, head.y + 0.2, -head.z) * SCALE;
        return Some(Camera { to, span: 1.45, ..side("спереди")? });
    }
    let [yaw, pitch, span, right, up] = shot(anim);
    let c = side("портрет")?;
    let (yaw, pitch) = (c.yaw + yaw.to_radians(), c.pitch - pitch.to_radians());
    let turn = DMat3::from_euler(EulerRot::YXZ, yaw, pitch, 0.0);
    Some(Camera { yaw, pitch, span, to: *MIDDLE + turn.x_axis * right + turn.y_axis * up })
}

#[derive(Clone, Copy, Debug)]
struct Camera {
    yaw: f64,
    pitch: f64,
    /// На что смотрит и сколько блоков влезает в меньшую сторону кадра
    to: DVec3,
    span: f64,
}

const SIDES: [&str; 8] = ["как в GIF", "портрет", "спереди", "сзади", "слева", "справа", "сверху", "снизу"];

/// Середина стоящей коровы
static MIDDLE: LazyLock<DVec3> = LazyLock::new(|| {
    let at = |k: usize| COW.parts.iter().flat_map(|p| &p.vertices).map(move |v| f64::from(v.at[k]));
    let mid = |k: usize| (at(k).fold(f64::MAX, f64::min) + at(k).fold(f64::MIN, f64::max)) / 2.0 * SCALE;
    DVec3::new(-mid(0), mid(1), -mid(2))
});

fn side(name: &str) -> Option<Camera> {
    use std::f64::consts::{FRAC_PI_2, PI};
    let (yaw, pitch) = match name {
        "портрет" => {
            let (at, back, span) = AUTHOR;
            let (at, back) = (from_blender(at) * SCALE, from_blender(back));
            let to = at - back * (at - *MIDDLE).dot(back);
            return Some(Camera { yaw: back.x.atan2(back.z), pitch: -back.y.asin(), to, span: span * SCALE });
        }
        // Левый бок — у самой коровы: она смотрит вдоль −Z, лево — вдоль −X
        "спереди" => (PI, 0.0),
        "сзади" => (0.0, 0.0),
        "слева" => (-FRAC_PI_2, 0.0),
        "справа" => (FRAC_PI_2, 0.0),
        "сверху" => (0.0, -FRAC_PI_2),
        "снизу" => (0.0, FRAC_PI_2),
        _ => return None,
    };
    Some(Camera { yaw, pitch, to: *MIDDLE, span: 2.35 })
}

pub struct Studio {
    pub cow: Puppet,
    camera: Camera,
    /// Камера — как у снимка автора: своя у каждого клипа
    like: bool,
    /// Скелет, оси костей, коробка
    pub marks: [bool; 3],
    /// Грани затенены, как в игре; иначе — чистые цвета картинки
    pub shade: bool,
    /// Рядом — снимки из Blender
    compare: bool,
    /// Без панели: одна корова на весь кадр
    bare: bool,
    /// Папка с Cow.blend
    folder: Option<PathBuf>,
    gif: Option<(String, Option<Gif>)>,
    /// Где мышь взялась за корову
    drag: Option<[f32; 2]>,
    /// Куда нарисовать корову, точек экрана, и сколько прямоугольников под ней
    pub area: Area,
    pub over: usize,
    now: f64,
}

impl Studio {
    /// `folder` — папка с Cow.blend и GIF; без неё сравнивать не с чем
    pub fn new(folder: Option<PathBuf>) -> Self {
        let mut cow = Puppet::new(0, 0, Clip::Idle, 0.0, false);
        cow.try_on(Some(CowAnimation::Idle), 0.0);
        let camera = side("портрет").unwrap_or(Camera { yaw: 0.0, pitch: 0.0, to: DVec3::ZERO, span: 2.0 });
        Self {
            cow,
            camera,
            like: true,
            marks: [false; 3],
            shade: true,
            compare: folder.is_some(),
            bare: false,
            folder,
            gif: None,
            drag: None,
            area: [0.0; 4],
            over: 0,
            now: 0.0,
        }
    }

    /// Мир → картинка: без перспективы, как у автора; глубина обратная
    pub fn view(&self) -> Mat4 {
        let c = &self.camera;
        let turn = DMat3::from_euler(EulerRot::YXZ, c.yaw, c.pitch, 0.0);
        let eye = c.to + turn.z_axis * DEEP / 2.0;
        let (w, h) = (f64::from(self.area[2]).max(1.0), f64::from(self.area[3]).max(1.0));
        let k = 2.0 * w.min(h) / c.span;
        let row = |a: DVec3, scale: f64, more: f64| -> Vec4 { (a * scale).extend(more - a.dot(eye) * scale).as_vec4() };
        let deep: DVec4 = (turn.z_axis / DEEP).extend(1.0 - turn.z_axis.dot(eye) / DEEP);
        Mat4::from_cols(row(turn.x_axis, k / w, 0.0), row(turn.y_axis, k / h, 0.0), deep.as_vec4(), Vec4::W).transpose()
    }

    /// Приказ из записки: `clip Walk 12`, `face Smirk`, `side слева`, `marks скелет оси коробка`, `bare`, `flat`…
    pub fn order(&mut self, text: &str) -> Result<(), String> {
        let words: Vec<&str> = text.split_whitespace().collect();
        let bad = || format!("просмотрщик не понимает «{text}»");
        match words[..] {
            ["clip", name, ref frame @ ..] => {
                let anim = CowAnimation::find(name).ok_or_else(bad)?;
                self.cow.try_on(Some(anim), self.now);
                self.cow.studio.speed = 1.0;
                if let Some(frame) = frame.first() {
                    let n: usize = frame.parse().map_err(|_| bad())?;
                    (self.cow.studio.speed, self.cow.studio.at) = (0.0, n.saturating_sub(1) as f64 / 30.0);
                }
            }
            ["face", name] => {
                let face = Expression::ALL.into_iter().find(|e| e.name().eq_ignore_ascii_case(name));
                if face.is_none() && name != "—" {
                    return Err(bad());
                }
                self.cow.studio.face = face;
            }
            ["speed", k] => self.cow.studio.speed = k.parse().map_err(|_| bad())?,
            ["side", "GIF"] => self.like = true,
            ["side", name] => (self.camera, self.like) = (side(name).ok_or_else(bad)?, false),
            ["turn", yaw, pitch, span] => {
                let [yaw, pitch, span] = [yaw, pitch, span].map(|v| v.parse::<f64>().unwrap_or(f64::NAN));
                if !(yaw + pitch + span).is_finite() {
                    return Err(bad());
                }
                (self.camera, self.like) = (Camera { yaw, pitch, to: *MIDDLE, span }, false);
            }
            ["marks", ref names @ ..] => self.marks = ["скелет", "оси", "коробка"].map(|m| names.contains(&m)),
            ["bare"] => (self.bare, self.compare) = (true, false),
            ["whole"] => self.bare = false,
            ["flat"] => self.shade = false,
            ["shade"] => self.shade = true,
            ["alone"] => self.compare = false,
            ["beside"] => self.compare = true,
            _ => return Err(bad()),
        }
        Ok(())
    }

    pub fn press(&mut self, code: &str) {
        let s = &mut self.cow.studio;
        match code {
            "Space" => s.speed = if s.speed == 0.0 { 1.0 } else { 0.0 },
            "ArrowLeft" => self.cow.frame_step(-1, self.now),
            "ArrowRight" => self.cow.frame_step(1, self.now),
            "ArrowUp" | "ArrowDown" => {
                let step = if code == "ArrowUp" { CowAnimation::ALL.len() - 1 } else { 1 };
                let next = (self.cow.anim() as usize + step) % CowAnimation::ALL.len();
                self.cow.try_on(Some(CowAnimation::ALL[next]), self.now);
            }
            _ => {
                let digit = code.strip_prefix("Digit").and_then(|d| d.parse::<usize>().ok());
                if let Some(name) = digit.and_then(|d| SIDES.get(d.wrapping_sub(1))) {
                    self.look(name);
                }
            }
        }
    }

    fn look(&mut self, name: &str) {
        let camera = side(name);
        self.like = camera.is_none();
        self.camera = camera.unwrap_or(self.camera);
    }

    /// Кадр из Blender: клип — тот же и тот же кадр; выбрано лицо — снимок этого лица
    fn original(&mut self) -> Option<&Picture> {
        let folder = self.folder.as_deref()?;
        let name = match self.cow.studio.face {
            Some(face) => format!("GIF/Expressions/{}.gif", face.name()),
            None => format!("GIF/Animations/{}.gif", self.cow.anim().name()),
        };
        if self.gif.as_ref().is_none_or(|g| g.0 != name) {
            let gif = load(folder, &name);
            self.gif = Some((name, gif));
        }
        let gif = self.gif.as_mut()?.1.as_mut()?;
        let time = if self.cow.studio.face.is_some() {
            self.now * 100.0 % f64::from(gif.length.max(1))
        } else {
            self.cow.studio.at * 100.0 + 0.51
        };
        Some(gif.at(time))
    }

    /// Один кадр: поза, картинка с панелью и место под корову
    pub fn frame(&mut self, ui: &mut Ui, now: f64) {
        self.now = now;
        self.cow.studio.anim.get_or_insert(CowAnimation::Idle);
        self.cow.step(now);
        if self.like {
            self.camera = like_author(self.cow.anim(), self.cow.studio.face.is_some()).unwrap_or(self.camera);
        }
        let [w, h] = ui.size;
        let stage = if self.bare { [0.0, 0.0, w, h] } else { [0.0, 0.0, (w - PANEL).max(100.0), h] };
        ui.fill([0.0, 0.0, w, h], rgb(PAPER));
        if self.bare {
            self.area = [0.0, 0.0, w * ui.scale, h * ui.scale];
            self.over = ui.paper.quads.len();
            return;
        }
        let mine = if self.compare { [0.0, 0.0, stage[2] / 2.0, h] } else { stage };
        let label = font(15.0, 700, rgb(0x5a_2c20), &[]);
        if self.compare {
            let side = (stage[2] / 2.0).min(h);
            let area = [stage[2] / 2.0, (h - side) / 2.0, side, side];
            if let Some(p) = self.original() {
                let size = [p.width, p.height];
                if let Some(spot) = ui.stored("снимок из Blender", size, |_, _| p.clone()) {
                    ui.restore(spot, p);
                    ui.picture(spot, area, false);
                }
            } else {
                ui.label(area, "Нет снимка из Blender: укажите папку с Cow.blend", &label, To::Middle);
            }
            ui.label([area[0], 14.0, side, 20.0], "Blender", &label, To::Middle);
            ui.label([mine[0], 14.0, mine[2], 20.0], "Игра", &label, To::Middle);
        }
        self.area = mine.map(|v| v * ui.scale);
        self.over = ui.paper.quads.len();
        self.steer(ui, mine);
        self.names(ui, mine);
        self.panel(ui, [stage[2], 0.0, PANEL, h]);
    }

    /// Мышь крутит камеру, колесо приближает
    fn steer(&mut self, ui: &mut Ui, area: Area) {
        let me = id("корова");
        let t = ui.touch(me, area, false);
        let (c, mouse) = (&mut self.camera, ui.events.at.filter(|_| ui.held == Some(me)));
        if let (Some(from), Some(to)) = (self.drag, mouse) {
            let [dx, dy] = [0, 1].map(|k| f64::from(to[k] - from[k]) * 0.01);
            let up = std::f64::consts::FRAC_PI_2;
            (c.yaw, c.pitch) = (c.yaw - dx, (c.pitch - dy).clamp(-up, up));
            self.like = false;
        }
        self.drag = mouse;
        if t.hover && ui.events.wheel != 0.0 {
            self.like = false;
            c.span = (c.span * 0.88_f64.powf(f64::from(ui.events.wheel))).clamp(0.3, 8.0);
        }
    }

    /// Имя кости у ближайшей к мыши оси
    fn names(&mut self, ui: &mut Ui, area: Area) {
        let Some(mouse) = ui.events.at.filter(|_| self.marks[1] && ui.over(area)) else { return };
        let (view, place) = (self.view(), crate::mobs::cow::place(DVec3::ZERO, 0.0, 1.0));
        let spot = |bone: usize| {
            let at = place.transform_point3(self.cow.bones[bone].translation.as_dvec3());
            let p = view.project_point3(at.as_vec3());
            [area[0] + (p.x + 1.0) / 2.0 * area[2], area[1] + (1.0 - p.y) / 2.0 * area[3]]
        };
        let far = |bone: usize| {
            let [x, y] = spot(bone);
            (x - mouse[0]).hypot(y - mouse[1])
        };
        let near = (0..COW.joints.len()).min_by(|&a, &b| far(a).total_cmp(&far(b))).filter(|&n| far(n) < 14.0);
        if let Some(n) = near {
            let f = font(13.0, 600, rgb(0xff_e9a8), &[]);
            let at = self.cow.bones[n].translation;
            let text = format!("{} · {:.3} {:.3} {:.3}", COW.joints[n].name, at.x, at.y, at.z);
            let [w, h] = ui.measure(&text, &f, None);
            let [x, y] = spot(n);
            ui.rect([x + 10.0, y - 12.0, w + 12.0, h + 6.0], &Look::fill(rgba(0x14_141e, 0.85)).round(5.0));
            ui.text([x + 16.0, y - 9.0], &text, &f);
        }
    }

    fn panel(&mut self, ui: &mut Ui, [x, y, w, h]: Area) {
        ui.rect([x, y, w, h], &Look::fill(rgb(0x12_141c)));
        let mut f = Flow { left: x + 12.0, x: x + 12.0, y: 14.0 };
        f.title(ui, "Корова из Blender", "");
        let about = self.cow.about(self.now);
        f.info(ui, &about);
        cow_controls(ui, &mut f, &mut self.cow, self.now, true);
        f.line();
        f.note(ui, "Вид:");
        for name in SIDES {
            if f.button(ui, name, true) {
                self.look(name);
            }
        }
        f.line();
        f.note(ui, "Показать:");
        for (mark, name) in self.marks.iter_mut().zip(["скелет", "оси", "коробка"]) {
            *mark ^= f.tick(ui, name, *mark, true);
        }
        self.shade ^= f.tick(ui, "свет как в игре", self.shade, true);
        self.compare ^= f.tick(ui, "рядом снимок из Blender", self.compare, self.folder.is_some());
        f.line();
        let help = "Мышь крутит, колесо приближает · пробел — пауза · ← → кадр · ↑ ↓ клип · 1–8 стороны";
        f.info(ui, help);
    }
}

pub fn load(folder: &Path, name: &str) -> Option<Gif> {
    Gif::read(&std::fs::read(folder.join(name)).ok()?)
}
