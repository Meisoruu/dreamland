//! Игрок: ходьба, прыжки, подъём на уступ, плавание, полёт и столкновения с блоками.

use super::{box_free, climb};
use crate::blocks::shapes::{Aabb, Blocks, for_each_box, intersects, lava_at, wet_at};
use crate::blocks::{AIR, CACTUS, ICE, Id, WATER, is_lava, is_water, lava_height, liquid_height, tables};
use crate::config::{EDGE_DROP, HEIGHT, PLAYER_HALF_W as HALF_W, PLAYER_HEIGHT, WORLD_LIMIT, body_height, speed as SPEED};
use crate::math::{Point, exp, floor, hypot2, sign, sin};
use crate::survival::SURVIVAL;

/// В приседе у края шаг укорачивается, пока под ногами не найдётся опора
const EDGE_STEP: f64 = 0.05;
const GRAVITY: f64 = 28.0;
const JUMP_SPEED: f64 = 8.6;
/// Быстрее этого игрок у края движется не сам (толкнули) — край его не держит
const CLING_SPEED: f64 = 1.8;
/// Столько без упора в край, с, — и он больше не держит
const CLING_TIME: f64 = 0.15;
/// Как быстро шаг набирает скорость и останавливается, 1/с: на земле и на льду
const GRIP: f64 = 14.0;
const ICE_GRIP: f64 = 1.8;
const LAVA_GRIP: f64 = 3.0;
/// В лаве: как быстро всплывает и тонет, блоков в секунду, и рывок, с которым вылезает на берег
const LAVA_RISE: f64 = 1.2;
const LAVA_SINK: f64 = 0.9;
const LAVA_LEAP: f64 = 4.8;
/// Самый длинный шаг за подшаг, чтобы не проскакивать сквозь блоки
const STEP: f64 = 0.4;

fn shrink(d: f64) -> f64 {
    if d.abs() <= EDGE_STEP { 0.0 } else { d - sign(d) * EDGE_STEP }
}

/// Что нажато
#[derive(Clone, Copy, Debug, Default)]
pub struct Input {
    pub forward: f64,
    pub strafe: f64,
    pub jump: bool,
    pub sneak: bool,
    pub sprint: bool,
}

/// Отпустил Shift у края и ещё не сделал нового шага
#[derive(Clone, Copy, Debug)]
struct Cling {
    f: f64,
    s: f64,
    t: f64,
}

/// Лезет на уступ
#[derive(Clone, Copy, Debug)]
pub struct Climb {
    pub top: f64,
    pub dx: f64,
    pub dz: f64,
    pub face: f64,
    pub from: f64,
    pub t: f64,
    pub hang: f64,
    pub time: f64,
    pub block: Id,
    pub hands: [Point; 2],
}

#[derive(Clone, Debug)]
pub struct Player {
    /// Край держит присевшего, как в прежней игре: только если он стоял на земле кадром раньше. Нужно лишь для сверки с ней
    pub old_edge: bool,
    /// Ноги, по центру хитбокса
    pub pos: Point,
    pub vel: Point,
    pub yaw: f64,
    pub pitch: f64,
    pub on_ground: bool,
    pub in_water: bool,
    /// Плывёт в лаве: она вязкая — медленно разгоняет, медленно и тонешь
    pub in_lava: bool,
    pub hit_wall: bool,
    /// Едет по льду, не перебирая ногами
    pub sliding: bool,
    pub target_speed: f64,
    /// Снаряжение: во сколько раз быстрее шаг и бег
    pub pace: f64,
    /// Обессилел от голода или жажды — не бежит
    pub exhausted: bool,
    pub fly: bool,
    /// Хост разрешил полёт
    pub fly_allowed: bool,
    pub auto_jump: bool,
    /// Присел: держится сам, пока над головой нет места встать
    pub crouch: bool,
    pub climb: Option<Climb>,
    /// Сколько блоков пролетел до приземления (игра забирает и сбрасывает)
    pub fell: f64,
    /// Подпрыгнул, схватился за край, влез на блок, упёрся на бегу — игра забирает и сбрасывает
    pub jumped: bool,
    pub grabbed: bool,
    pub mounted: Id,
    pub cancel_sprint: bool,
    /// Подъём на ступеньку, который камера ещё не догнала
    pub step_lift: f64,
    float_time: f64,
    cling: Option<Cling>,
    top: f64,
    /// Высота, на которой стоял последний раз: выше неё на два блока ещё можно залезть
    stood: f64,
    /// Пробел всё ещё зажат после подъёма: наверху от него не подпрыгивает
    spent: bool,
    last_y: Option<f64>,
}

impl Default for Player {
    fn default() -> Self {
        Self {
            pos: Point::default(),
            vel: Point::default(),
            yaw: 0.0,
            pitch: 0.0,
            old_edge: false,
            on_ground: false,
            in_water: false,
            in_lava: false,
            hit_wall: false,
            sliding: false,
            target_speed: SPEED::WALK,
            pace: 1.0,
            exhausted: false,
            fly: false,
            fly_allowed: false,
            auto_jump: false,
            crouch: false,
            climb: None,
            fell: 0.0,
            jumped: false,
            grabbed: false,
            mounted: AIR,
            cancel_sprint: false,
            step_lift: 0.0,
            float_time: 0.0,
            cling: None,
            top: 0.0,
            stood: 0.0,
            spent: false,
            last_y: None,
        }
    }
}

/// Твёрдый ли блок; незагруженные чанки считаем стеной
fn solid<W: Blocks + ?Sized>(w: &W) -> impl Fn(i32, i32, i32, Option<&Aabb>) -> bool {
    move |x, y, z, b| w.loaded(x, y, z).is_none_or(|id| intersects(id, x, y, z, b))
}

impl Player {
    pub fn height(&self) -> f64 {
        body_height(self.crouch)
    }

    /// Хватит ли места встать там, где стоит игрок
    pub fn can_stand(&self, w: &(impl Blocks + ?Sized)) -> bool {
        box_free(&solid(w), self.pos.x, self.pos.y, self.pos.z, PLAYER_HEIGHT)
    }

    pub fn update(&mut self, w: &(impl Blocks + ?Sized), dt: f64, input: &Input) {
        // Ждём, пока догрузится чанк
        if w.loaded(floor(self.pos.x), 0, floor(self.pos.z)).is_none() {
            return;
        }
        let was_ground = self.on_ground;
        if self.last_y != Some(self.pos.y) {
            // Перенёс кто-то другой (сервер, возрождение, выталкивание) — это не падение
            self.top = self.pos.y;
            self.stood = self.pos.y;
            self.climb = None;
        }
        let p = self.pos;
        self.in_water = wet_at(w, p.x, p.y + 0.12, p.z) || wet_at(w, p.x, p.y + self.height() * 0.55, p.z);
        self.in_lava = !self.in_water && (lava_at(w, p.x, p.y + 0.12, p.z) || lava_at(w, p.x, p.y + self.height() * 0.55, p.z));

        // Направление движения относительно взгляда (камера смотрит вдоль −Z)
        let (mut f, mut s) = (input.forward, input.strafe);
        let len = hypot2(f, s);
        if len > 1.0 {
            f /= len;
            s /= len;
        }
        let (sn, cs) = (sin(self.yaw), crate::math::cos(self.yaw));
        let wx = -sn * f + cs * s;
        let wz = -cs * f - sn * s;
        let moving = wx != 0.0 || wz != 0.0;

        if self.fly && !self.fly_allowed {
            self.fly = false; // хост запретил полёт — падаем
        }
        // Отпустили Shift — встаём, только если над головой есть место
        let want_crouch = input.sneak && !self.fly && !self.afloat();
        if want_crouch {
            self.crouch = true;
        } else if self.crouch && self.can_stand(w) {
            self.crouch = false;
        }
        // Подкрадывание: в приседе на земле — медленный шаг; с Shift ещё и с края блока не упасть
        let sneaking = self.crouch && !self.fly && !self.afloat() && self.on_ground;
        let speed = if self.fly {
            if input.sprint { SPEED::FLY_SPRINT } else { SPEED::FLY }
        } else if self.in_water {
            SPEED::SWIM * self.pace.min(1.0) // в воде сапоги не помогают, а панцирь тянет
        } else if self.in_lava {
            SPEED::LAVA * self.pace.min(1.0)
        } else {
            self.pace
                * if sneaking {
                    SPEED::SNEAK
                } else if input.sprint && !self.exhausted {
                    SPEED::SPRINT
                } else {
                    SPEED::WALK
                }
        };
        self.target_speed = speed;
        let ice = self.on_ground && !self.fly && w.loaded(floor(p.x), floor(p.y - 0.05), floor(p.z)) == Some(ICE);
        self.sliding = ice && !moving;
        let accel = if self.fly {
            10.0
        } else if self.in_lava {
            LAVA_GRIP
        } else if ice {
            ICE_GRIP
        } else if self.on_ground {
            GRIP
        } else if self.in_water {
            6.0
        } else {
            4.0
        };
        let k = 1.0 - exp(-accel * dt);
        self.vel.x += (wx * speed - self.vel.x) * k;
        self.vel.z += (wz * speed - self.vel.z) * k;

        if !input.jump {
            self.spent = false;
        }
        if self.climb.is_some() && (self.fly || self.afloat() || want_crouch || input.forward < 0.0 || self.climbed(speed)) {
            self.climb = None;
        }
        if self.on_ground {
            self.grab(w, input, wx, wz);
        }
        let hop = JUMP_SPEED - GRAVITY * (dt - 1.0 / 60.0).max(0.0) * 0.5;
        if self.climb.is_some() {
            self.pull(dt);
        } else if self.fly {
            let up = f64::from(i8::from(input.jump) - i8::from(input.sneak));
            let target = up * if input.sprint { SPEED::FLY_UP_SPRINT } else { SPEED::FLY_UP };
            self.vel.y += (target - self.vel.y) * k;
        } else if self.in_water {
            if input.jump {
                self.swim(w, dt, wx, wz, moving);
            } else {
                self.vel.y = ((self.vel.y - 9.0 * dt) * exp(-3.0 * dt)).max(-3.5);
            }
        } else if self.in_lava {
            if input.jump {
                self.swim(w, dt, wx, wz, moving);
            } else {
                let v = self.vel.y.max(-4.0 * LAVA_SINK); // упал с высоты — вязнет сразу
                self.vel.y = v - (v + LAVA_SINK) * (1.0 - exp(-4.0 * dt));
            }
        } else {
            self.vel.y = (self.vel.y - GRAVITY * dt).max(-55.0);
            // Дальше ступенька — прыгает и так
            if input.jump && self.on_ground && (!self.spent || self.hit_wall) {
                self.vel.y = hop;
                self.jumped = true;
            }
            // Автопрыжок на ступеньку в 1 блок (для сенсорного управления)
            if self.auto_jump && self.on_ground && self.hit_wall && moving {
                let (x, z, y) = (floor(p.x + wx * 0.7), floor(p.z + wz * 0.7), floor(p.y + 0.01));
                let s = solid(w);
                if s(x, y, z, None) && !s(x, y + 1, z, None) && !s(x, y + 2, z, None) {
                    self.vel.y = hop;
                }
            }
        }

        // Двигаемся подшагами: сначала по Y, затем по X и Z
        let v = self.vel;
        let steps = ((v.x.abs().max(v.y.abs()).max(v.z.abs()) * dt) / STEP).ceil().max(1.0);
        let sdt = dt / steps;
        // Подпрыгнул — край уже не держит
        let edge_guard = (want_crouch && v.y <= 0.0 && (sneaking || !self.old_edge)) || self.clinging(dt, input, was_ground);
        if sneaking && want_crouch {
            self.cling = Some(Cling { f: input.forward, s: input.strafe, t: self.cling.map_or(0.0, |c| c.t) });
        }
        let mut blocked = false;
        self.on_ground = false;
        self.hit_wall = false;
        for _ in 0..steps as i32 {
            // Стоит на волосок (1e-4) выше блока. При 530 к/с и больше за кадр столько не упасть, и земля пропадала через кадр:
            // край не держал, а присевший то шёл, то крался
            let mut dy = self.vel.y * sdt;
            if was_ground && !self.old_edge && !self.fly && !self.in_water && dy < 0.0 {
                dy = dy.min(-2e-4);
            }
            self.shift(w, 1, dy);
            let (mut dx, mut dz) = (self.vel.x * sdt, self.vel.z * sdt);
            // Сошёл на полблока вниз и ещё не коснулся земли — край держит и тут, иначе промахнёшься мимо ступеньки.
            // Прыгнувшего держит, только когда приземлился
            let stepping = !self.old_edge && want_crouch && self.top <= self.stood && self.pos.y > self.stood - EDGE_DROP;
            if edge_guard && (self.on_ground || stepping) {
                let from = if self.on_ground { self.pos.y } else { self.stood };
                let (ex, ez) = self.back_off(w, from, dx, dz);
                // Упёрся в край — и скорость туда гаснет, иначе после Shift она вынесла бы за край
                if dx != ex {
                    self.vel.x = 0.0;
                    blocked = true;
                }
                if dz != ez {
                    self.vel.z = 0.0;
                    blocked = true;
                }
                (dx, dz) = (ex, ez);
            }
            self.shift(w, 0, dx);
            self.shift(w, 2, dz);
        }

        if let Some(c) = &mut self.cling {
            c.t = if blocked { 0.0 } else { c.t + dt };
        }
        self.track_fall(w);
        if self.hit_wall && self.climb.is_none() && !self.on_ground {
            self.grab(w, input, wx, wz); // упёрся в прыжке
        }
        if self.fly && self.on_ground && input.sneak {
            self.fly = false; // спустился до земли — посадка
        }
        if self.hit_wall && self.climb.is_none() {
            self.cancel_sprint = true; // влезает на бегу — после подъёма бежит дальше
        }

        // Невидимая стена на краю мира
        let edge = f64::from(WORLD_LIMIT);
        self.pos.x = self.pos.x.max(-edge).min(edge);
        self.pos.z = self.pos.z.max(-edge).min(edge);
        let roof = HEIGHT as f64 + 20.0;
        if self.pos.y > roof {
            self.pos.y = roof;
            self.vel.y = 0.0;
        }
        self.last_y = Some(self.pos.y);
    }

    /// Держит ли его вода или лава
    fn afloat(&self) -> bool {
        self.in_water || self.in_lava
    }

    /// Плывёт с зажатым прыжком: держится у поверхности, у берега вылезает
    fn swim(&mut self, w: &(impl Blocks + ?Sized), dt: f64, wx: f64, wz: f64, moving: bool) {
        let p = self.pos;
        let at = |x, y, z| w.loaded(x, y, z).unwrap_or(AIR);
        let (x, z) = (floor(p.x), floor(p.z));
        let lava = self.in_lava;
        let feet = if lava { lava_at(w, p.x, p.y + 0.12, p.z) } else { wet_at(w, p.x, p.y + 0.12, p.z) };
        let from = if feet { 0.12 } else { self.height() * 0.55 };
        let mut y = floor(p.y + from);
        while f64::from(y) < p.y + 2.0 && if lava { is_lava(at(x, y + 1, z)) } else { is_water(at(x, y + 1, z)) } {
            y += 1;
        }
        let b = at(x, y, z);
        let h = tables().home[b as usize].as_ref();
        let level = match h {
            _ if lava => lava_height(b, AIR),
            Some(h) if h.up => 0.5,
            Some(h) if h.wet != 0 => liquid_height(WATER, AIR),
            _ => liquid_height(b, AIR),
        };
        let surface = f64::from(y) + level;
        self.float_time += dt;
        // Ноги на 0.75 ниже поверхности: голова и плечи над водой, а блок на клетку глубже проходит под ногами
        let target = 0.75 + 0.05 * sin(self.float_time * 3.5);
        let (rise, rate, leap) = if lava { (LAVA_RISE, 4.0, LAVA_LEAP) } else { (3.0, 10.0, 6.0) };
        self.vel.y += ((((surface - p.y) - target) * 4.0).min(rise) - self.vel.y) * (1.0 - exp(-dt * rate));
        // Упёрлись в берег или в блок под водой: подтягиваемся на него, если там есть место
        if self.hit_wall && moving && self.shore(w, wx, wz, surface) {
            self.vel.y = leap;
        }
    }

    /// Высота падения — от самой высокой точки до земли. Полёт и вода его обрывают
    fn track_fall(&mut self, w: &(impl Blocks + ?Sized)) {
        let p = self.pos;
        let wet = self.afloat() || wet_at(w, p.x, p.y + 0.12, p.z) || lava_at(w, p.x, p.y + 0.12, p.z);
        if self.fly || wet {
            self.top = p.y;
            self.stood = p.y;
        } else if self.on_ground {
            self.fell = self.fell.max(self.top - p.y);
            self.top = p.y;
            self.stood = p.y;
        } else {
            self.top = self.top.max(p.y);
        }
    }

    /// Ухватиться за край: идёт в стену с зажатым прыжком, а самому прыжку до верха не хватает.
    /// С земли — сразу, в воздухе — когда упёрся; падая слишком быстро, не удержаться. За кактус не берётся
    fn grab(&mut self, w: &(impl Blocks + ?Sized), input: &Input, wx: f64, wz: f64) {
        let (p, v) = (self.pos, self.vel);
        let push = hypot2(wx, wz);
        if self.climb.is_some()
            || !input.jump
            || input.forward <= 0.0
            || push < 0.3
            || self.crouch
            || self.fly
            || self.afloat()
            || v.y < -climb::FALL
        {
            return;
        }
        let rise = if self.on_ground { JUMP_SPEED } else { v.y.max(0.0) };
        let jump = p.y + rise * rise / (2.0 * GRAVITY) - 0.02; // докуда ноги поднимутся сами
        let max = p.y.min(self.stood) + climb::HEIGHT;
        let mut axes = [(sign(wx), 0.0, wx.abs() / push), (0.0, sign(wz), wz.abs() / push)];
        if axes[1].2 > axes[0].2 {
            axes.swap(0, 1);
        }
        let s = solid(w);
        let height = self.height();
        for (dx, dz, straight) in axes {
            if straight < climb::PRESS {
                continue;
            }
            let Some(top) = climb::ledge_at(&s, p, height, dx, dz, max) else { continue };
            if top <= jump {
                return; // ступенька — хватит прыжка
            }
            let (x, y, z) = (floor(p.x + dx * 0.5), (top - 1e-3).ceil() as i32 - 1, floor(p.z + dz * 0.5));
            // Забор выше своей клетки
            let block = match w.loaded(x, y, z) {
                Some(AIR) => w.loaded(x, y - 1, z).unwrap_or(AIR),
                id => id.unwrap_or(AIR),
            };
            if block == CACTUS {
                continue;
            }
            let face = climb::wall_face(&s, p, height, dx, dz);
            self.climb = Some(Climb {
                top,
                dx,
                dz,
                face,
                block,
                from: p.y,
                t: 0.0,
                hang: ((-v.y).max(0.0) * 0.0075).min(0.09), // поймал край на лету — миг висит
                time: (climb::BASE + climb::PER_BLOCK * (top - p.y)) / self.pace.min(1.0),
                hands: climb::hand_spots(&s, p, dx, dz, face, top),
            });
            self.cling = None;
            self.top = p.y; // повис — падение кончилось
            self.grabbed = true;
            return;
        }
    }

    /// Подтягивается: вверх — по кривой, к стене — прижимаясь. Над краем та же скорость делает шаг вперёд
    fn pull(&mut self, dt: f64) {
        let Some(c) = &mut self.climb else { return };
        c.t += dt;
        let want = c.from + (c.top + 0.002 - c.from) * climb::curve((c.t - c.hang) / c.time) - self.pos.y;
        self.vel.y = if dt != 0.0 { want.max(0.0) / dt } else { 0.0 };
        self.vel.x = c.dx * climb::PUSH;
        self.vel.z = c.dz * climb::PUSH;
    }

    /// Влез: ноги на высоте края, и середина тела над ним. Или что-то помешало
    fn climbed(&mut self, speed: f64) -> bool {
        let Some(c) = self.climb else { return false };
        let p = self.pos;
        let past = if c.dx != 0.0 { (p.x - c.face) * c.dx } else { (p.z - c.face) * c.dz };
        if past >= 0.0 && p.y >= c.top - 1e-3 {
            self.vel = Point::new(c.dx * speed, 0.0, c.dz * speed);
            self.mounted = c.block;
            self.spent = true;
            return true;
        }
        c.t > c.hang + c.time + 0.3
    }

    /// Shift отпущен, а край ещё держит: пока игрок стоит, и пока не отпущена клавиша, с которой он в край упирался.
    /// Нажал её заново, пошёл в другую сторону, прыгнул или его толкнули — обычная ходьба
    fn clinging(&mut self, _dt: f64, input: &Input, was_ground: bool) -> bool {
        let afloat = self.afloat();
        let Some(c) = &mut self.cling else { return false };
        let v = self.vel;
        let moving = input.forward != 0.0 || input.strafe != 0.0;
        let same = sign(input.forward) == sign(c.f) && sign(input.strafe) == sign(c.s);
        let holds = was_ground
            && !self.fly
            && !afloat
            && v.y <= 0.0
            && if moving { same && c.t < CLING_TIME } else { hypot2(v.x, v.z) < CLING_SPEED };
        if !holds {
            self.cling = None;
        } else if !moving {
            // Клавишу отпустил — следующее нажатие уже новый шаг
            c.f = 0.0;
            c.s = 0.0;
        }
        holds
    }

    /// Можно ли влезть из воды на то, во что упёрлись: верх не выше клетки над поверхностью воды и не выше 1.3 от ног,
    /// над ним и над головой — свободно. Проверяем и по одной оси: вдоль стены плывут наискосок
    fn shore(&self, w: &(impl Blocks + ?Sized), wx: f64, wz: f64, surface: f64) -> bool {
        let p = self.pos;
        let top = (p.y + 1.3).min(surface.floor() + 1.0);
        let (s, h) = (solid(w), self.height());
        for (dx, dz) in [(wx, wz), (sign(wx), 0.0), (0.0, sign(wz))] {
            if dx == 0.0 && dz == 0.0 {
                continue;
            }
            let (x, z) = (p.x + dx * 0.2, p.z + dz * 0.2);
            if box_free(&s, x, p.y, z, h) {
                continue; // сюда и так можно плыть
            }
            let mut y = (p.y * 2.0 + 1.0).floor() / 2.0;
            while y <= top + 1e-6 {
                if box_free(&s, x, y + 0.001, z, h) && box_free(&s, p.x, y + 0.001, p.z, h) {
                    return true;
                }
                y += 0.5;
            }
        }
        false
    }

    /// Будет ли опора, если ноги окажутся в (x, z): твёрдый блок под хитбоксом не глубже EDGE_DROP от `from`
    fn supported(&self, w: &(impl Blocks + ?Sized), from: f64, x: f64, z: f64) -> bool {
        let s = solid(w);
        for by in floor(from - EDGE_DROP)..=floor(from - 1e-3) {
            let y = f64::from(by);
            // Низкий блок в той же клетке может быть глубже: смотрим на его верх, а не на клетку
            let low = if self.old_edge { y } else { y.max(from - EDGE_DROP) };
            let b = [x - HALF_W, low, z - HALF_W, x + HALF_W, y + 1.0, z + HALF_W];
            for bz in floor(z - HALF_W + 1e-6)..=floor(z + HALF_W - 1e-6) {
                for bx in floor(x - HALF_W + 1e-6)..=floor(x + HALF_W - 1e-6) {
                    if s(bx, by, bz, Some(&b)) {
                        return true;
                    }
                }
            }
        }
        false
    }

    /// Присед у края: смещение по X, по Z и по обеим сразу укорачивается, пока опора не найдётся:
    /// вдоль края скользишь, за край не выходишь
    fn back_off(&self, w: &(impl Blocks + ?Sized), from: f64, mut dx: f64, mut dz: f64) -> (f64, f64) {
        let p = self.pos;
        while dx != 0.0 && !self.supported(w, from, p.x + dx, p.z) {
            dx = shrink(dx);
        }
        while dz != 0.0 && !self.supported(w, from, p.x, p.z + dz) {
            dz = shrink(dz);
        }
        while dx != 0.0 && dz != 0.0 && !self.supported(w, from, p.x + dx, p.z + dz) {
            dx = shrink(dx);
            dz = shrink(dz);
        }
        (dx, dz)
    }

    /// Сдвиг по одной оси с остановкой у ближайшего твёрдого блока
    fn shift(&mut self, w: &(impl Blocks + ?Sized), axis: usize, d: f64) {
        if d == 0.0 {
            return;
        }
        let start = self.pos.axis(axis);
        *self.pos.axis_mut(axis) = start + d;
        let (p, body) = (self.pos, self.height());

        let a = [p.x - HALF_W, p.y, p.z - HALF_W];
        let b = [p.x + HALF_W, p.y + body, p.z + HALF_W];
        let (lo, hi) = if axis == 1 { (0.0, body) } else { (HALF_W, HALF_W) };
        let now = p.axis(axis);
        let mut hit: Option<f64> = None;
        let mut step = 0.0_f64;
        for y in floor(p.y - 0.5)..=floor(p.y + body - 1e-6) {
            for z in floor(p.z - HALF_W)..=floor(p.z + HALF_W - 1e-6) {
                for x in floor(p.x - HALF_W)..=floor(p.x + HALF_W - 1e-6) {
                    let Some(id) = w.loaded(x, y, z) else { continue };
                    if y < floor(p.y) && !tables().home[id as usize].as_ref().is_some_and(|h| h.barrier) {
                        continue;
                    }
                    for_each_box(id, x, y, z, |c| {
                        let (min, max) = (c[axis], c[axis + 3]);
                        let crosses = if d > 0.0 {
                            start + hi <= min + 1e-8 && now + hi > min
                        } else {
                            start - lo >= max - 1e-8 && now - lo < max
                        };
                        let beside = |o: usize| a[o] < c[o + 3] - 1e-8 && b[o] > c[o] + 1e-8;
                        if !crosses || !(0..3).all(|o| o == axis || beside(o)) {
                            return;
                        }
                        if axis != 1 {
                            step = step.max(c[4] - p.y);
                        }
                        let plane = if d > 0.0 { min - hi } else { max + lo };
                        if hit.is_none_or(|h| if d > 0.0 { plane < h } else { plane > h }) {
                            hit = Some(plane);
                        }
                    });
                }
            }
        }
        let Some(hit) = hit else { return };
        if axis != 1 && self.on_ground && step > 0.0 && step <= 0.501 && box_free(&solid(w), p.x, p.y + step + 0.0001, p.z, body)
        {
            self.pos.y += step + 0.0001;
            self.step_lift = (self.step_lift + step).min(0.65);
            return;
        }
        *self.pos.axis_mut(axis) = hit + if d > 0.0 { -1e-4 } else { 1e-4 };
        *self.vel.axis_mut(axis) = 0.0;
        if axis == 1 && d < 0.0 {
            self.on_ground = true;
        }
        if axis != 1 {
            self.hit_wall = true;
        }
    }

    /// Двойной пробел: взлёт и посадка. false — полёт не разрешён
    pub fn toggle_fly(&mut self) -> bool {
        if !self.fly_allowed {
            return false;
        }
        self.fly = !self.fly;
        if self.fly {
            self.vel.y = self.vel.y.max(5.0); // небольшой подъём с земли
        }
        true
    }

    /// Касается ли игрок блока такого типа (бока и низ, с зазором 0.05) — для кактуса
    pub fn touching(&self, w: &(impl Blocks + ?Sized), id: Id) -> Option<[i32; 3]> {
        let (p, e) = (self.pos, 0.05);
        for y in floor(p.y - e)..=floor(p.y + self.height() - 1e-6) {
            for z in floor(p.z - HALF_W - e)..=floor(p.z + HALF_W + e) {
                for x in floor(p.x - HALF_W - e)..=floor(p.x + HALF_W + e) {
                    if w.loaded(x, y, z) == Some(id) {
                        return Some([x, y, z]);
                    }
                }
            }
        }
        None
    }

    /// Касается ли лавы хоть краем тела; лава ниже ног не в счёт
    pub fn touching_lava(&self, w: &(impl Blocks + ?Sized)) -> bool {
        let (p, e) = (self.pos, 0.02);
        for y in floor(p.y - e)..=floor(p.y + self.height()) {
            for z in floor(p.z - HALF_W - e)..=floor(p.z + HALF_W + e) {
                for x in floor(p.x - HALF_W - e)..=floor(p.x + HALF_W + e) {
                    let id = w.loaded(x, y, z).unwrap_or(AIR);
                    if is_lava(id) && p.y - e < f64::from(y) + lava_height(id, w.loaded(x, y + 1, z).unwrap_or(AIR)) {
                        return true;
                    }
                }
            }
        }
        false
    }

    /// Контакт с низкой моделью из коробок; учитывает небольшое касание верхней грани
    pub fn touching_model(&self, w: &(impl Blocks + ?Sized), id: Id) -> Option<[i32; 3]> {
        let (p, e) = (self.pos, SURVIVAL.fire.touch_epsilon);
        let b = [p.x - HALF_W - e, p.y - e, p.z - HALF_W - e, p.x + HALF_W + e, p.y + self.height() + e, p.z + HALF_W + e];
        for y in floor(b[1])..=floor(b[4]) {
            for z in floor(b[2])..=floor(b[5]) {
                for x in floor(b[0])..=floor(b[3]) {
                    if w.loaded(x, y, z) == Some(id) && intersects(id, x, y, z, Some(&b)) {
                        return Some([x, y, z]);
                    }
                }
            }
        }
        None
    }

    /// Пересекается ли хитбокс игрока с клеткой — туда нельзя ставить блок
    pub fn overlaps(&self, x: i32, y: i32, z: i32) -> bool {
        let (p, x, y, z) = (self.pos, f64::from(x), f64::from(y), f64::from(z));
        x + 1.0 > p.x - HALF_W
            && x < p.x + HALF_W
            && y + 1.0 > p.y
            && y < p.y + self.height()
            && z + 1.0 > p.z - HALF_W
            && z < p.z + HALF_W
    }

    /// Застрял в блоках (например, после изменений мира) — поднимаем вверх
    pub fn unstuck(&mut self, w: &(impl Blocks + ?Sized)) -> bool {
        let (p, s, h) = (self.pos, solid(w), self.height());
        if box_free(&s, p.x, p.y, p.z, h) {
            return false;
        }
        let mut y = p.y + 0.05;
        while y < HEIGHT as f64 {
            if box_free(&s, p.x, y, p.z, h) {
                self.pos.y = y;
                self.vel.y = 0.0;
                self.on_ground = false;
                return true;
            }
            y += 0.05;
        }
        false
    }
}
