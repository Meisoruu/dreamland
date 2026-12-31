//! Земля миров с 2.3.0: форма — объёмная плотность, а не карта высот.
//!
//! [`router`] даёт шумы, [`splines`] превращают их в высоту и жёсткость, [`density`] считает плотность по сетке
//! 4 × 8 × 4, [`biome`] выбирает биом по климату и рельефу, [`surface`] раскладывает грунт и породы. [`blend`] сводит
//! эту землю с землёй прежних миров. Все числа — в [`config`].

pub mod biome;
pub mod blend;
pub mod config;
pub mod density;
pub mod router;
pub mod splines;
pub mod surface;

use std::cell::RefCell;
use std::hash::Hash;
use std::rc::Rc;

use super::Column;
use crate::config::SEA_LEVEL;
use crate::hash::FastMap;
use crate::math::{Mulberry32, hash2};
use biome::BiomeResolver;
use blend::Past;
use config::{CONFIG, Config};
use density::{DensityField, Hollows, Line, Tile};
use router::NoiseRouter;
use surface::SurfaceBuilder;

/// Плиток 16 × 16 в памяти одного генератора
const TILES: usize = 256;

/// Память на последние плитки. На ответ не влияет
struct Memo<K, V>(RefCell<FastMap<K, Rc<V>>>);

impl<K: Hash + Eq + Copy, V> Memo<K, V> {
    fn new() -> Self {
        Self(RefCell::default())
    }
    fn get(&self, key: K, make: impl FnOnce() -> V) -> Rc<V> {
        if let Some(v) = self.0.borrow().get(&key) {
            return v.clone();
        }
        let v = Rc::new(make());
        let mut map = self.0.borrow_mut();
        if map.len() >= TILES {
            map.clear();
        }
        map.insert(key, v.clone());
        v
    }
}

type At = (i32, i32);

struct Shaped {
    tile: Tile,
    /// Высоты поверхности, уже вместе с прежней землёй
    h: [i16; 256],
}

pub struct Terrain {
    cfg: &'static Config,
    seed: i32,
    offset: i32,
    router: NoiseRouter,
    field: DensityField,
    biomes: BiomeResolver,
    pub surface: SurfaceBuilder,
    raw: Memo<At, Tile>,
    tiles: Memo<At, Shaped>,
    hollows: Memo<At, Hollows>,
    columns: Memo<At, [Column; 256]>,
}

impl Terrain {
    pub fn new(seed: i32, offset: i32) -> Self {
        let cfg = &CONFIG;
        let mut rand = Mulberry32::new((seed ^ cfg.salt) as u32);
        Self {
            cfg,
            seed,
            offset,
            router: NoiseRouter::new(&mut rand, cfg),
            field: DensityField::new(cfg),
            biomes: BiomeResolver::new(cfg),
            surface: SurfaceBuilder::new(&mut rand, cfg, seed, offset),
            raw: Memo::new(),
            tiles: Memo::new(),
            hollows: Memo::new(),
            columns: Memo::new(),
        }
    }

    fn tile(&self, at: At, past: Option<&Past>) -> Rc<Shaped> {
        self.tiles.get(at, || {
            let raw = |at: At| self.raw.get(at, || self.field.tile(&self.router, at));
            let tile = raw(at).settled(|dx, dz| raw((at.0 + dx, at.1 + dz)));
            let mut h = [0; 256];
            for (i, h) in h.iter_mut().enumerate() {
                let (x, z) = (i as i32 & 15, i as i32 >> 4);
                *h = self.mixed(&tile, (at.0 * 16 + x, at.1 * 16 + z), past).top() as i16;
            }
            Shaped { tile, h }
        })
    }

    /// Плотность столбца, в полосе перехода — вместе с прежней землёй
    fn mixed(&self, tile: &Tile, (x, z): At, past: Option<&Past>) -> Line {
        let new = || tile.line(x & 15, z & 15);
        let Some(past) = past else { return new() };
        let w = past.land.weight(x, z);
        if w >= 1.0 {
            return new();
        }
        let old = Line::flat(past.generator.column(x, z).h - self.offset);
        if w <= 0.0 { old } else { new().mix(&old, w as f32) }
    }

    /// Плотность готового столбца
    pub fn line(&self, x: i32, z: i32, past: Option<&Past>) -> Line {
        self.mixed(&self.tile((x >> 4, z >> 4), past).tile, (x, z), past)
    }

    /// Где в столбце шумовые пещеры: больше нуля — пусто. К прежней земле они сужаются и пропадают
    pub fn hollow(&self, x: i32, z: i32, past: Option<&Past>) -> Line {
        let at = (x >> 4, z >> 4);
        let line = self.hollows.get(at, || self.field.hollows(&self.router, at)).line(x & 15, z & 15);
        match past.map(|p| p.land.weight(x, z)) {
            Some(w) if w < 1.0 => line.lower(1.0 - w as f32),
            _ => line,
        }
    }

    pub fn roof(&self) -> i32 {
        self.cfg.hollows.roof
    }

    /// Выглядит ли земля ещё по-прежнему при доле новой `w`: биомы сменяются рваным краем, а не по линейке
    pub fn elder(&self, w: f64, x: i32, z: i32) -> bool {
        w <= 0.0 || (w < 1.0 && w < self.cfg.blend.style + self.router.ragged(x, z) * self.cfg.blend.ragged)
    }

    pub fn column(&self, x: i32, z: i32, past: Option<&Past>) -> Column {
        let at = (x >> 4, z >> 4);
        self.columns.get(at, || self.make_columns(at, past))[((z & 15) * 16 + (x & 15)) as usize]
    }

    fn make_columns(&self, at: At, past: Option<&Past>) -> [Column; 256] {
        let around: [_; 9] = std::array::from_fn(|i| self.tile((at.0 + i as i32 % 3 - 1, at.1 + i as i32 / 3 - 1), past));
        let height = |x: i32, z: i32| {
            let (x, z) = (x + 16, z + 16);
            i32::from(around[((z >> 4) * 3 + (x >> 4)) as usize].h[((z & 15) * 16 + (x & 15)) as usize])
        };
        std::array::from_fn(|i| {
            let (x, z) = (i as i32 & 15, i as i32 >> 4);
            let (wx, wz) = (at.0 * 16 + x, at.1 * 16 + z);
            let h = height(x, z);
            let w = past.map_or(1.0, |p| p.land.weight(wx, wz));
            let mut col = match past {
                Some(past) if w <= 0.0 => return past.generator.column(wx, wz),
                Some(past) if self.elder(w, wx, wz) => past.restyled(wx, wz, h + self.offset),
                _ => self.biomes.column(&self.router, &around[4].tile.place(x, z), (wx, wz), h).raised(self.offset),
            };
            if w > 0.15 {
                let near = |d: i32| [height(x + d, z), height(x - d, z), height(x, z + d), height(x, z - d)];
                let slope = near(2).into_iter().map(|n| (n - h).abs()).max().unwrap_or(0);
                let above = near(3).into_iter().map(|n| n - h).max().unwrap_or(0);
                self.surface.weather(&mut col, h, slope, above, self.router.ragged(wx, wz), hash2(wx, wz, self.seed ^ 0x7a1));
            }
            col
        })
    }

    /// Биом и высота без объёмных неровностей — быстро, для поиска. Точный ответ — [`Self::column`]
    pub fn guess(&self, x: i32, z: i32) -> Column {
        let place = self.field.place(&self.router, f64::from(x), f64::from(z));
        let h = (place.base.floor() as i32).clamp(SEA_LEVEL - 20, SEA_LEVEL + 30);
        self.biomes.column(&self.router, &place, (x, z), h).raised(self.offset)
    }
}

impl Column {
    fn raised(mut self, by: i32) -> Self {
        self.h += by;
        self
    }
}
