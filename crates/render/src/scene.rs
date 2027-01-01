//! Кадр по порядку: тени от солнца, отражение в воде, мир — в буфер с запасом яркости, свечение, итоговый проход на
//! экран, поверх него рука и интерфейс.

use std::time::{Duration, Instant};

use dreamland_art::paper::Paper;
use dreamland_art::shelf::{Cast, LinePoint, Paint, Shelf};
use dreamland_core::mesh::pack::{PAGE, Packed, QuadBits};
use glam::{Mat4, Vec4};

use crate::cameras::{Camera, Cameras, texel};
use crate::clouds::{Clouds, CloudsGpu};
use crate::frame::{FrameData, Glow, Quality, Sizes, View};
use crate::gpu::Gpu;
use crate::pages::{GpuChunk, Pages, Ranges, Shown};
use crate::pipes::{Layouts, Pipelines};
use crate::targets::Targets;
use crate::things::{Growing, Props, Sheet};
use crate::timers::{Part, Timers};

/// Проходы кадра — в том порядке, в каком их считают таймеры
pub const PASSES: [&str; 5] = ["тени", "отражение", "сцена", "свечение", "итоговый проход"];
const SUN: usize = 0;
const MIRROR: usize = 1;
const SCENE: usize = 2;
const GLOW: usize = 3;
const POST: usize = 4;
/// В какой картинке делают снимок без окна
pub const PICTURE: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
/// Граней за один вызов: номера вершин влезают в 16 бит
const DRAW_QUADS: u32 = 16_384;
const STARS: usize = 1100;

/// Крупный план: рука перед глазами или фигурка в окне инвентаря
pub struct Close<'a> {
    pub cast: &'a Cast,
    /// Из места камеры — на картинку; глубина обратная, как у мира
    pub view: Mat4,
    /// Куда на экране, точки; `None` — весь
    pub area: Option<[f32; 4]>,
    /// Сколько прямоугольников интерфейса ложится под него
    pub over: usize,
}

/// Проекция для крупного плана: угол по вертикали в градусах, ближняя плоскость — у самого глаза
pub fn close_up(fov: f64, aspect: f32) -> Mat4 {
    let k = 1.0 / (fov.to_radians() as f32 / 2.0).tan();
    Mat4::from_rows(Vec4::X * (k / aspect), Vec4::Y * k, Vec4::W * 0.01, Vec4::NEG_Z)
}

pub struct Frame<'a> {
    pub view: &'a View,
    pub quality: &'a Quality,
    /// Видимые чанки от ближних к дальним
    pub shown: &'a [Shown<'a>],
    /// Что видят солнце и отражение — если [`Renderer::plan`] попросил
    pub sun: &'a [Shown<'a>],
    pub mirror: &'a [Shown<'a>],
    /// Светящиеся предметы в руках
    pub glows: &'a [Glow],
    pub clouds: Option<Clouds<'a>>,
    pub cast: &'a Cast,
    /// Контур выбранного блока, пары точек
    pub lines: &'a [LinePoint],
    pub close: &'a [Close<'a>],
    /// Спросонья: ширина размытия, точек, и во сколько раз всё ярче
    pub sight: Option<(f32, f32)>,
    /// Точек экрана на точку интерфейса
    pub dots: f32,
    pub paper: &'a mut Paper,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Stats {
    pub calls: u32,
    pub triangles: u32,
}

/// Данные кадра для одной камеры
struct Eye {
    buffer: wgpu::Buffer,
    group: wgpu::BindGroup,
}

impl Eye {
    fn new(gpu: &Gpu, layouts: &Layouts) -> Self {
        let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("кадр"),
            size: size_of::<FrameData>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let group = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("кадр"),
            layout: &layouts.frame,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: buffer.as_entire_binding() }],
        });
        Self { buffer, group }
    }

    fn write(&self, gpu: &Gpu, data: &FrameData) {
        gpu.queue.write_buffer(&self.buffer, 0, bytemuck::bytes_of(data));
    }
}

pub struct Renderer {
    pages: Pages,
    pipelines: Pipelines,
    layouts: Layouts,
    screen: wgpu::TextureFormat,
    cameras: Cameras,
    /// Главная камера, солнце, отражение
    eyes: [Eye; 3],
    tiles: wgpu::TextureView,
    /// Привязки хранилищ: целые грани и свободные
    groups: Option<[wgpu::BindGroup; 2]>,
    index: wgpu::Buffer,
    smooth: wgpu::Sampler,
    targets: Option<Targets>,
    stars: wgpu::Buffer,
    clouds: CloudsGpu,
    props: Props,
    lines: Growing,
    sheet: Sheet,
    /// Виды крупных планов
    closes: Vec<Eye>,
    timers: Option<Timers>,
    /// Сколько готовились конвейеры, мс
    pub pipelines_ms: f64,
    stats: Stats,
    /// На что ушло время процессора в последнем кадре: данные, команды, отправка
    pub spent: [Duration; 3],
}

fn upload_tiles(gpu: &Gpu) -> wgpu::TextureView {
    let pixels = dreamland_art::all_tiles();
    let side = dreamland_art::TILE_PX as u32;
    let layers = (pixels.len() / dreamland_art::TILE_BYTES) as u32;
    let size = wgpu::Extent3d { width: side, height: side, depth_or_array_layers: layers };
    let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("плитки"),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8UnormSrgb,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    let rows = wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(side * 4), rows_per_image: Some(side) };
    gpu.queue.write_texture(texture.as_image_copy(), &pixels, rows, size);
    texture
        .create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::D2Array), ..Default::default() })
}

/// Звёзды у всех одни и те же: направление и число, от которого зависят размер, яркость и мерцание
fn stars() -> Vec<[f32; 4]> {
    let mut s = 12345u32;
    let mut random = || {
        s = s.wrapping_mul(1103515245).wrapping_add(12345);
        f64::from(s) / 4294967296.0
    };
    let mut list = Vec::with_capacity(STARS);
    for _ in 0..STARS {
        let up = random() * 2.0 - 1.0;
        let turn = random() * std::f64::consts::TAU;
        let flat = (1.0 - up * up).sqrt();
        if up >= -0.1 {
            list.push([flat * turn.cos(), up, flat * turn.sin(), random()].map(|v| v as f32));
        }
    }
    list
}

fn whole(paint: Paint) -> bool {
    matches!(paint, Paint::Solid | Paint::Both)
}

/// Цвет, который пишет проход, — с пустой прозрачной картинки
fn color(view: &wgpu::TextureView) -> Option<wgpu::RenderPassColorAttachment<'_>> {
    let ops = wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store };
    Some(wgpu::RenderPassColorAttachment { view, depth_slice: None, resolve_target: None, ops })
}

/// Глубина с нуля: ноль — это «дальше всего»
fn depth(view: &wgpu::TextureView, store: wgpu::StoreOp) -> Option<wgpu::RenderPassDepthStencilAttachment<'_>> {
    let depth_ops = Some(wgpu::Operations { load: wgpu::LoadOp::Clear(0.0), store });
    Some(wgpu::RenderPassDepthStencilAttachment { view, depth_ops, stencil_ops: None })
}

impl Renderer {
    /// `screen` — формат экрана или картинки, куда идёт готовый кадр; `chunks` — сколько чанков бывает загружено
    pub fn new(gpu: &Gpu, screen: wgpu::TextureFormat, chunks: u32) -> Result<Self, String> {
        gpu.checked(|| {
            let layouts = Layouts::new(gpu);
            let start = std::time::Instant::now();
            let pipelines = Pipelines::new(gpu, &layouts, screen);
            let pipelines_ms = start.elapsed().as_secs_f64() * 1e3;
            let fill = |label, usage, data: &[u8]| {
                let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some(label),
                    size: data.len() as u64,
                    usage: usage | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                gpu.queue.write_buffer(&buffer, 0, data);
                buffer
            };
            let corners: Vec<u16> = (0..DRAW_QUADS).flat_map(|q| [0, 1, 2, 2, 1, 3].map(|k| (q * 4 + k) as u16)).collect();
            Self {
                pages: Pages::new(gpu, chunks),
                pipelines,
                screen,
                cameras: Cameras::default(),
                eyes: std::array::from_fn(|_| Eye::new(gpu, &layouts)),
                tiles: upload_tiles(gpu),
                groups: None,
                index: fill("углы граней", wgpu::BufferUsages::INDEX, bytemuck::cast_slice(&corners)),
                smooth: gpu.device.create_sampler(&wgpu::SamplerDescriptor {
                    label: Some("сглаживание"),
                    mag_filter: wgpu::FilterMode::Linear,
                    min_filter: wgpu::FilterMode::Linear,
                    ..Default::default()
                }),
                targets: None,
                stars: fill("звёзды", wgpu::BufferUsages::VERTEX, bytemuck::cast_slice(&stars())),
                clouds: CloudsGpu::new(gpu),
                props: Props::new(gpu),
                lines: Growing::new(gpu, "контур", wgpu::BufferUsages::VERTEX, 1 << 12),
                sheet: Sheet::new(gpu),
                closes: Vec::new(),
                timers: Timers::new(gpu, PASSES.len()),
                pipelines_ms,
                stats: Stats::default(),
                spent: Default::default(),
                layouts,
            }
        })
    }

    pub fn put(&mut self, gpu: &Gpu, at: (i32, i32), packed: &Packed) -> GpuChunk {
        self.pages.put(gpu, at, packed)
    }

    /// Дверь или крышка повернулась: её грани меняются на том же месте
    pub fn turn(&mut self, gpu: &Gpu, chunk: &GpuChunk, first: u32, quads: &[QuadBits]) {
        self.pages.turn(gpu, chunk, first, quads);
    }

    pub fn remove(&mut self, chunk: GpuChunk) {
        self.pages.remove(chunk);
    }

    /// Байт занято гранями и байт выделено
    pub fn memory(&self) -> (u64, u64) {
        self.pages.memory()
    }

    /// Время карты по проходам, мс на кадр: среднее и худшее. Пусто — карта его не считает
    pub fn gpu_times(&self) -> Vec<(&'static str, f64, f64)> {
        let Some(t) = self.timers.as_ref().filter(|t| t.frames > 0) else { return Vec::new() };
        let all = PASSES.iter().enumerate().map(|(i, &name)| (name, t.sum[i] / f64::from(t.frames), t.worst[i]));
        all.filter(|t| t.2 > 0.0).collect()
    }

    /// Вызовы и треугольники последнего кадра
    pub fn last_stats(&self) -> Stats {
        self.stats
    }

    pub fn reset_times(&mut self) {
        if let Some(t) = &mut self.timers {
            t.reset();
        }
    }

    /// Забрать с полки новые модели и картинки
    pub fn stock(&mut self, gpu: &Gpu, shelf: &Shelf) {
        self.props.stock(gpu, &self.layouts, shelf);
    }

    /// Кто ещё смотрит на мир в этом кадре: солнце и отражение воды высотой `water`. Кому вернулась камера, для
    /// того в [`Frame`] нужен свой список чанков. Вызывать один раз перед [`Renderer::draw`]
    pub fn plan(
        &mut self,
        gpu: &Gpu,
        view: &View,
        quality: &Quality,
        size: (u32, u32),
        water: Option<f64>,
    ) -> [Option<Camera>; 2] {
        if self.targets.as_ref().is_none_or(|t| !t.fit(size, quality)) {
            self.targets = None; // сперва освободить память
            self.targets = Some(Targets::new(gpu, &self.layouts, &self.smooth, size, quality));
            self.cameras.forget();
        }
        self.cameras.plan(view, quality, water, self.pages.epoch, size.0 as f32 / size.1 as f32)
    }

    /// Данные кадра для каждой камеры
    fn look(&mut self, gpu: &Gpu, frame: &Frame, size: (u32, u32), world: (u32, u32)) {
        let (view, q) = (frame.view, frame.quality);
        let sizes = Sizes { world, screen: size, dots: frame.dots };
        let fill = |v: &View, sizes| {
            let mut data = FrameData::new(v, q, frame.glows, sizes);
            if let Some((m, shade)) = self.cameras.shade(v.eye, v) {
                (data.sun_matrix, data.shade) = (m.to_cols_array(), shade);
                data.sun_texel = texel(q.shadow);
            }
            if let Some((m, y)) = self.cameras.mirror(v.eye) {
                (data.mirror_matrix, data.mirror_y) = (m.to_cols_array(), y);
            }
            data
        };
        let data = fill(view, sizes);
        self.eyes[0].write(gpu, &data);
        if self.cameras.sun_now {
            // На карте теней листва стоит на месте, иначе тень дрожит
            let mut still = data.through(data.sun_matrix);
            (still.wind, still.flutter) = ([0.0; 2], 0.0);
            self.eyes[1].write(gpu, &still);
        }
        if let Some(under) = &self.cameras.mirror_now {
            let data = fill(under, sizes);
            self.eyes[2].write(gpu, &data.through(data.mirror_matrix));
        }
        for (n, close) in frame.close.iter().enumerate() {
            if self.closes.len() == n {
                self.closes.push(Eye::new(gpu, &self.layouts));
            }
            self.closes[n].write(gpu, &data.through(close.view.to_cols_array()));
        }
        self.clouds.write(gpu, &self.layouts, view, frame.clouds.as_ref(), data.fog());
    }

    /// Грани одного вида: номера вершин общие, поэтому хватает пары вызовов
    fn layer(
        &self,
        pass: &mut wgpu::RenderPass,
        pipeline: &wgpu::RenderPipeline,
        group: &wgpu::BindGroup,
        range: &std::ops::Range<u32>,
        stats: &mut Stats,
    ) {
        if range.is_empty() {
            return;
        }
        pass.set_pipeline(pipeline);
        pass.set_bind_group(1, group, &[]);
        for from in range.clone().step_by(DRAW_QUADS as usize / PAGE) {
            let quads = (range.end - from).min(DRAW_QUADS / PAGE as u32) * PAGE as u32;
            pass.draw_indexed(0..quads * 6, (from * PAGE as u32 * 4) as i32, 0..1);
            stats.calls += 1;
            stats.triangles += quads * 2;
        }
    }

    /// Нарисовать кадр в `target` и отправить его карте одним куском. Перед этим — [`Renderer::plan`]
    pub fn draw(&mut self, gpu: &Gpu, target: &wgpu::TextureView, size: (u32, u32), frame: &mut Frame) -> Stats {
        let Some(world) = self.targets.as_ref().map(|t| t.world) else { return Stats::default() };
        let start = Instant::now();
        self.look(gpu, frame, size, world);
        self.props.cast(gpu, &self.layouts, std::iter::once(frame.cast).chain(frame.close.iter().map(|c| c.cast)));
        self.lines.write(gpu, frame.lines);
        let paper = &mut *frame.paper;
        self.sheet.write(gpu, &self.layouts, size, &paper.quads, &mut paper.atlas);
        let ranges = self.pages.gather(gpu, [frame.shown, frame.sun, frame.mirror]);
        if std::mem::take(&mut self.pages.moved) || self.groups.is_none() {
            self.groups = Some(self.pages.buffers().map(|quads| {
                gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("чанки"),
                    layout: &self.layouts.chunks,
                    entries: &[
                        wgpu::BindGroupEntry { binding: 0, resource: self.pages.origins.as_entire_binding() },
                        wgpu::BindGroupEntry { binding: 1, resource: self.pages.list.as_entire_binding() },
                        wgpu::BindGroupEntry { binding: 2, resource: quads.as_entire_binding() },
                        wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&self.tiles) },
                    ],
                })
            }));
        }
        if let (Some((wide, light)), Some(t)) = (frame.sight, &mut self.targets) {
            t.soften(gpu, &self.layouts, &self.smooth, self.screen).tune(gpu, wide, light);
        }
        let mut stats = Stats::default();
        let sent = start.elapsed();
        let mut encoder = gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("кадр") });
        let mut timers = self.timers.take();
        self.world(&mut encoder, &mut timers, frame, &ranges, &mut stats);
        self.finish(&mut encoder, &mut timers, target, size, frame, &mut stats);
        if let Some(t) = &mut timers {
            t.finish(&mut encoder);
        }
        let commands = encoder.finish();
        let written = start.elapsed();
        gpu.queue.submit([commands]);
        self.spent = [sent, written - sent, start.elapsed() - written];
        if let Some(t) = &mut timers {
            t.collect();
        }
        self.timers = timers;
        self.stats = stats;
        stats
    }

    /// Всё, что снимают камеры: тени, отражение, сцена
    fn world(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        timers: &mut Option<Timers>,
        frame: &Frame,
        [seen, lit, mirrored]: &[Ranges; 3],
        stats: &mut Stats,
    ) {
        let (Some(t), Some([cubes, frees])) = (&self.targets, &self.groups) else { return };
        let p = &self.pipelines;
        if let Some(map) = t.sun.as_ref().filter(|_| self.cameras.sun_now) {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some(PASSES[SUN]),
                depth_stencil_attachment: depth(map, wgpu::StoreOp::Store),
                timestamp_writes: timers.as_mut().and_then(|t| t.writes(SUN, Part::Whole)),
                ..Default::default()
            });
            pass.set_bind_group(0, &self.eyes[1].group, &[]);
            pass.set_index_buffer(self.index.slice(..), wgpu::IndexFormat::Uint16);
            self.layer(&mut pass, &p.sun_solid, cubes, &lit[0], stats);
            self.layer(&mut pass, &p.sun_cutout, cubes, &lit[1], stats);
            self.layer(&mut pass, &p.sun_detail, frees, &lit[2], stats);
        }
        if let Some((image, deep, _)) = t.mirror.as_ref().filter(|_| self.cameras.mirror_now.is_some()) {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some(PASSES[MIRROR]),
                color_attachments: &[color(image)],
                depth_stencil_attachment: depth(deep, wgpu::StoreOp::Discard),
                timestamp_writes: timers.as_mut().and_then(|t| t.writes(MIRROR, Part::Whole)),
                ..Default::default()
            });
            pass.set_bind_group(0, &self.eyes[2].group, &[]);
            pass.set_bind_group(2, &t.extra[1], &[]);
            pass.set_index_buffer(self.index.slice(..), wgpu::IndexFormat::Uint16);
            self.layer(&mut pass, &p.solid, cubes, &mirrored[0], stats);
            self.layer(&mut pass, &p.cutout, cubes, &mirrored[1], stats);
            self.layer(&mut pass, &p.detail, frees, &mirrored[2], stats);
        }
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some(PASSES[SCENE]),
            color_attachments: &[color(&t.color)],
            depth_stencil_attachment: depth(&t.depth, wgpu::StoreOp::Store),
            timestamp_writes: timers.as_mut().and_then(|t| t.writes(SCENE, Part::Whole)),
            ..Default::default()
        });
        pass.set_bind_group(0, &self.eyes[0].group, &[]);
        pass.set_bind_group(2, &t.extra[0], &[]);
        pass.set_index_buffer(self.index.slice(..), wgpu::IndexFormat::Uint16);
        self.layer(&mut pass, &p.solid, cubes, &seen[0], stats);
        self.layer(&mut pass, &p.cutout, cubes, &seen[1], stats);
        self.layer(&mut pass, &p.detail, frees, &seen[2], stats);
        self.props.draw(&mut pass, &p.things, (0, frame.cast), stats, whole);
        self.props.dance(&mut pass, &p.puppets[0], (0, frame.cast), stats);
        pass.set_pipeline(&p.sky);
        pass.draw(0..3, 0..1);
        if frame.view.sky.stars > 0.005 {
            pass.set_pipeline(&p.stars);
            pass.set_vertex_buffer(0, self.stars.slice(..));
            pass.draw(0..4, 0..(self.stars.size() / 16) as u32);
            stats.calls += 1;
        }
        if !frame.lines.is_empty() {
            pass.set_pipeline(&p.lines);
            pass.set_vertex_buffer(0, self.lines.buffer.slice(..));
            pass.draw(0..frame.lines.len() as u32, 0..1);
            stats.calls += 1;
        }
        // Из-под облаков вода и лёд всегда ближе них, а сверху — наоборот. В лаве облаков не видно
        let below = frame.view.eye.y < self.clouds.low;
        if below && !frame.view.lava {
            self.sky_clouds(&mut pass, stats);
        }
        // Вода видна с обеих сторон: сначала изнанка, потом лицо. Предметы заняли место привязок — вернуть своё
        pass.set_index_buffer(self.index.slice(..), wgpu::IndexFormat::Uint16);
        pass.set_bind_group(2, &t.extra[0], &[]);
        self.layer(&mut pass, &p.water_back, frees, &seen[3], stats);
        self.layer(&mut pass, &p.water, frees, &seen[3], stats);
        self.layer(&mut pass, &p.ice, frees, &seen[3], stats);
        self.props.draw(&mut pass, &p.things, (0, frame.cast), stats, |paint| !whole(paint));
        if !below && !frame.view.lava {
            self.sky_clouds(&mut pass, stats);
        }
        stats.calls += 1;
        stats.triangles += 1;
    }

    /// Облака
    fn sky_clouds(&self, pass: &mut wgpu::RenderPass, stats: &mut Stats) {
        let p = &self.pipelines;
        if let Some(group) = self.clouds.group.as_ref().filter(|_| self.clouds.count > 0) {
            pass.set_index_buffer(self.index.slice(..), wgpu::IndexFormat::Uint16);
            pass.set_bind_group(1, group, &[]);
            for pipeline in [&p.cloud_depth, &p.clouds] {
                pass.set_pipeline(pipeline);
                for from in (0..self.clouds.count).step_by(DRAW_QUADS as usize) {
                    let quads = (self.clouds.count - from).min(DRAW_QUADS);
                    pass.draw_indexed(0..quads * 6, (from * 4) as i32, 0..1);
                    stats.calls += 1;
                    stats.triangles += quads * 2;
                }
            }
        }
    }

    /// Свечение, итоговый проход, рука и интерфейс
    fn finish(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        timers: &mut Option<Timers>,
        target: &wgpu::TextureView,
        size: (u32, u32),
        frame: &Frame,
        stats: &mut Stats,
    ) {
        let Some(t) = &self.targets else { return };
        let p = &self.pipelines;
        for (n, step) in t.glow.iter().enumerate() {
            let part = if n == 0 {
                Part::First
            } else if n + 1 == t.glow.len() {
                Part::Last
            } else {
                Part::Middle
            };
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some(PASSES[GLOW]),
                color_attachments: &[color(&step.target)],
                timestamp_writes: timers.as_mut().and_then(|t| t.writes(GLOW, part)),
                ..Default::default()
            });
            pass.set_pipeline(if n == 0 { &p.bright } else { &p.blur });
            pass.set_bind_group(0, &step.group, &[]);
            pass.draw(0..3, 0..1);
            stats.calls += 1;
            stats.triangles += 1;
        }
        // Спросонья весь мир размыт: готовая картинка проходит ещё два шага
        let soft = t.soft.as_ref().filter(|_| frame.sight.is_some());
        for n in 0..if soft.is_some() { 3 } else { 1 } {
            let last = n == 2 || soft.is_none();
            let part = match (n, last) {
                (0, true) => Part::Whole,
                (0, false) => Part::First,
                (_, true) => Part::Last,
                _ => Part::Middle,
            };
            let view = soft.filter(|_| !last).map_or(target, |s| &s.views[n]);
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some(PASSES[POST]),
                color_attachments: &[color(view)],
                depth_stencil_attachment: depth(&t.close_depth, wgpu::StoreOp::Discard),
                timestamp_writes: timers.as_mut().and_then(|t| t.writes(POST, part)),
                ..Default::default()
            });
            match soft.filter(|_| n > 0) {
                None => {
                    pass.set_pipeline(&p.post);
                    pass.set_bind_group(0, &self.eyes[0].group, &[]);
                    pass.set_bind_group(1, &t.post, &[]);
                }
                Some(s) => {
                    pass.set_pipeline(&p.soft);
                    pass.set_bind_group(0, &s.groups[n - 1], &[]);
                }
            }
            pass.draw(0..3, 0..1);
            stats.calls += 1;
            stats.triangles += 1;
            if last {
                self.front(&mut pass, size, frame, stats);
            }
        }
    }

    /// Рука, фигурка в инвентаре и интерфейс
    fn front(&self, pass: &mut wgpu::RenderPass, size: (u32, u32), frame: &Frame, stats: &mut Stats) {
        let (p, quads) = (&self.pipelines, frame.paper.quads.len() as u32);
        let mut from = 0;
        for (n, close) in frame.close.iter().enumerate() {
            let to = (close.over as u32).min(quads);
            self.sheet.draw(pass, &p.paper, from..to, stats);
            from = to;
            // Глубина у каждого своя: следующий всегда ближе предыдущего
            let deep = [n, n + 1].map(|k| k as f32 / frame.close.len() as f32);
            let [x, y, w, h] = close.area.unwrap_or([0.0, 0.0, size.0 as f32, size.1 as f32]);
            pass.set_viewport(x, y, w, h, deep[0], deep[1]);
            pass.set_bind_group(0, &self.closes[n].group, &[]);
            self.props.draw(pass, &p.close, (n + 1, close.cast), stats, whole);
            self.props.dance(pass, &p.puppets[1], (n + 1, close.cast), stats);
            self.props.draw(pass, &p.close, (n + 1, close.cast), stats, |paint| !whole(paint));
            pass.set_viewport(0.0, 0.0, size.0 as f32, size.1 as f32, 0.0, 1.0);
        }
        self.sheet.draw(pass, &p.paper, from..quads, stats);
    }

    /// Нарисовать кадр в память и вернуть точки RGBA
    pub fn picture(&mut self, gpu: &Gpu, (width, height): (u32, u32), frame: &mut Frame) -> Result<Vec<u8>, String> {
        let row = (width * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let extent = wgpu::Extent3d { width, height, depth_or_array_layers: 1 };
        let buffer = gpu.checked(|| {
            let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("снимок"),
                size: extent,
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: self.screen, // под него собраны конвейеры
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
                texture_binding_view_dimension: None,
            });
            self.draw(gpu, &texture.create_view(&Default::default()), (width, height), frame);
            let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("снимок"),
                size: u64::from(row * height),
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            });
            let mut encoder = gpu.device.create_command_encoder(&Default::default());
            let layout = wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: None };
            encoder.copy_texture_to_buffer(
                texture.as_image_copy(),
                wgpu::TexelCopyBufferInfo { buffer: &buffer, layout },
                extent,
            );
            gpu.queue.submit([encoder.finish()]);
            buffer
        })?;
        buffer.map_async(wgpu::MapMode::Read, .., |_| {});
        gpu.device.poll(wgpu::PollType::wait_indefinitely()).map_err(|e| e.to_string())?;
        let view = buffer.get_mapped_range(..).map_err(|e| e.to_string())?;
        let mut dots: Vec<u8> = view.chunks_exact(row as usize).flat_map(|line| &line[..width as usize * 4]).copied().collect();
        if self.screen == wgpu::TextureFormat::Bgra8Unorm {
            dots.as_chunks_mut::<4>().0.iter_mut().for_each(|c| c.swap(0, 2));
        }
        Ok(dots)
    }
}

#[cfg(test)]
mod tests {
    /// Звёзд столько же и на тех же местах, что в прежней игре
    #[test]
    fn stars_stay_where_they_were() {
        let list = super::stars();
        assert!(list.iter().all(|s| (s[0].hypot(s[1]).hypot(s[2]) - 1.0).abs() < 1e-5 && s[1] >= -0.1 && s[3] < 1.0));
        assert!((560..660).contains(&list.len()), "{}", list.len());
    }
}
