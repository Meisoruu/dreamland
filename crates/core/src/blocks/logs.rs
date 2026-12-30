//! Брёвна ложатся набок: на пол и потолок ставятся стоймя, к стене — торцом

use super::{
    ACACIA_LOG, ACACIA_LOG_X, ACACIA_LOG_Z, BIRCH_LOG, BIRCH_LOG_X, BIRCH_LOG_Z, Builder, Id, Kind, LOG, LOG_X, LOG_Z,
    SPRUCE_LOG, SPRUCE_LOG_X, SPRUCE_LOG_Z,
};

/// Стоячее бревно и лежачие вдоль X и вдоль Z. Предмет у всех трёх один — стоячее
const LOGS: [[Id; 3]; 4] = [
    [LOG, LOG_X, LOG_Z],
    [BIRCH_LOG, BIRCH_LOG_X, BIRCH_LOG_Z],
    [SPRUCE_LOG, SPRUCE_LOG_X, SPRUCE_LOG_Z],
    [ACACIA_LOG, ACACIA_LOG_X, ACACIA_LOG_Z],
];

/// Как поставить бревно на грань с такой нормалью: торец смотрит на неё. None — это не бревно
pub fn on_face(id: Id, normal: [i32; 3]) -> Option<Id> {
    let [up, x, z] = *LOGS.iter().find(|l| l[0] == id)?;
    Some(match normal {
        [0, _, 0] => up,
        [_, _, 0] => x,
        _ => z,
    })
}

/// Стоячее бревно вместо лежачего; None — блок не лежачее бревно
pub fn upright(id: Id) -> Option<Id> {
    LOGS.iter().find(|l| l[1..].contains(&id)).map(|l| l[0])
}

/// Вдоль какой оси лежит: 0 — X, 2 — Z
pub(super) fn axis(id: Id) -> Option<usize> {
    LOGS.iter().find_map(|l| l[1..].iter().position(|&b| b == id)).map(|i| i * 2)
}

/// Номера — после всех прежних блоков. Плитки: верх и низ — кора, вместо боковой — торец
pub(super) fn install(b: &mut Builder) {
    for [up, ..] in LOGS {
        let log = &b.blocks[up as usize];
        let (name, title, [end, bark, _]) = (log.name.clone(), log.title.clone(), log.tiles);
        for axis in ["x", "z"] {
            let id = b.def(format!("{name}_{axis}"), title.clone(), Kind::Solid, ["dirt"; 3]);
            b.blocks[id as usize].tiles = [bark, end, bark];
        }
    }
}
