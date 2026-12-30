//! Ферма: грядки, посевы, утварь, цветы — модели и состояния

use super::{Builder, Id, Kind, ModelBox};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Farm {
    pub item: &'static str,
    pub state: u8,
    pub soil: bool,
    /// Грядка влажная
    pub wet: bool,
    pub crop: Option<&'static str>,
    pub seed: Option<&'static str>,
    pub ripe: bool,
    pub plant: bool,
    pub flower: bool,
    pub potted: Option<&'static str>,
    /// Верхняя половина пугала
    pub top: bool,
    /// Где растение держится, кроме обычной земли: sand, water
    pub on: Option<&'static str>,
}

impl Farm {
    pub fn new(item: &'static str, state: u8) -> Self {
        Self { item, state, ..Self::default() }
    }
}

/// Посев: имя, стадий, семя, название
pub const CROPS: [(&str, usize, &str, &str); 4] = [
    ("wheat", 7, "seeds", "Пшеница"),
    ("carrot", 5, "carrot", "Морковь"),
    ("potato", 5, "potato", "Картофель"),
    ("tomato", 6, "tomato_seed", "Помидор"),
];

/// Что с фермы ставят из руки: первое состояние каждого
pub(super) const GOODS: [&str; 13] = [
    "daisy",
    "poppy",
    "cornflower",
    "sunflower",
    "tall_grass",
    "fern",
    "bush",
    "hay",
    "barrel",
    "composter",
    "trough",
    "pot",
    "scarecrow",
];

const FLOWERS: [(&str, &str, &str); 4] = [
    ("daisy", "Ромашка", "petal"),
    ("poppy", "Мак", "poppyRed"),
    ("cornflower", "Василёк", "bluepetal"),
    ("sunflower", "Подсолнух", "sun"),
];

#[derive(Clone, Copy)]
struct Part {
    v: [f64; 6],
    /// Плитки: бок, верх, низ
    tiles: [&'static str; 3],
}

fn part(v: [f64; 6], tile: &'static str) -> Part {
    Part { v, tiles: [tile; 3] }
}
fn part3(v: [f64; 6], side: &'static str, top: &'static str, bottom: &'static str) -> Part {
    Part { v, tiles: [side, top, bottom] }
}

fn reg(b: &mut Builder, title: &str, parts: &[Part], farm: Farm) {
    let item = farm.item;
    let state = b.ids.get(item).map_or(0, Vec::len);
    let [side, top, bottom] = parts[0].tiles;
    let name = if state != 0 { format!("{item}_{state}") } else { item.to_string() };
    let id = b.def(name, title, Kind::Cutout, [top, side, bottom]);
    b.ids.entry(item).or_default().push(id);
    b.farm[id as usize] = Some(Farm { state: state as u8, ..farm });
    b.models[id as usize] = parts
        .iter()
        .map(|p| {
            let [s, u, d] = p.tiles.map(|t| b.tile(t));
            ModelBox { bounds: p.v, tiles: [s, s, d, u, s, s], motion: 0, farm_uv: true, block_uv: None }
        })
        .collect();
}

fn crop_parts(crop: &str, i: usize, count: usize) -> Vec<Part> {
    let t = i as f64 / (count - 1) as f64;
    let y = 2.0
        + t * match crop {
            "wheat" => 12.0,
            "tomato" => 11.0,
            _ => 7.0,
        };
    let ripe = i == count - 1;
    let mut parts = Vec::new();
    if crop == "wheat" {
        for (x, z, dy) in [(4., 4., 0.), (10., 3., 1.), (7., 10., 2.), (12., 11., 0.)] {
            parts.push(part([x, -1., z, x + 1., y - dy * t, z + 1.], if ripe { "grain" } else { "stem" }));
            if t > 0.45 {
                let tile = if t > 0.75 { "grain" } else { "sprout" };
                parts.push(part([x - 0.5, y - dy * t - 2., z - 0.5, x + 1.5, y - dy * t + 1., z + 1.5], tile));
            }
        }
        return parts;
    }
    let (h, r) = (y * 0.55, 1.0 + t * 5.0);
    parts.push(part([7., -1., 7., 9., y, 9.], "stem"));
    parts.push(part([8. - r, h, 6., 8., h + 1.4, 9.], "sprout"));
    parts.push(part([8., h + 1., 7., 8. + r, h + 2., 10.], "stem"));
    parts.push(part([6., y - 1., 8., 9., y, 8. + r], "sprout"));
    if t >= 0.5 {
        for (x, z, k) in [(4., 6., 0.), (9., 9., 2.)] {
            let b = if crop == "tomato" { h - 1. + k } else { -1. };
            let tile = match crop {
                "tomato" if ripe => "berry",
                "tomato" if t > 0.7 => "root",
                "tomato" => "sprout",
                "carrot" => "root",
                _ => "tuber",
            };
            parts.push(part([x, b, z, x + 3., b + 3. * t + 1., z + 3.], tile));
        }
    }
    parts
}

fn bloom(name: &str, h: f64) -> [Part; 4] {
    let petal = FLOWERS.iter().find(|f| f.0 == name).unwrap().2;
    [
        part([7., 0., 7., 9., h, 9.], "stem"),
        part([4., h * 0.45, 7., 8., h * 0.45 + 1., 9.], "sprout"),
        part([5., h, 5., 11., h + 2., 11.], petal),
        part([7., h + 2., 7., 9., h + 3., 9.], if name == "sunflower" { "disk" } else { "grain" }),
    ]
}

pub(super) fn install(b: &mut Builder) {
    for wet in [false, true] {
        let (wall, top) = if wet { ("wetWall", "moist") } else { ("soilWall", "loam") };
        let farm = Farm { soil: true, wet, ..Farm::new("soil", 0) };
        reg(b, "Грядка", &[part3([0., 0., 0., 16., 15., 16.], wall, top, wall)], farm);
    }
    for (crop, count, seed, title) in CROPS {
        let item = match crop {
            "wheat" => "crop_wheat",
            "carrot" => "crop_carrot",
            "potato" => "crop_potato",
            _ => "crop_tomato",
        };
        for i in 0..count {
            let farm = Farm { crop: Some(crop), seed: Some(seed), ripe: i == count - 1, plant: true, ..Farm::new(item, 0) };
            reg(b, title, &crop_parts(crop, i, count), farm);
        }
    }
    for (name, title, _) in FLOWERS {
        let farm = Farm { plant: true, flower: true, ..Farm::new(name, 0) };
        reg(b, title, &bloom(name, if name == "sunflower" { 13. } else { 8. }), farm);
    }
    for (name, title, h) in [("tall_grass", "Высокая трава", 12.), ("fern", "Папоротник", 7.), ("bush", "Ягодный куст", 9.)]
    {
        let art = match name {
            "fern" => "frond",
            "bush" => "shrub",
            _ => "wild",
        };
        let mut p = vec![
            part([4., 0., 6., 5., h - 2., 8.], art),
            part([8., 0., 8., 9., h, 10.], art),
            part([11., 0., 5., 12., h - 3., 7.], art),
        ];
        if name != "tall_grass" {
            p.push(part([2., 3., 5., 14., 6., 9.], art));
            p.push(part([6., 4., 2., 10., 7., 14.], art));
        }
        if name == "bush" {
            p.push(part([4., 5., 4., 6., 7., 6.], "fruit"));
            p.push(part([9., 6., 10., 11., 8., 12.], "fruit"));
        }
        reg(b, title, &p, Farm { plant: true, ..Farm::new(name, 0) });
    }
    let bind = |y: f64, t| part([0.8, y, 0.8, 15.2, y + 1., 15.2], t);
    reg(
        b,
        "Тюк сена",
        &[part3([1., 0., 1., 15., 16., 15.], "haySide", "hayEnd", "hayEnd"), bind(3., "twine"), bind(12., "twine")],
        Farm::new("hay", 0),
    );
    reg(
        b,
        "Бочка",
        &[
            part3([1., 0., 1., 15., 16., 15.], "cask", "lid", "lid"),
            bind(2., "band"),
            bind(12., "band"),
            part([3., 16., 3., 13., 16.1, 13.], "lid"),
            part([7., 8., 15., 9., 10., 16.], "tap"),
        ],
        Farm::new("barrel", 0),
    );
    for (item, title) in [("composter", "Компостер"), ("trough", "Кормушка")] {
        let trough = item == "trough";
        let (h, z, board) = if trough { (7., 4., "cedar") } else { (15., 1., "slats") };
        for n in 0..=4 {
            let mut p = vec![
                part([1., 0., z, 15., 2., 16. - z], board),
                part([1., 2., z, 15., h, z + 1.], board),
                part([1., 2., 15. - z, 15., h, 16. - z], board),
                part([1., 2., z + 1., 2., h, 15. - z], board),
                part([14., 2., z + 1., 15., h, 15. - z], board),
            ];
            if n != 0 {
                let full = 2. + ((h - 2.) * f64::from(n)) / 4.;
                p.push(part([2., 2., z + 1., 14., full, 15. - z], if trough { "feed" } else { "compost" }));
            }
            reg(b, title, &p, Farm::new(item, 0));
        }
    }
    for flower in [None, Some("daisy"), Some("poppy"), Some("cornflower"), Some("sunflower")] {
        let mut p = vec![
            part([5., 0., 5., 11., 5., 11.], "terracotta"),
            part([4., 4., 4., 12., 6., 12.], "glaze"),
            part([5., 6., 5., 11., 6.2, 11.], "humus"),
        ];
        if let Some(name) = flower {
            p.extend(bloom(name, 6.).map(|q| {
                let [x, y, z, x1, y1, z1] = q.v;
                Part { v: [x, y + 6., z, x1, y1 + 6., z1], ..q }
            }));
        }
        reg(b, "Цветочный горшок", &p, Farm { potted: flower, ..Farm::new("pot", 0) });
    }
    reg(
        b,
        "Чучело",
        &[
            part([7., 0., 7., 9., 16., 9.], "pole"),
            part([3., 9., 4., 13., 16., 12.], "smock"),
            part([3., 12., 3.8, 13., 13., 12.2], "twine"),
        ],
        Farm::new("scarecrow", 0),
    );
    for n in 0..3 {
        let n = f64::from(n);
        let p = [
            part([0., 1., 7., 16., 3., 9.], "pole"),
            part([4., 0., 4., 12., 4., 12.], "scarf"),
            part([4., 4., 4., 12., 12., 12.], "sacking"),
            part([1., 12., 2., 15., 13., 14.], "brim"),
            part([4., 13., 4., 12., 16., 12.], "crown"),
            part([5., 8., 12., 6., 10., 13.], "stitch"),
            part([10., 8., 12., 11., 10. - n * 0.5, 13.], "stitch"),
            part([6., 5. + n, 12., 10., 6. + n, 13.], "stitch"),
            part([7., 7., 12., 9., 8., 14.], "root"),
        ];
        reg(b, "Чучело", &p, Farm { top: true, ..Farm::new("scarecrow", 0) });
    }
}

/// Последнее состояние предмета (спелая культура) — для генератора мира
pub fn last(item: &str) -> Id {
    *super::tables().ids[item].last().unwrap()
}
