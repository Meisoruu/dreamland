//! Поставить и сломать блок: дальность, частота, правила постановки.
//!
//! В выживании ставить можно только блок из своей ячейки, а ломать — не быстрее, чем позволяет предмет в руке:
//! время идёт от сообщения о начале добычи. Сломанное выпадает.

use dreamland_core::blocks::roots::{self, is_roots};
use dreamland_core::blocks::shapes::Blocks;
use dreamland_core::blocks::{AIR, BEDROCK, CACTUS, CAMPFIRE, CAMPFIRE_WET, Id, is_lava, left_after, logs, placeable, tables};
use dreamland_core::items::break_time;
use dreamland_core::items::inventory::From;
use dreamland_core::math::Point;
use dreamland_core::mobs::enemies::rules::BREAK_SOUND;
use dreamland_core::protocol::Cell;
use dreamland_core::protocol::from_client::Set;
use dreamland_core::protocol::from_server::FromServer;

use super::session::{BLOCK_RATE, spend};
use super::{Game, block_item, down, up};
use crate::land;

/// Игра у клиента и сервер считают время не одинаково: доля времени добычи и запас на дорогу, мс
const DIG_SLACK: f64 = 0.75;
const DIG_LAG: f64 = 150.0;
/// Напоминание о пределе изменений мира — не чаще, мс
const LIMIT_EVERY: f64 = 10_000.0;

impl Game {
    /// Начал ломать блок
    pub(super) fn dig(&mut self, id: i32, cell: Cell) {
        let now = self.now();
        self.who_mut(id).dig = Some((cell, now));
    }

    pub(super) fn set_block(&mut self, id: i32, m: Set) {
        self.ack(id, m.seq);
        let answer = |g: &mut Self| {
            if g.survival() && m.seq.is_some() {
                g.send_inv(id);
            }
        };
        let Some(cell) = m.cell else { return answer(self) };
        let was = self.block(cell);
        match self.try_block(id, cell, was, &m) {
            // Отказ: вернуть блок и инвентарь как были
            None => {
                self.send(id, FromServer::Block(cell, was));
                answer(self);
            }
            Some(()) if self.survival() => answer(self),
            Some(()) => {}
        }
    }

    /// None — нельзя
    fn try_block(&mut self, id: i32, cell: Cell, was: Id, m: &Set) -> Option<()> {
        let block = m.block.filter(|&b| b == AIR || placeable(b) || is_roots(b) || logs::upright(b).is_some())?;
        let now = self.now();
        let s = self.who_mut(id);
        if !spend(&mut s.block_tokens, &mut s.last_block, BLOCK_RATE, now) || !s.reaches(cell) {
            return None;
        }
        if block == AIR { self.break_block(id, cell, was, m) } else { self.place_block(id, cell, was, block, m) }
    }

    fn break_block(&mut self, id: i32, cell: Cell, was: Id, m: &Set) -> Option<()> {
        let now = self.now();
        let (survival, t) = (self.survival(), tables());
        let s = self.who(id);
        let held = s.item(m.slot);
        if was == AIR || t.liquid[was as usize] != 0 || is_lava(was) || was == BEDROCK {
            return None;
        }
        if survival {
            let need = break_time(was, held) * 1000.0;
            let (at, since) = s.dig?;
            if !need.is_finite() || at != cell || now - since < need * DIG_SLACK - DIG_LAG {
                return None;
            }
        }
        // Вода сверху затечёт, лёд растает
        let left = left_after(was, self.block(up(cell)), self.block(down(cell)));
        let home = t.home[was as usize].is_some();
        if !(if home { self.break_home(cell, was, left) } else { self.put(cell, left) }) {
            self.warn_limit(id);
            return None;
        }
        let [x, y, z] = cell.map(f64::from);
        self.enemies.noise(!survival, Point::new(x, y, z), BREAK_SOUND);
        if !home {
            self.around_cell(cell, FromServer::Block(cell, left));
        }
        self.settle(cell);
        if t.log_kind[was as usize] != 0 {
            land::felled(self, (cell[0], cell[1], cell[2]));
            // Первое срубленное дерево в мире — музыка начала игры, один раз
            if !std::mem::replace(&mut self.land.world.first_wood, true) {
                self.dirty();
                self.send(id, FromServer::Music("start"));
            }
        }
        if survival {
            let s = self.who_mut(id);
            s.cost += 0.042;
            s.dig = None;
            let stacks = self.loot(was, held);
            self.drop_at(cell, &stacks);
            if let Some(slot) = m.slot {
                self.who_mut(id).inv.wear(slot);
            }
        }
        Some(())
    }

    fn place_block(&mut self, id: i32, cell: Cell, was: Id, block: Id, m: &Set) -> Option<()> {
        let (survival, t) = (self.survival(), tables());
        let held = self.who(id).item(m.slot);
        let gesture = FromServer::Gesture { id: i64::from(id), place: true, item: held };
        if t.solid[block as usize] != 0 && self.enemy_in(cell) {
            return None;
        }
        let (home, farm) = (t.home[block as usize].is_some(), t.farm[block as usize].is_some());
        if home || farm {
            if survival && held != block_item(block) {
                return None;
            }
            if !(if farm { self.place_farm(cell, block) } else { self.place_home(id, cell, block, m) }) {
                return None;
            }
            self.broadcast(Some(id), gesture);
        } else {
            let wet = t.liquid[was as usize] != 0;
            if (was != AIR && !wet && !dreamland_core::blocks::land::replaces_snow(block, was))
                || self.sessions.values().any(|s| s.joined && s.fills(cell))
            {
                return None;
            }
            let below = self.block(down(cell));
            if block == CACTUS && t.sand_kind[below as usize] == 0 && below != CACTUS {
                return None; // кактус — только на песок
            }
            let [x, y, z] = cell;
            if is_roots(block) && !roots::held(block, |x, y, z| self.get(x, y, z), x, y, z) {
                return None;
            }
            if survival && held != dreamland_core::items::Item::of_block(block) {
                return None; // в руке нет такого блока
            }
            let result = if block == CAMPFIRE && wet {
                CAMPFIRE_WET
            } else if !self.land.old_rules {
                dreamland_core::blocks::land::turf_under(block, self.block(up(cell)))
            } else {
                block
            };
            if !self.put(cell, result) {
                self.warn_limit(id);
                return None;
            }
            self.broadcast(Some(id), gesture);
            if result == CAMPFIRE_WET {
                self.soak(cell);
            }
            self.around_cell(cell, FromServer::Block(cell, result));
            self.settle(cell);
        }
        if let Some(slot) = m.slot.filter(|_| survival) {
            self.who_mut(id).inv.take(From::Slot(slot), 1);
        }
        Some(())
    }

    /// Блок изменился: проверить двери и факелы рядом, осыпать песок
    fn settle(&mut self, [x, y, z]: Cell) {
        self.settle_homes();
        land::notify(self, x, y, z);
    }

    /// Стоит ли в клетке враг
    pub(super) fn enemy_in(&self, cell: Cell) -> bool {
        let [x, y, z] = cell.map(f64::from);
        self.enemies.list.iter().filter(|m| m.alive()).any(|m| {
            let (p, (r, h)) = (m.at(), (m.species.r, m.species.h));
            x + 1.0 > p.x - r && x < p.x + r && y + 1.0 > p.y && y < p.y + h && z + 1.0 > p.z - r && z < p.z + r
        })
    }

    /// Предел изменений мира достигнут — напомнить
    pub(super) fn warn_limit(&mut self, id: i32) {
        let now = self.now();
        let s = self.who_mut(id);
        if now - s.limit_notice <= LIMIT_EVERY {
            return;
        }
        s.limit_notice = now;
        self.say(id, "В мире слишком много изменений — новые блоки не сохраняются. Сломайте ненужные постройки.");
    }
}
