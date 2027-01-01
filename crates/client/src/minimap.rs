//! Мини-карта: вид сверху, один блок — одна точка. Чанк один раз снимается плиткой 16 × 16: цвет верхнего блока и его
//! высота; тени рельефа считаются по соседям с севера и запада. Плитки остаются и после выгрузки чанка: где был — видно.

use std::sync::LazyLock;
use std::time::Instant;

use dreamland_art::TILE_PX;
use dreamland_art::tile_pixels;
use dreamland_core::blocks::shapes::Blocks;
use dreamland_core::blocks::{AIR, Id, WATER, is_water, tables};
use dreamland_core::config::SEA_LEVEL;
use dreamland_core::world::generator::Chunk;
use indexmap::IndexMap;

use crate::world::World;

/// Блоков от середины до края карты
pub const ZOOMS: [i32; 3] = [36, 60, 96];
const MAX_TILES: usize = 4096;
/// Между обновлениями, с: карта сдвигается и между ними
const FRAME: f64 = 1.0 / 30.0;
/// Мс на съёмку чанков за раз
const SURVEY_MS: f64 = 1.2;
/// Между пересчётами пещеры, с
const CAVE_EVERY: f64 = 0.4;
const SIDE: usize = 16;

type At = (i32, i32);
type Rgb = [f64; 3];

/// Число в байт так, как это делает Uint8ClampedArray
fn byte(v: f64) -> u8 {
    v.clamp(0.0, 255.0).round_ties_even() as u8
}

/// Средний цвет верхней плитки каждого блока; зелень приглушена, иначе луг сплошным пятном режет глаз
static COLORS: LazyLock<Vec<Rgb>> = LazyLock::new(|| {
    let list = (0..tables().tile_of.len()).map(|id| color_of(id as Id)).collect();
    #[cfg(test)]
    let list = tests::old_colors(list);
    list
});

fn color_of(id: Id) -> Rgb {
    if id == AIR {
        return [0.0; 3];
    }
    let pixels = tile_pixels(tables().tile_of[id as usize][0] as usize);
    let (mut sum, mut n) = ([0.0; 3], 0.0);
    for px in pixels.as_chunks::<4>().0 {
        if px[3] < 128 && !is_water(id) {
            continue;
        }
        for (s, v) in sum.iter_mut().zip(px) {
            *s += f64::from(*v);
        }
        n += 1.0;
    }
    let n: f64 = if n == 0.0 { 1.0 } else { n };
    let [r, g, b] = sum;
    let grey = (r + g + b) / 3.0 / n;
    let green = g > r && g > b;
    let k = if green { 0.86 } else { 1.12 };
    sum.map(|v| ((grey + (v / n - grey) * k) * if green { 0.95 } else { 1.0 }).clamp(0.0, 255.0))
}

pub fn block_color(id: Id) -> Rgb {
    COLORS[id as usize]
}

/// Видно ли блок сверху: трава, цветы, факелы и посевы пропускаем — под ними земля
fn shows(id: Id) -> bool {
    id != AIR && (tables().solid[id as usize] == 1 || is_water(id))
}

fn grain(x: i32, z: i32) -> f64 {
    let h = (i64::from(x) * 374_761_393 + i64::from(z) * 668_265_263) as i32;
    let h = h.wrapping_mul(1_274_126_177) as u32;
    f64::from((h ^ (h >> 13)) % 1000) / 1000.0 - 0.5
}

/// Плитка карты: цвета без теней и высоты
#[derive(Clone, Debug, PartialEq)]
pub struct Tile {
    pub rgb: [u8; SIDE * SIDE * 3],
    pub h: [u8; SIDE * SIDE],
}

pub fn survey((cx, cz): At, chunk: &Chunk) -> Tile {
    let mut out = Tile { rgb: [0; SIDE * SIDE * 3], h: [0; SIDE * SIDE] };
    let at = |y: i32, i: usize| chunk.data[(y as usize) << 8 | i] as Id;
    let t = tables();
    for i in 0..SIDE * SIDE {
        let mut y = chunk.max_y;
        while y > 0 && !shows(at(y, i)) {
            y -= 1;
        }
        let id = at(y, i);
        let mut c = block_color(id);
        let rough = if t.leaf_kind[id as usize] != 0 {
            0.2
        } else if t.tuft[id as usize] != 0 {
            0.07
        } else {
            0.05
        };
        let mut k = 1.0 + grain(cx * 16 + (i & 15) as i32, cz * 16 + (i >> 4) as i32) * rough;
        if is_water(id) {
            // Сквозь мелкую воду просвечивает дно, глубокая темнее
            let mut bed = y;
            while bed > 0 && is_water(at(bed, i)) {
                bed -= 1;
            }
            let depth = f64::from(y - bed);
            let clear = (0.5 - depth * 0.11).clamp(0.0, 1.0);
            let (under, water) = (block_color(at(bed, i)), block_color(WATER));
            c = [0, 1, 2].map(|j| water[j] * (1.0 - clear) + under[j] * clear);
            k = (1.08 - depth * 0.045).clamp(0.62, 1.1);
        }
        out.h[i] = y as u8;
        for j in 0..3 {
            out.rgb[i * 3 + j] = byte(c[j] * k);
        }
    }
    out
}

/// Тень рельефа: склон к северо-западу светлее, от него темнее; выше — светлее
pub fn shade(h: u8, north: u8, west: u8) -> f64 {
    let [h, north, west] = [h, north, west].map(f64::from);
    let slope = ((h * 2.0 - north - west) * 0.085).clamp(-0.3, 0.26);
    1.0 + slope + ((h - f64::from(SEA_LEVEL)) * 0.006).clamp(-0.08, 0.14)
}

#[derive(Debug)]
struct Kept {
    tile: Tile,
    /// С какого чанка снята; None — чанк выгружен
    from: Option<(usize, u32)>,
}

/// Все увиденные плитки
#[derive(Debug, Default)]
pub struct Store {
    tiles: IndexMap<At, Kept>,
    pub revision: u32,
}

impl Store {
    pub fn get(&self, at: At) -> Option<&Tile> {
        self.tiles.get(&at).map(|k| &k.tile)
    }

    /// Снять чанк, если его ещё нет на карте или он изменился; `true` — карта поменялась
    pub fn update(&mut self, at: At, chunk: &Chunk, version: (usize, u32)) -> bool {
        let old = self.tiles.get(&at);
        if old.is_some_and(|k| k.from == Some(version)) {
            return false;
        }
        let tile = survey(at, chunk);
        // Версия растёт и от правок у соседа: если вид сверху тот же, перерисовывать нечего
        let same = old.is_some_and(|k| k.tile == tile);
        self.tiles.shift_remove(&at); // в конец очереди: вытесняются давно не виденные
        self.tiles.insert(at, Kept { tile, from: Some(version) });
        if self.tiles.len() > MAX_TILES {
            self.tiles.shift_remove_index(0);
        }
        self.revision += u32::from(!same);
        !same
    }

    /// Чанк мира выгружен: рисунок остаётся, но вернётся чанк — сверим заново
    pub fn release(&mut self, loaded: impl Fn(At) -> bool) {
        for (&at, k) in &mut self.tiles {
            if k.from.is_some() && !loaded(at) {
                k.from = None;
            }
        }
    }

    /// Квадрат `size` × `size` точек с левым верхним углом (x0, z0) → RGBA; неизвестное прозрачно
    pub fn compose(&self, x0: i32, z0: i32, size: i32) -> Vec<u8> {
        let mut out = vec![0; (size * size * 4) as usize];
        for cz in z0.div_euclid(16)..=(z0 + size - 1).div_euclid(16) {
            for cx in x0.div_euclid(16)..=(x0 + size - 1).div_euclid(16) {
                let Some(t) = self.get((cx, cz)) else { continue };
                let (north, west) = (self.get((cx, cz - 1)), self.get((cx - 1, cz)));
                for lz in (z0 - cz * 16).max(0)..(z0 + size - cz * 16).min(16) {
                    for lx in (x0 - cx * 16).max(0)..(x0 + size - cx * 16).min(16) {
                        let i = (lz * 16 + lx) as usize;
                        let h = t.h[i];
                        let n = if lz > 0 { t.h[i - 16] } else { north.map_or(h, |t| t.h[240 + lx as usize]) };
                        let w = if lx > 0 { t.h[i - 1] } else { west.map_or(h, |t| t.h[i + 15]) };
                        let k = shade(h, n, w);
                        let o = (((cz * 16 + lz - z0) * size + cx * 16 + lx - x0) * 4) as usize;
                        for j in 0..3 {
                            out[o + j] = byte(f64::from(t.rgb[i * 3 + j]) * k);
                        }
                        out[o + 3] = 255;
                    }
                }
            }
        }
        out
    }
}

/// Пещера: проходы, до которых от игрока можно дойти (чужие пустоты за камнем не показываем). `get` отвечает блоком, None
/// — не загружен. Ответ — RGBA, игрок в середине
pub fn compose_cave(get: impl Fn(i32, i32, i32) -> Option<Id>, [px, py, pz]: [i32; 3], size: i32) -> Vec<u8> {
    const NEW: i32 = -1;
    /// Стена у прохода
    const WALL: i32 = -2;
    let mut out = vec![0; (size * size * 4) as usize];
    let half = size / 2;
    let (x0, z0) = (px - half, pz - half);
    let mut floors = vec![NEW; (size * size) as usize];
    let open = |x: i32, y: i32, z: i32| get(x, y, z).is_some_and(|b| tables().solid[b as usize] == 0);
    // Пол под клеткой: шаг вверх на 1 или вниз до 4
    let floor_at = |x: i32, y: i32, z: i32| {
        let mut f = y;
        if !open(x, f, z) {
            f += 1;
            if !open(x, f, z) {
                return None;
            }
        }
        for _ in 0..5 {
            if f <= 0 || !open(x, f - 1, z) || get(x, f - 1, z).is_some_and(is_water) {
                break;
            }
            f -= 1;
        }
        Some(f)
    };
    let Some(start) = floor_at(px, py, pz) else { return out };
    let mut queue = vec![[half, half]];
    floors[(half * size + half) as usize] = start;
    let mut n = 0;
    while let Some(&[i, j]) = queue.get(n) {
        n += 1;
        let y = floors[(j * size + i) as usize];
        for [dx, dz] in [[1, 0], [-1, 0], [0, 1], [0, -1]] {
            let (a, b) = (i + dx, j + dz);
            if a < 0 || b < 0 || a >= size || b >= size || floors[(b * size + a) as usize] != NEW {
                continue;
            }
            if f64::from(a - half).hypot(f64::from(b - half)) > f64::from(half) {
                continue;
            }
            let f = floor_at(x0 + a, y, z0 + b);
            floors[(b * size + a) as usize] = f.unwrap_or(WALL);
            if f.is_some() {
                queue.push([a, b]);
            }
        }
    }
    for j in 0..size {
        for i in 0..size {
            let f = floors[(j * size + i) as usize];
            if f == NEW {
                continue;
            }
            let o = ((j * size + i) * 4) as usize;
            let id = if f < 0 { None } else { get(x0 + i, f - 1, z0 + j).filter(|&b| b > 0) };
            let c = id.map_or([54.0, 60.0, 62.0], block_color);
            let k = if f < 0 {
                0.8
            } else {
                (1.0 + f64::from(f - py) * 0.09).clamp(0.5, 1.35) * (1.0 + grain(x0 + i, z0 + j) * 0.08)
            };
            for v in 0..3 {
                out[o + v] = byte(c[v] * k);
            }
            out[o + 3] = 255;
        }
    }
    out
}

/// Метка на карте: смещение от середины в долях радиуса; за краем — прижата к ободу
pub fn project(dx: f64, dz: f64, range: f64, turn: f64) -> ([f64; 2], bool) {
    let (s, c) = turn.sin_cos();
    let (x, y) = ((dx * c - dz * s) / range, (dx * s + dz * c) / range);
    let d = x.hypot(y);
    if d > 0.9 { ([x * 0.9 / d, y * 0.9 / d], true) } else { ([x, y], false) }
}

pub fn clock_text(time: f64, day: f64) -> String {
    let m = (((time / day) * 24.0 + 6.0) % 24.0 * 60.0).floor();
    format!("{:02}:{:02}", (m / 60.0).floor(), m % 60.0)
}

/// Карта игрока: что снято и готовый рисунок местности
#[derive(Debug, Default)]
pub struct Minimap {
    pub store: Store,
    /// Рисунок: сторона, левый верхний угол в блоках, точки
    pub size: i32,
    pub corner: [i32; 2],
    pub pixels: Vec<u8>,
    /// Растёт с каждым новым рисунком
    pub drawn: u32,
    key: Option<(bool, i32, i32, i32, u32)>,
    t: f64,
    cave_t: f64,
    ticks: u32,
    /// Под землёй: небо не светит, а поверхность заметно выше головы
    pub covered: bool,
}

impl Minimap {
    /// Снять ближние новые и изменившиеся чанки и обновить рисунок
    pub fn update(&mut self, world: &World, at: [f64; 3], zoom: usize, dt: f64) {
        self.cave_t += dt;
        self.t += dt;
        if self.t < FRAME && self.drawn > 0 {
            return;
        }
        self.t = 0.0;
        let [bx, by, bz] = at.map(|v| v.floor() as i32);
        let start = Instant::now();
        for (at, chunk, version) in world.seen_from(bx.div_euclid(16), bz.div_euclid(16)) {
            if self.store.update(at, chunk, version) && start.elapsed().as_secs_f64() * 1e3 > SURVEY_MS {
                break;
            }
        }
        self.ticks += 1;
        if self.ticks % 300 == 0 {
            self.store.release(|at| world.is_chunk_loaded(at.0, at.1));
        }
        let top = self.store.get((bx >> 4, bz >> 4)).map_or(0, |t| t.h[((bz & 15) << 4 | (bx & 15)) as usize]);
        self.covered = i32::from(top) > by + 4 && world.light(bx, by + 1, bz) == 0;
        let range = self.range(zoom);
        let size = range * 2 + 4;
        let was_cave = self.key.is_some_and(|k| k.0);
        if self.covered && was_cave && self.cave_t < CAVE_EVERY {
            return;
        }
        let key = (self.covered, bx, bz, range, self.store.revision);
        if !self.covered && self.key == Some(key) {
            return;
        }
        (self.key, self.cave_t, self.size) = (Some(key), 0.0, size);
        self.corner = [bx - size / 2, bz - size / 2];
        self.pixels = if self.covered {
            compose_cave(|x, y, z| world.loaded(x, y, z), [bx, by, bz], size)
        } else {
            self.store.compose(self.corner[0], self.corner[1], size)
        };
        self.drawn += 1;
    }

    /// Блоков от середины до края сейчас
    pub fn range(&self, zoom: usize) -> i32 {
        if self.covered { ZOOMS[0] } else { ZOOMS[zoom.min(2)] }
    }
}

const _: () = assert!(TILE_PX == 32);

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use dreamland_core::blocks::{BEDROCK, GRASS, SAND};
    use dreamland_core::config::HEIGHT;
    use dreamland_core::world::generator::{Features, Generator};
    use serde_json::Value;
    use sha2::{Digest, Sha256};

    use super::*;

    fn print(bytes: &[u8]) -> String {
        Sha256::digest(bytes)[..8].iter().map(|v| format!("{v:02x}")).collect()
    }

    fn golden() -> Value {
        let packed = include_bytes!("../../../golden/minimap.json.gz");
        serde_json::from_reader(flate2::read::GzDecoder::new(&packed[..])).unwrap()
    }

    /// Блоки с тех пор перерисованы. Чтобы сверять саму карту, в проверках цвета — прежние
    pub(super) fn old_colors(mut list: Vec<Rgb>) -> Vec<Rgb> {
        for (id, c) in golden()["colors"].as_array().unwrap().iter().enumerate().skip(1) {
            list[id] = [0, 1, 2].map(|k| c[k].as_f64().unwrap());
        }
        list
    }

    /// Плитки, вид сверху, пещеры, метки и часы — как в прежней игре (golden/minimap.mjs)
    #[test]
    fn same_as_the_old_map() {
        let want = golden();
        let int = |v: &Value| v.as_i64().unwrap() as i32;
        // Дёрн и песок не перерисованы: их цвет считается из рисунка и обязан совпасть
        for id in [GRASS, SAND] {
            assert_eq!(color_of(id), block_color(id), "{}", tables().blocks[id as usize].name);
        }
        for area in want["areas"].as_array().unwrap() {
            let features = Features { land: 2, trees: true, version: 3, flora: true };
            let g = Generator::new(int(&area["seed"]), features);
            let (ox, oz) = (int(&area["at"][0]), int(&area["at"][1]));
            let (mut store, mut chunks) = (Store::default(), HashMap::new());
            let cells = (-4..4).flat_map(|cz| (-4..4).map(move |cx| (ox + cx, oz + cz)));
            for (at, want) in cells.zip(area["tiles"].as_array().unwrap()) {
                let c = g.generate_chunk(at.0, at.1);
                assert!(store.update(at, &c, (0, 0)) && !store.update(at, &c, (0, 0)) && !store.update(at, &c, (0, 1)));
                let t = store.get(at).unwrap();
                assert_eq!(print(&[&t.rgb[..], &t.h[..]].concat()), want.as_str().unwrap(), "чанк {at:?}");
                chunks.insert(at, c);
            }
            for v in area["views"].as_array().unwrap() {
                let got = store.compose(ox * 16 + int(&v[0]), oz * 16 + int(&v[1]), int(&v[2]));
                assert_eq!(print(&got), v[3].as_str().unwrap(), "вид {v}");
            }
            let get = |x: i32, y: i32, z: i32| match y {
                ..0 => Some(BEDROCK),
                _ if y >= HEIGHT as i32 => Some(AIR),
                _ => chunks.get(&(x >> 4, z >> 4)).map(|c| c.data[(y << 8 | (z & 15) << 4 | (x & 15)) as usize]),
            };
            for c in area["caves"].as_array().unwrap() {
                let got = compose_cave(get, [int(&c[0]), int(&c[1]), int(&c[2])], 76);
                assert_eq!(print(&got), c[3].as_str().unwrap(), "пещера {c}");
            }
        }
        for m in want["marks"].as_array().unwrap() {
            let n = |i: usize| m[i].as_f64().unwrap();
            let ([x, y], edge) = project(n(0), n(1), n(2), n(3));
            assert!((x - n(4)).abs() < 1e-12 && (y - n(5)).abs() < 1e-12 && edge == m[6].as_bool().unwrap(), "{m}");
        }
        for c in want["clocks"].as_array().unwrap() {
            assert_eq!(clock_text(c[0].as_f64().unwrap(), c[1].as_f64().unwrap()), c[2].as_str().unwrap());
        }
    }
}
