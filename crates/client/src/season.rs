//! Погода, сытость и еда. Погоду и сытость присылает сервер, здесь — плавные переходы и трапеза в руке.

use dreamland_core::items::Item;
use dreamland_core::math::exp;
use dreamland_core::protocol::from_client::FarmOp;
use dreamland_core::sky::Sky as Colors;
use dreamland_core::sky::clouds::Sky;

/// Откусить: первый раз, потом каждые столько секунд; доел
pub const FIRST_BITE: f64 = 0.2;
pub const BITE: f64 = 0.38;
pub const MEAL: f64 = 1.35;

/// Облачность и осадки по погоде 0…5
const CLOUD: [f64; 6] = [0.0, 0.0, 0.65, 0.77, 0.89, 0.98];
const RAIN: [f64; 6] = [0.0, 0.0, 0.0, 0.28, 0.78, 1.0];

#[derive(Clone, Copy, Debug)]
struct Meal {
    item: Item,
    slot: usize,
    t: f64,
    next: f64,
    done: bool,
}

#[derive(Clone, Debug)]
pub struct Season {
    /// 0 — ясно, 1 — обычная, 2 — пасмурно, 3…5 — дождь, ливень, гроза
    pub weather: u8,
    pub clear: f64,
    pub cloud: f64,
    pub rain: f64,
    /// 0 — дождь, 1 — снег
    pub frost: f64,
    /// Вспышка молнии
    pub flash: f64,
    /// Голод действует; сколько сытости, 0…20
    pub on: bool,
    pub food: i32,
    meal: Option<Meal>,
}

impl Default for Season {
    fn default() -> Self {
        Self { weather: 1, clear: 0.0, cloud: 0.0, rain: 0.0, frost: 0.0, flash: 0.0, on: false, food: 20, meal: None }
    }
}

/// Что сделать из-за еды
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Bite {
    Send(usize, FarmOp),
    /// Жуёт: звук и крошки
    Chew(Item),
}

impl Season {
    /// Проголодался: сам не лечится; совсем — не бегает
    pub fn hungry(&self) -> bool {
        self.on && self.food < 16
    }
    pub fn exhausted(&self) -> bool {
        self.on && self.food <= 5
    }

    pub fn update(&mut self, dt: f64, cold: bool) {
        let k = 1.0 - exp(-dt * 0.65);
        let i = usize::from(self.weather.min(5));
        self.clear += (f64::from(u8::from(self.weather == 0)) - self.clear) * k;
        self.cloud += (CLOUD[i] - self.cloud) * k;
        self.rain += (RAIN[i] - self.rain) * k;
        self.frost += (f64::from(u8::from(cold)) - self.frost) * k;
    }

    /// Облачность с погодой
    pub fn cover(&self, c: f64) -> f64 {
        (c * (1.0 - self.cloud) + self.cloud) * (1.0 - self.clear)
    }

    /// Дождь темнит небо и прячет солнце, молния на миг всё освещает
    pub fn shade(&self, sky: &mut Colors) {
        let dim = |c: &mut [f64; 3], k: f64| c.iter_mut().for_each(|c| *c *= 1.0 - k * self.rain + self.flash);
        dim(&mut sky.zenith, 0.73);
        dim(&mut sky.horizon, 0.54);
        sky.sun_visible *= 1.0 - self.rain;
    }

    pub fn sky(&self, s: &Sky) -> Sky {
        let mut out = *s;
        if self.cloud > 0.005 || self.clear > 0.005 {
            out.cover.value = self.cover(s.cover.value);
            (out.cover.fixed, out.cover.from) = (true, None);
        }
        out
    }

    /// Держит еду у рта прямо сейчас
    pub fn eating(&self) -> Option<Item> {
        self.meal.filter(|m| !m.done).map(|m| m.item)
    }

    /// Что и сколько секунд ест
    pub fn meal(&self) -> Option<(Item, f64)> {
        self.meal.filter(|m| !m.done).map(|m| (m.item, m.t))
    }

    /// Каждый кадр; `food` — что ест, пока зажато взаимодействие
    pub fn eat(&mut self, dt: f64, food: Option<Item>, slot: usize) -> Vec<Bite> {
        let mut out = Vec::new();
        if let Some(m) = self.meal
            && (m.slot != slot || food != Some(m.item))
        {
            if !m.done {
                out.push(Bite::Send(slot, FarmOp::Cancel));
            }
            self.meal = None;
        }
        let Some(item) = food else { return out };
        let m = self.meal.get_or_insert_with(|| {
            out.push(Bite::Send(slot, FarmOp::Eat));
            Meal { item, slot, t: 0.0, next: FIRST_BITE, done: false }
        });
        if m.done {
            return out;
        }
        m.t += dt;
        if m.t >= m.next {
            m.next += BITE;
            out.push(Bite::Chew(item));
        }
        if m.t >= MEAL {
            m.done = true;
            out.push(Bite::Send(slot, FarmOp::Finish));
        }
        out
    }
}

pub fn chew_sound(item: Item) -> &'static str {
    match item.name() {
        "milk" => "drink",
        "apple" | "carrot" | "salad" => "crunch",
        _ => "chew",
    }
}
