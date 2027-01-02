//! Какашки коров, овец и медведей, броски их и снежков: вылет, попадание в стену или игрока. Урона нет, поэтому и запрет драк их не касается.

use dreamland_core::config::body_height;
use dreamland_core::items::Stack;
use dreamland_core::math::{Point, floor};
use dreamland_core::protocol::from_server::FromServer;
use dreamland_core::throwing;

use super::Game;
use crate::poop::{Body, Hit, Lump, MAX, fly};

impl Game {
    /// Из коровы, овцы или медведя вышла какашка
    pub(super) fn dung(&mut self, at: Point, speed: Point) {
        self.spawn_thing(Stack::of("poop", 1), at, speed, 0.8);
        self.farm_fx([at.x, at.y, at.z].map(floor), "plop");
    }

    /// Бросок какашки или снежка
    pub(super) fn throw_lump(&mut self, id: i32, slot: usize, snow: bool, power: f64) {
        if self.poops.len() >= MAX {
            return;
        }
        let s = self.who(id);
        let at = Point::new(s.at.x, s.at.y + s.eye(), s.at.z);
        let pace = throwing::speed(if snow { "snowball" } else { "poop" }).unwrap_or_default();
        let speed = throwing::velocity(s.yaw, s.pitch, pace * power);
        self.poops.push(Lump { by: id, at, speed, t: 0.0, snow });
        let news = if snow { FromServer::Snowball { at, speed } } else { FromServer::Poop { at, speed } };
        self.around(at.x, at.z, None, news);
        self.spend(id, slot, None);
    }

    pub(super) fn tick_poops(&mut self, dt: f64) {
        if self.poops.is_empty() {
            return;
        }
        let here = self.sessions.values().filter(|s| s.joined && s.respawn_at.is_none() && !s.asleep);
        let bodies: Vec<Body> = here.map(|s| Body { id: s.id, at: s.at, high: body_height(s.crouch) }).collect();
        let (world, mut hits) = (&self.land.world, Vec::new());
        self.poops.retain_mut(|p| {
            let hit = fly(world, p, &bodies, dt);
            hits.extend(hit.map(|h| (h, p.snow)));
            hit.is_none()
        });
        for (hit, snow) in hits {
            match hit {
                Hit::Wall { at, .. } | Hit::Player { at, .. } if snow => self.around(at.x, at.z, None, FromServer::SnowHit(at)),
                Hit::Wall { at, face } => self.around(at.x, at.z, None, FromServer::Splat { at, face }),
                Hit::Player { id, head, at } => self.broadcast(None, FromServer::PoopHit { id: i64::from(id), head, at }),
                Hit::Lost => {}
            }
        }
    }
}
