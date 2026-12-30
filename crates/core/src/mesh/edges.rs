//! Кромки на верхних гранях: трава и песок заходят на соседний песок, гравий и землю.
//! Биты — по часовой стрелке от верхнего края рисунка: −Z, +X, +Z, −X.

use std::sync::LazyLock;

use crate::blocks::{TILE_NAMES, tile};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Base {
    Sand,
    Gravel,
    Dirt,
}

impl Base {
    const ALL: [Self; 3] = [Self::Sand, Self::Gravel, Self::Dirt];
    pub fn tile(self) -> u16 {
        match self {
            Self::Sand => tile::SAND,
            Self::Gravel => tile::GRAVEL,
            Self::Dirt => tile::DIRT,
        }
    }
    fn name(self) -> &'static str {
        TILE_NAMES[self.tile() as usize]
    }
}

/// Рисунок кромки: где трава, где песок, углы, за которыми трава по диагонали
#[derive(Clone, Copy, Debug)]
pub struct EdgeTile {
    pub tile: u16,
    pub base: Base,
    pub grass: u8,
    pub sand: u8,
    pub corners: u8,
}

/// Плитка и сколько раз повернуть её на четверть оборота
pub type Choice = Option<(u16, u8)>;

pub struct Edges {
    pub tiles: Vec<EdgeTile>,
    /// По `grass | sand << 4`, у песка старшие биты — углы
    pub of: [[Choice; 256]; 3],
    /// Полоса гравия между песком слева и справа [10] или сверху и снизу [5]: выбор по углам
    pub strip: [[Choice; 16]; 2],
}

fn rotate(m: usize) -> usize {
    ((m << 1) & 15) | (m >> 3)
}

static EDGES: LazyLock<Edges> = LazyLock::new(build);

pub fn edges() -> &'static Edges {
    &EDGES
}

fn build() -> Edges {
    let mut e = Edges { tiles: Vec::new(), of: [[None; 256]; 3], strip: [[None; 16]; 2] };
    let find = |name: String| TILE_NAMES.iter().position(|&n| n == name).unwrap_or_else(|| panic!("нет плитки {name}")) as u16;
    for (base, of) in Base::ALL.into_iter().zip(&mut e.of) {
        for grass in 0..16usize {
            for sand in 0..if base == Base::Gravel { 16usize } else { 1 } {
                if grass | sand == 0 || grass & sand != 0 || of[grass | (sand << 4)].is_some() {
                    continue;
                }
                let tile = find(format!("{}_rim_{grass}_{sand}", base.name()));
                e.tiles.push(EdgeTile { tile, base, grass: grass as u8, sand: sand as u8, corners: 0 });
                // Сохраняем направление волн на песке. У остального экономим места поворотами
                let fixed = base == Base::Sand || (grass == 0 && (sand == 5 || sand == 10));
                let (mut g, mut s) = (grass, sand);
                for turns in 0..if fixed { 1 } else { 4 } {
                    of[g | (s << 4)].get_or_insert((tile, turns));
                    (g, s) = (rotate(g), rotate(s));
                }
            }
        }
    }
    // Угол имеет значение только между двумя свободными сторонами
    for grass in 0..16usize {
        for corners in 1..16usize {
            if (corners | rotate(corners)) & grass != 0 {
                continue;
            }
            let tile = find(format!("sand_curve_{grass}_{corners}"));
            e.tiles.push(EdgeTile { tile, base: Base::Sand, grass: grass as u8, sand: 0, corners: corners as u8 });
            e.of[0][grass | (corners << 4)] = Some((tile, 0));
        }
    }
    // На узкой гравийной полосе песок с двух сторон может примыкать к повороту луга
    for corners in [1usize, 2, 4, 8, 5] {
        let tile = find(format!("gravel_curve_{corners}"));
        e.tiles.push(EdgeTile { tile, base: Base::Gravel, grass: 0, sand: 10, corners: corners as u8 });
        let mut mask = corners;
        for turns in 0..if corners == 5 { 4u8 } else { 2 } {
            e.strip[usize::from(turns % 2 == 0)][mask].get_or_insert((tile, turns));
            mask = rotate(mask);
        }
    }
    e
}
