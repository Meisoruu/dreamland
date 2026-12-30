//! Снаряжение: четыре ячейки — голова, тело, ноги, ступни. Это не броня с процентами защиты: каждая вещь меняет
//! то, что умеет игрок.

use serde_json::Value;

use super::Item;
use crate::survival::Fire;

pub const WORN_NAMES: [&str; 4] = ["Голова", "Тело", "Ноги", "Ступни"];
/// Ячеек в карманах штанов
pub const POCKETS: usize = 9;

/// Вещь. Умения, которых нет, — обычные: множители 1, остальное выключено
pub struct Gear {
    pub id: &'static str,
    pub title: &'static str,
    /// Ячейка: 0 — голова … 3 — ступни
    pub at: u8,
    pub hint: &'static str,
    /// Светит: уровень света (факел — 12) и оттенок
    pub light: Option<(u8, [f64; 3])>,
    /// Во сколько раз ближе враги замечают; во сколько раз ближе слышат бег и прыжки
    pub sight: f64,
    pub noise: f64,
    /// Во сколько раз быстрее шаг и бег
    pub speed: f64,
    /// Доля урона, которая проходит (врагов и игроков), и доля отбрасывания
    pub armor: f64,
    pub push: f64,
    /// Не горит, костёр не жжёт, лава жжёт реже
    pub fireproof: bool,
    pub pockets: bool,
    /// Звук, когда надели
    pub sound: &'static str,
    /// Рецепт верстака
    pub needs: &'static [(&'static str, u32)],
}

const PLAIN: Gear = Gear {
    id: "",
    title: "",
    at: 0,
    hint: "",
    light: None,
    sight: 1.0,
    noise: 1.0,
    speed: 1.0,
    armor: 1.0,
    push: 1.0,
    fireproof: false,
    pockets: false,
    sound: "place:wool",
    needs: &[],
};

pub static GEAR: [Gear; 5] = [
    Gear {
        id: "miner_helmet",
        title: "Шахтёрская каска",
        hint: "Светит как факел, рука свободна",
        light: Some((12, [0.78, 0.94, 1.0])),
        sound: "place:stone",
        needs: &[("copper_ingot", 4), ("lantern", 1), ("glass", 1)],
        ..PLAIN
    },
    Gear {
        id: "pelt_cloak",
        title: "Плащ из шкур",
        at: 1,
        hint: "Враги замечают вас почти вдвое ближе",
        sight: 0.55,
        needs: &[("pelt", 4), ("leather", 2)],
        ..PLAIN
    },
    Gear {
        id: "obsidian_plate",
        title: "Обсидиановый панцирь",
        at: 1,
        hint: "Удары вдвое слабее, огонь не жжёт, но вы медленнее",
        armor: 0.5,
        push: 0.5,
        fireproof: true,
        speed: 0.85,
        sound: "place:stone",
        needs: &[("obsidian", 6), ("leather", 3)],
        ..PLAIN
    },
    Gear {
        id: "pocket_pants",
        title: "Штаны с карманами",
        at: 2,
        hint: "Ещё девять ячеек для вещей",
        pockets: true,
        needs: &[("leather", 6)],
        ..PLAIN
    },
    Gear {
        id: "feather_boots",
        title: "Сапоги с перьями",
        at: 3,
        hint: "Бег и шаг быстрее, враги хуже вас слышат",
        speed: 1.15,
        noise: 0.5,
        needs: &[("feather", 6), ("leather", 3)],
        ..PLAIN
    },
];

/// Надетое: голова, тело, ноги, ступни
pub type Worn = [Option<Item>; 4];

pub fn of(item: Item) -> Option<&'static Gear> {
    item.info().wear?;
    GEAR.iter().find(|g| g.id == item.name())
}

/// Что дают вместе надетые вещи
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Abilities {
    /// Вещь, которая светит
    pub light: Option<Item>,
    pub sight: f64,
    pub noise: f64,
    pub speed: f64,
    pub armor: f64,
    pub push: f64,
    pub fireproof: bool,
    pub pockets: bool,
}

pub const NOTHING: Abilities =
    Abilities { light: None, sight: 1.0, noise: 1.0, speed: 1.0, armor: 1.0, push: 1.0, fireproof: false, pockets: false };

pub fn abilities(worn: &Worn) -> Abilities {
    let mut sum = NOTHING;
    for &item in worn.iter().flatten() {
        let Some(g) = of(item) else { continue };
        sum.sight *= g.sight;
        sum.noise *= g.noise;
        sum.speed *= g.speed;
        sum.armor *= g.armor;
        sum.push *= g.push;
        if g.light.is_some() {
            sum.light = Some(item);
        }
        sum.fireproof |= g.fireproof;
        sum.pockets |= g.pockets;
    }
    sum
}

/// Список надетого из сети: четыре места, на каждом — своя вещь или ничего
pub fn clean_worn(raw: &Value) -> Worn {
    std::array::from_fn(|k| {
        let item = Item::find(raw.get(k)?.as_str()?)?;
        (item.info().wear == Some(k as u8)).then_some(item)
    })
}

/// Урон после панциря: хотя бы половинка сердца проходит всегда
pub fn softened(amount: i32, able: &Abilities) -> i32 {
    if able.armor == 1.0 { amount } else { ((f64::from(amount) * able.armor).ceil() as i32).max(1) }
}

/// Правила горения: в панцире игрок не загорается, а лава жжёт втрое реже
pub fn fire_rules(able: &Abilities, cfg: &Fire) -> Fire {
    let mut cfg = cfg.clone();
    if able.fireproof {
        cfg.burn_seconds = 0.0;
        cfg.contact_every *= 3.0;
    }
    cfg
}
