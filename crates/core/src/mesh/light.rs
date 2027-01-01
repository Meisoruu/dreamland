//! Свет 0…14: от неба и от блоков — два отдельных канала. Свет теряет 1 за блок, листва, вода и лёд гасят ещё,
//! сплошной блок останавливает.
//!
//! Считается в объёме 3×3 чанка вокруг собираемого: свет заходит в туннель через вход у соседа. Нужны ответы только
//! для самого чанка и каймы в один блок, поэтому свет, который до них уже не дойдёт, дальше не разливаем.
//! Клетки обходим от светлых к тёмным: так каждая получает окончательный уровень почти всегда с первого раза.

use std::sync::LazyLock;

use crate::blocks::{self, TABLE, tables};
use crate::config::{CHUNK, HEIGHT};
use crate::world::Chunk;

pub const LIGHT_MAX: u8 = 14;
/// Сторона объёма 3×3 чанка
pub const BIG: usize = CHUNK * 3;
const LAYER: usize = BIG * BIG;
/// Над самым высоким блоком свет блоков считается ещё на столько слоёв (стоящие игроки, предметы)
pub const BLOCK_ABOVE: usize = 3;
/// Потеря света в сплошном блоке: больше любого уровня
const WALL: u8 = 255;

/// Чанк и восемь соседей: `(dz + 1) · 3 + dx + 1`. Нет соседа — воздух
pub type Around<'a> = [Option<&'a Chunk>; 9];

/// По номеру блока: младший байт — сколько света гасит, старший — сколько даёт
static CELL: LazyLock<[u16; TABLE]> = LazyLock::new(|| {
    let t = tables();
    std::array::from_fn(|id| {
        let fade = if t.opaque[id] == 1 {
            WALL
        } else if blocks::is_water(id as u16) || id == blocks::ICE as usize {
            1
        } else {
            t.leaf_kind[id] * 2
        };
        u16::from(fade) | u16::from(t.emit[id]) << 8
    })
});

/// Рабочая память расчёта. Слой 0 и последний — стены под миром и над ним
pub struct Light {
    fade: Vec<u8>,
    pub sky: Vec<u8>,
    pub block: Vec<u8>,
    /// Шагов по X и Z до каймы чанка
    far: Vec<u8>,
    level: Vec<u8>,
    /// Клетки, от которых свет идёт дальше, по уровням
    waves: [Vec<u32>; LIGHT_MAX as usize + 1],
    lamps: Vec<(u32, u8)>,
    /// Есть ли в объёме источники: иначе `block` не заполнен
    pub burning: bool,
}

impl Default for Light {
    fn default() -> Self {
        let volume = || vec![0; LAYER * (HEIGHT + 2)];
        let steps = |v: usize| (CHUNK - 1).saturating_sub(v) + v.saturating_sub(CHUNK * 2);
        Self {
            fade: volume(),
            sky: volume(),
            block: volume(),
            far: (0..LAYER).map(|k| (steps(k % BIG) + steps(k / BIG)) as u8).collect(),
            level: vec![0; LAYER],
            waves: Default::default(),
            lamps: Vec::new(),
            burning: false,
        }
    }
}

/// Место клетки в объёме: `x` и `z` — от угла чанка (от −16 до 31)
#[inline]
pub const fn at(x: i32, y: usize, z: i32) -> usize {
    (y + 1) * LAYER + (z + CHUNK as i32) as usize * BIG + (x + CHUNK as i32) as usize
}

impl Light {
    /// Свет вокруг чанка. Возвращает верхний занятый слой объёма: выше — открытое небо
    pub fn compute(&mut self, around: &Around) -> usize {
        let top = self.fill(around);
        self.sky(top);
        self.lamps(top);
        top
    }

    /// Раскладывает 9 чанков по объёму и собирает источники, свет которых дойдёт до чанка
    fn fill(&mut self, around: &Around) -> usize {
        let cell = &*CELL;
        let tops = around.map(|c| c.map(|c| (c.max_y.max(0) as usize).min(HEIGHT - 1)));
        let top = tops.iter().flatten().copied().max().unwrap_or(0);
        self.fade[..LAYER].fill(WALL);
        self.fade[LAYER..LAYER * (HEIGHT + 1)].fill(0);
        self.fade[LAYER * (HEIGHT + 1)..].fill(WALL);
        self.lamps.clear();
        self.burning = false;
        for (n, chunk) in around.iter().enumerate() {
            let (Some(chunk), Some(top)) = (chunk, tops[n]) else { continue };
            for (row, src) in chunk.data[..(top + 1) * CHUNK * CHUNK].as_chunks::<CHUNK>().0.iter().enumerate() {
                let (y, z) = (row / CHUNK, row % CHUNK + n / 3 * CHUNK);
                let start = (y + 1) * LAYER + z * BIG + n % 3 * CHUNK;
                let mut any = 0;
                for (to, &id) in self.fade[start..start + CHUNK].iter_mut().zip(src) {
                    let c = cell[id as usize % TABLE];
                    any |= c;
                    *to = c as u8;
                }
                if any >> 8 == 0 {
                    continue;
                }
                self.burning = true;
                for (x, &id) in src.iter().enumerate() {
                    let mut glow = (cell[id as usize % TABLE] >> 8) as u8;
                    if glow > 0 {
                        glow = chunk.dimmed(row * CHUNK + x).map_or(glow, |weak| weak.min(glow));
                    }
                    if glow > self.far[(start + x) % LAYER] {
                        self.lamps.push(((start + x) as u32, glow));
                    }
                }
            }
        }
        top
    }

    /// Свет неба: сверху вниз по столбцам, потом растекание под навесы и в пещеры
    fn sky(&mut self, top: usize) {
        self.sky[LAYER * (top + 2)..].fill(LIGHT_MAX);
        self.sky[..LAYER].fill(0);
        self.level.fill(LIGHT_MAX);
        for y in (0..=top).rev() {
            let layer = LAYER * (y + 1)..LAYER * (y + 2);
            for ((level, out), fade) in self.level.iter_mut().zip(&mut self.sky[layer.clone()]).zip(&self.fade[layer]) {
                *level = level.saturating_sub(*fade);
                *out = *level;
            }
        }
        // Первый шаг вбок — сразу рядами. Сверху и снизу его не бывает: столбцы уже посчитаны
        let mut found = [0u8; BIG];
        for y in 0..=top {
            for z in 1..BIG - 1 {
                let k = LAYER * (y + 1) + z * BIG;
                let (sky, fade) = (&self.sky[k - BIG..k + BIG * 2], &self.fade[k..k + BIG]);
                let (north, here, south) = (&sky[..BIG], &sky[BIG..BIG * 2], &sky[BIG * 2..]);
                let (west, east) = (&sky[BIG - 1..BIG * 2 - 1], &sky[BIG + 1..BIG * 2 + 1]);
                let mut any = 0;
                for x in 0..BIG {
                    let best = north[x].max(south[x]).max(west[x]).max(east[x]).saturating_sub(1).saturating_sub(fade[x]);
                    found[x] = if best > here[x] { best } else { 0 };
                    any |= found[x];
                }
                if any == 0 {
                    continue;
                }
                for (x, &level) in found.iter().enumerate() {
                    if level > self.far[z * BIG + x] {
                        self.sky[k + x] = level;
                        self.waves[level as usize].push((k + x) as u32);
                    }
                }
            }
        }
        spread(&mut self.sky, &self.fade, &self.far, &mut self.waves);
    }

    /// Свет блоков: костры, факелы, лава
    fn lamps(&mut self, top: usize) {
        if !self.burning {
            return;
        }
        let end = (top + BLOCK_ABOVE).min(HEIGHT - 1);
        self.block[..LAYER * (end + 2)].fill(0);
        self.fade[LAYER * (end + 2)..].fill(WALL);
        for &(k, level) in &self.lamps {
            self.block[k as usize] = level;
            self.waves[level as usize].push(k);
        }
        spread(&mut self.block, &self.fade, &self.far, &mut self.waves);
    }
}

fn spread(light: &mut [u8], fade: &[u8], far: &[u8], waves: &mut [Vec<u32>; LIGHT_MAX as usize + 1]) {
    for level in (2..=LIGHT_MAX).rev() {
        let mut wave = std::mem::take(&mut waves[level as usize]);
        for &k in &wave {
            let k = k as usize;
            // Клетке уже достался свет ярче, или до чанка отсюда не достать
            if light[k] != level || level <= far[k % LAYER] {
                continue;
            }
            for j in [k - 1, k + 1, k - BIG, k + BIG, k - LAYER, k + LAYER] {
                let next = (level - 1).saturating_sub(fade[j]);
                if next > light[j] {
                    light[j] = next;
                    waves[next as usize].push(j as u32);
                }
            }
        }
        wave.clear();
        waves[level as usize] = wave;
    }
    waves[1].clear();
}
