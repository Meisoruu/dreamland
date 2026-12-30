//! Подключение и игрок за ним.

use dreamland_core::config::{REACH, body_height, eye_height};
use dreamland_core::hash::FastSet;
use dreamland_core::items::gear::Worn;
use dreamland_core::items::inventory::Inventory;
use dreamland_core::items::{Item, Stack};
use dreamland_core::math::{Point, hypot};
use dreamland_core::protocol::Cell;
use dreamland_core::survival::{Needs, Survival};
use indexmap::IndexSet;

/// Номер подключения: его выдаёт тот, кто подключил
pub type Conn = u64;

/// «Ещё ни разу» для времён
pub const NEVER: f64 = f64::NEG_INFINITY;
/// Блоков запаса у проверки скорости: сеть неровная
pub const MOVE_SLACK: f64 = 3.0;
/// Изменений блоков в секунду
pub const BLOCK_RATE: f64 = 15.0;

/// Открытый сундук, бочка или печь
#[derive(Clone, Copy, Debug)]
pub struct Opened {
    pub at: Cell,
    pub token: i64,
    /// Номер последнего учтённого действия
    pub seq: i64,
}

/// Начал есть
#[derive(Clone, Copy, Debug)]
pub struct Meal {
    pub slot: usize,
    pub item: Item,
    pub since: f64,
}

/// Начал пить: из бутылки или пустой рукой из блока воды
#[derive(Clone, Copy, Debug)]
pub enum Drinking {
    Bottle { slot: usize, start: f64 },
    Sips { slot: usize, at: Cell, last: f64 },
}

/// Кипятит бутылку на костре
#[derive(Clone, Copy, Debug)]
pub struct Kettle {
    pub at: Cell,
    pub start: f64,
    pub slot: usize,
}

/// Времена `real` — настоящие, остальные — по часам игры, мс
pub struct Session {
    pub id: i32,
    pub conn: Conn,
    /// Хозяин мира в той же программе, а не по сети
    pub local: bool,
    /// Подключение ещё принимает сообщения
    pub open: bool,
    pub joined: bool,
    pub nick: String,
    pub host: bool,
    /// Почему связь оборвали: допишется к «вышел»
    pub why: Option<&'static str>,
    /// До какого времени ждём приветствия (real)
    pub hello_by: f64,
    /// Последнее, что слышали (real)
    pub seen: f64,
    pub ping: i32,

    pub at: Point,
    pub yaw: f64,
    pub pitch: f64,
    pub crouch: bool,
    /// Лезет на уступ: поза
    pub climb: f64,
    pub sneak: bool,
    pub fly: bool,
    pub moved: bool,
    /// Последнее движение (real) и сколько ещё можно пройти вбок и вверх
    pub last_move: f64,
    pub allow_h: f64,
    pub allow_up: f64,
    pub next_noise: f64,

    pub inv: Inventory,
    /// Номер последнего учтённого действия с инвентарём
    pub ack: i64,
    /// Ячейка в руке
    pub held: usize,
    /// Что в руке и на теле уже видят остальные
    pub shown_item: Option<Option<Item>>,
    pub shown_worn: Option<Worn>,
    pub skin: Option<String>,

    pub queue: IndexSet<(i32, i32)>,
    /// Чанки, изменения которых клиент получил: только о них и говорим
    pub loaded: FastSet<(i32, i32)>,

    /// Начатая добыча
    pub dig: Option<(Cell, f64)>,
    pub block_tokens: f64,
    pub last_block: Option<f64>,

    pub last_chat: f64,
    pub last_skin: f64,
    pub last_swing: f64,
    pub last_home: f64,
    pub last_farm: f64,
    pub last_attack: f64,
    pub last_hurt: f64,
    pub hit_by: Option<(i32, f64)>,
    pub last_respawn: f64,
    /// Погиб и появится в это время
    pub respawn_at: Option<f64>,
    pub pvp_notice: f64,
    pub limit_notice: f64,

    /// 1…20 половинок сердца; 0 — погиб
    pub hp: i32,
    /// Растёт с каждым ударом врага: старые сообщения о здоровье его не отменят
    pub hurts: i64,
    pub next_heal: f64,
    pub needs: Needs,
    /// Что о жажде уже знает сам игрок: целых единиц, действует ли, отравлен ли
    pub told_needs: Option<(i32, bool, bool)>,
    /// Что об отравлении знают остальные
    pub told_poison: bool,
    pub drinking: Option<Drinking>,
    pub told_drinking: bool,
    pub kettle: Option<Kettle>,
    pub use_tokens: f64,
    pub last_use: Option<f64>,
    /// Пройдено за окно и сколько длится окно, бежит ли, в пустыне ли
    pub run: (f64, f64),
    pub sprint: bool,
    pub desert_in: f64,
    pub desert: bool,

    /// Сытость и её запас
    pub food: [f64; 2],
    pub meal: Option<Meal>,
    /// Потрачено сил и сколько секунд голодает
    pub cost: f64,
    pub starve: f64,
    pub fell: f64,
    pub told_season: Option<(bool, i32, u8)>,

    pub bed: Option<Cell>,
    pub asleep: bool,
    pub chest: Option<Opened>,

    pub enemy_debug: bool,
    /// В прошлый раз враги рядом были: пустой список тоже нужно отправить
    pub had_enemies: bool,
}

impl Session {
    pub fn new(id: i32, conn: Conn, local: bool, now: f64, cfg: &Survival) -> Self {
        Self {
            id,
            conn,
            local,
            open: true,
            joined: false,
            nick: String::new(),
            host: false,
            why: None,
            hello_by: f64::INFINITY,
            seen: now,
            ping: 0,
            at: Point::default(),
            yaw: 0.0,
            pitch: 0.0,
            crouch: false,
            climb: 0.0,
            sneak: false,
            fly: false,
            moved: false,
            last_move: 0.0,
            allow_h: MOVE_SLACK,
            allow_up: MOVE_SLACK,
            next_noise: 0.0,
            inv: Inventory::default(),
            ack: 0,
            held: 0,
            shown_item: None,
            shown_worn: None,
            skin: None,
            queue: IndexSet::new(),
            loaded: FastSet::default(),
            dig: None,
            block_tokens: BLOCK_RATE,
            last_block: None,
            last_chat: NEVER,
            last_skin: NEVER,
            last_swing: NEVER,
            last_home: NEVER,
            last_farm: NEVER,
            last_attack: NEVER,
            last_hurt: NEVER,
            hit_by: None,
            last_respawn: NEVER,
            respawn_at: None,
            pvp_notice: NEVER,
            limit_notice: NEVER,
            hp: dreamland_core::protocol::from_server::MAX_HP,
            hurts: 0,
            next_heal: 0.0,
            needs: Needs::new(cfg),
            told_needs: None,
            told_poison: false,
            drinking: None,
            told_drinking: false,
            kettle: None,
            use_tokens: cfg.use_rate,
            last_use: None,
            run: (0.0, 0.0),
            sprint: false,
            desert_in: 0.0,
            desert: false,
            food: [20.0, 5.0],
            meal: None,
            cost: 0.0,
            starve: 0.0,
            fell: 0.0,
            told_season: None,
            bed: None,
            asleep: false,
            chest: None,
            enemy_debug: false,
            had_enemies: false,
        }
    }

    pub fn eye(&self) -> f64 {
        eye_height(self.crouch)
    }

    /// От глаз до середины блока
    pub fn eye_to(&self, [x, y, z]: Cell) -> f64 {
        let mid = |v: i32| f64::from(v) + 0.5;
        hypot(&[mid(x) - self.at.x, mid(y) - (self.at.y + self.eye()), mid(z) - self.at.z])
    }

    /// От середины тела до середины блока
    pub fn body_to(&self, [x, y, z]: Cell) -> f64 {
        let mid = |v: i32| f64::from(v) + 0.5;
        hypot(&[mid(x) - self.at.x, mid(y) - (self.at.y + body_height(self.crouch) / 2.0), mid(z) - self.at.z])
    }

    /// Достаёт ли рукой до блока, с запасом на сеть
    pub fn reaches(&self, cell: Cell) -> bool {
        self.eye_to(cell) <= REACH + 1.5
    }

    pub fn stack(&self, slot: Option<usize>) -> Option<Stack> {
        self.inv.slots[slot?]
    }
    pub fn item(&self, slot: Option<usize>) -> Option<Item> {
        self.stack(slot).map(|s| s.item)
    }
    pub fn in_hand(&self) -> Option<Item> {
        self.item(Some(self.held))
    }

    pub fn has_chunk(&self, x: f64, z: f64) -> bool {
        self.loaded.contains(&chunk_of(x, z))
    }

    /// Задевает ли игрок полный блок в клетке
    pub fn fills(&self, [x, y, z]: Cell) -> bool {
        use dreamland_core::config::PLAYER_HALF_W as W;
        let (x, y, z, p) = (f64::from(x), f64::from(y), f64::from(z), self.at);
        x + 1.0 > p.x - W
            && x < p.x + W
            && y + 1.0 > p.y
            && y < p.y + body_height(self.crouch)
            && z + 1.0 > p.z - W
            && z < p.z + W
    }
}

pub fn chunk_of(x: f64, z: f64) -> (i32, i32) {
    let size = dreamland_core::config::CHUNK as f64;
    ((x / size).floor() as i32, (z / size).floor() as i32)
}

/// Копит одно и то же разрешение: не больше rate в секунду. true — можно
pub fn spend(tokens: &mut f64, last: &mut Option<f64>, rate: f64, now: f64) -> bool {
    *tokens = rate.min(*tokens + (now - last.unwrap_or(now)) / 1000.0 * rate);
    *last = Some(now);
    let ok = *tokens >= 1.0;
    if ok {
        *tokens -= 1.0;
    }
    ok
}
