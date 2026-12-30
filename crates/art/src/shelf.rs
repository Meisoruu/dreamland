//! Полка: модели и картинки, которые рисуют поверх мира, — простыми данными. Кладёт игра, забирает рисовалка.

use bytemuck::{Pod, Zeroable};

/// Картинка RGBA построчно, цвета в sRGB, прозрачность отдельно
#[derive(Clone, Default, PartialEq, Eq, Debug)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

impl Picture {
    pub fn new(width: u32, height: u32) -> Self {
        Self { width, height, pixels: vec![0; (width * height * 4) as usize] }
    }

    pub fn at(&self, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * self.width + x) * 4) as usize;
        std::array::from_fn(|k| self.pixels[i + k])
    }

    pub fn set(&mut self, x: u32, y: u32, c: [u8; 4]) {
        let i = ((y * self.width + x) * 4) as usize;
        self.pixels[i..i + 4].copy_from_slice(&c);
    }
}

/// Развёртка — сверху вниз, 0…1
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
pub struct Vertex {
    pub at: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
    /// Затенение, линейный множитель цвета
    pub color: [f32; 3],
}

#[derive(Clone, Debug, Default)]
pub struct Mesh {
    pub vertices: Vec<Vertex>,
    pub index: Vec<u16>,
}

impl Mesh {
    /// Четырёхугольник: углы верх-лево, верх-право, низ-лево, низ-право; снаружи — против часовой
    pub fn quad(&mut self, corners: [[f32; 3]; 4], uv: [[f32; 2]; 4], color: [f32; 3]) {
        let at = self.vertices.len() as u16;
        let d = |a: usize, b: usize| -> [f32; 3] { std::array::from_fn(|k| corners[b][k] - corners[a][k]) };
        let (u, v) = (d(0, 2), d(0, 1));
        let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
        let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-12);
        let normal = n.map(|c| c / len);
        self.vertices.extend((0..4).map(|k| Vertex { at: corners[k], normal, uv: uv[k], color }));
        self.index.extend([0, 2, 1, 1, 2, 3].map(|k| at + k));
    }

    /// Крайние точки
    pub fn bounds(&self) -> [[f32; 3]; 2] {
        let mut out = [[f32::MAX; 3], [f32::MIN; 3]];
        for v in &self.vertices {
            for k in 0..3 {
                out[0][k] = out[0][k].min(v.at[k]);
                out[1][k] = out[1][k].max(v.at[k]);
            }
        }
        out
    }

    /// Сдвинуть так, чтобы середина была в нуле
    pub fn center(&mut self) {
        let [lo, hi] = self.bounds();
        for v in &mut self.vertices {
            for k in 0..3 {
                v.at[k] -= (lo[k] + hi[k]) / 2.0;
            }
        }
    }
}

/// Вершина модели со скелетом: до четырёх костей и сколько весит каждая
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
pub struct Jointed {
    pub at: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
    pub joints: [u8; 4],
    pub weights: [f32; 4],
}

/// Модель со скелетом. Кусок — своя картинка и углы подряд: откуда и сколько
#[derive(Clone, Debug, Default)]
pub struct Puppet {
    pub vertices: Vec<Jointed>,
    pub index: Vec<u16>,
    pub parts: Vec<(PictureId, u32, u32)>,
    pub joints: u32,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct PuppetId(pub u32);
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct MeshId(pub u32);
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct PictureId(pub u32);

/// Моделей и картинок только прибавляется: рисовалка каждый кадр забирает новое
#[derive(Default)]
pub struct Shelf {
    pub meshes: Vec<Mesh>,
    pub pictures: Vec<Picture>,
    pub puppets: Vec<Puppet>,
}

impl Shelf {
    pub fn mesh(&mut self, m: Mesh) -> MeshId {
        self.meshes.push(m);
        MeshId(self.meshes.len() as u32 - 1)
    }

    pub fn picture(&mut self, p: Picture) -> PictureId {
        self.pictures.push(p);
        PictureId(self.pictures.len() as u32 - 1)
    }

    pub fn puppet(&mut self, p: Puppet) -> PuppetId {
        self.puppets.push(p);
        PuppetId(self.puppets.len() as u32 - 1)
    }
}

/// Как закрашивать
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Paint {
    /// Непрозрачное: точка с прозрачностью меньше половины не рисуется
    Solid,
    /// То же с обеих сторон
    Both,
    /// Просвечивает, глубину не пишет; с обеих сторон
    Glass,
    /// Наклейка: просвечивает и лежит прямо на блоке
    Decal,
    /// Прибавляет свет
    Glow,
}

/// Один предмет в кадре
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct Actor {
    /// Строки матрицы: места — от глаза
    pub place: [[f32; 4]; 3],
    /// Линейный множитель цвета и прозрачность
    pub color: [f32; 4],
    /// Сдвиг и размер развёртки
    pub uv: [f32; 4],
    /// Доля света «как у руки», доля тумана, порог прозрачности, запас
    pub more: [f32; 4],
}

/// Точка линии, место — от глаза
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct LinePoint {
    pub at: [f32; 3],
    pub color: [f32; 4],
}

/// Подряд идущие предметы с одной моделью, картинкой и закраской рисуются одним вызовом
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Batch {
    pub paint: Paint,
    pub mesh: MeshId,
    pub picture: PictureId,
    pub from: u32,
    pub count: u32,
}

/// Строки матрицы кости: из исходной позы — на место от глаза
pub type Bone = [[f32; 4]; 3];

/// Один зверь со скелетом в кадре
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct Doll {
    /// Линейный множитель цвета и доля тумана
    pub color: [f32; 4],
    /// Доля дымки
    pub air: f32,
    /// Первая из его матриц в общем списке
    pub bones: u32,
}

/// Предметы кадра
#[derive(Default)]
pub struct Cast {
    pub actors: Vec<Actor>,
    pub batches: Vec<Batch>,
    pub dolls: Vec<Doll>,
    pub bones: Vec<Bone>,
    /// Модель и сколько таких зверей подряд
    pub troupes: Vec<(PuppetId, u32)>,
}

impl Cast {
    pub fn is_empty(&self) -> bool {
        self.actors.is_empty() && self.dolls.is_empty()
    }

    pub fn clear(&mut self) {
        self.actors.clear();
        self.batches.clear();
        self.dolls.clear();
        self.bones.clear();
        self.troupes.clear();
    }

    /// Зверь со скелетом: `light` — цвет света, `fog` и `air` — доли тумана и дымки. Матриц — столько, сколько костей
    pub fn doll(&mut self, puppet: PuppetId, [r, g, b]: [f32; 3], fog: f32, air: f32, bones: impl Iterator<Item = Bone>) {
        self.dolls.push(Doll { color: [r, g, b, fog], air, bones: self.bones.len() as u32 });
        self.bones.extend(bones);
        match self.troupes.last_mut() {
            Some(t) if t.0 == puppet => t.1 += 1,
            _ => self.troupes.push((puppet, 1)),
        }
    }

    pub fn add(&mut self, paint: Paint, mesh: MeshId, picture: PictureId, actor: Actor) {
        let from = self.actors.len() as u32;
        self.actors.push(actor);
        match self.batches.last_mut() {
            Some(b) if (b.paint, b.mesh, b.picture) == (paint, mesh, picture) => b.count += 1,
            _ => self.batches.push(Batch { paint, mesh, picture, from, count: 1 }),
        }
    }
}
