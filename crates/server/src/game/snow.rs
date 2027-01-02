//! Снежный покров растёт только под открытым небом в загруженных чанках.
use super::{Game, soft, up};
use dreamland_core::blocks::{
    AIR, Id, SNOW,
    land::{FIRST_LAYER, MAX_NATURAL_LAYERS, snow_depth, supports_snow, turf_under},
    shapes::Blocks,
};
use dreamland_core::config::HEIGHT;
use dreamland_core::math::{Mulberry32, floor};
use dreamland_core::protocol::Cell;
use dreamland_core::world::biomes::BIOMES;

// Секунды серверной симуляции. При дожде в среднем 625 * 2.5 / (10 * 0.65) ≈ 240 с на слой.
const INTERVAL: (f64, f64) = (1.5, 3.5);
const SAMPLES: usize = 10;
const RADIUS: i32 = 12;
const CHANCE: [f64; 3] = [0.30, 0.65, 0.80]; // морось, дождь, гроза

pub(super) struct Snowfall {
    rng: Mulberry32,
    remaining: f64,
}

impl Snowfall {
    pub(super) fn new(seed: u32) -> Self {
        let mut snow = Self { rng: Mulberry32::new(seed ^ 0x534e4f57), remaining: 0.0 };
        snow.schedule();
        snow
    }

    fn schedule(&mut self) {
        self.remaining += INTERVAL.0 + self.rng.next() * (INTERVAL.1 - INTERVAL.0);
    }

    fn sample(&mut self, dt: f64, weather: usize, players: impl FnOnce() -> Vec<(i32, i32)>) -> Vec<(i32, i32)> {
        if weather < 3 {
            return Vec::new();
        }
        self.remaining -= dt;
        if self.remaining > 0.0 {
            return Vec::new();
        }
        self.schedule();
        let mut cells = Vec::new();
        let centers = players();
        for (i, &(cx, cz)) in centers.iter().enumerate() {
            for _ in 0..SAMPLES {
                if self.rng.next() >= CHANCE[weather - 3] {
                    continue;
                }
                let x = cx + self.rng.below(2 * RADIUS + 1) - RADIUS;
                let z = cz + self.rng.below(2 * RADIUS + 1) - RADIUS;
                // Пересечение квадратов соседей обслуживает только первый игрок.
                if centers[..i].iter().any(|&(a, b)| (a - x).abs() <= RADIUS && (b - z).abs() <= RADIUS) {
                    continue;
                }
                if !cells.contains(&(x, z)) {
                    cells.push((x, z));
                }
            }
        }
        cells
    }
}

/// Первое препятствие задерживает снег, даже если на нём слой не держится.
fn deposit(w: &impl Blocks, x: i32, z: i32) -> Option<(Cell, Id)> {
    for y in (1..HEIGHT as i32).rev() {
        let b = w.loaded(x, y, z)?;
        if b == AIR {
            continue;
        }
        if let Some(depth) = snow_depth(b) {
            return (depth < MAX_NATURAL_LAYERS).then_some(([x, y, z], b + 1));
        }
        let cell = [x, y + 1, z];
        return (soft(cell) && supports_snow(b)).then_some((cell, FIRST_LAYER));
    }
    None
}

impl Game {
    pub(super) fn tick_snow(&mut self, dt: f64) {
        if self.land.old_rules {
            return;
        }
        let cells = self.snowfall.sample(dt, self.farm.weather, || {
            self.sessions.values().filter(|s| s.joined).map(|s| (floor(s.at.x), floor(s.at.z))).collect()
        });
        for (x, z) in cells {
            self.snow_at(x, z);
        }
    }

    fn snow_at(&mut self, x: i32, z: i32) {
        if !soft([x, 1, z]) || !BIOMES[self.land.world.generator.column(x, z).biome as usize].cold {
            return;
        }
        let Some((cell, next)) = deposit(self, x, z) else { return };
        if !self.sessions.values().any(|s| s.joined && s.fills(cell)) && !self.enemy_in(cell) {
            self.cover(cell, next);
        }
    }

    // Природные изменения не должны проигрывать звук установки блока игроком.
    fn cover(&mut self, cell: Cell, id: Id) {
        if self.put(cell, id) {
            self.around_cell(cell, dreamland_core::protocol::from_server::FromServer::Blocks(vec![(cell, id)]));
            crate::land::notify(self, cell[0], cell[1], cell[2]);
        }
    }

    pub(super) fn check_snow(&mut self, cell: Cell, was: Id, now: Id) {
        if self.land.old_rules {
            return;
        }
        let covers = |id| id == SNOW || snow_depth(id).is_some();
        if covers(was) != covers(now) {
            let lower = super::down(cell);
            let ground = self.block(lower);
            let turf = turf_under(ground, now);
            if turf != ground {
                self.cover(lower, turf);
            }
        }
        if supports_snow(was) && !supports_snow(now) && snow_depth(self.block(up(cell))).is_some() {
            self.change(up(cell), AIR);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dreamland_core::blocks::{PLANKS, STONE, WATER};

    #[test]
    fn snow_on_buildings_needs_cold_and_support() {
        use crate::store::WorldStore;
        use dreamland_core::world::{Rules, biomes, generator::Generator};
        let dir = std::env::temp_dir().join(format!("dreamland-snow-{}", std::process::id()));
        let mut world = WorldStore::open(&dir, None).unwrap();
        world.generator = Generator::new(20, Rules::NEW);
        let mut game = Game::new(world, Default::default(), 0.0);
        for biome in [biomes::PLAINS, biomes::SNOW] {
            let (x, _, z) = game.land.world.generator.locate_biome(biome, 0, 0, 6000).unwrap();
            let y = HEIGHT as i32 - 2;
            assert!(game.change([x, y, z], PLANKS));
            game.snow_at(x, z);
            let top = [x, y + 1, z];
            assert_eq!(game.block(top), if biome == biomes::SNOW { FIRST_LAYER } else { AIR });
            assert!(game.change([x, y, z], AIR));
            assert_eq!(game.block(top), AIR);
        }
    }

    #[test]
    fn snow_rate_is_slow_irregular_and_independent_of_frames() {
        let run = |hz: usize| {
            let mut snow = Snowfall::new(22);
            let mut totals = [0u16; 625];
            let mut batches = Vec::new();
            for i in 0..(hz * 240) {
                let cells = snow.sample(1.0 / hz as f64, 4, || vec![(0, 0)]);
                if !cells.is_empty() {
                    batches.push(i);
                }
                for (x, z) in cells {
                    totals[((z + 12) * 25 + x + 12) as usize] += 1;
                }
            }
            assert!(snow.sample(300.0, 1, || panic!()).is_empty());
            assert!(batches.windows(3).any(|w| w[1] - w[0] != w[2] - w[1]));
            let hits: u16 = totals.iter().sum();
            assert!((480..780).contains(&hits));
            assert!(totals.contains(&0) && totals.contains(&2));
            totals
        };
        assert_eq!(run(20), run(60));
    }

    #[test]
    fn snow_dig_build_and_reload_at_chunk_edge() {
        use crate::store::WorldStore;
        use dreamland_core::blocks::{GRASS, SNOWY_GRASS};
        use dreamland_core::math::Point;
        use dreamland_core::protocol::from_client::Set;
        let dir = std::env::temp_dir().join(format!(
            "dreamland-snow-save-{}-{}",
            std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let world = WorldStore::open(&dir, None).unwrap();
        let mut g = Game::new(world, super::super::Options { creative: true, ..Default::default() }, 0.0);
        let mut player = super::super::Session::new(1, 1, true, 0.0, &g.cfg);
        player.joined = true;
        player.at = Point::new(14.5, 120.0, 2.5);
        g.sessions.insert(1, player);
        let set = |g: &mut Game, x, block| {
            g.set_block(1, Set { seq: None, cell: Some([x, 120, 0]), block: Some(block), slot: None, wall: None, up: false })
        };
        for x in [15, 16, 17] {
            assert!(g.change([x, 119, 0], GRASS));
            assert!(g.change([x, 120, 0], FIRST_LAYER));
            assert_eq!(g.block([x, 119, 0]), SNOWY_GRASS);
            assert!(g.change([x, 120, 0], FIRST_LAYER + 1));
            set(&mut g, x, AIR);
            assert_eq!(g.block([x, 120, 0]), FIRST_LAYER);
            assert_eq!(g.block([x, 119, 0]), SNOWY_GRASS);
            set(&mut g, x, AIR);
            assert_eq!(g.block([x, 120, 0]), AIR);
            assert_eq!(g.block([x, 119, 0]), GRASS);
            if x == 17 {
                continue;
            }
            assert!(g.change([x, 120, 0], FIRST_LAYER + 2));
            assert_eq!(g.block([x, 119, 0]), SNOWY_GRASS);
        }
        set(&mut g, 15, PLANKS);
        assert_eq!(g.block([15, 120, 0]), PLANKS);
        assert_eq!(g.block([15, 121, 0]), AIR);
        assert_eq!(g.block([15, 119, 0]), GRASS);
        g.land.world.save_now();
        drop(g);
        let w = WorldStore::open(&dir, None).unwrap();
        assert_eq!(w.generator.features.land, 4);
        assert_eq!(w.get(15, 120, 0), PLANKS);
        assert_eq!(w.get(16, 120, 0), FIRST_LAYER + 2);
        assert_eq!(w.get(16, 119, 0), SNOWY_GRASS);
        assert_eq!(w.get(17, 120, 0), AIR);
        drop(w);
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Засыпало всё вокруг кровати — просыпаются всё равно у неё, на снегу
    #[test]
    fn bed_in_the_snow_keeps_its_place() {
        use crate::store::WorldStore;
        use dreamland_core::blocks::{STONE, tables};
        let dir = std::env::temp_dir().join(format!("dreamland-snow-bed-{}", std::process::id()));
        let mut g = Game::new(WorldStore::open(&dir, None).unwrap(), Default::default(), 0.0);
        let head = (0..tables().home.len() as Id)
            .find(|&id| tables().home[id as usize].as_ref().is_some_and(|h| h.item == "bed" && h.head))
            .unwrap();
        for (x, z) in (-1..=1).flat_map(|x| (-1..=1).map(move |z| (x, z))) {
            assert!(g.put([x, 119, z], STONE));
            assert!(g.put([x, 120, z], if (x, z) == (0, 0) { head } else { FIRST_LAYER + 2 }));
        }
        let at = g.respawn_point(Some([0, 120, 0]));
        assert_eq!(at.y, 120.375);
        assert!((at.x - 0.5).abs() + (at.z - 0.5).abs() == 1.0);
    }

    struct Column(Id, Id);
    impl Blocks for Column {
        fn get(&self, _: i32, y: i32, _: i32) -> Id {
            match y {
                10 => STONE,
                15 => self.0,
                16 => self.1,
                _ => AIR,
            }
        }
    }

    #[test]
    fn snow_only_on_top_and_capped() {
        assert_eq!(deposit(&Column(AIR, AIR), 1, 2), Some(([1, 11, 2], FIRST_LAYER)));
        assert_eq!(deposit(&Column(WATER, AIR), 1, 2), None);
        let mut w = Column(PLANKS, AIR);
        for depth in 1..=MAX_NATURAL_LAYERS {
            let (cell, id) = deposit(&w, 1, 2).unwrap();
            assert_eq!(cell, [1, 16, 2]);
            assert_eq!(snow_depth(id), Some(depth));
            w.1 = id;
        }
        assert_eq!(deposit(&w, 1, 2), None);
    }
}
