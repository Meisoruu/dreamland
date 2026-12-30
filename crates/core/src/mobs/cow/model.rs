//! Корова из Blender: сетка, скелет и клипы — как они записаны в `data/Cow.glb`. Здесь нет ни одного размера, угла или
//! тайминга, написанного руками: всё берётся из файла, а сверяет это с самим Blender `cow_validate` (crates/check).
//!
//! Оси glTF: Y вверх, вперёд +Z, по левую руку коровы +X. Перевод из осей Blender уже сделал экспорт.

use std::sync::LazyLock;

use glam::{Affine3A, Mat3A, Mat4, Quat, Vec3, Vec3A};

use super::faces::Expression;
use super::glb::{Glb, Interpolation, index, list};

/// Копыто ниже — на земле, единиц модели
const GROUND: f32 = 0.02;

/// Костей у коровы; другое число в файле — ошибка загрузки
pub const JOINTS: usize = 47;

macro_rules! animations {
    ($($id:ident $name:literal $looped:literal),* $(,)?) => {
        /// Клипы под их именами из Blender. Порядок = номер в сети: новые — только в конец
        #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
        #[repr(u8)]
        pub enum CowAnimation { $($id),* }

        impl CowAnimation {
            pub const ALL: [Self; 20] = [$(Self::$id),*];

            /// Имя клипа в Cow.glb
            pub fn name(self) -> &'static str {
                match self { $(Self::$id => $name),* }
            }

            /// Повторяется, пока корова занята этим; крайние позы у таких клипов совпадают
            pub fn looped(self) -> bool {
                match self { $(Self::$id => $looped),* }
            }
        }
    };
}

animations! {
    Idle "Idle" true, IdleLookAround "Idle_LookAround" true, Walk "Walk" true, Run "Run" true, Jump "Jump" false,
    EatStart "Eat_Start" false, EatLoop "Eat_Loop" true, EatEnd "Eat_End" false, Chew "Chew" true,
    LieDown "LieDown" false, Sleep "Sleep" true, WakeUp "WakeUp" false, Hurt "Hurt" false, Scared "Scared" false,
    Moo "Moo" false, Curious "Curious" false, LickNose "LickNose" false, ShakeBody "ShakeBody" false,
    TailSwish "TailSwish" false, Death "Death" false,
}

impl CowAnimation {
    /// По имени из Blender, большие и малые буквы всё равно
    pub fn find(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|a| a.name().eq_ignore_ascii_case(name))
    }

    pub fn clip(self) -> &'static Clip {
        &COW.clips[self as usize]
    }

    /// Длина клипа, с
    pub fn duration(self) -> f64 {
        f64::from(self.clip().duration)
    }
}

/// Кость относительно родителя
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Local {
    pub at: Vec3,
    pub turn: Quat,
    pub size: Vec3,
}

impl Local {
    pub fn matrix(&self) -> Affine3A {
        Affine3A::from_scale_rotation_translation(self.size, self.turn, self.at)
    }

    /// Часть пути к `to`: повороты — по кратчайшей дуге, как велит glTF
    pub fn toward(&self, to: &Self, k: f32) -> Self {
        Self { at: self.at.lerp(to.at, k), turn: self.turn.slerp(to.turn, k).normalize(), size: self.size.lerp(to.size, k) }
    }
}

/// Все кости относительно родителей
pub type Pose = [Local; JOINTS];
/// Матрицы костей: место в модели или «вершина исходной позы → вершина сейчас»
pub type Matrices = [Affine3A; JOINTS];

pub struct Joint {
    pub name: String,
    pub parent: Option<usize>,
    pub rest: Local,
    pub inverse_bind: Affine3A,
    /// Маска лица или зрачок: переключается ключом разом, без перехода
    pub discrete: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Vertex {
    pub at: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
    pub joints: [u8; 4],
    pub weights: [f32; 4],
}

/// Кусок сетки с одним материалом
pub struct Part {
    pub mesh: String,
    pub material: usize,
    pub vertices: Vec<Vertex>,
    pub index: Vec<u16>,
}

pub struct Material {
    pub name: String,
    /// Картинка, как она лежит в файле, — PNG
    pub png: &'static [u8],
    /// Видна с обеих сторон
    pub double_sided: bool,
}

pub struct Track<T> {
    pub how: Interpolation,
    pub values: Vec<T>,
}

/// Дорожки одной кости; нет дорожки — кость стоит, как в исходной позе
#[derive(Default)]
pub struct Tracks {
    pub at: Option<Track<Vec3>>,
    pub turn: Option<Track<Quat>>,
    pub size: Option<Track<Vec3>>,
}

pub struct Clip {
    /// Ключи всех дорожек стоят в одни и те же моменты, с
    pub times: Vec<f32>,
    pub duration: f32,
    pub tracks: Vec<Tracks>,
}

pub struct Model {
    pub joints: Vec<Joint>,
    /// Номера костей: родитель раньше детей
    order: Vec<usize>,
    /// Где стоит весь скелет: узлы над корневой костью
    base: Affine3A,
    pub parts: Vec<Part>,
    pub materials: Vec<Material>,
    /// По порядку [`CowAnimation`]
    pub clips: Vec<Clip>,
    pub(super) faces: [usize; Expression::ALL.len()],
    pub(super) pupils: [usize; 2],
}

/// Разобранная один раз на всю программу. Файл вшит и проверен тестами: ошибка в нём — ошибка сборки, а не игрока
pub static COW: LazyLock<Model> =
    LazyLock::new(|| Model::load(include_bytes!("../../../data/Cow.glb")).unwrap_or_else(|e| panic!("Cow.glb: {e}")));

fn three(v: &[f32]) -> Vec3 {
    Vec3::new(v[0], v[1], v[2])
}

fn four(v: &[f32]) -> Quat {
    Quat::from_xyzw(v[0], v[1], v[2], v[3]).normalize()
}

impl Model {
    pub fn load(raw: &'static [u8]) -> Result<Self, String> {
        let glb = Glb::parse(raw)?;
        let nodes = list(&glb.doc["nodes"]);
        let name = |n: usize| nodes[n]["name"].as_str().unwrap_or("?").to_owned();
        let skin = match list(&glb.doc["skins"]) {
            [one] => one,
            other => return Err(format!("скелетов {}, а нужен один", other.len())),
        };
        let bones: Vec<usize> = list(&skin["joints"]).iter().filter_map(index).filter(|&n| n < nodes.len()).collect();
        if bones.len() != JOINTS {
            return Err(format!("костей {}, а нужно {JOINTS}", bones.len()));
        }
        let parent = |n: usize| nodes.iter().position(|p| list(&p["children"]).iter().any(|c| index(c) == Some(n)));
        let bone_of = |n: usize| bones.iter().position(|&b| b == n);
        let rest = |n: usize| -> Result<Local, String> {
            let node = &nodes[n];
            if !node["matrix"].is_null() {
                return Err(format!("{}: место задано матрицей, а не сдвигом, поворотом и размером", name(n)));
            }
            let read = |key: &str, or: &[f32]| -> Vec<f32> {
                let v: Vec<f32> = list(&node[key]).iter().filter_map(|v| v.as_f64()).map(|v| v as f32).collect();
                if v.len() == or.len() { v } else { or.to_vec() }
            };
            Ok(Local {
                at: three(&read("translation", &[0.0; 3])),
                turn: four(&read("rotation", &[0.0, 0.0, 0.0, 1.0])),
                size: three(&read("scale", &[1.0; 3])),
            })
        };
        let binds = glb.floats(index(&skin["inverseBindMatrices"]), "исходная поза", 16)?;
        let mut joints = Vec::with_capacity(JOINTS);
        for (&n, m) in bones.iter().zip(binds.as_chunks::<16>().0) {
            joints.push(Joint {
                name: name(n),
                parent: parent(n).and_then(bone_of),
                rest: rest(n)?,
                inverse_bind: Affine3A::from_mat4(Mat4::from_cols_array(m)),
                discrete: false,
            });
        }
        let mut order: Vec<usize> = Vec::with_capacity(JOINTS);
        while order.len() < JOINTS {
            let ready = |i: usize| joints[i].parent.is_none_or(|p| order.contains(&p));
            let next: Vec<usize> = (0..JOINTS).filter(|&i| !order.contains(&i) && ready(i)).collect();
            if next.is_empty() {
                return Err("кости замкнуты в кольцо".into());
            }
            order.extend(next);
        }
        let mut base = Affine3A::IDENTITY;
        let mut above = parent(bones[order[0]]);
        while let Some(n) = above {
            base = rest(n)?.matrix() * base;
            above = parent(n);
        }
        let parts = Self::parts(&glb)?;
        let materials = Self::materials(&glb)?;
        if let Some(p) = parts.iter().find(|p| p.material >= materials.len()) {
            return Err(format!("{}: нет материала", p.mesh));
        }
        let clips = Self::clips(&glb, bone_of)?;
        for (i, j) in joints.iter_mut().enumerate() {
            let step = |t: &Tracks| t.size.as_ref().is_some_and(|s| s.how == Interpolation::Step);
            j.discrete = clips.iter().any(|c| step(&c.tracks[i]));
        }
        let find = |wanted: &str| {
            let found = joints.iter().position(|j| j.name == wanted);
            found.ok_or_else(|| format!("нет кости «{wanted}»"))
        };
        let mut faces = [0; Expression::ALL.len()];
        for (to, e) in faces.iter_mut().zip(Expression::ALL) {
            *to = find(&format!("Face.{}", e.name()))?;
        }
        let pupils = [find("Pupil.L")?, find("Pupil.R")?];
        Ok(Self { joints, order, base, parts, materials, clips, faces, pupils })
    }

    fn parts(glb: &Glb<'static>) -> Result<Vec<Part>, String> {
        let mut out = Vec::new();
        for mesh in list(&glb.doc["meshes"]) {
            let name = mesh["name"].as_str().unwrap_or("?");
            for p in list(&mesh["primitives"]) {
                if index(&p["mode"]).unwrap_or(4) != 4 {
                    return Err(format!("{name}: сетка не из треугольников"));
                }
                let of = |key: &str| index(&p["attributes"][key]);
                let at = glb.floats(of("POSITION"), &format!("{name}: вершины"), 3)?;
                let normal = glb.floats(of("NORMAL"), &format!("{name}: нормали"), 3)?;
                let uv = glb.floats(of("TEXCOORD_0"), &format!("{name}: развёртка"), 2)?;
                let joints = glb.whole(of("JOINTS_0"), &format!("{name}: кости"), 4)?;
                let weights = glb.floats(of("WEIGHTS_0"), &format!("{name}: веса"), 4)?;
                let count = at.len() / 3;
                if [normal.len() / 3, uv.len() / 2, joints.len() / 4, weights.len() / 4] != [count; 4] {
                    return Err(format!("{name}: у вершин не хватает данных"));
                }
                if joints.iter().any(|&j| j as usize >= JOINTS) {
                    return Err(format!("{name}: вершина на несуществующей кости"));
                }
                let index_list = glb.whole(index(&p["indices"]), &format!("{name}: треугольники"), 1)?;
                if index_list.iter().any(|&i| i as usize >= count) || index_list.len() % 3 != 0 {
                    return Err(format!("{name}: треугольник без вершины"));
                }
                let vertices = (0..count).map(|i| Vertex {
                    at: std::array::from_fn(|k| at[i * 3 + k]),
                    normal: std::array::from_fn(|k| normal[i * 3 + k]),
                    uv: std::array::from_fn(|k| uv[i * 2 + k]),
                    joints: std::array::from_fn(|k| joints[i * 4 + k] as u8),
                    weights: std::array::from_fn(|k| weights[i * 4 + k]),
                });
                out.push(Part {
                    mesh: name.to_owned(),
                    material: index(&p["material"]).ok_or_else(|| format!("{name}: нет материала"))?,
                    vertices: vertices.collect(),
                    index: index_list.iter().map(|&i| i as u16).collect(),
                });
            }
        }
        Ok(out)
    }

    fn materials(glb: &Glb<'static>) -> Result<Vec<Material>, String> {
        let one = |m: &serde_json::Value| -> Option<Material> {
            let texture = index(&m["pbrMetallicRoughness"]["baseColorTexture"]["index"])?;
            let image = index(&glb.doc["textures"][texture]["source"])?;
            let png = glb.view(index(&glb.doc["images"][image]["bufferView"])?).ok()?;
            Some(Material { name: m["name"].as_str()?.to_owned(), png, double_sided: m["doubleSided"] == true })
        };
        list(&glb.doc["materials"]).iter().map(|m| one(m).ok_or_else(|| format!("материал {} без картинки", m["name"]))).collect()
    }

    fn clips(glb: &Glb<'static>, bone_of: impl Fn(usize) -> Option<usize>) -> Result<Vec<Clip>, String> {
        let raw = list(&glb.doc["animations"]);
        let names: Vec<&str> = raw.iter().filter_map(|a| a["name"].as_str()).collect();
        let lost: Vec<&str> = CowAnimation::ALL.iter().map(|a| a.name()).filter(|n| !names.contains(n)).collect();
        if !lost.is_empty() {
            return Err(format!("нет клипов: {}. В файле есть: {}", lost.join(", "), names.join(", ")));
        }
        let read = |a: CowAnimation| -> Result<Clip, String> {
            let of = names.iter().position(|n| *n == a.name()).map_or(&serde_json::Value::Null, |i| &raw[i]);
            let mut tracks: Vec<Tracks> = std::iter::repeat_with(Tracks::default).take(JOINTS).collect();
            let mut times: Option<Vec<f32>> = None;
            for c in glb.channels(of)? {
                let bone = bone_of(c.node).ok_or_else(|| format!("{}: дорожка двигает не кость", a.name()))?;
                if times.get_or_insert_with(|| c.times.clone()) != &c.times {
                    return Err(format!("{}: у дорожек разное время ключей", a.name()));
                }
                let (how, to) = (c.how, &mut tracks[bone]);
                let threes = || Track { how, values: c.values.as_chunks::<3>().0.iter().map(|v| three(v)).collect() };
                match c.path.as_str() {
                    "translation" => to.at = Some(threes()),
                    "scale" => to.size = Some(threes()),
                    _ => to.turn = Some(Track { how, values: c.values.as_chunks::<4>().0.iter().map(|v| four(v)).collect() }),
                }
            }
            let times = times.ok_or_else(|| format!("{}: клип пуст", a.name()))?;
            Ok(Clip { duration: times[times.len() - 1], times, tracks })
        };
        CowAnimation::ALL.into_iter().map(read).collect()
    }

    pub fn rest(&self) -> Pose {
        std::array::from_fn(|i| self.joints[i].rest)
    }

    /// Поза клипа в момент `t` от его начала, с; за краями — крайняя
    pub fn sample(&self, clip: &Clip, t: f32, out: &mut Pose) {
        let next = clip.times.partition_point(|&k| k <= t);
        let from = next.saturating_sub(1);
        let to = next.min(clip.times.len() - 1);
        let gap = clip.times[to] - clip.times[from];
        let k = if gap > 0.0 { ((t - clip.times[from]) / gap).clamp(0.0, 1.0) } else { 0.0 };
        let mix = |t: &Track<Vec3>| match t.how {
            Interpolation::Step => t.values[from],
            Interpolation::Linear => t.values[from].lerp(t.values[to], k),
        };
        for ((out, tracks), joint) in out.iter_mut().zip(&clip.tracks).zip(&self.joints) {
            *out = Local {
                at: tracks.at.as_ref().map_or(joint.rest.at, mix),
                turn: tracks.turn.as_ref().map_or(joint.rest.turn, |t| match t.how {
                    Interpolation::Step => t.values[from],
                    Interpolation::Linear => t.values[from].slerp(t.values[to], k).normalize(),
                }),
                size: tracks.size.as_ref().map_or(joint.rest.size, mix),
            };
        }
    }

    /// Кости в системе модели
    pub fn solve(&self, pose: &Pose, out: &mut Matrices) {
        for &i in &self.order {
            let above = self.joints[i].parent.map_or(self.base, |p| out[p]);
            out[i] = above * pose[i].matrix();
        }
    }

    /// Где вершины копыт в каждом кадре клипа
    fn hooves(&self, anim: CowAnimation) -> Vec<Vec<Vec3>> {
        let clip = &self.clips[anim as usize];
        let (mut pose, mut bones) = (self.rest(), [Affine3A::IDENTITY; JOINTS]);
        let mut skin = bones;
        let of_hoof = |v: &&Vertex| self.joints[usize::from(v.joints[0])].name.starts_with("Hoof");
        let points: Vec<&Vertex> = self.parts.iter().flat_map(|p| &p.vertices).filter(of_hoof).collect();
        let frame = |&t: &f32| {
            self.sample(clip, t, &mut pose);
            self.solve(&pose, &mut bones);
            self.skin(&bones, &mut skin);
            points.iter().map(|v| skinned(v, &skin).0).collect()
        };
        clip.times.iter().map(frame).collect()
    }

    /// С какой скоростью идти, чтобы копыта не скользили, единиц модели в секунду: так быстро уходит под коровой назад
    /// то, чем копыто стоит на земле
    pub fn pace(&self, anim: CowAnimation) -> f64 {
        let (steps, times) = (self.hooves(anim), &self.clips[anim as usize].times);
        let mut speeds = Vec::new();
        for (now, t) in steps.windows(2).zip(times.windows(2)) {
            for (a, b) in now[0].iter().zip(&now[1]).filter(|(a, b)| a.y < GROUND && b.y < GROUND) {
                speeds.push(f64::from(a.z - b.z) / f64::from(t[1] - t[0]));
            }
        }
        speeds.sort_by(f64::total_cmp);
        speeds.get(speeds.len() / 2).copied().unwrap_or(0.0)
    }

    /// Когда все копыта в воздухе: с какой и по какую секунду клипа
    pub fn air(&self, anim: CowAnimation) -> (f64, f64) {
        let (steps, times) = (self.hooves(anim), &self.clips[anim as usize].times);
        let up = |s: &Vec<Vec3>| s.iter().all(|p| p.y > GROUND);
        let (from, to) = (steps.iter().position(up).unwrap_or(0), steps.iter().rposition(up).unwrap_or(0));
        (f64::from(times[from]), f64::from(times[to]))
    }

    /// Из мест костей — матрицы для вершин
    pub fn skin(&self, bones: &Matrices, out: &mut Matrices) {
        for ((out, bone), joint) in out.iter_mut().zip(bones).zip(&self.joints) {
            *out = *bone * joint.inverse_bind;
        }
    }

    pub fn joint(&self, name: &str) -> Option<usize> {
        self.joints.iter().position(|j| j.name == name)
    }
}

/// Вершина и нормаль после скелета. Видеокарта считает то же самое (`shaders/puppet.wgsl`)
pub fn skinned(v: &Vertex, skin: &Matrices) -> (Vec3, Vec3) {
    let (mut at, mut turn) = (Vec3A::ZERO, Mat3A::ZERO);
    for (&j, &w) in v.joints.iter().zip(&v.weights) {
        let m = &skin[usize::from(j)];
        at += m.transform_point3a(Vec3A::from(v.at)) * w;
        turn += m.matrix3 * w;
    }
    // Нормаль при разном размере по осям: обратная транспонированная, с точностью до длины — векторные произведения
    let Mat3A { x_axis: x, y_axis: y, z_axis: z } = turn;
    let n = Vec3::from(v.normal);
    let normal = y.cross(z) * n.x + z.cross(x) * n.y + x.cross(y) * n.z;
    (at.into(), Vec3::from(normal).normalize_or_zero())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cow_numbers_come_from_the_file() {
        let (walk, run, air) = (COW.pace(CowAnimation::Walk), COW.pace(CowAnimation::Run), COW.air(CowAnimation::Jump));
        println!("шаг {walk:.3}, бег {run:.3}, в воздухе {air:?}");
        assert!((0.4..0.9).contains(&walk) && (2.0..4.0).contains(&run) && walk * 3.0 < run);
        assert!(air.0 > 0.0 && air.1 > air.0 && air.1 < CowAnimation::Jump.duration());
    }

    #[test]
    fn a_broken_cow_file_is_a_clear_error() {
        let whole = include_bytes!("../../../data/Cow.glb");
        let load = |raw: Vec<u8>| Model::load(raw.leak()).err().unwrap_or_default();
        assert!(load(whole[..5000].to_vec()).contains("обрезан"));
        assert!(load(b"not a model at all".to_vec()).contains("не GLB"));
        // Переименованный клип: игра называет, какого не хватает
        let at = whole
            .windows(12)
            .position(|w| w == br#""TailSwish"}"#.as_slice())
            .or_else(|| whole.windows(11).position(|w| w == br#""TailSwish""#.as_slice()));
        let mut raw = whole.to_vec();
        raw[at.unwrap() + 1] = b'X';
        let said = load(raw);
        assert!(said.contains("нет клипов: TailSwish") && said.contains("XailSwish"), "{said}");
    }
}
