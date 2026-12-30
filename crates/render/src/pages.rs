//! Хранилище граней на видеокарте. Один буфер на все чанки поделён на страницы по 64 грани: чанк занимает любые
//! свободные, поэтому память не дробится, а кадр — это просто список видимых страниц. Соседство чанков в памяти не
//! важно, и весь мир рисуется десятком вызовов.

use dreamland_core::mesh::pack::{CubeBits, PAGE, Packed, QuadBits, Stream};
use dreamland_core::mesh::view::SECTIONS;

use crate::gpu::Gpu;

/// Запись списка: номер страницы в младших битах, место чанка — в старших
const SLOT_SHIFT: u32 = 20;
pub const SLOTS: usize = 1 << (32 - SLOT_SHIFT);
/// Страниц на чанк, с запасом: в полёте над разными биомами в среднем выходит 30 и 8
const CUBE_PAGES: u32 = 40;
const FREE_PAGES: u32 = 11;

fn storage(gpu: &Gpu, label: &'static str, size: u64) -> wgpu::Buffer {
    gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    })
}

struct Pool {
    label: &'static str,
    buffer: wgpu::Buffer,
    page_bytes: u64,
    /// Свободные страницы: берём с конца, там номера идут по порядку
    free: Vec<u32>,
    pages: u32,
}

impl Pool {
    fn new(gpu: &Gpu, label: &'static str, quad_bytes: usize, pages: u32) -> Self {
        let page_bytes = (quad_bytes * PAGE) as u64;
        Self {
            label,
            buffer: storage(gpu, label, page_bytes * u64::from(pages)),
            page_bytes,
            free: (0..pages).rev().collect(),
            pages,
        }
    }

    /// Места не хватило: новый буфер в полтора раза больше, старое содержимое — туда же
    fn grow(&mut self, gpu: &Gpu, need: usize) {
        let more = (self.pages / 2).max(need as u32);
        let buffer = storage(gpu, self.label, self.page_bytes * u64::from(self.pages + more));
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        encoder.copy_buffer_to_buffer(&self.buffer, 0, &buffer, 0, self.page_bytes * u64::from(self.pages));
        gpu.queue.submit([encoder.finish()]);
        self.buffer = buffer;
        self.free.splice(0..0, (self.pages..self.pages + more).rev());
        self.pages += more;
    }

    fn put<T: bytemuck::Pod>(&mut self, gpu: &Gpu, stream: &Stream<T>) -> Part {
        debug_assert_eq!(stream.quads.len() % PAGE, 0, "страницы дополняет Packed::finish");
        let need = stream.quads.len() / PAGE;
        if need > self.free.len() {
            self.grow(gpu, need);
        }
        let mut pages = self.free.split_off(self.free.len() - need);
        pages.reverse();
        let mut from = 0;
        while from < need {
            let run = 1 + pages[from..].windows(2).take_while(|p| p[0] + 1 == p[1]).count();
            let quads = &stream.quads[from * PAGE..(from + run) * PAGE];
            gpu.queue.write_buffer(&self.buffer, u64::from(pages[from]) * self.page_bytes, bytemuck::cast_slice(quads));
            from += run;
        }
        Part { pages, rows: stream.rows }
    }

    fn take_back(&mut self, part: Part) {
        self.free.extend(part.pages.into_iter().rev());
    }
}

/// Грани одного вида у одного чанка
#[derive(Default)]
struct Part {
    pages: Vec<u32>,
    rows: [u32; SECTIONS + 1],
}

impl Part {
    fn visible(&self, lo: usize, hi: usize) -> &[u32] {
        let (from, to) = (self.rows[lo] as usize, self.rows[hi + 1] as usize);
        if from == to { &[] } else { &self.pages[from / PAGE..to.div_ceil(PAGE)] }
    }
}

/// Чанк на видеокарте. Ненужный отдаётся обратно через [`Pages::remove`]
pub struct GpuChunk {
    slot: u32,
    parts: [Part; 4],
}

/// Виды граней — в том порядке, в каком их рисуют
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layer {
    Solid,
    Cutout,
    Detail,
    Water,
}

/// Чанк, который попал в кадр: секции от `lo` до `hi`
pub struct Shown<'a> {
    pub chunk: &'a GpuChunk,
    pub lo: usize,
    pub hi: usize,
}

/// Где в списке страниц сплошное, вырез, свободные грани и вода
pub type Ranges = [std::ops::Range<u32>; 4];

pub struct Pages {
    cubes: Pool,
    frees: Pool,
    slots: Vec<u32>,
    pub origins: wgpu::Buffer,
    pub list: wgpu::Buffer,
    entries: Vec<u32>,
    /// Меняется с каждым новым или ушедшим чанком
    pub epoch: u32,
    /// Буферы заменены — привязки к ним пора собрать заново
    pub moved: bool,
}

impl Pages {
    /// Место сразу под `chunks` чанков, с запасом: расширяться посреди игры — это кадр на 30 мс
    pub fn new(gpu: &Gpu, chunks: u32) -> Self {
        Self {
            cubes: Pool::new(gpu, "целые грани", size_of::<CubeBits>(), chunks * CUBE_PAGES),
            frees: Pool::new(gpu, "свободные грани", size_of::<QuadBits>(), chunks * FREE_PAGES),
            slots: (0..SLOTS as u32).rev().collect(),
            origins: storage(gpu, "места чанков", SLOTS as u64 * 8),
            list: storage(gpu, "видимые страницы", 4 * 16_384),
            entries: Vec::new(),
            epoch: 0,
            moved: true,
        }
    }

    pub fn put(&mut self, gpu: &Gpu, (cx, cz): (i32, i32), packed: &Packed) -> GpuChunk {
        let had = (self.cubes.pages, self.frees.pages);
        self.epoch = self.epoch.wrapping_add(1);
        let slot = self.slots.pop().expect("чанков не бывает больше четырёх тысяч");
        gpu.queue.write_buffer(&self.origins, u64::from(slot) * 8, bytemuck::cast_slice(&[cx, cz]));
        let parts = [
            self.cubes.put(gpu, &packed.solid),
            self.cubes.put(gpu, &packed.cutout),
            self.frees.put(gpu, &packed.detail),
            self.frees.put(gpu, &packed.water),
        ];
        self.moved |= had != (self.cubes.pages, self.frees.pages);
        GpuChunk { slot, parts }
    }

    /// Поменять свободные грани чанка на том же месте; `first` — номер первой
    pub fn turn(&mut self, gpu: &Gpu, chunk: &GpuChunk, first: u32, quads: &[QuadBits]) {
        self.epoch = self.epoch.wrapping_add(1);
        let pages = &chunk.parts[Layer::Detail as usize].pages;
        for (n, q) in (first as usize..).zip(quads) {
            let Some(&page) = pages.get(n / PAGE) else { return };
            let at = u64::from(page) * self.frees.page_bytes + (n % PAGE * size_of::<QuadBits>()) as u64;
            gpu.queue.write_buffer(&self.frees.buffer, at, bytemuck::bytes_of(q));
        }
    }

    pub fn remove(&mut self, chunk: GpuChunk) {
        self.epoch = self.epoch.wrapping_add(1);
        let [solid, cutout, detail, water] = chunk.parts;
        self.cubes.take_back(solid);
        self.cubes.take_back(cutout);
        self.frees.take_back(detail);
        self.frees.take_back(water);
        self.slots.push(chunk.slot);
    }

    pub fn buffers(&self) -> [&wgpu::Buffer; 2] {
        [&self.cubes.buffer, &self.frees.buffer]
    }

    /// Собрать списки страниц всех камер кадра. Возвращает, где в общем списке каждый вид граней каждой камеры.
    /// Чанки идут от ближних к дальним; вода смешивается с тем, что за ней, поэтому она — от дальних к ближним.
    /// Воду видит только главная камера — первая
    pub fn gather<const N: usize>(&mut self, gpu: &Gpu, cameras: [&[Shown]; N]) -> [Ranges; N] {
        let entries = &mut self.entries;
        entries.clear();
        let mut main = true;
        let ranges = cameras.map(|shown| {
            let main = std::mem::take(&mut main);
            [Layer::Solid, Layer::Cutout, Layer::Detail, Layer::Water].map(|layer| {
                let from = entries.len() as u32;
                let mut add = |s: &Shown| {
                    let slot = s.chunk.slot << SLOT_SHIFT;
                    entries.extend(s.chunk.parts[layer as usize].visible(s.lo, s.hi).iter().map(|p| p | slot));
                };
                if layer != Layer::Water {
                    shown.iter().for_each(&mut add);
                } else if main {
                    shown.iter().rev().for_each(&mut add);
                }
                from..entries.len() as u32
            })
        });
        let bytes: &[u8] = bytemuck::cast_slice(entries);
        if bytes.len() as u64 > self.list.size() {
            self.list = storage(gpu, "видимые страницы", (bytes.len() as u64).next_power_of_two());
            self.moved = true;
        }
        if !bytes.is_empty() {
            gpu.queue.write_buffer(&self.list, 0, bytes);
        }
        ranges
    }

    /// Байт занято гранями и байт выделено
    pub fn memory(&self) -> (u64, u64) {
        [&self.cubes, &self.frees].iter().fold((0, 0), |(used, all), p| {
            let pages = u64::from(p.pages);
            (used + (pages - p.free.len() as u64) * p.page_bytes, all + pages * p.page_bytes)
        })
    }
}
