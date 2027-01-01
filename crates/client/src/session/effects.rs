//! Погода, частицы, огонь и подвижные части: то, что видно и слышно вокруг, но на игру не влияет.

use dreamland_core::blocks::home::DIR;
use dreamland_core::blocks::shapes::Blocks;
use dreamland_core::blocks::tables;
use dreamland_core::config::CHUNK;
use dreamland_core::math::{Point, floor};
use dreamland_core::mobs::enemies::rules;
use dreamland_core::protocol::Cell;
use dreamland_core::survival::fuel;

use super::{Cue, Session, middle};
use crate::creatures::{BeastNews, FoeNews};
use crate::effects::Moment;
use crate::gauge::{self, Gauge};
use crate::light;
use crate::particles::Kind;
use crate::settings::Settings;
use crate::sight::Sight;
use crate::sounds::{foe, foe_rate, known};
use crate::stranger::Around;
use crate::world::chunk_of;

/// Дверь поворачивается столько секунд
const TURN: f64 = 0.32;

impl Session {
    pub(super) fn weather(&mut self, dt: f64, settings: &Settings) {
        let under = self.underwater() || self.in_lava();
        let Self { world, fx, season, camera, random, cues, roasts, .. } = self;
        let m = Moment {
            dt,
            w: world,
            eye: camera.at,
            yaw: camera.yaw,
            time: self.time,
            day_length: self.day_length,
            ambient: settings.ambient,
            rain: settings.rain,
            under,
        };
        fx.weather(&m, season, random, cues);
        for (&cell, &(food, t)) in roasts.iter() {
            fx.roast(&m, cell, food, t, random, cues);
        }
        fx.plants(&m, season.rain, random);
    }

    /// Костры догорают: идут таймеры, слабеет свет
    pub(super) fn tend_fires(&mut self, dt: f64) {
        let eyes = self.eyes();
        let mut gauges = std::mem::take(&mut self.gauges);
        gauges.retain(|&cell @ [x, y, z], g| {
            let fire = middle(cell);
            let near =
                eyes.distance(fire) <= gauge::FAR && self.world.sees(self.camera.at, Point::new(fire.x, fire.y + 0.4, fire.z));
            g.update(dt, near.then(|| eyes.distance(fire)));
            if self.fires.contains(&cell) {
                self.world.dim([x, y, z], fuel::light(g.burn.share()));
            }
            !g.gone()
        });
        self.gauges = gauges;
    }

    /// Все частицы летят дальше: свет каждой — от места, где она
    pub(super) fn air(&mut self, dt: f64) {
        let wind = self.clouds.weather.wind(&self.weather, self.clock());
        let eye = (self.camera.at, self.camera.turn());
        for cell in self.fires.iter().copied().collect::<Vec<_>>() {
            let power = self.gauges.get(&cell).map_or(1.0, Gauge::strength);
            if let Some(gain) = self.fx.hearth(cell, eye.0, dt, power, &mut self.random) {
                let side = self.side(Point::new(f64::from(cell[0]) + 0.5, f64::from(cell[1]) + 0.5, f64::from(cell[2]) + 0.5));
                self.cues.push(Cue::Sound("crackle", gain, side));
            }
        }
        self.fx.smoulder(&self.world, eye.0, dt, &mut self.random);
        let Self { fx, world, daylight, glows, .. } = self;
        let shine = |p: Point| light::at(world, daylight, glows, p);
        let t = tables();
        let wall = |[x, y, z]: Cell| world.loaded(x, y, z).is_none_or(|b| t.solid[b as usize] != 0 || t.liquid[b as usize] != 0);
        (fx.fire.wind, fx.air.wind) = (wind, wind);
        fx.air.update(dt, eye, shine, wall);
        for pool in [&mut fx.fire, &mut fx.flock, &mut fx.foes] {
            pool.update(dt, eye, shine, |_| false);
        }
    }

    /// Двери, калитки и крышки поворачиваются, факелы горят
    pub(super) fn move_parts(&mut self, dt: f64) {
        let c = self.camera.at;
        let mut torches: Vec<(Cell, [f64; 2])> = Vec::new();
        let (lids, doors) = (&self.lids, &self.doors);
        self.world.turn((chunk_of(c.x), chunk_of(c.z)), |m| {
            let homes = &tables().home;
            let Some(h) = &homes[m.id as usize] else { return m.t };
            if h.torch {
                if m.part == 1 {
                    let off = if h.wall { 3.0 / 16.0 } else { 0.0 };
                    torches.push((m.cell, DIR[usize::from(h.d)].map(|v| f64::from(v) * off)));
                }
                return m.t;
            }
            if h.item == "chest" {
                let to = f64::from(u8::from(lids.contains(&m.cell)));
                let t = m.t + (to - m.t) * (1.0 - (-dt * 12.0).exp());
                return if (to - t).abs() < 0.002 { to } else { t };
            }
            let Some(d) = doors.get(&m.cell).filter(|d| d.to == m.id) else { return 0.0 };
            let f = (d.age / TURN).min(1.0);
            let from = homes[d.from as usize].as_ref().map_or(0, |h| h.state);
            // Калитка открывается от того, кто её толкнул
            let away = h.item == "gate" && (if h.state != 0 { h.state } else { from }) == 2;
            let side = if h.open { -1.0 } else { 1.0 } * if away { -1.0 } else { 1.0 };
            side * (1.0 - f * f * (3.0 - 2.0 * f))
        });
        let back = self.camera.turn() * glam::DVec3::Z;
        self.fx.torches(&torches, c, back.to_array(), dt, &mut self.random);
    }

    /// Человек вдалеке; о нём знает только хозяин, который сам его позвал
    pub(super) fn far_away(&mut self, dt: f64, sight: &Sight) {
        let c = self.camera.at;
        let open = self.world.light(floor(c.x), floor(c.y), floor(c.z)) >= 8;
        let around = Around {
            w: &self.world,
            sight,
            reach: self.reach(),
            outside: open && !self.underwater() && !self.dead() && !self.resting(),
            day: self.day,
            phase: self.time / self.day_length,
        };
        let called = self.stranger.called();
        self.stranger.update(dt, &around, &mut self.random);
        if self.stranger.tired() {
            self.chat.say("Здесь ему негде встать незаметно.");
        } else if let Some(s) = self.stranger.stand.filter(|_| called && !self.stranger.called()) {
            self.chat.say(s.about(sight));
        }
    }

    /// Докуда виден мир: дождь подвигает туман ближе
    pub fn reach(&self) -> f64 {
        (f64::from(self.world.radius) - 0.5) * CHUNK as f64 * (1.0 - 0.32 * self.season.rain)
    }

    pub(super) fn tell_beasts(&mut self, news: Vec<BeastNews>) {
        for n in news {
            match n {
                BeastNews::Gone(at) => {
                    self.fx.flock.emit(Kind::Dust, Point::new(at.x, at.y + 0.4, at.z), 8, &mut self.random);
                }
                BeastNews::Puff(name, at, n) => {
                    if let Some(kind) = Kind::find(&name) {
                        self.fx.flock.emit(kind, at, n, &mut self.random);
                    }
                }
                BeastNews::Sound { id, name, gain, near } => self.bleat(id, &name, gain, near),
            }
        }
    }

    /// Голос и шаги животного
    pub(super) fn bleat(&mut self, id: i32, name: &str, gain: f64, near: f64) {
        let Some(b) = self.herd.list.get(&id) else { return };
        let (at, name) = (b.at, b.voice(name).or_else(|| known(name)));
        let far = self.camera.at.distance(at);
        let gain = gain * (1.0 - far / near).max(0.0) * if self.indoor && far > 4.0 { 0.36 } else { 1.0 };
        if let Some(name) = name.filter(|_| gain > 0.0) {
            let side = self.side(at);
            self.cues.push(Cue::World(name, gain, side));
        }
    }

    pub(super) fn tell_foes(&mut self, news: Vec<FoeNews>) {
        for n in news {
            match n {
                FoeNews::Puff(kind, at, n) => self.fx.foes.emit(kind, at, n, &mut self.random),
                FoeNews::Sound(kind, event, at) => {
                    let far = self.camera.at.distance(at);
                    let near = (1.0 - (far / rules::SOUND_RANGE).min(1.0)).powi(2);
                    let gain = near * (0.8 + self.random.next() * 0.35);
                    if let Some(name) = foe(kind, event).filter(|_| gain > 0.01) {
                        // Сторона — просто вправо от взгляда, без смягчения
                        let side = self.side(at) / 0.86 * far.max(1.0) / far.max(1e-6);
                        self.cues.push(Cue::Beast(name, gain, side, foe_rate(kind, event)));
                    }
                }
            }
        }
    }
}
