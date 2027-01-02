//! Сборка чанка сверяется с прежней игрой: вершины, свет, порядок граней, проходы секций.
//! Эталоны снимает golden/mesh.mjs; положение и рисунок — до 10⁻⁵, остальное — точно.

use std::collections::HashMap;
use std::io::Read;
use std::path::PathBuf;

use dreamland_core::blocks::{DIAMOND_ORE, GRAVEL, ICE, Id, SNOW, STONE, WATER, is_free, tables, tile};
use dreamland_core::config::{CHUNK, CHUNK_VOLUME, HEIGHT};
use dreamland_core::math::Mulberry32;
use dreamland_core::mesh::light::Around;
use dreamland_core::mesh::pack::{FINE, PAGE, Packed, blend, cube, free};
use dreamland_core::mesh::view::SECTIONS;
use dreamland_core::mesh::{Built, CubeFace, FACES, Mesher, Near, Quad, Sink, ao_light, cube_corner, order};
use dreamland_core::world::{Blocks, Chunk, Features, Generator, block_index};
use serde_json::Value;
use sha2::{Digest, Sha256};

/// Последние миры прежней игры: с ними сверяем
const OLD_GAME: Features = Features { version: 3, land: 2, ..Features::NEW };

/// Записывает всё подряд, как прежний сборщик: сплошное, с вырезом, вода
#[derive(Default)]
struct Record {
    faces: [Vec<Face>; 3],
    rows: [Vec<u32>; 3],
    /// Место каждой свободной грани среди граней с вырезом
    details: Vec<u32>,
}
enum Face {
    Cube(CubeFace),
    Free(Quad),
}
impl Sink for Record {
    fn section(&mut self, s: usize) {
        for (rows, faces) in self.rows.iter_mut().zip(&self.faces) {
            assert_eq!(rows.len(), s);
            rows.push(faces.len() as u32 * 6);
        }
    }
    fn solid(&mut self, q: &CubeFace) {
        self.faces[0].push(Face::Cube(*q));
    }
    fn cutout(&mut self, q: &CubeFace) {
        self.faces[1].push(Face::Cube(*q));
    }
    fn detail(&mut self, q: &Quad) {
        self.details.push(self.faces[1].len() as u32);
        self.faces[1].push(Face::Free(*q));
    }
    fn water(&mut self, q: &Quad) {
        self.faces[2].push(Face::Free(*q));
    }
}

#[derive(Clone, Copy, Debug)]
struct Vertex {
    pos: [f32; 3],
    uv: [f32; 2],
    aux: [f32; 2],
    gray: f32,
    sky: f32,
    block: u8,
    wet: u8,
}
impl Vertex {
    fn same(&self, o: &Self) -> bool {
        let near = |a: &[f32], b: &[f32]| a.iter().zip(b).all(|(a, b)| (a - b).abs() <= 1e-5);
        near(&self.pos, &o.pos)
            && near(&self.uv, &o.uv)
            && near(&self.aux, &o.aux)
            && (self.gray, self.sky, self.block, self.wet) == (o.gray, o.sky, o.block, o.wet)
    }
}

/// Место на атласе прежней игры: 8 × 32 плитки
fn atlas(tile: u16, [u, v]: [f32; 2]) -> [f32; 2] {
    let (col, row) = (f64::from(tile % 8), f64::from(tile / 8));
    [((col + f64::from(u)) / 8.0) as f32, (1.0 - (row + 1.0 - f64::from(v)) / 32.0) as f32]
}

impl Face {
    fn vertices(&self) -> [Vertex; 4] {
        std::array::from_fn(|k| match self {
            Self::Cube(q) => {
                let (pos, uv) = cube_corner(q, k);
                let low = 1 - FACES[q.side as usize].corners[k].at[1];
                Vertex {
                    pos,
                    uv: atlas(q.tile, uv),
                    aux: [f32::from(q.sway >> k & 1), 0.0],
                    gray: (FACES[q.side as usize].shade * ao_light(q.ao[k])) as f32,
                    sky: (f64::from(q.sky[k]) / 168.0) as f32,
                    block: q.block[k],
                    wet: if q.wet == 0 { 0 } else { q.wet + 16 * low },
                }
            }
            Self::Free(q) => Vertex {
                pos: q.pos[k],
                uv: atlas(q.tile, q.uv[k]),
                aux: q.aux[k],
                gray: q.color(k) as f32,
                sky: (f64::from(q.sky[k]) / 168.0) as f32,
                block: q.block[k],
                wet: 0,
            },
        })
    }
    fn triangles(&self) -> [[Vertex; 3]; 2] {
        let split = match self {
            Self::Cube(q) => q.split,
            Self::Free(q) => q.split,
        };
        let v = self.vertices();
        let [a, b, c, d] = order(split).map(|k| v[k]);
        [[a, b, c], [c, b, d]]
    }
}

/// Распаковывает каждую грань так же, как шейдер, и сверяет с тем, что выдал сборщик
#[derive(Default)]
struct Unpack {
    packed: Packed,
    counts: [usize; 4],
    /// Сколько граней было к началу каждой секции
    begun: Vec<[usize; 4]>,
}
impl Unpack {
    fn byte(w: u32, k: usize) -> u8 {
        w.to_le_bytes()[k]
    }
    fn cube(q: &CubeFace) {
        let w = cube(q);
        let bits = |from: u32, n: u32| w[0] >> from & ((1 << n) - 1);
        assert_eq!([bits(0, 4), bits(8, 7), bits(4, 4)], q.cell.map(u32::from));
        assert_eq!((bits(15, 3), bits(18, 10), bits(28, 2)), (u32::from(q.side), u32::from(q.tile), u32::from(q.turns)));
        assert_eq!((bits(30, 2), w[3] >> 8 & 255, w[3] >> 16), (u32::from(q.split), u32::from(q.wet), u32::from(q.sway)));
        for k in 0..4 {
            assert_eq!((Self::byte(w[1], k), Self::byte(w[2], k)), (q.sky[k], q.block[k]));
            assert_eq!((w[3] >> (k * 2) & 3) as u8, q.ao[k]);
        }
    }
    fn free(q: &Quad, water: bool) {
        let w = free(q, water);
        assert_eq!((w[9] & 1023, w[9] >> 10 & 7), (u32::from(q.tile), u32::from(q.side)));
        for (k, c) in order(q.split).into_iter().enumerate() {
            for a in 0..3 {
                let n = [w[k], w[4 + k / 2] >> (k % 2 * 16), w[k] >> 16][a] & 65535;
                let at = n as f32 / FINE[a] - 1.0;
                assert!((at - q.pos[c][a]).abs() <= 0.51 / FINE[a], "место {at} вместо {}", q.pos[c][a]);
            }
            assert_eq!((Self::byte(w[6], k), Self::byte(w[7], k)), (q.sky[c], q.block[c]));
            assert_eq!((w[9] >> (13 + k * 2) & 3) as u8, q.ao[c]);
            let (first, flame) = (f32::from(Self::byte(w[8], k)) / 255.0, w[9] >> 21 & 1 == 1);
            let (uv, aux) = if water {
                let uv = FACES[q.side as usize].corners[k].uv.map(|t| if t == 1 { 0.99 } else { 0.01 });
                (uv, [first, f32::from(Self::byte(w[10], k)) / 255.0])
            } else {
                let side = |i: usize| (w[10 + i] >> ((w[9] >> (22 + i * 4 + k) & 1) * 16) & 65535) as f32 / 65535.0;
                ([side(0), side(1)], if flame { [0.0, first] } else { [first, 0.0] })
            };
            for i in 0..2 {
                assert!((uv[i] - q.uv[c][i]).abs() < 2e-5, "рисунок {uv:?} вместо {:?}", q.uv[c]);
                assert!((aux[i] - q.aux[c][i]).abs() < 0.002, "добавка {aux:?} вместо {:?}", q.aux[c]);
            }
        }
    }
}
impl Sink for Unpack {
    fn section(&mut self, s: usize) {
        self.packed.section(s);
        self.begun.push(self.counts);
    }
    fn solid(&mut self, q: &CubeFace) {
        Self::cube(q);
        self.counts[0] += 1;
        self.packed.solid(q);
    }
    fn blend(&mut self, q: &CubeFace, near: &Near) {
        let (plain, [face, around]) = (cube(q), blend(q, near));
        assert_eq!((face[0] & 0x4003_ffff, &face[1..]), (plain[0] & 0x4003_ffff, &plain[1..]));
        assert_eq!((face[0] >> 18 & 1023, face[0] >> 28 & 3, face[0] >> 31), (u32::from(near.own), 0, 1));
        assert_eq!(around[0], u32::MAX, "место с плитками вокруг ничего не рисует");
        assert_eq!(std::array::from_fn(|k| (around[1 + k / 3] >> (k % 3 * 10) & 1023) as u16), near.tiles);
        self.counts[0] += if self.counts[0] % PAGE == PAGE - 1 { 3 } else { 2 };
        self.packed.blend(q, near);
        let quads = &self.packed.solid.quads;
        assert_eq!(quads[quads.len() - 2..], [face, around]);
        assert_ne!(quads.len() % PAGE, 1, "грань и плитки вокруг неё — на разных страницах");
    }
    fn cutout(&mut self, q: &CubeFace) {
        Self::cube(q);
        self.counts[1] += 1;
        self.packed.cutout(q);
    }
    fn detail(&mut self, q: &Quad) {
        Self::free(q, false);
        self.counts[2] += 1;
        self.packed.detail(q);
    }
    fn water(&mut self, q: &Quad) {
        Self::free(q, true);
        self.counts[3] += 1;
        self.packed.water(q);
    }
}

struct Reader(Vec<u8>, usize);
impl Reader {
    fn open(name: &str) -> Self {
        let mut data = Vec::new();
        flate2::read::GzDecoder::new(std::fs::File::open(golden(&format!("{name}.bin.gz"))).unwrap())
            .read_to_end(&mut data)
            .unwrap();
        Self(data, 0)
    }
    fn bytes(&mut self, n: usize) -> &[u8] {
        self.1 += n;
        &self.0[self.1 - n..self.1]
    }
    fn u32s(&mut self, n: usize) -> Vec<u32> {
        self.bytes(n * 4).as_chunks().0.iter().map(|&b| u32::from_le_bytes(b)).collect()
    }
    fn f32s(&mut self, n: usize) -> Vec<f32> {
        self.u32s(n).into_iter().map(f32::from_bits).collect()
    }
}

fn golden(file: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../golden/mesh").join(file)
}

/// Девять чанков случая: настоящие — из генератора, искусственные — случайная смесь по тем же числам, что в mesh.mjs
/// Лёд в прежней игре был непрозрачным: в сверке с ней вместо него снег
fn no_ice(mut c: Chunk) -> Chunk {
    c.data.iter_mut().filter(|b| **b == ICE).for_each(|b| *b = SNOW);
    c
}

fn chunks(case: &Value) -> ([Chunk; 9], [i32; 2]) {
    let at = [0, 1].map(|i| case["at"][i].as_i64().unwrap() as i32);
    if let Some(w) = case["world"].as_array() {
        let features = Features {
            flora: w[1].as_bool().unwrap(),
            version: w[2].as_u64().unwrap() as u8,
            trees: w[3].as_bool().unwrap(),
            land: w[4].as_u64().unwrap() as u8,
        };
        let g = Generator::new(w[0].as_i64().unwrap() as i32, features);
        return (std::array::from_fn(|n| no_ice(g.generate_chunk(at[0] + n as i32 % 3 - 1, at[1] + n as i32 / 3 - 1))), at);
    }
    let mix = &case["mix"];
    let t = tables();
    let number = |key: &str| mix[key].as_f64().unwrap();
    let list: Vec<Id> = match mix["blocks"].as_array().unwrap() {
        names if names[0] == "*" => (1..DIAMOND_ORE).filter(|&id| !is_free(id)).collect(),
        names => names.iter().map(|n| t.id(n.as_str().unwrap()).unwrap()).collect(),
    };
    let mut rnd = Mulberry32::new(number("seed") as u32);
    let (ground, height, density) = (number("ground") as usize, number("height") as usize, number("density"));
    let chunks = std::array::from_fn(|_| {
        let mut data: Box<Blocks> = Box::new([0; CHUNK_VOLUME]);
        let mut max_y = 0;
        for y in 0..ground + height {
            for z in 0..CHUNK {
                for x in 0..CHUNK {
                    if y >= ground && rnd.next() >= density {
                        continue;
                    }
                    data[block_index(x as i32, y as i32, z as i32)] = list[(rnd.next() * list.len() as f64) as usize];
                    max_y = y as i32;
                }
            }
        }
        no_ice(Chunk { data, max_y, dim: Vec::new() })
    });
    (chunks, at)
}

fn check(name: &str) {
    let cases: Value = serde_json::from_slice(&std::fs::read(golden("cases.json")).unwrap()).unwrap();
    let (chunks, [cx, cz]) = chunks(&cases[name]);
    let around: Around = std::array::from_fn(|n| Some(&chunks[n]));
    let mut mesher = Mesher::default();
    // Рабочая память сборщика не должна помнить прошлый чанк
    mesher.build(&std::array::from_fn(|_| Some(&chunks[0])), 5, 5, &mut Record::default());
    let mut got = Record::default();
    let built = mesher.build(&around, cx, cz, &mut got);

    let mut unpack = Unpack::default();
    mesher.build(&around, cx, cz, &mut unpack);
    unpack.packed.finish();
    let p = &unpack.packed;
    for (kind, (len, rows)) in [
        (p.solid.quads.len(), p.solid.rows),
        (p.cutout.quads.len(), p.cutout.rows),
        (p.detail.quads.len(), p.detail.rows),
        (p.water.quads.len(), p.water.rows),
    ]
    .into_iter()
    .enumerate()
    {
        assert_eq!(len, unpack.counts[kind].next_multiple_of(PAGE));
        for (s, &row) in rows.iter().enumerate() {
            assert_eq!(
                row as usize,
                unpack.begun.get(s).unwrap_or(&unpack.counts)[kind],
                "{name}, вид {kind}: начало секции {s}"
            );
        }
    }

    let mut want = Reader::open(name);
    for (kind, faces) in ["сплошные", "с вырезом", "вода"].into_iter().zip(&got.faces) {
        let head = want.u32s(2);
        let (n, count) = (head[0] as usize, head[1] as usize / 6);
        assert_eq!(faces.len(), count, "{name}, {kind}: число граней");
        if n == 0 {
            continue;
        }
        let (pos, uv, gray, aux, sky) = (want.f32s(n * 3), want.f32s(n * 2), want.f32s(n), want.f32s(n * 2), want.f32s(n));
        let (index, rows) = (want.u32s(count * 6), want.u32s(SECTIONS + 1));
        let (wet, block) = (want.bytes(n).to_vec(), want.bytes(n).to_vec());
        let vertex = |i: u32| {
            let i = i as usize;
            Vertex {
                pos: [pos[i * 3], pos[i * 3 + 1], pos[i * 3 + 2]],
                uv: [uv[i * 2], uv[i * 2 + 1]],
                aux: [aux[i * 2], aux[i * 2 + 1]],
                gray: gray[i],
                sky: sky[i],
                block: block[i],
                wet: wet[i],
            }
        };
        for (q, face) in faces.iter().enumerate() {
            for (t, mine) in face.triangles().iter().enumerate() {
                let theirs: [Vertex; 3] = std::array::from_fn(|v| vertex(index[q * 6 + t * 3 + v]));
                let same = (0..3).any(|turn| (0..3).all(|v| mine[(v + turn) % 3].same(&theirs[v])));
                assert!(same, "{name}, {kind}, грань {q}, треугольник {t}:\nRust {mine:#?}\nJS {theirs:#?}");
            }
        }
        let group = &got.rows[["сплошные", "с вырезом", "вода"].iter().position(|&k| k == kind).unwrap()];
        for (s, &row) in rows.iter().enumerate() {
            assert_eq!(group.get(s).copied().unwrap_or(count as u32 * 6), row, "{name}, {kind}: начало секции {s}");
        }
    }
    let links = want.bytes(SECTIONS * 6).to_vec();
    assert_eq!(built.links.to_vec(), links, "{name}: проходы секций");
    let head = want.u32s(2);
    assert_eq!(built.lit_low, head[0] as usize, "{name}: нижняя освещённая секция");
    let moving = want.u32s(head[1] as usize);
    let mine: Vec<u32> = built
        .moving
        .iter()
        .flat_map(|m| {
            let (first, last) = (got.details[m.quads.start as usize], got.details[m.quads.end as usize - 1]);
            let [x, y, z] = m.cell.map(u32::from);
            [x, y, z, u32::from(m.id), u32::from(m.motion), first * 4, last * 4 + 4]
        })
        .collect();
    assert_eq!(mine, moving, "{name}: подвижные части");
    assert_eq!(built.sky[..], *want.bytes(CHUNK_VOLUME), "{name}: свет неба");
    let burning = want.u32s(1)[0] == 1;
    assert_eq!(built.block.is_some(), burning, "{name}: есть ли свет блоков");
    if let Some(block) = &built.block {
        assert_eq!(block[..], *want.bytes(CHUNK_VOLUME), "{name}: свет блоков");
    }
    assert_eq!(want.1, want.0.len(), "{name}: эталон прочитан до конца");
}

macro_rules! cases {
    ($($name:ident)*) => {
        $(#[test] fn $name() { check(stringify!($name)); })*
        /// Ни один снятый случай не забыт
        #[test]
        fn all_cases_are_here() {
            let cases: Value = serde_json::from_slice(&std::fs::read(golden("cases.json")).unwrap()).unwrap();
            let mut names: Vec<_> = cases.as_object().unwrap().keys().map(String::as_str).collect();
            let mut here = vec![$(stringify!($name)),*];
            names.sort_unstable();
            here.sort_unstable();
            assert_eq!(names, here);
        }
    };
}
cases! {
    oak spruce birch acacia willow snow ice swamp lily sea spring beach red_sand cactus mine rails lava magma old1 old3 old5
    every_sparse every_dense edges water_mix lava_mix leaves litter
}

#[test]
fn snow_layers_have_distinct_heights() {
    use dreamland_core::blocks::land::{FIRST_LAYER, LAYERS};
    let mut data: Box<Blocks> = Box::new([0; CHUNK_VOLUME]);
    for n in 0..LAYERS {
        data[block_index(5 + i32::from(n), 1, 6)] = STONE;
        data[block_index(5 + i32::from(n), 2, 6)] = FIRST_LAYER + n;
    }
    let chunk = Chunk { data, max_y: 2, dim: Vec::new() };
    let mut got = Record::default();
    Mesher::default().build(&[Some(&chunk); 9], 0, 0, &mut got);
    let mut tops = Vec::new();
    for face in &got.faces[1] {
        if let Face::Free(q) = face
            && q.tile == tile::SNOW
            && q.side == 3
        {
            tops.push(q.pos[0][1]);
        }
    }
    tops.sort_by(f32::total_cmp);
    assert_eq!(tops, [2.125, 2.25, 2.375, 2.5]);
}

/// Сквозь лёд видно: он в полупрозрачном слое, вода под ним своей поверхности не рисует, дно видно, свет проходит
#[test]
fn ice_is_clear() {
    let lake = |roof: Id| -> ([Chunk; 9], Record, Built) {
        let chunks = std::array::from_fn(|_| {
            let mut data: Box<Blocks> = Box::new([0; CHUNK_VOLUME]);
            for z in 0..16 {
                for x in 0..16 {
                    let column = [STONE, GRAVEL, WATER, WATER, WATER, roof];
                    column.iter().enumerate().for_each(|(y, &id)| data[block_index(x, y as i32, z)] = id);
                }
            }
            Chunk { data, max_y: 5, dim: Vec::new() }
        });
        let mut got = Record::default();
        let built = Mesher::default().build(&std::array::from_fn(|n| Some(&chunks[n])), 0, 0, &mut got);
        (chunks, got, built)
    };
    let (_, got, built) = lake(ICE);
    let liquid: Vec<&Quad> = got.faces[2].iter().map(|f| if let Face::Free(q) = f { q } else { panic!("куб") }).collect();
    assert!(liquid.iter().all(|q| q.tile == tile::ICE), "у воды подо льдом нет своей поверхности");
    let side = |s: u8| liquid.iter().filter(|q| q.side == s).count();
    assert_eq!((side(3), side(2), liquid.len()), (256, 256, 512), "верх и низ, между льдинами граней нет");
    let top = liquid.iter().find(|q| q.side == 3).unwrap();
    assert!(top.aux.iter().all(|a| a[0] == 0.375), "три блока воды из восьми: {:?}", top.aux);
    assert_eq!(got.faces[0].len(), 256, "дно видно");
    let sky = |built: &Built, y: i32| built.sky[block_index(8, y, 8)];
    assert_eq!([5, 4, 3, 2].map(|y| sky(&built, y)), [13, 12, 11, 10]);
    let (_, got, built) = lake(SNOW);
    assert!(got.faces[2].is_empty() && sky(&built, 4) == 0, "снег закрывает");
}

/// Видимые грани кубов: плитка и к чему она переходит
#[derive(Default)]
struct Meet(HashMap<([i32; 3], u8), (u16, Option<Near>)>);
impl Sink for Meet {
    fn section(&mut self, _: usize) {}
    fn solid(&mut self, q: &CubeFace) {
        self.0.insert((q.cell.map(i32::from), q.side), (q.tile, None));
    }
    fn blend(&mut self, q: &CubeFace, near: &Near) {
        self.0.insert((q.cell.map(i32::from), q.side), (near.own, Some(*near)));
    }
    fn cutout(&mut self, _: &CubeFace) {}
    fn detail(&mut self, _: &Quad) {}
    fn water(&mut self, _: &Quad) {}
}

/// Плавный переход: соседние грани называют друг друга одинаково — иначе посередине стыка была бы ступенька.
/// Сделанное руками остаётся с ровным краем
#[test]
fn neighbours_fade_into_each_other() {
    const BACK: [usize; 8] = [1, 0, 3, 2, 7, 6, 5, 4];
    let cases: Value = serde_json::from_slice(&std::fs::read(golden("cases.json")).unwrap()).unwrap();
    let mut joints = 0;
    for name in ["oak", "snow", "swamp", "beach", "red_sand", "mine", "every_dense", "every_sparse"] {
        let (chunks, [cx, cz]) = chunks(&cases[name]);
        let mut meet = Meet::default();
        Mesher::default().build(&std::array::from_fn(|n| Some(&chunks[n])), cx, cz, &mut meet);
        for (&(cell, side), (own, near)) in &meet.0 {
            let Some(near) = near else { continue };
            // Куда на рисунке право и верх
            let at = |uv: [u8; 2]| FACES[side as usize].corners.iter().find(|c| c.uv == uv).unwrap().at.map(i32::from);
            let (zero, right, up) = (at([0, 0]), at([1, 0]), at([0, 1]));
            let go = |u: i32, v: i32| std::array::from_fn(|a| cell[a] + (right[a] - zero[a]) * u + (up[a] - zero[a]) * v);
            let around: [[i32; 3]; 8] = [go(-1, 0), go(1, 0), go(0, 1), go(0, -1), go(-1, 1), go(1, 1), go(-1, -1), go(1, -1)];
            assert!(near.tiles.iter().any(|&t| t != Near::ALONE && t != *own), "{name}: переходить не к чему");
            for (k, (tile, to)) in near.tiles.into_iter().zip(around).enumerate() {
                if !(0..16).contains(&to[0]) || !(0..16).contains(&to[2]) || !(0..HEIGHT as i32).contains(&to[1]) {
                    continue;
                }
                let their = meet.0.get(&(to, side));
                if tile == Near::ALONE {
                    assert!(their.is_none_or(|t| t.1.is_none()), "{name}: {cell:?} не видит соседа {to:?}, сторона {side}");
                    continue;
                }
                let block = &tables().blocks[chunks[4].data[block_index(to[0], to[1], to[2])] as usize];
                assert!(!["planks", "cobblestone", "bricks", "log", "glass"].contains(&&*block.name), "{}", block.name);
                let (theirs, back) = their.unwrap_or_else(|| panic!("{name}: у {to:?} нет стороны {side}"));
                // Боковой рисунок травы свисает сверху: к нижнему соседу она подходит землёй
                let (above, below) = (side / 2 != 1 && matches!(k, 2 | 4 | 5), side / 2 != 1 && matches!(k, 3 | 6 | 7));
                assert!(above || *theirs == tile, "{name}: {cell:?} видит у {to:?} плитку {tile}, а там {theirs}");
                if theirs != own && !above && !below {
                    assert_eq!(back.unwrap().tiles[BACK[k]], *own, "{name}: {to:?} видит {cell:?} иначе, сторона {side}");
                    joints += 1;
                }
            }
        }
    }
    assert!(joints > 1500, "переходов всего {joints}");
}

/// 225 чанков нового мира с зерном 20: уровни света и число граней (раздел 7.2 задания)
#[test]
fn light_print() {
    const R: i32 = 7;
    const SIDE: i32 = R * 2 + 3;
    let g = Generator::new(20, OLD_GAME);
    let world: Vec<Chunk> = (0..SIDE * SIDE).map(|n| no_ice(g.generate_chunk(n % SIDE - R - 1, n / SIDE - R - 1))).collect();
    let (mut sky, mut fire, mut burning, mut quads) = (Sha256::new(), Sha256::new(), 0, [0; 3]);
    let mut mesher = Mesher::default();
    for cx in -R..=R {
        for cz in -R..=R {
            let around: Around =
                std::array::from_fn(|n| Some(&world[((cz + R + n as i32 / 3) * SIDE + cx + R + n as i32 % 3) as usize]));
            let mut got = Record::default();
            let Built { sky: levels, block, .. } = mesher.build(&around, cx, cz, &mut got);
            sky.update(&levels[..]);
            if let Some(block) = block {
                fire.update(&block[..]);
                burning += 1;
            }
            for (sum, faces) in quads.iter_mut().zip(&got.faces) {
                *sum += faces.len();
            }
        }
    }
    let hex = |sum: Sha256| sum.finalize().iter().take(6).map(|v| format!("{v:02x}")).collect::<String>();
    assert_eq!((hex(sky).as_str(), hex(fire).as_str(), burning), ("3e3d595104d9", "0acddabb2876", 112));
    assert_eq!(quads, [380_779, 407_168, 3_045], "граней: сплошных, с вырезом, воды");
    assert_eq!(HEIGHT, 124);
}
