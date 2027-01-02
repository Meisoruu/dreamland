//! Что летает в воздухе: частицы мобов, костров и растений, дождь и снег, бабочки и светлячки, крошки, скорлупа,
//! сердечки, брошенные яйца. И голос погоды — гром, дождь, ветер, птицы.

use std::collections::HashMap;

use dreamland_core::blocks::shapes::Blocks;
use dreamland_core::blocks::{CAMPFIRE, GLASS, Id, PLANKS, SNOWY_GRASS, tables};
use dreamland_core::config::HEIGHT;
use dreamland_core::items::Item;
use dreamland_core::math::{Mulberry32, Point, exp, floor};
use dreamland_core::protocol::Cell;
use dreamland_core::world::biomes::BIOMES;

use crate::light::Rgb;
use crate::particles::{Kind, Pool};
use crate::poop::{Lump, SPLAT_TIME, SPLATS, Splat};
use crate::props::hex;
use crate::season::Season;
use crate::session::Cue;
use crate::sounds::{fade, fade_to};
use crate::world::World;
use dreamland_server::poop::Hit;

/// Дальше костры не дымят
const FX_RANGE: f64 = 48.0;
/// С между язычками, клубами дыма и искрами одного костра, между треском
const FLAME_EVERY: f64 = 0.4;
const SMOKE_EVERY: f64 = 0.4;
const SPARK_EVERY: f64 = 0.7;
const CRACKLE_EVERY: [f64; 2] = [0.45, 1.3];
/// После долгого кадра — не больше стольких частиц одного вида
const CATCH_UP: usize = 3;
/// Язычки отрываются от верхней половины пламени, дым — над ним
const FLAME_Y: f64 = 0.75;
const SMOKE_Y: f64 = 1.05;
/// Догоревший костёр дымит ещё столько секунд, всё слабее; клубов в секунду сначала
pub const SMOULDER: f64 = 12.0;
const WISPS: f64 = 2.2;
const ASH_Y: f64 = 0.45;
/// Факелы горят не дальше и не больше стольких
const TORCH_RANGE: f64 = 17.0;
const TORCHES: usize = 64;
/// Коробок погоды в кадре и капель при самом сильном дожде
const BOXES: usize = 1850;
const DROPS: f64 = 1280.0;
/// Бабочек, пылинок и светлячков вокруг
const FLIERS: i32 = 55;
/// Раз в столько секунд крыши смотрятся заново
const ROOFS_EVERY: f64 = 0.6;
const GRAVITY: f64 = 16.0;
/// Между точками линии броска, блоков
const TRACE_STEP: f64 = 0.7;

/// Коробка одного цвета; `turn` — вокруг оси Z
#[derive(Clone, Copy, Debug)]
pub struct Speck {
    pub at: [f64; 3],
    pub size: [f64; 3],
    pub color: Rgb,
    pub turn: f64,
}

/// Крошка, скорлупка или сердечко
#[derive(Clone, Copy, Debug)]
struct Bit {
    at: Point,
    t: f64,
    color: Rgb,
    heart: bool,
}

#[derive(Clone, Copy, Debug)]
struct Egg {
    at: Point,
    speed: Point,
    t: f64,
    /// Это снежок
    snow: bool,
}

/// Сколько осталось до следующей частицы костра
#[derive(Clone, Copy, Debug)]
struct Hearth {
    flame: f64,
    smoke: f64,
    spark: f64,
    crackle: f64,
}

#[derive(Debug)]
pub struct Effects {
    /// Частицы животных, костров и всего остального, врагов, растений
    pub flock: Pool,
    pub fire: Pool,
    pub foes: Pool,
    pub air: Pool,
    pub specks: Vec<Speck>,
    hearths: HashMap<Cell, Hearth>,
    /// Угли, которые ещё дымят, и сколько им осталось
    pub smoulders: Vec<(Cell, f64)>,
    bits: Vec<Bit>,
    eggs: Vec<Egg>,
    /// Какашки в полёте и следы от них
    pub poops: Vec<Lump>,
    pub splats: Vec<Splat>,
    /// Первая свободная клетка под небом
    roofs: HashMap<(i32, i32), i32>,
    pub biome: usize,
    biome_cell: Option<(i32, i32)>,
    look: f64,
    pub t: f64,
    lightning: f64,
    /// До грома, с; 0 — не ждём
    thunder: f64,
    rain_sound: f64,
    rain_side: f64,
    wind_sound: f64,
    song: f64,
    credit: f64,
}

impl Default for Effects {
    fn default() -> Self {
        Self {
            flock: Pool::new(384),
            fire: Pool::new(512),
            foes: Pool::new(128),
            air: Pool::new(160),
            specks: Vec::new(),
            hearths: HashMap::new(),
            smoulders: Vec::new(),
            bits: Vec::new(),
            eggs: Vec::new(),
            poops: Vec::new(),
            splats: Vec::new(),
            roofs: HashMap::new(),
            biome: 0,
            biome_cell: None,
            look: 0.0,
            t: 0.0,
            lightning: 7.0,
            thunder: 0.0,
            rain_sound: 0.0,
            rain_side: 1.0,
            wind_sound: 0.0,
            song: 0.0,
            credit: 0.0,
        }
    }
}

/// Кадр глазами погоды
pub struct Moment<'a> {
    pub dt: f64,
    pub w: &'a World,
    /// Камера и её поворот по сторонам света
    pub eye: Point,
    pub yaw: f64,
    pub time: f64,
    pub day_length: f64,
    /// Громкость природы и доля дождя из настроек
    pub ambient: f64,
    pub rain: f64,
    pub under: bool,
}

fn wrap(v: f64, size: f64) -> f64 {
    v - (v / size).floor() * size
}

fn between(random: &mut Mulberry32, [a, b]: [f64; 2]) -> f64 {
    a + random.next() * (b - a)
}

fn solid(id: Id) -> bool {
    tables().solid[id as usize] != 0
}

fn is_liquid(id: Id) -> bool {
    tables().liquid[id as usize] != 0
}

/// Небо закрывают сплошные блоки, стекло и вода
fn roof(roofs: &mut HashMap<(i32, i32), i32>, w: &World, x: f64, z: f64) -> i32 {
    let (x, z) = (floor(x), floor(z));
    *roofs.entry((x, z)).or_insert_with(|| {
        let closed = |y: &i32| {
            let b = w.get(x, *y, z);
            solid(b) || b == GLASS || is_liquid(b)
        };
        (1..HEIGHT as i32).rev().find(closed).unwrap_or(0) + 1
    })
}

impl Effects {
    /// Всё, что летало в прежнем месте, пропадает
    pub fn clear(&mut self) {
        for p in [&mut self.flock, &mut self.fire, &mut self.foes, &mut self.air] {
            p.clear();
        }
        self.biome_cell = None;
        self.hearths.clear();
        self.smoulders.clear();
        self.roofs.clear();
        self.bits.clear();
        self.eggs.clear();
        self.poops.clear();
        self.splats.clear();
    }

    pub fn egg(&mut self, at: Point, speed: Point) {
        self.eggs.push(Egg { at, speed, t: 0.0, snow: false });
    }

    pub fn snowball(&mut self, at: Point, speed: Point) {
        self.eggs.push(Egg { at, speed, t: 0.0, snow: true });
    }

    pub fn snowballs(&self) -> usize {
        self.eggs.iter().filter(|e| e.snow).count()
    }

    /// Линия будущего броска: точки через равные промежутки бегут к цели, на ней — метка. `power` — накопленная сила, 0…1
    pub fn trace(&mut self, path: &[Point], hand: Point, end: Option<Hit>, power: f64) {
        let calm = [0xff_ffff, 0xff_d36b].map(hex);
        let color = std::array::from_fn(|i| calm[0][i] + (calm[1][i] - calm[0][i]) * power);
        let whole: f64 = path.windows(2).map(|w| w[0].distance(w[1])).sum();
        let (mut next, mut gone) = (0.5 + (self.t * 1.6).fract() * TRACE_STEP, 0.0);
        for w in path.windows(2) {
            let long = w[0].distance(w[1]);
            while next < gone + long {
                let k = (next - gone) / long;
                let near = (1.0 - next / whole.min(6.0)).max(0.0);
                let at = |a: f64, b: f64, side: f64| a + (b - a) * k + side * near;
                let at = [at(w[0].x, w[1].x, hand.x), at(w[0].y, w[1].y, hand.y), at(w[0].z, w[1].z, hand.z)];
                self.speck(at, [0.03 + 0.0045 * next; 3], color, 0.0);
                next += TRACE_STEP;
            }
            gone += long;
        }
        let Some(&p) = path.last() else { return };
        let wide = 0.24 + 0.006 * whole;
        match end {
            Some(Hit::Wall { face, .. }) => {
                let mut size = [wide; 3];
                size[face / 2] = 0.03;
                self.speck([p.x, p.y, p.z], size, color, 0.0);
            }
            Some(Hit::Player { .. }) => self.speck([p.x, p.y, p.z], [wide; 3], hex(0xff_6b57), 0.0),
            _ => {}
        }
    }

    /// Снежок рассыпался: где — знает сервер
    pub fn powder(&mut self, at: Point, random: &mut Mulberry32) {
        let flying = self.eggs.iter().enumerate().filter(|(_, e)| e.snow).map(|(i, e)| (i, e.at.distance(at)));
        if let Some((i, _)) = flying.min_by(|a, b| a.1.total_cmp(&b.1)).filter(|n| n.1 < 4.0) {
            self.eggs.remove(i);
        }
        for color in [0xff_ffff, 0xe7_f5ff, 0xc9_e2f2].into_iter().cycle().take(14) {
            let mut spread = || (random.next() - 0.5) * 0.5;
            let at = Point::new(at.x + spread(), at.y + spread(), at.z + spread());
            self.bits.push(Bit { at, t: 0.0, color: hex(color), heart: false });
        }
    }

    /// Какашка долетела: где — знает сервер. Летевшая рядом исчезает, во все стороны — брызги
    pub fn mess(&mut self, at: Point, random: &mut Mulberry32) {
        let near = self.poops.iter().enumerate().map(|(i, l)| (i, l.at.distance(at))).min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((i, _)) = near.filter(|n| n.1 < 4.0) {
            self.poops.remove(i);
        }
        for color in [0x6e_4031, 0x92_603f, 0x4a_2628].into_iter().cycle().take(14) {
            let mut spread = || (random.next() - 0.5) * 0.7;
            let at = Point::new(at.x + spread(), at.y + spread(), at.z + spread());
            self.bits.push(Bit { at, t: 0.0, color: hex(color), heart: false });
        }
    }

    pub fn splat(&mut self, at: Point, face: usize) {
        if self.splats.len() >= SPLATS {
            self.splats.remove(0);
        }
        self.splats.push(Splat { at, face, t: 0.0 });
    }

    /// Крошки еды у рта
    pub fn crumbs(&mut self, item: Item, p: Point, random: &mut Mulberry32) {
        let color = item.info().good.as_ref().and_then(|g| u32::from_str_radix(g.color.trim_start_matches('#'), 16).ok());
        for _ in 0..4 {
            let at = Point::new(p.x + random.next() * 0.1, p.y, p.z + random.next() * 0.1);
            self.bits.push(Bit { at, t: 0.0, color: hex(color.unwrap_or(0xff_ffff)), heart: false });
        }
    }

    /// Скорлупа или сердечки над клеткой
    pub fn over(&mut self, [x, y, z]: Cell, heart: bool, random: &mut Mulberry32) {
        let color = hex(if heart { 0xf2_4756 } else { 0xff_efd3 });
        for _ in 0..if heart { 4 } else { 8 } {
            let at = Point::new(f64::from(x) + random.next(), f64::from(y) + 1.0, f64::from(z) + random.next());
            self.bits.push(Bit { at, t: 0.0, color, heart });
        }
    }

    fn speck(&mut self, at: [f64; 3], size: [f64; 3], color: Rgb, turn: f64) {
        if self.specks.len() < BOXES {
            self.specks.push(Speck { at, size, color, turn });
        }
    }

    /// Крыша над камерой: под ней погода глуше
    pub fn covered(&mut self, w: &World, eye: Point) -> bool {
        f64::from(roof(&mut self.roofs, w, eye.x, eye.z)) > eye.y
    }

    /// Дождь, снег, молнии, мелочь в воздухе и голос погоды
    pub fn weather(&mut self, m: &Moment, season: &mut Season, random: &mut Mulberry32, cues: &mut Vec<Cue>) {
        let (dt, c) = (m.dt, m.eye);
        self.specks.clear();
        self.t += dt;
        self.look -= dt;
        if self.look <= 0.0 {
            self.look = ROOFS_EVERY;
            self.roofs.clear();
        }
        let cell = (floor(c.x), floor(c.z));
        if self.biome_cell != Some(cell) {
            self.biome_cell = Some(cell);
            self.biome = m.w.generator.column(cell.0, cell.1).biome as usize;
        }
        let biome = &BIOMES[self.biome];
        season.update(dt, biome.cold);
        let (wet, night) = (season.rain, m.time > m.day_length / 2.0);
        let under = self.covered(m.w, c);
        let volume = m.ambient * if under { 0.4 } else { 1.0 };
        let mut say = |name, v: f64, side| cues.push(Cue::Sound(name, v * volume, side));

        season.flash *= exp(-dt * 10.0);
        if biome.cold || season.weather != 5 {
            self.thunder = 0.0;
            season.flash = 0.0;
        } else {
            self.lightning -= dt;
            if self.lightning < 0.0 {
                self.lightning = 5.0 + random.next() * 12.0;
                let distance = 85.0 + random.next() * 695.0;
                season.flash = 1.6 - distance / 900.0;
                self.thunder = distance / 343.0;
            }
        }
        if self.thunder > 0.0 {
            self.thunder -= dt;
            if self.thunder <= 0.0 {
                say("thunder", 1.5, 0.0);
            }
        }
        // Запись дождя длится 1,28 с, из них 0,56 с занимает плавный переход
        if biome.cold || wet <= 0.04 {
            self.rain_sound = 0.0;
        } else {
            self.rain_sound -= dt;
            if self.rain_sound <= 0.0 {
                self.rain_sound += 0.72;
                self.rain_side = -self.rain_side;
                let top = if under { roof(&mut self.roofs, m.w, c.x, c.z) - 1 } else { 0 };
                let above = m.w.get(floor(c.x), top, floor(c.z));
                let wooden = tables().log_kind[above as usize] != 0 || above == PLANKS;
                let level = if under && !wooden { 0.72 } else { 1.0 };
                let name = if under { "rainWood" } else { "rain" };
                say(name, wet * level, self.rain_side * (0.18 + random.next() * 0.18));
            }
        }
        self.wind_sound -= dt;
        if self.wind_sound < 0.0 {
            self.wind_sound = 0.27 + random.next() * 0.13;
            if season.cloud > 0.45 {
                say("wind", (0.42 - 0.24 * wet * (1.0 - season.frost)) * season.cloud, 0.0);
            }
        }
        self.song -= dt;
        if self.song < 0.0 {
            self.song = 3.0 + random.next() * 6.0;
            if wet < 0.4 && biome.songs {
                say(if night { "cricket" } else { ["wind", "bird"][usize::from(m.time < 150.0)] }, 0.44, 0.0);
            }
        }
        self.fall(m, wet, biome.cold);
        if wet < 0.25 && !biome.cold {
            self.fliers(m, night);
        }
        self.bits(dt);
        self.fly(dt, m.w);
        for l in &mut self.poops {
            l.t += dt;
            l.speed.y -= GRAVITY * dt;
            l.at = Point::new(l.at.x + l.speed.x * dt, l.at.y + l.speed.y * dt, l.at.z + l.speed.z * dt);
        }
        // Упёрлась — ждём слова сервера уже без неё
        self.poops.retain(|l| {
            let b = m.w.at(l.at.x, l.at.y, l.at.z);
            l.t < 6.0 && !solid(b) && !is_liquid(b)
        });
        self.splats.iter_mut().for_each(|s| s.t += dt);
        self.splats.retain(|s| s.t < SPLAT_TIME);
    }

    /// Капли и снежинки: каждая ходит по своему кругу вокруг камеры
    fn fall(&mut self, m: &Moment, wet: f64, snow: bool) {
        let (c, t) = (m.eye, self.t);
        let [snowy, splash, drop] = [0xf4_f9ff, 0xb1_e0ef, 0x99_bdd4].map(hex);
        for n in 0..(wet * m.rain * DROPS).ceil() as i32 {
            let i = f64::from(n);
            let sway = |a: f64| if snow { a * 0.45 } else { 0.0 };
            let x = c.x + wrap(i * 7.372 - c.x + 10.0 + sway((t * 0.9 + i).sin()), 20.0) - 10.0;
            let z = c.z + wrap(i * 11.1943 - c.z + 10.0 + sway((t * 0.7 + i * 1.7).cos()), 20.0) - 10.0;
            let h = f64::from(roof(&mut self.roofs, m.w, x, z));
            if snow {
                let y = c.y + wrap(i * 2.092 - t * (1.3 + f64::from(n % 5) * 0.22) - c.y, 13.0) - 5.0;
                let s = 0.035 + f64::from(n % 4) * 0.011;
                let surface = if y <= h && y > h - 1.0 {
                    let b = m.w.get(floor(x), h as i32 - 1, floor(z));
                    dreamland_core::blocks::land::snow_depth(b).map_or(h, |_| h - 1.0 + f64::from(tables().low[b as usize]))
                } else {
                    h
                };
                if y > surface {
                    self.speck([x, y, z], [s; 3], snowy, t + i);
                }
                continue;
            }
            let y = c.y + wrap(i * 2.092 - t * f64::from(13 + n % 7) - c.y, 13.0) - 5.0;
            if y > h + 0.2 {
                self.speck([x, y, z], [0.014, 0.22 + wet * 0.21, 0.014], drop, -0.14);
            } else if y > h - 0.18 {
                self.speck([x, h + 0.03, z], [0.067, 0.048, 0.067], splash, 0.0);
            }
        }
    }

    /// Днём бабочки и пылинки, ночью светлячки
    fn fliers(&mut self, m: &Moment, night: bool) {
        let (c, t) = (m.eye, self.t);
        let [glow, dust, orange, blue] = [0xff_ef82, 0xfd_e8a6, 0xff_ab3a, 0x87_bdff].map(hex);
        for n in 0..FLIERS {
            let i = f64::from(n);
            let x = c.x + wrap(i * 4.544 - c.x + 9.0, 18.0) - 9.0 + (t * 0.8 + i).sin();
            let z = c.z + wrap(i * 7.73 - c.z + 9.0, 18.0) - 9.0 + (t * 0.7 + i).cos();
            let top = roof(&mut self.roofs, m.w, x, z);
            let h = f64::from(top);
            if h > c.y + 3.0 || h < c.y - 4.0 {
                continue;
            }
            let y = h + 1.0 + 0.47 * (i + t).sin();
            if night {
                let b = m.w.get(floor(x), top - 1, floor(z));
                let home = is_liquid(b) || tables().leaf_kind[b as usize] != 0 || n % 6 == 0;
                if home && (t * 2.0 + i).sin() > -0.4 {
                    self.speck([x, y, z], [0.037; 3], glow, 0.0);
                }
            } else if n % 8 == 0 {
                let color = if n % 3 != 0 { orange } else { blue };
                for side in [-1.0, 1.0] {
                    self.speck([x + side * 0.037, y, z], [0.08, 0.013, 0.106], color, side * (17.0 * t).sin() * 0.94);
                }
            } else {
                self.speck([x, y, z], [0.013; 3], dust, 0.0);
            }
        }
    }

    fn bits(&mut self, dt: f64) {
        for b in std::mem::take(&mut self.bits) {
            let b = Bit { t: b.t + dt, ..b };
            if b.t > if b.heart { 0.95 } else { 0.48 } {
                continue;
            }
            let Point { x, y, z } = b.at;
            if b.heart {
                for s in [-1.0, 1.0] {
                    self.speck([x + s * 0.04, y + b.t, z], [0.09, 0.16, 0.08], b.color, -s * 0.65);
                }
            } else {
                self.speck([x, y - b.t * b.t * 1.8, z], [0.022, 0.017, 0.024], b.color, 0.0);
            }
            self.bits.push(b);
        }
    }

    fn fly(&mut self, dt: f64, w: &World) {
        for mut e in std::mem::take(&mut self.eggs) {
            e.t += dt;
            e.speed.y -= GRAVITY * dt;
            let Point { x, y, z } = e.speed;
            e.at = Point::new(e.at.x + x * dt, e.at.y + y * dt, e.at.z + z * dt);
            let [x, y, z] = [e.at.x, e.at.y, e.at.z];
            if e.t <= 4.0 && !solid(w.get(floor(x), floor(y), floor(z))) {
                let (size, color) = if e.snow { ([0.19; 3], 0xf4_f9ff) } else { ([0.15, 0.21, 0.15], 0xff_f0cc) };
                self.speck([x, y, z], size, hex(color), self.t * 9.0);
                self.eggs.push(e);
            }
        }
    }

    /// Еда на костре: темнеет, пока жарится; пар и шипение
    pub fn roast(&mut self, m: &Moment, cell: Cell, food: &str, t: f64, random: &mut Mulberry32, cues: &mut Vec<Cue>) {
        let [x, y, z] = cell.map(f64::from);
        if m.eye.distance(Point::new(x, y, z)) > 24.0 {
            return;
        }
        let color = Item::find(food)
            .and_then(|i| i.info().good.as_ref())
            .map_or(0xff_ffff, |g| u32::from_str_radix(g.color.trim_start_matches('#'), 16).unwrap_or(0xff_ffff));
        let (raw, done, k) = (hex(color), hex(0x85_421e), (t / 14.0).min(1.0));
        let color = std::array::from_fn(|i| raw[i] + (done[i] - raw[i]) * k);
        self.speck([x + 0.5, y + 0.55, z + 0.5], [0.48, 0.14, 0.32], color, 0.0);
        for i in [-1.0, 0.0, 1.0] {
            self.speck([x + 0.5 + i * 0.13, y + 0.625, z + 0.5], [0.04, 0.02, 0.28], hex(0x63_3a25), 0.0);
        }
        if random.next() < m.dt * 3.0 {
            self.fire.emit(Kind::Steam, Point::new(x + 0.5, y + 0.75, z + 0.5), 1, random);
            let under = self.covered(m.w, m.eye);
            cues.push(Cue::Sound("sizzle", 0.38 * m.ambient * if under { 0.4 } else { 1.0 }, 0.0));
        }
    }

    /// Пыльца, светлячки и листья с крон — вокруг камеры
    pub fn plants(&mut self, m: &Moment, rain: f64, random: &mut Mulberry32) {
        if m.under {
            return;
        }
        let sat = |v: f64| v.clamp(0.0, 1.0);
        let sun = (m.time / m.day_length * std::f64::consts::TAU).sin();
        let pollen = sat((sun - 0.06) * 4.0) * (1.0 - rain).powi(2);
        let flies = sat((0.06 - sun) * 6.0) * (1.0 - rain);
        self.credit += m.dt.min(0.15) * 23.0;
        while self.credit >= 1.0 {
            self.credit -= 1.0;
            // Часть точек остаётся за спиной: повернётся — они уже там
            let side = random.next() - 0.5;
            let angle = m.yaw + side * if random.next() < 0.65 { 1.75 } else { std::f64::consts::TAU };
            let r = 1.5 + random.next() * 8.0;
            self.column(m.w, [m.eye.x - angle.sin() * r, m.eye.y.floor(), m.eye.z - angle.cos() * r], [pollen, flies], random);
        }
    }

    fn column(&mut self, w: &World, [x, y, z]: [f64; 3], [pollen, flies]: [f64; 2], random: &mut Mulberry32) {
        let (t, i, k) = (tables(), floor(x), floor(z));
        let mut canopy = false;
        for h in ((y as i32 - 6)..=(y as i32 + 10)).rev() {
            let Some(b) = w.loaded(i, h, k) else { return };
            if t.leaf_kind[b as usize] != 0 {
                canopy = true;
                continue;
            }
            let closed = solid(b) || is_liquid(b);
            if canopy && !closed && w.light(i, h, k) >= 4 && random.next() < 0.4 {
                return self.air.emit(Kind::Leaf, Point::new(x, f64::from(h) + 0.94, z), 1, random);
            }
            canopy = false;
            if t.tuft[b as usize] != 0 && b != SNOWY_GRASS && w.light(i, h + 1, k) >= 7 {
                let at = Point::new(x, f64::from(h) + 1.25 + random.next() * 1.9, z);
                let roll = random.next();
                if roll < pollen * 0.78 {
                    self.air.emit(Kind::Pollen, at, 1, random);
                } else if roll < flies * 0.44 {
                    self.air.emit(Kind::Firefly, at, 1, random);
                }
                return;
            }
            if closed {
                return;
            }
        }
    }

    /// Костёр погас рядом — шипение и дымок
    pub fn fire_out(&mut self, cell: Cell, eye: Point, random: &mut Mulberry32) -> Option<f64> {
        self.hearths.remove(&cell)?;
        let at = Point::new(f64::from(cell[0]) + 0.5, f64::from(cell[1]) + 0.5, f64::from(cell[2]) + 0.5);
        let gain = fade(eye.distance(at));
        if gain <= 0.0 {
            return None;
        }
        self.fire.emit(Kind::Steam, at, 4, random);
        Some(gain)
    }

    /// Лёгкий дым над углями. Костёр сломали, залили или разожгли — дыма нет
    pub fn smoulder(&mut self, w: &World, eye: Point, dt: f64, random: &mut Mulberry32) {
        let fire = &mut self.fire;
        self.smoulders.retain_mut(|(cell, left)| {
            let [x, y, z] = *cell;
            *left -= dt;
            if *left <= 0.0 || w.loaded(x, y, z) != Some(CAMPFIRE) {
                return false;
            }
            let at = Point::new(f64::from(x) + 0.5, f64::from(y) + ASH_Y, f64::from(z) + 0.5);
            if eye.distance(at) <= FX_RANGE && random.next() < dt * WISPS * *left / SMOULDER {
                fire.emit(Kind::Smoke, at, 1, random);
            }
            true
        });
    }

    /// Огонь, дым и искры над костром; громкость треска, если он прозвучал. `power` — сила огня, 1 — полная:
    /// у слабого язычки, искры и треск реже, а треск ещё и тише
    pub fn hearth(&mut self, cell: Cell, eye: Point, dt: f64, power: f64, random: &mut Mulberry32) -> Option<f64> {
        let h = self.hearths.entry(cell).or_insert_with(|| Hearth {
            flame: random.next() * FLAME_EVERY,
            smoke: random.next() * SMOKE_EVERY,
            spark: between(random, [0.0, SPARK_EVERY * 2.0]),
            crackle: between(random, CRACKLE_EVERY),
        });
        let [x, y, z] = [f64::from(cell[0]) + 0.5, f64::from(cell[1]), f64::from(cell[2]) + 0.5];
        let far = eye.distance(Point::new(x, y + 0.5, z));
        if far > FX_RANGE {
            return None;
        }
        for (left, every, kind, up) in
            [(&mut h.flame, FLAME_EVERY / power, Kind::Flame, FLAME_Y * power), (&mut h.smoke, SMOKE_EVERY, Kind::Smoke, SMOKE_Y)]
        {
            *left -= dt;
            let mut n = 0;
            while *left <= 0.0 {
                if n < CATCH_UP {
                    self.fire.emit(kind, Point::new(x, y + up, z), 1, random);
                }
                n += 1;
                *left += every;
            }
        }
        h.spark -= dt;
        if h.spark <= 0.0 {
            h.spark = between(random, [SPARK_EVERY * 0.3, SPARK_EVERY * 1.7]) / power;
            self.fire.emit(Kind::Spark, Point::new(x, y + FLAME_Y * power + 0.1, z), 1, random);
        }
        h.crackle -= dt;
        if h.crackle > 0.0 {
            return None;
        }
        h.crackle = between(random, CRACKLE_EVERY) / power;
        Some(fade_to(far, 16.0) * power).filter(|&g| g > 0.0)
    }

    /// Факелы рядом: язычки, искры и дымок. `at` — клетка и сдвиг к стене; `back` — куда не смотрит камера
    pub fn torches(&mut self, list: &[(Cell, [f64; 2])], eye: Point, back: [f64; 3], dt: f64, random: &mut Mulberry32) {
        let mut lit = 0;
        for &(cell, [sx, sz]) in list {
            let [x, y, z] = cell.map(f64::from);
            let d = [x - eye.x, y - eye.y, z - eye.z];
            let behind: f64 = d.iter().zip(back).map(|(a, b)| a * b).sum();
            if lit >= TORCHES || eye.distance(Point::new(x, y, z)) > TORCH_RANGE || behind > 2.0 {
                continue;
            }
            lit += 1;
            let at = |up: f64| Point::new(x + 0.5 + sx, y + up, z + 0.5 + sz);
            if random.next() < dt * 6.0 {
                self.fire.emit(Kind::Flame, at(0.89), 1, random);
            }
            if random.next() < dt * 0.9 {
                let kind = if random.next() < 0.5 { Kind::Spark } else { Kind::Smoke };
                self.fire.emit(kind, at(0.98), 1, random);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cold_storm_has_only_snow_even_on_entry() {
        let w = World::new(20, dreamland_core::world::Rules::NEW, 3, false, || {});
        let (x, _, z) = w.generator.locate_biome(dreamland_core::world::biomes::SNOW, 0, 0, 6000).unwrap();
        let m = Moment {
            dt: 0.05,
            w: &w,
            eye: Point::new(x as f64, HEIGHT as f64 + 6.0, z as f64),
            yaw: 0.0,
            time: 1.0,
            day_length: 600.0,
            ambient: 1.0,
            rain: 1.0,
            under: false,
        };
        let mut fx = Effects { lightning: 0.0, thunder: 0.01, look: 0.2, ..Effects::default() };
        let mut season = Season::default();
        season.weather = 5;
        season.rain = 1.0;
        season.flash = 1.0;
        let mut cues = Vec::new();
        fx.weather(&m, &mut season, &mut Mulberry32::new(1), &mut cues);
        assert_eq!((season.flash, fx.thunder), (0.0, 0.0));
        assert!(!cues.iter().any(|c| matches!(c, Cue::Sound("thunder" | "rain" | "rainWood", ..))));
        assert!(!fx.specks.is_empty());
        assert!(fx.specks.iter().all(|s| s.size == [s.size[0]; 3]));

        let (x, _, z) = w.generator.locate_biome(dreamland_core::world::biomes::PLAINS, 0, 0, 6000).unwrap();
        let m = Moment { eye: Point::new(x as f64, m.eye.y, z as f64), ..m };
        season.weather = 4;
        fx.thunder = 0.01;
        fx.weather(&m, &mut season, &mut Mulberry32::new(1), &mut cues);
        assert!(cues.iter().any(|c| matches!(c, Cue::Sound("rain", ..))));
        assert!(!cues.iter().any(|c| matches!(c, Cue::Sound("thunder", ..))));
        assert!(fx.specks.iter().any(|s| s.size[1] > 0.2));
    }

    #[test]
    fn a_fire_smokes_and_dies() {
        let (mut fx, mut random) = (Effects::default(), Mulberry32::new(3));
        let (cell, eye) = ([2, 5, 3], Point::new(0.0, 6.0, 0.0));
        let crackles = (0..200).filter_map(|_| fx.hearth(cell, eye, 0.05, 1.0, &mut random)).count();
        assert!((7..=25).contains(&crackles), "треск: {crackles}");
        assert!(fx.fire_out(cell, eye, &mut random).is_some_and(|g| g > 0.0 && g < 1.0));
        assert!(fx.fire_out(cell, eye, &mut random).is_none(), "второй раз не гаснет");
        assert!(fx.hearth(cell, Point::new(0.0, 90.0, 0.0), 9.0, 1.0, &mut random).is_none(), "издали не дымит");
    }
}
