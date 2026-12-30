//! Предметы на видеокарте: модели и картинки с полки, списки предметов кадра и лист интерфейса.

use bytemuck::Pod;
use dreamland_art::paper::{Atlas, PAGE, Quad};
use dreamland_art::shelf::{Batch, Bone, Cast, Doll, MeshId, Paint, Picture, Puppet, PuppetId, Shelf, Vertex};

use crate::gpu::Gpu;
use crate::pipes::{Layouts, ThingPipelines};
use crate::scene::Stats;

/// Буфер, который растёт: писать можно сколько угодно
pub struct Growing {
    label: &'static str,
    usage: wgpu::BufferUsages,
    pub buffer: wgpu::Buffer,
}

impl Growing {
    pub fn new(gpu: &Gpu, label: &'static str, usage: wgpu::BufferUsages, size: u64) -> Self {
        let usage = usage | wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::COPY_SRC;
        Self { label, usage, buffer: Self::make(gpu, label, usage, size) }
    }

    fn make(gpu: &Gpu, label: &'static str, usage: wgpu::BufferUsages, size: u64) -> wgpu::Buffer {
        gpu.device.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size, usage, mapped_at_creation: false })
    }

    /// Прежнее содержимое (первые `keep` байт) переезжает
    pub fn room(&mut self, gpu: &Gpu, size: u64, keep: u64) {
        if size <= self.buffer.size() {
            return;
        }
        let next = Self::make(gpu, self.label, self.usage, size.next_power_of_two());
        if keep > 0 {
            let mut encoder = gpu.device.create_command_encoder(&Default::default());
            encoder.copy_buffer_to_buffer(&self.buffer, 0, &next, 0, keep);
            gpu.queue.submit([encoder.finish()]);
        }
        self.buffer = next;
    }

    pub fn write<T: Pod>(&mut self, gpu: &Gpu, list: &[T]) {
        let bytes: &[u8] = bytemuck::cast_slice(list);
        self.room(gpu, bytes.len() as u64, 0);
        if !bytes.is_empty() {
            gpu.queue.write_buffer(&self.buffer, 0, bytes);
        }
    }

    fn append(&mut self, gpu: &Gpu, at: u64, bytes: &[u8]) {
        self.room(gpu, at + bytes.len() as u64, at);
        gpu.queue.write_buffer(&self.buffer, at, bytes);
    }
}

#[derive(Clone, Copy)]
struct Place {
    vertex: i32,
    index: u32,
    count: u32,
}

/// Всё, что с полки уже переехало на карту
pub struct Props {
    vertices: Growing,
    index: Growing,
    used: [u64; 2],
    meshes: Vec<Place>,
    pictures: Vec<wgpu::BindGroup>,
    dots: wgpu::Sampler,
    actors: Growing,
    /// Откуда в общем списке начинается каждая труппа
    starts: Vec<u32>,
    puppets: Vec<Skinned>,
    dolls: Growing,
    /// То же для зверей со скелетом
    doll_starts: Vec<u32>,
    bones: Growing,
    /// Матрицы всех костей кадра; буфер вырос — привязка новая
    skeleton: Option<wgpu::BindGroup>,
    /// Собранные списки: память та же от кадра к кадру
    lists: (Vec<Doll>, Vec<Bone>),
}

/// Модель со скелетом на карте: одна на всех зверей этого вида
struct Skinned {
    vertices: wgpu::Buffer,
    index: wgpu::Buffer,
    parts: Vec<(usize, std::ops::Range<u32>)>,
}

impl Props {
    pub fn new(gpu: &Gpu) -> Self {
        use wgpu::BufferUsages as U;
        Self {
            vertices: Growing::new(gpu, "модели", U::VERTEX, 1 << 20),
            index: Growing::new(gpu, "номера вершин моделей", U::INDEX, 1 << 18),
            used: [0; 2],
            meshes: Vec::new(),
            pictures: Vec::new(),
            dots: gpu.device.create_sampler(&wgpu::SamplerDescriptor { label: Some("точки"), ..Default::default() }),
            actors: Growing::new(gpu, "предметы", U::VERTEX, 1 << 16),
            starts: Vec::new(),
            puppets: Vec::new(),
            dolls: Growing::new(gpu, "звери", U::VERTEX, 1 << 12),
            doll_starts: Vec::new(),
            bones: Growing::new(gpu, "кости", U::STORAGE, 1 << 16),
            skeleton: None,
            lists: Default::default(),
        }
    }

    /// Забрать с полки новое
    pub fn stock(&mut self, gpu: &Gpu, layouts: &Layouts, shelf: &Shelf) {
        for mesh in &shelf.meshes[self.meshes.len()..] {
            let mut index: Vec<u16> = mesh.index.clone();
            if index.len() % 2 == 1 {
                index.push(0); // запись идёт четвёрками байт
            }
            self.meshes.push(Place {
                vertex: (self.used[0] / size_of::<Vertex>() as u64) as i32,
                index: (self.used[1] / 2) as u32,
                count: mesh.index.len() as u32,
            });
            let vertices: &[u8] = bytemuck::cast_slice(&mesh.vertices);
            let index: &[u8] = bytemuck::cast_slice(&index);
            if !index.is_empty() {
                self.vertices.append(gpu, self.used[0], vertices);
                self.index.append(gpu, self.used[1], index);
            }
            self.used[0] += vertices.len() as u64;
            self.used[1] += index.len() as u64;
        }
        for p in &shelf.pictures[self.pictures.len()..] {
            let view = upload(gpu, p, wgpu::TextureFormat::Rgba8UnormSrgb);
            self.pictures.push(gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("картинка"),
                layout: &layouts.picture,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&view) },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.dots) },
                ],
            }));
        }
        for p in &shelf.puppets[self.puppets.len()..] {
            self.puppets.push(Skinned::new(gpu, p));
        }
    }

    /// Списки предметов кадра — одной записью
    pub fn cast<'a>(&mut self, gpu: &Gpu, layouts: &Layouts, casts: impl Iterator<Item = &'a Cast>) {
        let mut all = Vec::new();
        self.starts.clear();
        self.doll_starts.clear();
        let (dolls, bones) = &mut self.lists;
        dolls.clear();
        bones.clear();
        for c in casts {
            self.starts.push(all.len() as u32);
            all.extend_from_slice(&c.actors);
            self.doll_starts.push(dolls.len() as u32);
            let from = bones.len() as u32;
            dolls.extend(c.dolls.iter().map(|d| Doll { bones: from + d.bones, ..*d }));
            bones.extend_from_slice(&c.bones);
        }
        self.actors.write(gpu, &all);
        if dolls.is_empty() {
            return;
        }
        self.dolls.write(gpu, dolls);
        let size = self.bones.buffer.size();
        self.bones.write(gpu, bones);
        if self.skeleton.is_none() || self.bones.buffer.size() != size {
            self.skeleton = Some(gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("кости"),
                layout: &layouts.bones,
                entries: &[wgpu::BindGroupEntry { binding: 0, resource: self.bones.buffer.as_entire_binding() }],
            }));
        }
    }

    /// Звери со скелетом из труппы `n`: по вызову на картинку, сколько бы их ни было. Занимает привязки 1 и 2
    pub fn dance(
        &self,
        pass: &mut wgpu::RenderPass,
        pipeline: &wgpu::RenderPipeline,
        (n, cast): (usize, &Cast),
        stats: &mut Stats,
    ) {
        let Some(skeleton) = self.skeleton.as_ref().filter(|_| !cast.dolls.is_empty()) else { return };
        pass.set_pipeline(pipeline);
        pass.set_bind_group(2, skeleton, &[]);
        pass.set_vertex_buffer(1, self.dolls.buffer.slice(..));
        let mut from = self.doll_starts[n];
        for &(PuppetId(id), count) in &cast.troupes {
            let to = from + count;
            if let Some(p) = self.puppets.get(id as usize) {
                pass.set_vertex_buffer(0, p.vertices.slice(..));
                pass.set_index_buffer(p.index.slice(..), wgpu::IndexFormat::Uint16);
                for (picture, range) in &p.parts {
                    pass.set_bind_group(1, &self.pictures[*picture], &[]);
                    pass.draw_indexed(range.clone(), 0, from..to);
                    stats.calls += 1;
                    stats.triangles += range.len() as u32 / 3 * count;
                }
            }
            from = to;
        }
    }

    /// Нарисовать из труппы `n` тех, кого выбрали. Группа 0 — вид — уже стоит
    pub fn draw(
        &self,
        pass: &mut wgpu::RenderPass,
        pipelines: &ThingPipelines,
        (n, cast): (usize, &Cast),
        stats: &mut Stats,
        want: impl Fn(Paint) -> bool,
    ) {
        let mut last: Option<Batch> = None;
        for b in cast.batches.iter().filter(|b| want(b.paint)) {
            let MeshId(id) = b.mesh;
            let Some(m) = self.meshes.get(id as usize).filter(|m| m.count > 0) else { continue };
            if last.is_none() {
                pass.set_vertex_buffer(0, self.vertices.buffer.slice(..));
                pass.set_vertex_buffer(1, self.actors.buffer.slice(..));
                pass.set_index_buffer(self.index.buffer.slice(..), wgpu::IndexFormat::Uint16);
            }
            if last.is_none_or(|l| l.paint != b.paint) {
                pass.set_pipeline(pipelines.get(b.paint));
            }
            if last.is_none_or(|l| l.picture != b.picture) {
                pass.set_bind_group(1, &self.pictures[b.picture.0 as usize], &[]);
            }
            last = Some(*b);
            let from = self.starts[n] + b.from;
            pass.draw_indexed(m.index..m.index + m.count, m.vertex, from..from + b.count);
            stats.calls += 1;
            stats.triangles += m.count / 3 * b.count;
        }
    }
}

impl Skinned {
    fn new(gpu: &Gpu, p: &Puppet) -> Self {
        let fill = |label, usage, bytes: &[u8]| {
            let size = (bytes.len() as u64).next_multiple_of(4).max(4);
            let usage = usage | wgpu::BufferUsages::COPY_DST;
            let desc = wgpu::BufferDescriptor { label: Some(label), size, usage, mapped_at_creation: false };
            let buffer = gpu.device.create_buffer(&desc);
            let mut whole = bytes.to_vec(); // запись идёт четвёрками байт
            whole.resize(size as usize, 0);
            gpu.queue.write_buffer(&buffer, 0, &whole);
            buffer
        };
        Self {
            vertices: fill("модель со скелетом", wgpu::BufferUsages::VERTEX, bytemuck::cast_slice(&p.vertices)),
            index: fill("углы модели со скелетом", wgpu::BufferUsages::INDEX, bytemuck::cast_slice(&p.index)),
            parts: p.parts.iter().map(|&(picture, from, count)| (picture.0 as usize, from..from + count)).collect(),
        }
    }
}

pub fn upload(gpu: &Gpu, p: &Picture, format: wgpu::TextureFormat) -> wgpu::TextureView {
    let size = wgpu::Extent3d { width: p.width, height: p.height, depth_or_array_layers: 1 };
    let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("картинка"),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    let rows = wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(p.width * 4), rows_per_image: None };
    gpu.queue.write_texture(texture.as_image_copy(), &p.pixels, rows, size);
    texture.create_view(&Default::default())
}

/// Интерфейс: страницы картинок и список прямоугольников
pub struct Sheet {
    screen: wgpu::Buffer,
    quads: Growing,
    smooth: wgpu::Sampler,
    pages: Option<(wgpu::Texture, wgpu::BindGroup)>,
    epoch: u32,
}

impl Sheet {
    pub fn new(gpu: &Gpu) -> Self {
        use wgpu::BufferUsages as U;
        Self {
            screen: Growing::new(gpu, "экран", U::UNIFORM, 16).buffer,
            quads: Growing::new(gpu, "интерфейс", U::VERTEX, 1 << 16),
            smooth: gpu.device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("сглаживание"),
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                ..Default::default()
            }),
            pages: None,
            epoch: 0,
        }
    }

    pub fn write(&mut self, gpu: &Gpu, layouts: &Layouts, (width, height): (u32, u32), quads: &[Quad], atlas: &mut Atlas) {
        gpu.queue.write_buffer(&self.screen, 0, bytemuck::cast_slice(&[width as f32, height as f32, INK[0], INK[1]]));
        self.quads.write(gpu, quads);
        let count = atlas.pages().max(1);
        let old = self.pages.as_ref().is_none_or(|p| p.0.depth_or_array_layers() < count);
        let whole = old || self.epoch != atlas.epoch;
        if old {
            let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("страницы интерфейса"),
                size: wgpu::Extent3d { width: PAGE, height: PAGE, depth_or_array_layers: count },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
                texture_binding_view_dimension: None,
            });
            let view = texture.create_view(&wgpu::TextureViewDescriptor {
                dimension: Some(wgpu::TextureViewDimension::D2Array),
                ..Default::default()
            });
            let group = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("интерфейс"),
                layout: &layouts.paper,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: self.screen.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&view) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&self.smooth) },
                ],
            });
            self.pages = Some((texture, group));
        }
        let Some((texture, _)) = &self.pages else { return };
        let send = |page: u32, [x, y]: [u32; 2], [w, h]: [u32; 2]| {
            gpu.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d { x, y, z: page },
                    aspect: wgpu::TextureAspect::All,
                },
                &atlas.pixels(page)[((y * PAGE + x) * 4) as usize..],
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(PAGE * 4), rows_per_image: None },
                wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            );
        };
        if whole {
            (0..atlas.pages()).for_each(|p| send(p, [0; 2], [PAGE; 2]));
        } else {
            atlas.dirty.iter().for_each(|s| send(s.page, s.at, s.size));
        }
        atlas.dirty.clear();
        self.epoch = atlas.epoch;
    }

    pub fn draw(
        &self,
        pass: &mut wgpu::RenderPass,
        pipeline: &wgpu::RenderPipeline,
        range: std::ops::Range<u32>,
        stats: &mut Stats,
    ) {
        let Some((_, group)) = self.pages.as_ref().filter(|_| !range.is_empty()) else { return };
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, group, &[]);
        pass.set_vertex_buffer(0, self.quads.buffer.slice(..));
        stats.calls += 1;
        stats.triangles += range.len() as u32 * 2;
        pass.draw(0..4, range);
    }
}
/// Кривая и контраст букв — как у Chromium на Windows
const INK: [f32; 2] = [1.8, 0.5];
