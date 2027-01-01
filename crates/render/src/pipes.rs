//! Шейдеры, раскладки и конвейеры. Все собираются сразу и заранее: посреди игры новых не бывает.

use dreamland_art::paper::Quad;
use dreamland_art::shelf::{Actor, Doll, Jointed, LinePoint, Paint, Vertex};
use dreamland_core::blocks::tile;
use dreamland_core::mesh::FACES;
use dreamland_core::mesh::pack::PAGE;

use crate::clouds::{CloudData, HALF, MIDDLE};
use crate::frame::FrameData;
use crate::gpu::Gpu;

pub const HDR: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
/// Обратный порядок: ближнее — 1, дальнее — 0. Так точность глубины вдали не теряется
pub const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

/// Числа, которые шейдер берёт из таблиц игры
fn chunk_shader() -> String {
    let bits = |f: &dyn Fn(usize, usize) -> u8| {
        let word = (0..24).fold(0u32, |w, i| w | u32::from(f(i / 4, i % 4)) << i);
        format!("{word:x}")
    };
    let head = format!(
        "const PAGE = {PAGE}u;\nconst TILE_PX = {}.0;\nconst TILE_FLAME = {}u;\nconst TILE_EMBER = {}u;\nconst TILE_LAVA = {}u;\nconst TILE_LAVA_THIN = {}u;\n\
         const TILE_COAL_ORE = {}u;\nconst TILE_COPPER_ORE = {}u;\nconst TILE_ABYSS_ORE = {}u;\nconst TILE_DIAMOND_ORE = {}u;\nconst TILE_ICE = {}u;\n",
        dreamland_art::TILE_PX,
        tile::FLAME,
        tile::EMBER,
        tile::LAVA,
        tile::LAVA_THIN,
        tile::COAL_ORE,
        tile::COPPER_ORE,
        tile::ABYSS_ORE,
        tile::DIAMOND_ORE,
        tile::ICE
    );
    head + &include_str!("shaders/chunk.wgsl")
        .replace("{X}", &bits(&|s, k| FACES[s].corners[k].at[0]))
        .replace("{Y}", &bits(&|s, k| FACES[s].corners[k].at[1]))
        .replace("{Z}", &bits(&|s, k| FACES[s].corners[k].at[2]))
        .replace("{U}", &bits(&|s, k| FACES[s].corners[k].uv[0]))
        .replace("{V}", &bits(&|s, k| FACES[s].corners[k].uv[1]))
}

/// Готовые тексты: чанки, небо, предметы, облака, итоговый проход, свечение, интерфейс, звери
fn shaders() -> [(&'static str, String); 8] {
    let common = include_str!("shaders/common.wgsl");
    [
        ("чанки", format!("{common}{}", chunk_shader())),
        ("небо", format!("{common}{}", include_str!("shaders/sky.wgsl"))),
        ("предметы", format!("{common}{}", include_str!("shaders/things.wgsl"))),
        ("облака", {
            let code = include_str!("shaders/clouds.wgsl");
            let code = code.replace("{MIDDLE}", &format!("{MIDDLE}.0")).replace("{HALF}", &format!("{HALF}.0"));
            format!("{common}{code}")
        }),
        ("итоговый проход", format!("{common}{}", include_str!("shaders/post.wgsl"))),
        ("свечение", include_str!("shaders/glow.wgsl").into()),
        ("интерфейс", include_str!("shaders/paper.wgsl").into()),
        ("звери со скелетом", format!("{common}{}", include_str!("shaders/puppet.wgsl"))),
    ]
}

pub struct Layouts {
    pub frame: wgpu::BindGroupLayout,
    pub chunks: wgpu::BindGroupLayout,
    /// Карта теней и отражение
    pub extra: wgpu::BindGroupLayout,
    pub picture: wgpu::BindGroupLayout,
    /// Матрицы костей
    pub bones: wgpu::BindGroupLayout,
    pub clouds: wgpu::BindGroupLayout,
    pub post: wgpu::BindGroupLayout,
    pub glow: wgpu::BindGroupLayout,
    pub paper: wgpu::BindGroupLayout,
}

impl Layouts {
    pub fn new(gpu: &Gpu) -> Self {
        let entry = |binding, visibility, ty| wgpu::BindGroupLayoutEntry { binding, visibility, ty, count: None };
        let (vertex, fragment) = (wgpu::ShaderStages::VERTEX, wgpu::ShaderStages::FRAGMENT);
        let uniform = |binding, size: usize| {
            let ty = wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: wgpu::BufferSize::new(size as u64),
            };
            entry(binding, vertex | fragment, ty)
        };
        let texture = |binding, view_dimension, filterable| {
            let sample_type = wgpu::TextureSampleType::Float { filterable };
            entry(binding, fragment, wgpu::BindingType::Texture { sample_type, view_dimension, multisampled: false })
        };
        let depth = |binding| {
            let ty = wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Depth,
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            };
            entry(binding, fragment, ty)
        };
        let list = |binding| {
            let ty = wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Storage { read_only: true },
                has_dynamic_offset: false,
                min_binding_size: None,
            };
            entry(binding, vertex, ty)
        };
        let sampler = |binding, kind| entry(binding, fragment, wgpu::BindingType::Sampler(kind));
        let make = |label, entries: &[wgpu::BindGroupLayoutEntry]| {
            gpu.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some(label), entries })
        };
        let (flat, array) = (wgpu::TextureViewDimension::D2, wgpu::TextureViewDimension::D2Array);
        let smooth = wgpu::SamplerBindingType::Filtering;
        Self {
            frame: make("кадр", &[uniform(0, size_of::<FrameData>())]),
            chunks: make("чанки", &[list(0), list(1), list(2), texture(3, array, false)]),
            picture: make("картинка", &[texture(0, flat, false), sampler(1, wgpu::SamplerBindingType::NonFiltering)]),
            bones: make("кости", &[list(0)]),
            extra: make("тень и отражение", &[depth(0), texture(1, flat, true), sampler(2, smooth)]),
            clouds: make("облака", &[uniform(0, size_of::<CloudData>()), list(1), list(2)]),
            post: make(
                "итоговый проход",
                &[
                    texture(0, flat, true),
                    depth(1),
                    depth(2),
                    texture(3, flat, true),
                    texture(4, flat, true),
                    texture(5, flat, true),
                    sampler(6, smooth),
                ],
            ),
            glow: make("свечение", &[texture(0, flat, true), sampler(1, smooth), uniform(2, 16)]),
            paper: make("интерфейс", &[uniform(0, 16), texture(1, array, true), sampler(2, smooth)]),
        }
    }
}

/// Одни и те же закраски — для мира и для крупного плана
pub struct ThingPipelines([wgpu::RenderPipeline; PAINTS.len()]);

const PAINTS: [Paint; 5] = [Paint::Solid, Paint::Both, Paint::Glass, Paint::Decal, Paint::Glow];

impl ThingPipelines {
    pub fn get(&self, paint: Paint) -> &wgpu::RenderPipeline {
        &self.0[PAINTS.iter().position(|&p| p == paint).unwrap_or(0)]
    }
}

pub struct Pipelines {
    pub solid: wgpu::RenderPipeline,
    pub cutout: wgpu::RenderPipeline,
    pub detail: wgpu::RenderPipeline,
    pub water_back: wgpu::RenderPipeline,
    pub water: wgpu::RenderPipeline,
    pub ice: wgpu::RenderPipeline,
    /// Те же грани — на карту теней
    pub sun_solid: wgpu::RenderPipeline,
    pub sun_cutout: wgpu::RenderPipeline,
    pub sun_detail: wgpu::RenderPipeline,
    pub sky: wgpu::RenderPipeline,
    pub stars: wgpu::RenderPipeline,
    pub cloud_depth: wgpu::RenderPipeline,
    pub clouds: wgpu::RenderPipeline,
    pub things: ThingPipelines,
    pub close: ThingPipelines,
    /// Звери со скелетом: в мире и крупным планом
    pub puppets: [wgpu::RenderPipeline; 2],
    pub lines: wgpu::RenderPipeline,
    pub post: wgpu::RenderPipeline,
    /// Свечение: выделить яркое, размыть; размытие всего кадра
    pub bright: wgpu::RenderPipeline,
    pub blur: wgpu::RenderPipeline,
    pub soft: wgpu::RenderPipeline,
    pub paper: wgpu::RenderPipeline,
}

const fn stream(
    array_stride: usize,
    step_mode: wgpu::VertexStepMode,
    attributes: &[wgpu::VertexAttribute],
) -> wgpu::VertexBufferLayout<'_> {
    wgpu::VertexBufferLayout { array_stride: array_stride as u64, step_mode, attributes }
}

const VERTEX: [wgpu::VertexAttribute; 4] =
    wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x2, 3 => Float32x3];
const ACTOR: [wgpu::VertexAttribute; 6] =
    wgpu::vertex_attr_array![4 => Float32x4, 5 => Float32x4, 6 => Float32x4, 7 => Float32x4, 8 => Float32x4, 9 => Float32x4];
const JOINTED: [wgpu::VertexAttribute; 5] =
    wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x2, 3 => Uint8x4, 4 => Float32x4];
const DOLL: [wgpu::VertexAttribute; 3] = wgpu::vertex_attr_array![5 => Float32x4, 6 => Float32, 7 => Uint32];
const STAR: [wgpu::VertexAttribute; 1] = wgpu::vertex_attr_array![0 => Float32x4];
const LINE: [wgpu::VertexAttribute; 2] = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x4];
const QUAD: [wgpu::VertexAttribute; 9] = wgpu::vertex_attr_array![
    0 => Float32x4, 1 => Float32x4, 2 => Float32x4, 3 => Float32x4, 4 => Float32x2, 5 => Uint32x2,
    6 => Unorm8x4, 7 => Unorm8x4, 8 => Unorm8x4
];

const ADD: wgpu::BlendState = {
    let one = wgpu::BlendFactor::One;
    let plus =
        wgpu::BlendComponent { src_factor: wgpu::BlendFactor::SrcAlpha, dst_factor: one, operation: wgpu::BlendOperation::Add };
    let keep =
        wgpu::BlendComponent { src_factor: wgpu::BlendFactor::Zero, dst_factor: one, operation: wgpu::BlendOperation::Add };
    wgpu::BlendState { color: plus, alpha: keep }
};

#[derive(Clone, Copy)]
struct Plan<'a> {
    label: &'static str,
    layout: &'a wgpu::PipelineLayout,
    module: &'a wgpu::ShaderModule,
    /// Вершинный и пиксельный; без пиксельного пишется одна глубина
    entries: (&'static str, Option<&'static str>),
    streams: &'a [Option<wgpu::VertexBufferLayout<'a>>],
    topology: wgpu::PrimitiveTopology,
    cull: Option<wgpu::Face>,
    /// Проверка глубины и запись в неё; `None` — в проходе её нет
    depth: Option<(wgpu::CompareFunction, bool)>,
    /// Ближе к глазу, чем на самом деле: наклейка лежит на блоке
    near: bool,
    blend: Option<wgpu::BlendState>,
    /// `None` — цвета в проходе нет
    format: Option<wgpu::TextureFormat>,
    write: wgpu::ColorWrites,
}

impl Plan<'_> {
    fn make(&self, gpu: &Gpu) -> wgpu::RenderPipeline {
        let bias = wgpu::DepthBiasState { constant: 1, slope_scale: 1.0, clamp: 0.0 };
        let targets = [self.format.map(|format| wgpu::ColorTargetState { format, blend: self.blend, write_mask: self.write })];
        gpu.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(self.label),
            layout: Some(self.layout),
            vertex: wgpu::VertexState {
                module: self.module,
                entry_point: Some(self.entries.0),
                compilation_options: Default::default(),
                buffers: self.streams,
            },
            primitive: wgpu::PrimitiveState { topology: self.topology, cull_mode: self.cull, ..Default::default() },
            depth_stencil: self.depth.map(|(compare, write)| wgpu::DepthStencilState {
                format: DEPTH,
                depth_write_enabled: Some(write),
                depth_compare: Some(compare),
                stencil: Default::default(),
                bias: if self.near { bias } else { Default::default() },
            }),
            multisample: Default::default(),
            fragment: self.entries.1.map(|entry| wgpu::FragmentState {
                module: self.module,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                targets: &targets[..usize::from(self.format.is_some())],
            }),
            multiview_mask: None,
            cache: gpu.cache.as_ref(),
        })
    }
}

impl Pipelines {
    /// Каждый собирается в своём потоке. `screen` — формат экрана
    pub fn new(gpu: &Gpu, layouts: &Layouts, screen: wgpu::TextureFormat) -> Self {
        use wgpu::CompareFunction::{Always, Greater, GreaterEqual};
        use wgpu::PrimitiveTopology::{LineList, TriangleList, TriangleStrip};
        use wgpu::VertexStepMode::{Instance, Vertex as PerVertex};
        let [chunk, sky, thing, cloud, post, glow, paper, puppet] = shaders().map(|(label, code)| {
            gpu.device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some(label),
                source: wgpu::ShaderSource::Wgsl(code.into()),
            })
        });
        let layout = |label, groups: &[&wgpu::BindGroupLayout]| {
            gpu.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some(label),
                bind_group_layouts: &groups.iter().map(|&g| Some(g)).collect::<Vec<_>>(),
                immediate_size: 0,
            })
        };
        let chunk_layout = layout("чанки", &[&layouts.frame, &layouts.chunks, &layouts.extra]);
        let sun_layout = layout("тень", &[&layouts.frame, &layouts.chunks]);
        let cloud_layout = layout("облака", &[&layouts.frame, &layouts.clouds]);
        let glow_layout = layout("свечение", &[&layouts.glow]);
        let sky_layout = layout("небо", &[&layouts.frame]);
        let thing_layout = layout("предметы", &[&layouts.frame, &layouts.picture]);
        let puppet_layout = layout("звери со скелетом", &[&layouts.frame, &layouts.picture, &layouts.bones]);
        let post_layout = layout("итоговый проход", &[&layouts.frame, &layouts.post]);
        let paper_layout = layout("интерфейс", &[&layouts.paper]);

        let thing_streams =
            [Some(stream(size_of::<Vertex>(), PerVertex, &VERTEX)), Some(stream(size_of::<Actor>(), Instance, &ACTOR))];
        let puppet_streams =
            [Some(stream(size_of::<Jointed>(), PerVertex, &JOINTED)), Some(stream(size_of::<Doll>(), Instance, &DOLL))];
        let star_streams = [Some(stream(16, Instance, &STAR))];
        let line_streams = [Some(stream(size_of::<LinePoint>(), PerVertex, &LINE))];
        let quad_streams = [Some(stream(size_of::<Quad>(), Instance, &QUAD))];
        let base = Plan {
            label: "небо",
            layout: &sky_layout,
            module: &sky,
            entries: ("sky_vertex", Some("sky_fragment")),
            streams: &[],
            topology: TriangleList,
            cull: None,
            depth: Some((GreaterEqual, false)), // дальняя плоскость — 0: проходит только там, где пусто
            near: false,
            blend: None,
            format: Some(HDR),
            write: wgpu::ColorWrites::ALL,
        };
        let block = |label, vertex, fragment, cull, water: bool| Plan {
            label,
            layout: &chunk_layout,
            module: &chunk,
            entries: (vertex, Some(fragment)),
            cull: Some(cull),
            depth: Some((Greater, !water)),
            blend: water.then_some(wgpu::BlendState::ALPHA_BLENDING),
            ..base
        };
        // Тень дают обе стороны граней: солнце бывает и по ту сторону
        let shadow = |label, vertex, fragment| Plan {
            label,
            layout: &sun_layout,
            module: &chunk,
            entries: (vertex, fragment),
            depth: Some((Greater, true)),
            format: None,
            ..base
        };
        let cloud = |label, fragment, depth, write| Plan {
            label,
            layout: &cloud_layout,
            module: &cloud,
            entries: ("cloud_vertex", Some(fragment)),
            depth: Some(depth),
            blend: Some(wgpu::BlendState::ALPHA_BLENDING),
            write,
            ..base
        };
        // Последний проход держит глубину для руки, поэтому она есть и у всех, кто рисует в нём
        let full = |label, fragment, format, depth: bool| Plan {
            label,
            layout: &glow_layout,
            module: &glow,
            entries: ("full_vertex", Some(fragment)),
            depth: depth.then_some((Always, false)),
            format: Some(format),
            ..base
        };
        let things = |paint: Paint, close: bool| {
            let (alpha, back) = (wgpu::BlendState::ALPHA_BLENDING, Some(wgpu::Face::Back));
            let (cull, blend) = match paint {
                Paint::Solid => (back, None),
                Paint::Both => (None, None),
                Paint::Glass => (None, Some(alpha)),
                Paint::Decal => (back, Some(alpha)),
                Paint::Glow => (None, Some(ADD)),
            };
            let look = if close { 2 } else { usize::from(paint == Paint::Glow) };
            Plan {
                label: if close { "крупный план" } else { "предметы" },
                layout: &thing_layout,
                module: &thing,
                entries: ("thing_vertex", Some(["thing_fragment", "glow_fragment", "close_fragment"][look])),
                streams: &thing_streams,
                cull,
                depth: Some((if paint == Paint::Decal { GreaterEqual } else { Greater }, blend.is_none())),
                near: paint == Paint::Decal,
                blend,
                format: Some(if close { screen } else { HDR }),
                ..base
            }
        };
        let sheet = |label, blend| Plan {
            label,
            layout: &paper_layout,
            module: &paper,
            entries: ("quad_vertex", Some("quad_fragment")),
            streams: &quad_streams,
            topology: TriangleStrip,
            depth: Some((Always, false)),
            blend: Some(blend),
            format: Some(screen),
            ..base
        };
        let mut plans = vec![
            block("сплошное", "solid_vertex", "solid_fragment", wgpu::Face::Back, false),
            block("с вырезом", "cutout_vertex", "cutout_fragment", wgpu::Face::Back, false),
            block("листва и модели", "detail_vertex", "cutout_fragment", wgpu::Face::Back, false),
            block("вода изнутри", "water_vertex", "water_fragment", wgpu::Face::Front, true),
            block("вода", "water_vertex", "water_fragment", wgpu::Face::Back, true),
            // Лёд пишет глубину: иначе щели дна затеняли бы и его
            Plan { depth: Some((Greater, true)), ..block("лёд", "ice_vertex", "ice_fragment", wgpu::Face::Back, true) },
            shadow("тень сплошного", "solid_vertex", None),
            shadow("тень листвы", "cutout_vertex", Some("alpha_fragment")),
            shadow("тень моделей", "detail_vertex", Some("alpha_fragment")),
            Plan { ..base },
            Plan {
                label: "звёзды",
                entries: ("star_vertex", Some("star_fragment")),
                streams: &star_streams,
                topology: TriangleStrip,
                blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                ..base
            },
            cloud("глубина облаков", "cloud_depth", (Greater, true), wgpu::ColorWrites::empty()),
            cloud("облака", "cloud_fragment", (GreaterEqual, false), wgpu::ColorWrites::ALL),
            Plan {
                label: "контур",
                layout: &sky_layout,
                module: &thing,
                entries: ("line_vertex", Some("line_fragment")),
                streams: &line_streams,
                topology: LineList,
                depth: Some((Greater, false)),
                blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                ..base
            },
            Plan {
                label: "итоговый проход",
                layout: &post_layout,
                module: &post,
                entries: ("full_vertex", Some("post_fragment")),
                depth: Some((Always, false)),
                format: Some(screen),
                ..base
            },
            full("яркое", "bright_fragment", HDR, false),
            full("размытие", "blur_fragment", HDR, false),
            full("пробуждение", "soft_fragment", screen, true),
            sheet("интерфейс", wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
        ];
        plans.extend([false, true].into_iter().flat_map(|close| PAINTS.map(|p| things(p, close))));
        // Материал из Blender виден с обеих сторон
        plans.extend([("puppet_fragment", HDR), ("puppet_close", screen)].map(|(fragment, format)| Plan {
            label: "звери со скелетом",
            layout: &puppet_layout,
            module: &puppet,
            entries: ("puppet_vertex", Some(fragment)),
            streams: &puppet_streams,
            depth: Some((Greater, true)),
            format: Some(format),
            ..base
        }));
        let made: Vec<_> = std::thread::scope(|s| {
            let work: Vec<_> = plans.iter().map(|p| s.spawn(|| p.make(gpu))).collect();
            work.into_iter().map(|w| w.join().unwrap_or_else(|e| std::panic::resume_unwind(e))).collect()
        });
        let mut made = made.into_iter();
        let mut next = || made.next().expect("конвейер");
        Self {
            solid: next(),
            cutout: next(),
            detail: next(),
            water_back: next(),
            water: next(),
            ice: next(),
            sun_solid: next(),
            sun_cutout: next(),
            sun_detail: next(),
            sky: next(),
            stars: next(),
            cloud_depth: next(),
            clouds: next(),
            lines: next(),
            post: next(),
            bright: next(),
            blur: next(),
            soft: next(),
            paper: next(),
            things: ThingPipelines(std::array::from_fn(|_| next())),
            close: ThingPipelines(std::array::from_fn(|_| next())),
            puppets: std::array::from_fn(|_| next()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::shaders;
    use wgpu::naga;

    /// Тексты шейдеров разбираются и проходят проверку без видеокарты — с понятным местом ошибки
    #[test]
    fn shaders_are_correct() {
        for (name, code) in shaders() {
            let module = naga::front::wgsl::parse_str(&code).unwrap_or_else(|e| panic!("{name}: {}", e.emit_to_string(&code)));
            let mut check = naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::empty());
            check.validate(&module).unwrap_or_else(|e| panic!("{name}: {}", e.emit_to_string(&code)));
        }
    }
}
