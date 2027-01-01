//! Облака на видеокарте: таблица плотности «было — стало» и список граней непустых клеток.

use dreamland_core::sky::clouds::{CLOUD_THICK, CLOUD_Y};
use glam::DVec3;

use crate::frame::View;
use crate::gpu::Gpu;
use crate::pipes::Layouts;
use crate::things::Growing;

/// Середина слоя и половина толщины — для шейдера
pub const MIDDLE: i32 = CLOUD_Y + CLOUD_THICK / 2;
pub const HALF: i32 = CLOUD_THICK / 2;
/// Плотность 0…255, с которой клетка пуста
const EMPTY: u8 = 1;
/// Ближе этого туман облака не закрывает, даже под водой
const FOG: f32 = 60.0;

/// Облака одного кадра
pub struct Clouds<'a> {
    /// Плотность каждой клетки, «было» и «стало» подряд, — если изменилась
    pub cells: Option<&'a [u8]>,
    /// Клеток по стороне и размер клетки, блоков
    pub n: usize,
    pub cell: f64,
    /// Угол сетки; высота — на сколько поднят мир
    pub corner: DVec3,
    /// sRGB
    pub color: [f64; 3],
    /// Доля перехода от прошлого снимка к следующему
    pub alpha: f64,
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct CloudData {
    origin: [f32; 3],
    cell: f32,
    color: [f32; 3],
    alpha: f32,
    fog: [f32; 2],
    n: u32,
    spare: f32,
}

/// Стороны: верх, низ, по x — верхняя и нижняя половина, по z — так же
fn faces(cells: &[u8], n: usize, out: &mut Vec<u32>) {
    out.clear();
    let full = |x: i32, z: i32| {
        let n = n as i32;
        x >= 0 && z >= 0 && x < n && z < n && {
            let k = (z * n + x) as usize * 2;
            cells[k].max(cells[k + 1]) > EMPTY
        }
    };
    for z in -1..n as i32 {
        for x in -1..n as i32 {
            let (own, side, front) = (full(x, z), full(x + 1, z), full(x, z + 1));
            let mut add = |on: bool, kinds: [u32; 2]| {
                if on {
                    out.extend(kinds.map(|k| (x + 1) as u32 | ((z + 1) as u32) << 8 | k << 16));
                }
            };
            add(own, [0, 1]);
            add(own || side, [2, 3]);
            add(own || front, [4, 5]);
        }
    }
}

pub struct CloudsGpu {
    data: wgpu::Buffer,
    density: Growing,
    faces: Growing,
    list: Vec<u32>,
    pub group: Option<wgpu::BindGroup>,
    pub count: u32,
    /// Высота нижнего края
    pub low: f64,
}

impl CloudsGpu {
    pub fn new(gpu: &Gpu) -> Self {
        use wgpu::BufferUsages as U;
        Self {
            data: Growing::new(gpu, "облака", U::UNIFORM, size_of::<CloudData>() as u64).buffer,
            density: Growing::new(gpu, "плотность облаков", U::STORAGE, 1 << 14),
            faces: Growing::new(gpu, "грани облаков", U::STORAGE, 1 << 16),
            list: Vec::new(),
            group: None,
            count: 0,
            low: 0.0,
        }
    }

    pub fn write(&mut self, gpu: &Gpu, layouts: &Layouts, view: &View, clouds: Option<&Clouds>, fog: [f32; 2]) {
        let Some(c) = clouds else {
            self.count = 0;
            return;
        };
        if let Some(cells) = c.cells {
            let pairs: Vec<u32> = cells.as_chunks::<2>().0.iter().map(|p| u32::from(p[0]) | u32::from(p[1]) << 8).collect();
            faces(cells, c.n, &mut self.list);
            let had = (self.density.buffer.size(), self.faces.buffer.size());
            self.density.write(gpu, &pairs);
            self.faces.write(gpu, &self.list);
            if had != (self.density.buffer.size(), self.faces.buffer.size()) {
                self.group = None;
            }
        }
        self.count = self.list.len() as u32;
        self.low = c.corner.y + f64::from(MIDDLE - HALF);
        let data = CloudData {
            origin: (c.corner - view.eye).as_vec3().into(),
            cell: c.cell as f32,
            color: c.color.map(|v| v as f32),
            alpha: c.alpha as f32,
            fog: [fog[0], fog[1].max(FOG)],
            n: c.n as u32,
            spare: 0.0,
        };
        gpu.queue.write_buffer(&self.data, 0, bytemuck::bytes_of(&data));
        self.group.get_or_insert_with(|| {
            let entry = |binding, buffer: &wgpu::Buffer| (binding, buffer.clone());
            let list = [entry(0, &self.data), entry(1, &self.density.buffer), entry(2, &self.faces.buffer)];
            gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("облака"),
                layout: &layouts.clouds,
                entries: &list
                    .each_ref()
                    .map(|(binding, b)| wgpu::BindGroupEntry { binding: *binding, resource: b.as_entire_binding() }),
            })
        });
    }
}

#[cfg(test)]
mod tests {
    use super::faces;

    #[test]
    fn only_real_clouds_have_faces() {
        let mut cells = vec![0u8; 3 * 3 * 2];
        let mut list = Vec::new();
        faces(&cells, 3, &mut list);
        assert!(list.is_empty(), "небо чистое");
        cells[4 * 2 + 1] = 90; // облако появится посередине
        faces(&cells, 3, &mut list);
        assert_eq!(list.len(), 10, "верх, низ и четыре стороны по две половины");
        cells[4 * 2 + 1] = 1;
        faces(&cells, 3, &mut list);
        assert!(list.is_empty(), "меньше четырёх тысячных — пусто");
    }
}
