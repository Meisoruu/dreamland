//! Какой звук чему принадлежит: материал блока, шаги по пройденному пути, громкость с расстоянием. Сам звук — дело
//! того, кто забирает [`crate::session::Cue`].

use dreamland_core::blocks::{
    AIR, CACTUS, CAMPFIRE, CAMPFIRE_LIT, DIRT, GLASS, GRASS, GRAVEL, Id, LEAVES, PLANKS, SAND, SNOW, SNOWY_GRASS, WOOL, is_water,
    tables,
};
use dreamland_core::mobs::enemies::Kind;

/// Материал: по нему выбирается звук шага, стука, поломки и установки
pub fn material(id: Id) -> Option<&'static str> {
    if is_water(id) {
        return Some("water");
    }
    let t = tables();
    let i = id as usize;
    let name = t.blocks.get(i)?.name.as_str();
    if t.log_kind[i] != 0 || matches!(name, "workbench" | "campfire_wet") {
        return Some("wood");
    }
    let known = match name {
        "clay" | "rooted_dirt" | "podzol" | "mud" | "clay_red" | "clay_orange" | "clay_pale" => "dirt",
        "snowy_grass" | "snow" => "wool",
        _ if dreamland_core::blocks::land::snow_depth(id).is_some() => "wool",
        "ice" => "glass",
        "dry_grass" | "bog_grass" => "grass",
        "red_sand" => "sand",
        "birch_leaves" | "spruce_leaves" | "snowy_leaves" | "acacia_leaves" | "willow_leaves" => "leaves",
        _ if name.starts_with("roots") => "leaves",
        _ => "",
    };
    if !known.is_empty() {
        return Some(known);
    }
    if let Some(f) = &t.farm[i] {
        return Some(if f.plant {
            "leaves"
        } else if f.soil {
            "dirt"
        } else {
            "wood"
        });
    }
    if let Some(h) = &t.home[i] {
        return Some(if h.item.starts_with("stone") {
            "stone"
        } else if h.rug || h.item == "bed" {
            "wool"
        } else {
            "wood"
        });
    }
    Some(match id {
        AIR => return None,
        GRASS => "grass",
        DIRT => "dirt",
        SAND => "sand",
        GRAVEL => "gravel",
        CACTUS => "cactus",
        PLANKS | CAMPFIRE | CAMPFIRE_LIT => "wood",
        LEAVES => "leaves",
        GLASS => "glass",
        WOOL => "wool",
        _ => "stone",
    })
}

const MATERIALS: [&str; 10] = ["cactus", "dirt", "glass", "grass", "gravel", "leaves", "sand", "stone", "wood", "wool"];

/// Все записанные звуки
pub const BANK: [&str; 114] = [
    "airPop",
    "barrel",
    "bird",
    "bleat",
    "boil",
    "boilDone",
    "break:cactus",
    "break:dirt",
    "break:glass",
    "break:grass",
    "break:gravel",
    "break:leaves",
    "break:sand",
    "break:stone",
    "break:wood",
    "break:wool",
    "calf",
    "cascade",
    "catch",
    "cavern",
    "chew",
    "chick",
    "close",
    "cluck",
    "crackle",
    "crag_idle",
    "crag_ready",
    "crag_step",
    "crag_strike",
    "cricket",
    "crunch",
    "door",
    "drink",
    "dusk_idle",
    "dusk_ready",
    "dusk_step",
    "dusk_strike",
    "fill",
    "fizzle",
    "gate",
    "grow",
    "hit:cactus",
    "hit:dirt",
    "hit:glass",
    "hit:grass",
    "hit:gravel",
    "hit:leaves",
    "hit:sand",
    "hit:stone",
    "hit:wood",
    "hit:wool",
    "hoe",
    "hurt",
    "ignite",
    "jump",
    "lamb",
    "land",
    "moo",
    "open",
    "panel",
    "pickup",
    "place:cactus",
    "place:dirt",
    "place:glass",
    "place:grass",
    "place:gravel",
    "place:leaves",
    "place:sand",
    "place:stone",
    "place:wood",
    "place:wool",
    "poison",
    "rain",
    "rainWood",
    "rustle_idle",
    "rustle_land",
    "rustle_ready",
    "rustle_step",
    "rustle_strike",
    "shear",
    "sheepHurt",
    "sip",
    "sizzle",
    "skeleton_blade",
    "skeleton_bone",
    "skeleton_death",
    "skeleton_idle",
    "skeleton_ready",
    "skeleton_rise",
    "skeleton_step",
    "skeleton_strike",
    "skeleton_swing",
    "snore",
    "splash",
    "step:cactus",
    "step:dirt",
    "step:glass",
    "step:grass",
    "step:gravel",
    "step:leaves",
    "step:sand",
    "step:snow",
    "step:stone",
    "step:wood",
    "step:wool",
    "swim",
    "swing",
    "thunder",
    "timber",
    "toolBreak",
    "toss",
    "transfer",
    "water",
    "wind",
];

/// Звук с таким именем
pub fn known(name: &str) -> Option<&'static str> {
    BANK.iter().copied().find(|n| *n == name)
}

/// Голос врага; не у всякого события он есть
pub fn foe(kind: Kind, event: &str) -> Option<&'static str> {
    if kind == Kind::Bear {
        let (_, name) = BEAR.iter().find(|b| b.0 == event)?;
        return Some(name);
    }
    BANK.iter().copied().find(|n| n.strip_prefix(kind.key()).and_then(|n| n.strip_prefix('_')) == Some(event))
}

/// Своих записей у медведя нет: чужие, но ниже и медленнее
const BEAR: [(&str, &str); 6] = [
    ("idle", "rustle_idle"),
    ("roar", "rustle_ready"),
    ("step", "dusk_step"),
    ("ready", "swing"),
    ("strike", "rustle_strike"),
    ("death", "rustle_land"),
];

/// Во сколько раз быстрее записи звучит голос врага
pub fn foe_rate(kind: Kind, event: &str) -> f64 {
    match (kind, event) {
        (Kind::Bear, "roar") => 0.53,
        (Kind::Bear, _) => 0.78,
        _ => 1.0,
    }
}

macro_rules! by_material {
    ($($action:ident: $word:literal),*) => { $(
        pub fn $action(id: Id) -> Option<&'static str> {
            const NAMES: [&str; 10] = [
                concat!($word, ":cactus"), concat!($word, ":dirt"), concat!($word, ":glass"), concat!($word, ":grass"),
                concat!($word, ":gravel"), concat!($word, ":leaves"), concat!($word, ":sand"), concat!($word, ":stone"),
                concat!($word, ":wood"), concat!($word, ":wool"),
            ];
            let m = material(id).filter(|&m| m != "water")?;
            // Материала без своей записи нет — звучит как камень
            NAMES.get(MATERIALS.iter().position(|&n| n == m).unwrap_or(7)).copied()
        }
    )* };
}
by_material!(hit: "hit", tread: "step", place: "place", shatter: "break");

/// Шаг: у снега свой хруст, остальные звуки у него как у шерсти
pub fn step(id: Id) -> Option<&'static str> {
    if matches!(id, SNOW | SNOWY_GRASS) || dreamland_core::blocks::land::snow_depth(id).is_some() {
        Some("step:snow")
    } else {
        tread(id)
    }
}

/// Сломали блок
pub fn broken(id: Id) -> Option<&'static str> {
    if is_water(id) { Some("splash") } else { shatter(id) }
}

/// Чужое действие на расстоянии `d`: рядом 1, плавно до нуля
pub fn fade(d: f64) -> f64 {
    fade_to(d, 16.0)
}

pub fn fade_to(d: f64, far: f64) -> f64 {
    if (0.0..far).contains(&d) { (1.0 - d / far).powi(2) } else { 0.0 }
}

/// Громкость из настроек → множитель. Кривая на слух: половина ползунка — примерно вдвое тише
pub fn gain(volume: f64) -> f64 {
    let v = if volume.is_finite() { volume.clamp(0.0, 1.0) } else { 0.0 };
    v * v
}

/// Какой ползунок настроек отвечает за звук
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Group {
    /// Ломают, ставят, открывают, обрабатывают
    Blocks,
    /// Шаги, удары, еда, вещи в руках
    Players,
    /// Природа, огонь, вода, животные и враги
    World,
    /// Погода: свою громкость она получает там, где рождается
    Weather,
}

pub fn group(name: &str) -> Group {
    if ["hit:", "break:", "place:"].iter().any(|s| name.starts_with(s)) {
        return Group::Blocks;
    }
    if name.starts_with("step:") {
        return Group::Players;
    }
    match name {
        "barrel" | "close" | "door" | "gate" | "grow" | "hoe" | "ignite" | "open" | "timber" => Group::Blocks,
        "airPop" | "catch" | "chew" | "crunch" | "drink" | "fill" | "hurt" | "jump" | "land" | "pickup" | "poison" | "shear"
        | "sip" | "snore" | "splash" | "swim" | "swing" | "toolBreak" | "toss" | "transfer" => Group::Players,
        "bird" | "cricket" | "rain" | "rainWood" | "sizzle" | "thunder" | "wind" => Group::Weather,
        _ => Group::World,
    }
}

const STRIDE: f64 = 1.7;

/// Шаги по пройденному пути: на земле, не в полёте и не в воде
#[derive(Clone, Debug)]
pub struct Steps {
    dist: f64,
}

impl Default for Steps {
    fn default() -> Self {
        Self { dist: STRIDE * 0.6 } // первый шаг — вскоре после начала движения
    }
}

impl Steps {
    /// true — пора сыграть шаг
    pub fn walk(&mut self, distance: f64, on_foot: bool) -> bool {
        if !on_foot {
            *self = Self::default();
            return false;
        }
        if distance.is_nan() || distance <= 0.0 {
            return false;
        }
        self.dist += distance;
        if self.dist < STRIDE {
            return false;
        }
        self.dist -= STRIDE;
        if self.dist > STRIDE {
            self.dist = 0.0; // рывок (перенос, откат) — один шаг, а не очередь
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use dreamland_core::blocks::{LOG, STONE, WATER};

    use super::*;

    #[test]
    fn every_slider_has_its_sounds() {
        assert_eq!((group("break:stone"), group("door")), (Group::Blocks, Group::Blocks));
        assert_eq!((group("step:snow"), group("hurt")), (Group::Players, Group::Players));
        assert_eq!((group("crag_step"), group("crackle"), group("wind")), (Group::World, Group::World, Group::Weather));
    }

    #[test]
    fn names_and_steps() {
        assert_eq!((hit(STONE), step(GRASS), place(LOG)), (Some("hit:stone"), Some("step:grass"), Some("place:wood")));
        assert_eq!((step(SNOW), step(SNOWY_GRASS), step(WOOL)), (Some("step:snow"), Some("step:snow"), Some("step:wool")));
        assert_eq!((broken(WATER), hit(WATER), hit(AIR)), (Some("splash"), None, None));
        let mut s = Steps::default();
        let n = (0..100).filter(|_| s.walk(0.17, true)).count();
        assert_eq!(n, 10); // 17 блоков и 0,6 шага в запасе
        assert!(!s.walk(1.0, false));
        assert_eq!((fade(0.0), fade(16.0), fade(8.0)), (1.0, 0.0, 0.25));
    }
}
