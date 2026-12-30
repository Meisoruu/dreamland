//! Жажда, отравление, вода и костёр. Считает сервер (он же сохраняет), игра показывает шкалы и применяет урон.
//! Урон — в половинках сердца: у игрока 20.

pub mod air;
pub mod burning;
pub mod fuel;

use serde_json::{Value, json};

use crate::blocks::{Id, SPRING_WATER, WATER, is_water};
use crate::js;
use crate::math::{Mulberry32, clamp, round};

#[derive(Clone, Debug)]
pub struct Thirst {
    /// Полная шкала: 10 капель
    pub max: f64,
    /// Стоя на месте: −1 единица за столько секунд
    pub seconds_per_unit: f64,
    /// Бег, пустыня и отравление — во столько раз быстрее
    pub sprint: f64,
    pub desert: f64,
    pub poisoned: f64,
    /// На нуле — по столько секунд между уронами
    pub damage_every: f64,
    pub damage: i32,
    /// Ниже этого здоровья жажда не опускает: сама жажда не убивает
    pub damage_floor: i32,
    /// Выше этой доли шкалы здоровье восстанавливается как обычно, ниже — во столько раз медленнее
    pub regen_full: f64,
    pub regen_slow: f64,
}

#[derive(Clone, Debug)]
pub struct Drink {
    /// Сколько секунд вторая рука открывает бутылку: пить — после
    pub open_time: f64,
    /// Сколько держать бутылку, с
    pub hold_time: f64,
    /// Единиц жажды за бутылку
    pub bottle_gain: f64,
    /// Один глоток прямо из воды, с
    pub sip_time: f64,
    pub sip_gain: f64,
    /// Морская вода не утоляет, а сушит
    pub salt_sip_gain: f64,
    /// Сервер принимает «выпил», если прошло не меньше slack × положенного времени минус lag мс
    pub slack: f64,
    pub lag: f64,
}

#[derive(Clone, Debug)]
pub struct Poison {
    pub chance_bottle: f64,
    pub chance_sip: f64,
    /// Новое отравление продлевает до полного, а не складывается
    pub duration: f64,
    pub damage_every: f64,
    pub damage: i32,
    /// Отравление не убивает
    pub damage_floor: i32,
}

#[derive(Clone, Debug)]
pub struct Fall {
    /// С этой высоты больно, и ещё по damage за каждый следующий блок
    pub height: i32,
    pub damage: i32,
}

#[derive(Clone, Debug)]
pub struct Air {
    pub seconds: f64,
    pub damage: i32,
    pub every: f64,
    pub regain: f64,
    pub bubbles: i32,
    pub bubble_every: f64,
}

#[derive(Clone, Debug)]
pub struct Fire {
    /// Секунд горения костра от одной штуки топлива
    pub fuel: &'static [(&'static str, f64)],
    /// Больше запаса в костёр не набрать, с
    pub max_burn: f64,
    /// Вскипятить бутылку грязной воды, с
    pub boil_time: f64,
    /// Отошёл от костра дальше — кипячение сбрасывается
    pub boil_range: f64,
    pub contact_damage: i32,
    pub contact_every: f64,
    /// Сколько игрок горит после касания, с
    pub burn_seconds: f64,
    pub burn_damage: i32,
    pub burn_every: f64,
    /// Чтобы касание верхней грани тоже считалось
    pub touch_epsilon: f64,
    /// Мокрый после установки в воду костёр нельзя зажечь сразу
    pub wet_placement_dry_seconds: f64,
}

/// Все числа выживания; в проверках — копия с изменениями
#[derive(Clone, Debug)]
pub struct Survival {
    pub thirst: Thirst,
    pub drink: Drink,
    pub poison: Poison,
    pub fall: Fall,
    pub air: Air,
    pub fire: Fire,
    /// Бутылок в одной стопке
    pub bottle_stack: u32,
    /// Действий «набрать воду / подбросить топливо / кипятить» в секунду — не больше
    pub use_rate: f64,
}

pub static SURVIVAL: Survival = Survival {
    thirst: Thirst {
        max: 20.0,
        seconds_per_unit: 60.0,
        sprint: 2.5,
        desert: 1.5,
        poisoned: 2.0,
        damage_every: 4.0,
        damage: 1,
        damage_floor: 2,
        regen_full: 0.7,
        regen_slow: 0.5,
    },
    drink: Drink {
        open_time: 0.5,
        hold_time: 1.2,
        bottle_gain: 6.0,
        sip_time: 0.5,
        sip_gain: 1.0,
        salt_sip_gain: -1.0,
        slack: 0.8,
        lag: 150.0,
    },
    poison: Poison { chance_bottle: 0.7, chance_sip: 0.7, duration: 15.0, damage_every: 2.0, damage: 1, damage_floor: 1 },
    fall: Fall { height: 4, damage: 1 },
    air: Air { seconds: 15.0, damage: 2, every: 1.0, regain: 1.0, bubbles: 10, bubble_every: 0.3 },
    fire: Fire {
        fuel: &[
            ("stick", 15.0),
            ("planks", 45.0),
            ("log", 90.0),
            ("birch_log", 90.0),
            ("spruce_log", 90.0),
            ("acacia_log", 90.0),
            ("coal", 180.0),
        ],
        max_burn: 600.0,
        boil_time: 8.0,
        boil_range: 4.0,
        contact_damage: 1,
        contact_every: 0.5,
        burn_seconds: 5.0,
        burn_damage: 1,
        burn_every: 1.0,
        touch_epsilon: 0.02,
        wet_placement_dry_seconds: 2.0,
    },
    bottle_stack: 16,
    use_rate: 6.0,
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cause {
    Thirst,
    Poison,
    Hunger,
}

impl Cause {
    pub fn name(self) -> &'static str {
        match self {
            Self::Thirst => "thirst",
            Self::Poison => "poison",
            Self::Hunger => "hunger",
        }
    }

    pub fn find(name: &str) -> Option<Self> {
        [Self::Thirst, Self::Poison, Self::Hunger].into_iter().find(|c| c.name() == name)
    }
}

/// Снять amount половинок сердца, но не ниже floor
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Harm {
    pub cause: Cause,
    pub amount: i32,
    pub floor: i32,
}

/// Жажда и отравление игрока
#[derive(Clone, Debug, PartialEq)]
pub struct Needs {
    /// 0…max, убывает плавно
    pub thirst: f64,
    /// Секунд отравления осталось
    pub poison: f64,
    /// Сколько секунд накоплено до следующего урона
    pub thirst_t: f64,
    pub poison_t: f64,
}

/// Как игрок тратит воду: бежит, в пустыне
#[derive(Clone, Copy, Default, Debug)]
pub struct Effort {
    pub sprint: bool,
    pub desert: bool,
}

impl Needs {
    pub fn new(cfg: &Survival) -> Self {
        Self { thirst: cfg.thirst.max, poison: 0.0, thirst_t: 0.0, poison_t: 0.0 }
    }

    /// Шаг времени. Возвращает уроны, которые надо нанести (обычно пусто)
    pub fn step(&mut self, dt: f64, effort: Effort, cfg: &Survival) -> Vec<Harm> {
        let mut out = Vec::new();
        if dt.is_nan() || dt <= 0.0 {
            return out;
        }
        let poisoned = self.poison > 0.0;
        self.thirst = (self.thirst - thirst_rate(effort, poisoned, cfg) * dt).max(0.0);
        if self.thirst <= 0.0 {
            self.thirst_t += dt;
            while self.thirst_t >= cfg.thirst.damage_every {
                self.thirst_t -= cfg.thirst.damage_every;
                out.push(Harm { cause: Cause::Thirst, amount: cfg.thirst.damage, floor: cfg.thirst.damage_floor });
            }
        } else {
            self.thirst_t = 0.0;
        }
        if poisoned {
            // Урон — только пока отравление действует
            let step = dt.min(self.poison);
            self.poison = (self.poison - dt).max(0.0);
            self.poison_t += step;
            while self.poison_t >= cfg.poison.damage_every - 1e-9 {
                self.poison_t -= cfg.poison.damage_every;
                out.push(Harm { cause: Cause::Poison, amount: cfg.poison.damage, floor: cfg.poison.damage_floor });
            }
            if self.poison <= 0.0 {
                self.poison_t = 0.0;
            }
        }
        out
    }

    /// Отравиться: действие — снова полное, ритм урона не сбивается
    pub fn poison(&mut self, cfg: &Survival) {
        if self.poison <= 0.0 {
            self.poison_t = 0.0;
        }
        self.poison = cfg.poison.duration;
    }

    fn gain(&mut self, units: f64, cfg: &Survival) {
        self.thirst = clamp(self.thirst + units, 0.0, cfg.thirst.max);
        if self.thirst > 0.0 {
            self.thirst_t = 0.0;
        }
    }

    /// Выпить бутылку. true — отравился
    pub fn drink(&mut self, dirty: bool, random: &mut Mulberry32, cfg: &Survival) -> bool {
        self.gain(cfg.drink.bottle_gain, cfg);
        let sick = dirty && random.next() < cfg.poison.chance_bottle;
        if sick {
            self.poison(cfg);
        }
        sick
    }

    /// Глоток прямо из воды. true — отравился
    pub fn sip(&mut self, water: Water, random: &mut Mulberry32, cfg: &Survival) -> bool {
        if water == Water::Salt {
            self.gain(cfg.drink.salt_sip_gain, cfg);
            return false;
        }
        self.gain(cfg.drink.sip_gain, cfg);
        let sick = water == Water::Fresh && random.next() < cfg.poison.chance_sip;
        if sick {
            self.poison(cfg);
        }
        sick
    }

    /// Сохранение и сеть: с одним знаком после запятой
    pub fn pack(&self) -> Value {
        let tenths = |v: f64| js::num(round(v * 10.0) / 10.0);
        json!({ "th": tenths(self.thirst), "ps": tenths(self.poison) })
    }

    /// Из сохранения или сети; в старых сохранениях нет — полная шкала, здоров
    pub fn unpack(raw: &Value, cfg: &Survival) -> Self {
        let mut n = Self::new(cfg);
        if let Some(th) = raw["th"].as_f64() {
            n.thirst = clamp(th, 0.0, cfg.thirst.max);
        }
        if let Some(ps) = raw["ps"].as_f64() {
            n.poison = clamp(ps, 0.0, cfg.poison.duration);
        }
        n
    }
}

/// Сколько единиц жажды уходит в секунду
pub fn thirst_rate(effort: Effort, poisoned: bool, cfg: &Survival) -> f64 {
    let mut k = 1.0;
    for (on, times) in [(effort.sprint, cfg.thirst.sprint), (effort.desert, cfg.thirst.desert), (poisoned, cfg.thirst.poisoned)] {
        if on {
            k *= times;
        }
    }
    k / cfg.thirst.seconds_per_unit
}

/// Какая вода: родниковая безопасна, обычная может отравить, морская сушит
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Water {
    Spring,
    Fresh,
    Salt,
}

/// sea — столбец над океанским дном материка: обычная вода там морская
pub fn water_kind(id: Id, sea: bool) -> Option<Water> {
    if id == SPRING_WATER {
        Some(Water::Spring)
    } else if !is_water(id) {
        None
    } else if id == WATER && sea {
        Some(Water::Salt)
    } else {
        Some(Water::Fresh)
    }
}

/// Что окажется в бутылке: родник — чистая, любая другая — грязная
pub fn bottle_from(id: Id) -> Option<&'static str> {
    match water_kind(id, false)? {
        Water::Spring => Some("bottle_clean"),
        _ => Some("bottle_dirty"),
    }
}

/// Урон без смерти: не ниже floor, уже ниже — не трогать
pub fn apply_harm(hp: i32, amount: i32, floor: i32) -> i32 {
    if hp <= floor { hp } else { floor.max(hp - amount) }
}

/// Урон от падения с высоты blocks. 0.01 — запас: ноги стоят на 0.0001 выше блока
pub fn fall_damage(blocks: f64) -> i32 {
    let f = &SURVIVAL.fall;
    ((blocks + 0.01).floor() as i32 - f.height + 1).max(0) * f.damage
}

/// Восстановление здоровья: 1 — как обычно, 0 — не восстанавливается. active — жажда включена
pub fn regen_factor(thirst: f64, active: bool, cfg: &Survival) -> f64 {
    if !active {
        1.0
    } else if thirst <= 0.0 {
        0.0
    } else if thirst / cfg.thirst.max > cfg.thirst.regen_full {
        1.0
    } else {
        cfg.thirst.regen_slow
    }
}

/// Шкала жажды: у каждой капли 0, 1 или 2 половинки. Первая половинка пропадает, когда ушла целая единица
pub fn thirst_icons(thirst: f64, cfg: &Survival) -> Vec<u8> {
    let units = (clamp(thirst, 0.0, cfg.thirst.max) - 1e-6).ceil() as i32;
    (0..(cfg.thirst.max / 2.0) as i32).map(|i| (units - i * 2).clamp(0, 2) as u8).collect()
}

/// Костёр: подбросить топливо на seconds секунд. until — когда погаснет, мс. Горит — запас прибавляется
pub fn add_fuel(until: f64, now: f64, seconds: f64, cfg: &Survival) -> f64 {
    (now + cfg.fire.max_burn * 1000.0).min(now.max(until) + seconds * 1000.0)
}

/// Кипячение: готово, ждём, костёр погас, игрок отошёл
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Boil {
    Done,
    Wait,
    Fire,
    Far,
}

pub fn boil_state(start: f64, now: f64, lit: bool, dist: f64, cfg: &Survival) -> Boil {
    if !lit {
        Boil::Fire
    } else if dist.is_nan() || dist > cfg.fire.boil_range {
        Boil::Far
    } else if now - start >= cfg.fire.boil_time * 1000.0 {
        Boil::Done
    } else {
        Boil::Wait
    }
}

/// Удерживание принято сервером? started — когда началось, мс; need — сколько нужно, с
pub fn held_long_enough(started: f64, now: f64, need: f64, cfg: &Survival) -> bool {
    now - started >= need * 1000.0 * cfg.drink.slack - cfg.drink.lag
}
