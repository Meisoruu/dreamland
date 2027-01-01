//! Кадр: что из мира видно — игроку, солнцу и отражению в воде, — вещи и рука, облака, интерфейс. Всё вместе отдаётся
//! видеокарте.

use std::collections::HashMap;

use dreamland_art::shelf::{Cast, LinePoint, Picture};
use dreamland_client::crew::At;
use dreamland_client::graphics::Level;
use dreamland_client::hand;
use dreamland_client::pack;
use dreamland_client::props::Props;
use dreamland_client::session::{Session, Stage};
use dreamland_client::shell::Shell;
use dreamland_client::world::{Model, chunk_of};
use dreamland_core::config::{CHUNK, HEIGHT};
use dreamland_core::items::Item;
use dreamland_core::mesh::view::{Links, SECTIONS, Walk};
use dreamland_core::sky::Sky;
use dreamland_render::gpu::Gpu;
use dreamland_render::{Camera, Close, Frame, Glow, GpuChunk, Quality, Renderer, Shown, Stats, View, close_up, wgpu};
use glam::{DVec3, Vec3};

use crate::heavens::Heavens;

/// Половина секции с запасом по краям: трава и листва качаются и выступают за свою клетку
const HALF: Vec3 = Vec3::new(9.0, 9.5, 9.0);
/// Солнце светит сбоку и ниже этого — тени бывают и под землёй: свет входит в пещеры с обрыва
const LOW_SUN: f64 = HEIGHT as f64 - 8.0;
/// Размытие спросонья, точек интерфейса, и насколько всё ярче
const BLUR: f64 = 18.0;
const GLARE: f64 = 0.9;
/// Мир под паузой: пять точек при 1080 в высоту
const HAZE: f32 = 5.0 / 1080.0;

/// Чанк, который уже на видеокарте
struct Piece {
    links: Links,
    chunk: GpuChunk,
    /// Ниже этой секции свет неба не доходит
    lit_low: usize,
    /// Ровная вода: высота и сколько её
    planes: Vec<(f32, u32)>,
}

/// Чанки на видеокарте и то, что из них видно
#[derive(Default)]
struct Chunks {
    list: HashMap<At, Piece>,
    walk: Walk,
    seen_from: Option<[i32; 3]>,
    /// Что видно из этой секции: чанк, нижняя и верхняя секции, ближние первыми
    seen: Vec<(At, usize, usize)>,
}

/// Середина нижней секции чанка — в мире
fn middle(at: At) -> DVec3 {
    let side = CHUNK as f64;
    DVec3::new(f64::from(at.0) * side + 8.0, 8.5, f64::from(at.1) * side + 8.0)
}

/// Убрать секции сверху и снизу, которых не видно; `None` — не видно ни одной
fn trim(mut lo: usize, mut hi: usize, inside: impl Fn(usize) -> bool) -> Option<(usize, usize)> {
    while lo < hi && !inside(lo) {
        lo += 1;
    }
    while lo < hi && !inside(hi) {
        hi -= 1;
    }
    (lo < hi || inside(lo)).then_some((lo, hi))
}

impl Chunks {
    fn take(&mut self, gpu: &Gpu, renderer: &mut Renderer, models: Vec<Model>) {
        for m in models {
            if let Model::Turned(at, first, quads) = &m {
                if let Some(piece) = self.list.get(at) {
                    renderer.turn(gpu, &piece.chunk, *first, quads);
                }
                continue;
            }
            self.seen_from = None;
            let old = match m {
                Model::Turned(..) => None,
                Model::Ready(at, ready) => {
                    let chunk = renderer.put(gpu, at, &ready.packed);
                    let (links, lit_low) = (ready.about.links, ready.about.lit_low);
                    self.list.insert(at, Piece { links, chunk, lit_low, planes: ready.packed.planes })
                }
                Model::Gone(at) => self.list.remove(&at),
            };
            if let Some(piece) = old {
                renderer.remove(piece.chunk);
            }
        }
    }

    fn clear(&mut self, renderer: &mut Renderer) {
        self.seen_from = None;
        self.seen.clear();
        for (_, piece) in self.list.drain() {
            renderer.remove(piece.chunk);
        }
    }

    /// До каких секций дотягивается взгляд из этой. Пока камера в той же секции, ответ прежний
    fn walk(&mut self, eye: DVec3, radius: i32) {
        let from = eye.to_array().map(chunk_of);
        if self.seen_from == Some(from) {
            return;
        }
        self.seen_from = Some(from);
        let reach = radius + 4;
        self.walk.run(eye.to_array(), reach, |cx, cz| self.list.get(&(cx, cz)).map(|c| c.links));
        let side = reach * 2 + 1;
        self.seen.clear();
        self.seen.extend(self.walk.seen.iter().enumerate().filter(|(_, s)| s.any()).map(|(i, s)| {
            let (dx, dz) = (i as i32 % side - reach, i as i32 / side - reach);
            ((from[0] + dx, from[2] + dz), usize::from(s.lo), s.hi as usize)
        }));
        self.seen.sort_by_key(|&((x, z), ..)| (x - from[0]).pow(2) + (z - from[2]).pow(2));
    }

    /// Чанки в кадре, ближние первыми
    fn shown(&self, view: &View, aspect: f32) -> Vec<(At, Shown<'_>)> {
        let eye = view.eye;
        let sides = view.sides(aspect);
        let mut shown = Vec::with_capacity(self.seen.len());
        for &(at, lo, hi) in &self.seen {
            let Some(Piece { chunk, .. }) = self.list.get(&at) else { continue };
            let center = (middle(at) - eye).as_vec3();
            if let Some((lo, hi)) = trim(lo, hi, |s| in_view(&sides, center + Vec3::Y * (s * CHUNK) as f32)) {
                shown.push((at, Shown { chunk, lo, hi }));
            }
        }
        shown
    }

    /// Какую воду отражать: больше всего и ближе всего из той, что в кадре и ниже глаз
    fn water(&self, eye: DVec3, shown: &[(At, Shown)]) -> Option<f64> {
        let mut best = (0.0, None);
        for (at, s) in shown {
            let Some(piece) = self.list.get(at) else { continue };
            let [bottom, top] = [s.lo, s.hi + 1].map(|n| (n * CHUNK) as f64);
            let d = middle(*at) - eye;
            for &(y, area) in &piece.planes {
                let y = f64::from(y);
                let score = f64::from(area) / (64.0 + d.x * d.x + d.z * d.z + (y - eye.y).powi(2));
                if y < eye.y && y > bottom && y < top && score > best.0 {
                    best = (score, Some(y));
                }
            }
        }
        best.1
    }

    /// Что видит лишняя камера среди всех чанков. `low` — с какой секции начинать
    fn seen_by(&self, camera: &Camera, low: impl Fn(&Piece) -> usize) -> Vec<Shown<'_>> {
        let mut out: Vec<(f64, Shown)> = Vec::new();
        for (&at, piece) in &self.list {
            let center = middle(at);
            let sees = |s: usize| camera.sees(center + DVec3::Y * (s * CHUNK) as f64, HALF);
            if let Some((lo, hi)) = trim(low(piece).min(SECTIONS - 1), SECTIONS - 1, sees) {
                let far = (center.x - camera.eye.x).powi(2) + (center.z - camera.eye.z).powi(2);
                out.push((far, Shown { chunk: &piece.chunk, lo, hi }));
            }
        }
        out.sort_by(|a, b| a.0.total_cmp(&b.0));
        out.into_iter().map(|(_, s)| s).collect()
    }
}

fn quality(level: Level) -> Quality {
    match level {
        Level::Low => Quality::LOW,
        Level::Medium => Quality::MEDIUM,
        Level::High => Quality::HIGH,
    }
}

/// Попадает ли секция в поле зрения
fn in_view(sides: &[Vec3; 4], center: Vec3) -> bool {
    sides.iter().all(|n| n.dot(center) + n.abs().dot(HALF) >= 0.0)
}

/// Всё, что рисует. Модели и картинки вещей переживают потерю видеокарты, остальное собирается заново
pub struct Drawer {
    chunks: Chunks,
    props: Props,
    cast: Cast,
    hand: Cast,
    /// Фигурка в окне инвентаря
    portrait: Cast,
    /// Просмотрщик: корова и отметки поверх неё
    studio: [Cast; 2],
    lines: Vec<LinePoint>,
    heavens: Heavens,
    /// Накопленная фаза листвы: ветер меняется — она не прыгает
    sway: f64,
    game: u32,
}

/// Кадр, который осталось нарисовать
pub struct Scene {
    pub view: View,
    quality: Quality,
    glows: Vec<Glow>,
    sight: Option<(f32, f32)>,
    dots: f32,
}

/// Заданный вид для сверки с прежней игрой: ничего случайного в нём нет
pub struct Still {
    pub at: [f64; 3],
    pub yaw: f64,
    pub pitch: f64,
    pub phase: f64,
    pub cover: f64,
    pub wind: [f64; 2],
    pub time: f64,
    pub sway: f64,
    pub fov: f64,
    pub under: bool,
    pub lava: bool,
    pub level: Level,
}

impl Drawer {
    pub fn new() -> Self {
        Self {
            chunks: Chunks::default(),
            props: Props::new(),
            cast: Cast::default(),
            hand: Cast::default(),
            portrait: Cast::default(),
            studio: Default::default(),
            lines: Vec::new(),
            heavens: Heavens::default(),
            sway: 0.0,
            game: 0,
        }
    }

    /// Видеокарта потеряна вместе со всем, что ей отдали
    pub fn forget(&mut self, shell: &mut Shell) {
        self.chunks = Chunks::default();
        self.heavens.forget();
        if let Some(s) = &mut shell.session {
            s.world.forget_models();
        }
    }

    /// Сценка без руки перед глазами
    pub fn hide_hand(&mut self) {
        self.hand.clear();
    }

    pub fn chunks(&self) -> usize {
        self.chunks.list.len()
    }

    fn view(&mut self, s: &Session, dt: f64, wisps: bool) -> View {
        let wind = s.clouds.weather.wind(&s.weather, s.clock());
        self.sway += dt * (1.2 + wind[0].hypot(wind[1]).min(15.0) * 0.12);
        let c = &s.camera;
        let far = s.reach();
        let [near, end] = s.cave.fog();
        View {
            eye: DVec3::new(c.at.x, c.at.y, c.at.z),
            yaw: c.yaw,
            pitch: c.pitch,
            roll: c.roll,
            fov: s.fov,
            sky: s.sky,
            time: s.now,
            sway_time: self.sway,
            wind,
            under: s.underwater(),
            lava: s.in_lava(),
            fog: [far * 0.55 * near, far * end],
            haze: 1.0 - s.cave.fade,
            sea: f64::from(s.world.generator.sea),
            wisps,
            swim: s.smear.map_or(0.0, dreamland_client::poop::sway),
        }
    }

    /// Вещи одного кадра и чанки, которые за этот кадр собрались. Вызывать после `shell.frame`
    pub fn prepare(&mut self, gpu: &Gpu, renderer: &mut Renderer, shell: &mut Shell, size: (u32, u32), dt: f64) -> Scene {
        if self.game != shell.games || shell.session.is_none() {
            self.game = shell.games;
            self.chunks.clear(renderer);
            self.heavens = Heavens::default();
        }
        self.cast.clear();
        self.hand.clear();
        self.portrait.clear();
        self.studio.iter_mut().for_each(Cast::clear);
        self.lines.clear();
        if let Some(st) = &shell.studio {
            let [cow, marks] = &mut self.studio;
            self.props.studio(st, cow, marks);
        }
        let settings = &shell.memory.settings;
        let quality = quality(shell.graphics.level(settings.graphics));
        let (dots, haze) = (shell.ui.scale, shell.haze());
        let mut scene = Scene {
            view: nowhere(),
            quality: Quality { scale: settings.scale as f32 / 100.0, ..quality },
            glows: Vec::new(),
            sight: None,
            dots,
        };
        if let Some(s) = &mut shell.session {
            self.chunks.take(gpu, renderer, std::mem::take(&mut s.world.models));
            if s.stage == Stage::Playing {
                self.heavens.update(s, settings.clouds);
                scene.view = self.view(s, dt, settings.clouds == "live");
                let at = |p: dreamland_core::math::Point| DVec3::new(p.x, p.y, p.z);
                scene.glows = s.glows.iter().map(|g| Glow { at: at(g.at), level: g.level, color: g.color }).collect();
                let wake = s.wake.as_ref().map(|w| w.sight()).filter(|w| w.blur > 0.01);
                let (blur, light) = wake.map_or((0.0, 1.0), |w| ((w.blur * BLUR) as f32 * dots, (1.0 + w.glare * GLARE) as f32));
                let blur = blur.max(haze * HAZE * size.1 as f32);
                scene.sight = (blur > 0.0).then_some((blur, light));
                let known: Vec<Item> = s.drops.list.values().map(|d| d.item).filter(|i| !s.drops.lift.contains_key(i)).collect();
                for item in known {
                    let lift = self.props.lift(item);
                    s.drops.lift.insert(item, lift);
                }
                self.props.high = f64::from(size.1) * scene.quality.scale as f64;
                self.props.world(s, &mut self.cast, &mut self.lines);
                if shell.open {
                    self.lines.clear(); // под паузой нет ни контура блока, ни руки
                } else {
                    let eye = s.camera.at;
                    shell.panel.lines(s, |a, b, color| {
                        let point = |p: [f64; 3]| LinePoint {
                            at: [p[0] - eye.x, p[1] - eye.y, p[2] - eye.z].map(|v| v as f32),
                            color: [color[0] as f32, color[1] as f32, color[2] as f32, 0.8],
                        };
                        self.lines.extend([point(a), point(b)]);
                    });
                    self.props.hand(s, f64::from(size.0) / f64::from(size.1), &mut self.hand);
                    if let Some(p) = &shell.pack.portrait {
                        self.props.portrait(s, p, &mut self.portrait);
                    }
                }
            }
        }
        shell.meter.clouds = self.heavens.about();
        renderer.stock(gpu, &self.props.shelf);
        scene
    }

    /// Снять мир на память: тот же вид, но без руки, контура блока, надписей, меню и размытия
    pub fn remember(&mut self, gpu: &Gpu, renderer: &mut Renderer, shell: &mut Shell, scene: &mut Scene, size: (u32, u32)) {
        let sight = scene.sight.take();
        let (hand, portrait) = (std::mem::take(&mut self.hand), std::mem::take(&mut self.portrait));
        let (lines, quads) = (std::mem::take(&mut self.lines), std::mem::take(&mut shell.ui.paper.quads));
        let dots = self.draw(gpu, renderer, shell, scene, size, |r, frame| r.picture(gpu, size, frame));
        scene.sight = sight;
        (self.hand, self.portrait, self.lines, shell.ui.paper.quads) = (hand, portrait, lines, quads);
        shell.picture(dots.map(|pixels| Picture { width: size.0, height: size.1, pixels }));
    }

    /// Вид для сверки: только мир, небо и облака. Чанки вокруг уже собраны
    pub fn still(&mut self, gpu: &Gpu, renderer: &mut Renderer, shell: &mut Shell, s: &Still) -> Scene {
        self.cast.clear();
        self.hand.clear();
        self.portrait.clear();
        self.lines.clear();
        let clouds = shell.memory.settings.clouds;
        if let Some(game) = &mut shell.session {
            self.chunks.take(gpu, renderer, std::mem::take(&mut game.world.models));
            (game.camera.at.x, game.camera.at.y, game.camera.at.z) = (s.at[0], s.at[1], s.at[2]);
            game.time = s.phase * game.day_length;
            self.heavens = Heavens::default(); // плотность считается сразу и вся
            self.heavens.update(game, clouds);
        }
        let (radius, sea) = shell.session.as_ref().map_or((7, 0.0), |s| (s.world.radius, f64::from(s.world.generator.sea)));
        let far = (f64::from(radius) - 0.5) * CHUNK as f64;
        shell.ui.paper.clear();
        renderer.stock(gpu, &self.props.shelf);
        Scene {
            view: View {
                eye: DVec3::from_array(s.at),
                yaw: s.yaw,
                pitch: s.pitch,
                roll: 0.0,
                fov: s.fov,
                sky: Sky::new(s.phase, s.cover),
                time: s.time,
                sway_time: s.sway,
                wind: s.wind,
                under: s.under,
                lava: s.lava,
                fog: [far * 0.55, far],
                haze: 1.0,
                sea,
                wisps: clouds == "live",
                swim: 0.0,
            },
            quality: quality(s.level),
            glows: Vec::new(),
            sight: None,
            dots: 1.0,
        }
    }

    /// Нарисовать: `paint` получает готовый кадр
    pub fn draw<T>(
        &mut self,
        gpu: &Gpu,
        renderer: &mut Renderer,
        shell: &mut Shell,
        scene: &Scene,
        size: (u32, u32),
        paint: impl FnOnce(&mut Renderer, &mut Frame) -> T,
    ) -> T {
        let Scene { view, quality, glows, sight, dots } = scene;
        let aspect = size.0 as f32 / size.1 as f32;
        let playing = shell.playing();
        let radius = shell.session.as_ref().map_or(0, |s| s.world.radius);
        if playing {
            self.chunks.walk(view.eye, radius);
        }
        let chunks = &self.chunks;
        let shown = if playing { chunks.shown(view, aspect) } else { Vec::new() };
        let quality = if playing { *quality } else { Quality::LOW };
        let water = if quality.mirror > 0 { chunks.water(view.eye, &shown) } else { None };
        let [sun, mirror] = renderer.plan(gpu, view, &quality, size, water);
        let sun = sun.map_or(Vec::new(), |c| {
            let slanting = c.eye.y < LOW_SUN;
            chunks.seen_by(&c, |p| if slanting { 0 } else { p.lit_low.saturating_sub(1) })
        });
        let mirror = mirror
            .map_or(Vec::new(), |c| chunks.seen_by(&c, |_| ((water.unwrap_or(0.0) - 1.0) / CHUNK as f64).max(0.0) as usize));
        let shown: Vec<Shown> = shown.into_iter().map(|(_, s)| s).collect();
        let mut close = Vec::new();
        if !self.hand.is_empty() {
            close.push(Close { cast: &self.hand, view: close_up(hand::FOV, aspect), area: None, over: 0 });
        }
        if let Some(p) = shell.pack.portrait.as_ref().filter(|_| !self.portrait.is_empty()) {
            let [_, _, w, h] = p.area;
            close.push(Close { cast: &self.portrait, view: close_up(pack::FOV, w / h), area: Some(p.area), over: p.over });
        }
        if let Some(st) = &shell.studio {
            let list = self.studio.iter().filter(|c| !c.is_empty());
            close.extend(list.map(|cast| Close { cast, view: st.view(), area: Some(st.area), over: st.over }));
        }
        let mut frame = Frame {
            view,
            quality: &quality,
            shown: &shown,
            sun: &sun,
            mirror: &mirror,
            glows,
            clouds: shell.session.as_ref().filter(|_| playing).and_then(|s| self.heavens.show(s)),
            cast: &self.cast,
            lines: &self.lines,
            close: &close,
            sight: *sight,
            dots: *dots,
            paper: &mut shell.ui.paper,
        };
        paint(renderer, &mut frame)
    }
}

/// Вид, когда мира ещё нет: под меню его не видно
fn nowhere() -> View {
    View {
        eye: DVec3::ZERO,
        yaw: 0.0,
        pitch: 0.0,
        roll: 0.0,
        fov: 75.0,
        sky: Sky::new(0.25, 0.3),
        time: 0.0,
        sway_time: 0.0,
        wind: [0.0; 2],
        under: false,
        lava: false,
        fog: [55.0, 100.0],
        haze: 1.0,
        sea: 0.0,
        wisps: false,
        swim: 0.0,
    }
}

/// Время карты по проходам — для журнала и отчётов
pub fn times(renderer: &Renderer) -> String {
    let list: Vec<_> =
        renderer.gpu_times().iter().map(|(name, mean, worst)| format!("{name} {mean:.2} мс (худший {worst:.2})")).collect();
    if list.is_empty() { "карта не считает".into() } else { list.join(", ") }
}

pub fn numbers(s: Stats) -> (u32, u32) {
    (s.calls, s.triangles)
}

/// Формат, в котором цвета интерфейса складываются как на странице: без перевода в линейные
pub fn plain(formats: &[wgpu::TextureFormat]) -> Option<wgpu::TextureFormat> {
    formats.iter().copied().find(|f| matches!(f, wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Rgba8Unorm))
}
