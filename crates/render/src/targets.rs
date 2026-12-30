//! Картинки, в которые рисуется кадр по частям: сцена, карта теней, отражение, свечение. Заменяются только вместе
//! с размером окна или качеством графики.

use crate::frame::Quality;
use crate::gpu::Gpu;
use crate::pipes::{DEPTH, HDR, Layouts};

/// Высота отражения от его ширины
const MIRROR: f32 = 0.625;

/// Один шаг свечения: откуда берёт — в группе, куда пишет — здесь
pub struct Step {
    pub target: wgpu::TextureView,
    pub group: wgpu::BindGroup,
}

/// Размытие всего кадра, пока игрок просыпается: две картинки и по шагу вширь и ввысь
pub struct Soft {
    pub views: [wgpu::TextureView; 2],
    pub groups: [wgpu::BindGroup; 2],
    steps: [wgpu::Buffer; 2],
    size: (u32, u32),
}

impl Soft {
    /// `wide` — ширина размытия, точек; `light` — во сколько раз ярче
    pub fn tune(&self, gpu: &Gpu, wide: f32, light: f32) {
        let (w, h) = (self.size.0 as f32, self.size.1 as f32);
        gpu.queue.write_buffer(&self.steps[0], 0, bytemuck::cast_slice(&[1.0 / w, 0.0, wide, 1.0]));
        gpu.queue.write_buffer(&self.steps[1], 0, bytemuck::cast_slice(&[0.0, 1.0 / h, wide, light]));
    }
}

pub struct Targets {
    screen: (u32, u32),
    quality: Quality,
    /// Размер картинки мира
    pub world: (u32, u32),
    pub color: wgpu::TextureView,
    pub depth: wgpu::TextureView,
    /// Глубина последнего прохода — для руки и фигурки в инвентаре
    pub close_depth: wgpu::TextureView,
    pub sun: Option<wgpu::TextureView>,
    /// Отражение, его глубина и размер
    pub mirror: Option<(wgpu::TextureView, wgpu::TextureView, (u32, u32))>,
    /// Тень и отражение для сцены; для самого отражения — только тень
    pub extra: [wgpu::BindGroup; 2],
    pub post: wgpu::BindGroup,
    pub glow: Vec<Step>,
    pub soft: Option<Soft>,
}

fn texture(
    gpu: &Gpu,
    label: &'static str,
    (width, height): (u32, u32),
    format: wgpu::TextureFormat,
    usage: wgpu::TextureUsages,
) -> wgpu::TextureView {
    let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    texture.create_view(&Default::default())
}

fn blur_group(
    gpu: &Gpu,
    layouts: &Layouts,
    from: &wgpu::TextureView,
    smooth: &wgpu::Sampler,
    step: [f32; 4],
) -> (wgpu::BindGroup, wgpu::Buffer) {
    let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("размытие"),
        size: 16,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    gpu.queue.write_buffer(&buffer, 0, bytemuck::cast_slice(&step));
    let group = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("размытие"),
        layout: &layouts.glow,
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(from) },
            wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(smooth) },
            wgpu::BindGroupEntry { binding: 2, resource: buffer.as_entire_binding() },
        ],
    });
    (group, buffer)
}

/// Семь шагов свечения: яркое, потом размытие вширь и ввысь — в половине, четверти и восьмой доле размера.
/// Возвращает шаги и три готовые картинки
fn glow(
    gpu: &Gpu,
    layouts: &Layouts,
    scene: &wgpu::TextureView,
    (w, h): (u32, u32),
    smooth: &wgpu::Sampler,
) -> (Vec<Step>, [wgpu::TextureView; 3]) {
    use wgpu::TextureUsages as U;
    let part =
        |label, k: u32| texture(gpu, label, ((w / k).max(1), (h / k).max(1)), HDR, U::RENDER_ATTACHMENT | U::TEXTURE_BINDING);
    let [half, half_2] = ["свечение 1/2", "свечение 1/2, вширь"].map(|l| part(l, 2));
    let [quarter, quarter_2] = ["свечение 1/4, вширь", "свечение 1/4"].map(|l| part(l, 4));
    let [eighth, eighth_2] = ["свечение 1/8, вширь", "свечение 1/8"].map(|l| part(l, 8));
    let dot = |k: u32| [1.0 / (w / k).max(1) as f32, 1.0 / (h / k).max(1) as f32];
    let step = |from, to: &wgpu::TextureView, x: f32, y: f32| Step {
        target: to.clone(),
        group: blur_group(gpu, layouts, from, smooth, [x, y, 0.0, 1.0]).0,
    };
    let steps = vec![
        step(scene, &half, 0.0, 0.0),
        step(&half, &half_2, dot(2)[0], 0.0),
        step(&half_2, &half, 0.0, dot(2)[1]),
        step(&half, &quarter, 2.0 * dot(2)[0], 0.0),
        step(&quarter, &quarter_2, 0.0, dot(4)[1]),
        step(&quarter_2, &eighth, 1.4 * dot(8)[0], 0.0),
        step(&eighth, &eighth_2, 0.0, 1.4 * dot(8)[1]),
    ];
    (steps, [half, quarter_2, eighth_2])
}

impl Targets {
    pub fn fit(&self, screen: (u32, u32), quality: &Quality) -> bool {
        self.screen == screen && self.quality == *quality
    }

    pub fn new(gpu: &Gpu, layouts: &Layouts, smooth: &wgpu::Sampler, screen: (u32, u32), q: &Quality) -> Self {
        use wgpu::TextureUsages as U;
        let both = U::RENDER_ATTACHMENT | U::TEXTURE_BINDING;
        let small = |v: u32| ((v as f32 * q.scale).round() as u32).clamp(1, v.max(1));
        let world = (small(screen.0), small(screen.1));
        let color = texture(gpu, "сцена", world, HDR, both);
        let depth = texture(gpu, "глубина", world, DEPTH, both);
        let sun = (q.shadow > 0).then(|| texture(gpu, "карта теней", (q.shadow, q.shadow), DEPTH, both));
        let mirror = (q.mirror > 0).then(|| {
            let size = (q.mirror, (q.mirror as f32 * MIRROR) as u32);
            (
                texture(gpu, "отражение", size, HDR, both),
                texture(gpu, "глубина отражения", size, DEPTH, U::RENDER_ATTACHMENT),
                size,
            )
        });
        // Пустые: там, где по качеству графики ничего нет
        let nothing = texture(gpu, "пусто", (1, 1), HDR, U::TEXTURE_BINDING);
        let no_depth = texture(gpu, "пусто", (1, 1), DEPTH, both);
        let sun_map = sun.as_ref().unwrap_or(&no_depth);
        let extra = |mirror| {
            gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("тень и отражение"),
                layout: &layouts.extra,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(sun_map) },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(mirror) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(smooth) },
                ],
            })
        };
        let extra = [extra(mirror.as_ref().map_or(&nothing, |m| &m.0)), extra(&nothing)];
        let (glow, glows) = if q.bloom > 0.0 {
            glow(gpu, layouts, &color, world, smooth)
        } else {
            (Vec::new(), std::array::from_fn(|_| nothing.clone()))
        };
        let view = |binding, v| wgpu::BindGroupEntry { binding, resource: wgpu::BindingResource::TextureView(v) };
        let post = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("итоговый проход"),
            layout: &layouts.post,
            entries: &[
                view(0, &color),
                view(1, &depth),
                view(2, sun_map),
                view(3, &glows[0]),
                view(4, &glows[1]),
                view(5, &glows[2]),
                wgpu::BindGroupEntry { binding: 6, resource: wgpu::BindingResource::Sampler(smooth) },
            ],
        });
        let close_depth = texture(gpu, "глубина руки", screen, DEPTH, U::RENDER_ATTACHMENT);
        Self { screen, quality: *q, world, color, depth, close_depth, sun, mirror, extra, post, glow, soft: None }
    }

    /// Картинки для пробуждения: нужны на несколько секунд, поэтому не заранее
    pub fn soften(&mut self, gpu: &Gpu, layouts: &Layouts, smooth: &wgpu::Sampler, format: wgpu::TextureFormat) -> &Soft {
        use wgpu::TextureUsages as U;
        let size = self.screen;
        self.soft.get_or_insert_with(|| {
            let views = ["пробуждение", "пробуждение, вширь"]
                .map(|l| texture(gpu, l, size, format, U::RENDER_ATTACHMENT | U::TEXTURE_BINDING));
            let [(a, x), (b, y)] = views.each_ref().map(|v| blur_group(gpu, layouts, v, smooth, [0.0; 4]));
            Soft { groups: [a, b], steps: [x, y], views, size }
        })
    }
}
