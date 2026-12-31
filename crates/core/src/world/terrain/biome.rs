//! Биом следует за рельефом: выше — холоднее, у воды — влажнее, за хребтом — суше.

use super::config::{Config, SEA};
use super::density::Place;
use super::router::NoiseRouter;
use crate::blocks as b;
use crate::config::SEA_LEVEL;
use crate::world::Column;
use crate::world::biomes::*;
use crate::world::land::{COLD, HOT, climate};

pub struct BiomeResolver {
    cfg: &'static Config,
}

impl BiomeResolver {
    pub fn new(cfg: &'static Config) -> Self {
        Self { cfg }
    }

    /// Столбец с высотой `h` (без подъёма глубоких миров): биом и грунт на ровном месте
    pub fn column(&self, n: &NoiseRouter, p: &Place, (x, z): (i32, i32), h: i32) -> Column {
        let c = &self.cfg.climate;
        let (sea, up) = (SEA_LEVEL, f64::from(h) - SEA);
        let spots = n.spots(x, z);
        let shake = n.ragged(x, z) * 0.035;
        let temp = p.temp - (f64::from(h) - c.lapse_from).max(0.0) * c.lapse;
        let zone = climate(temp, p.moist);
        let near = climate(temp + shake, p.moist - shake);
        let cold = temp < COLD;
        let snowy = f64::from(h) + spots * 5.0 > c.snow_line;

        let (mut biome, mut kind, mut top, mut filler) = (zone, near, b::GRASS, b::DIRT);
        let (mut depth, mut layers, mut ice) = (3, false, false);
        if h < sea {
            biome = if p.continent < 0.0 {
                OCEAN
            } else if p.bog > 0.5 {
                SWAMP
            } else if p.river > p.pool {
                RIVER
            } else {
                LAKE
            };
            kind = biome;
            ice = cold && (h > sea - 5 || spots > -0.15);
            top = if biome == SWAMP {
                b::MUD
            } else if zone == RED_DESERT {
                b::RED_SAND
            } else if h < sea - 5 || cold || (biome == RIVER && spots > 0.1) {
                b::GRAVEL
            } else if biome == LAKE && spots > 0.3 {
                b::CLAY
            } else {
                b::SAND
            };
            filler = top;
        } else if snowy || (p.mountain > 0.3 && up > 9.0) {
            let white = cold || snowy;
            biome = if white { SNOW_HILLS } else { HILLS };
            kind = biome;
            if snowy {
                (top, filler) = (b::SNOW, b::STONE);
            } else if cold {
                top = b::SNOWY_GRASS;
            } else if temp >= HOT {
                top = b::DRY_GRASS;
            }
        } else if h <= sea + 1 && p.continent < 0.035 && !cold && zone != SWAMP && zone != RED_DESERT && spots > -0.45 {
            (biome, kind, top, filler) = (BEACH, BEACH, b::SAND, b::SAND);
        } else {
            match near {
                SNOW | SNOW_FOREST => top = b::SNOWY_GRASS,
                TAIGA if spots > -0.1 => top = b::PODZOL,
                SWAMP => top = if h <= sea && spots > 0.1 { b::MUD } else { b::BOG_GRASS },
                SAVANNA if h > sea + 1 || spots > 0.0 => top = b::DRY_GRASS,
                // У озера и реки — оазис
                DESERT if p.pool.max(p.river) < 0.2 && h > sea + 1 => (top, filler, depth) = (b::SAND, b::SAND, 4),
                RED_DESERT => {
                    (layers, depth) = (true, 26);
                    top = if h < sea + 9 || spots > 0.35 { b::RED_SAND } else { b::CLAY_RED };
                }
                _ => {}
            }
        }
        Column { h, biome, top, filler, depth, cont: p.continent, kind, layers, ice, temp }
    }
}
