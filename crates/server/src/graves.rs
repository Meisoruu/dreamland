//! Места гибели: вещи погибшего лежат, пока их не заберут, и сохраняются вместе с миром. Хозяин видит метку на карте
//! и в мире; нет вещей — нет метки. Сами вещи — обычные вещи на земле ([`Drops`]) с номером места.

use std::collections::BTreeMap;

use dreamland_core::blocks::shapes::Blocks;
use dreamland_core::blocks::tables;
use dreamland_core::config::{HEIGHT, WORLD_LIMIT};
use dreamland_core::items::Stack;
use dreamland_core::items::inventory::{SLOTS, clean_stack};
use dreamland_core::math::{Mulberry32, Point, cents, cos, floor, sin};
use serde_json::{Value, json};

use crate::drops::{Dropped, Drops};

/// Больше мест у игрока не бывает: вещи самого старого становятся обычными и со временем исчезнут
pub const PER_PLAYER: usize = 5;
const MAX_SAVED: usize = 400;

#[derive(Clone, PartialEq, Debug)]
pub struct Grave {
    pub nick: String,
    pub at: Point,
}

#[derive(Default)]
pub struct Graves {
    /// По номерам, то есть по порядку появления
    pub list: BTreeMap<i32, Grave>,
    last: i32,
    /// У кого изменился список мест и какое место новое
    pub news: Vec<(String, Option<i32>)>,
}

fn things(drops: &Drops, id: i32) -> impl Iterator<Item = &Dropped> {
    drops.list.values().filter(move |e| e.grave == Some(id))
}

/// Упал за край мира или в пустоту — вещи окажутся на поверхности
fn place(w: &(impl Blocks + ?Sized), p: Point) -> Point {
    let edge = f64::from(WORLD_LIMIT - 1);
    let top = HEIGHT as f64 - 1.0;
    let (x, z) = (p.x.max(-edge).min(edge), p.z.max(-edge).min(edge));
    let mut y = p.y;
    if y < 1.0 {
        y = top;
        while y > 1.0 && tables().solid[w.get(floor(x), floor(y) - 1, floor(z)) as usize] == 0 {
            y -= 1.0;
        }
    }
    Point::new(x, y.min(top), z)
}

fn inside(x: &Value, y: &Value, z: &Value) -> Option<Point> {
    let p = Point::new(x.as_f64()?, y.as_f64()?, z.as_f64()?);
    let limit = f64::from(WORLD_LIMIT);
    (p.x.abs() <= limit && p.z.abs() <= limit && (0.0..=HEIGHT as f64).contains(&p.y)).then_some(p)
}

impl Graves {
    /// Рассыпать вещи погибшего; ответ — номера новых вещей
    pub fn add(
        &mut self,
        w: &(impl Blocks + ?Sized),
        drops: &mut Drops,
        now: f64,
        nick: &str,
        at: Point,
        stacks: &[Stack],
        random: &mut Mulberry32,
    ) -> Vec<i32> {
        if stacks.is_empty() {
            return Vec::new();
        }
        let p = place(w, at);
        self.last += 1;
        let id = self.last;
        self.list.insert(id, Grave { nick: nick.to_owned(), at: p });
        let mut made = Vec::with_capacity(stacks.len());
        for &st in stacks {
            let a = random.next() * std::f64::consts::PI * 2.0;
            let v = 0.4 + random.next() * 1.6;
            let speed = Point::new(sin(a) * v, 2.0 + random.next() * 1.5, cos(a) * v);
            let e = drops.spawn(now, st, Point::new(p.x, p.y + 0.6, p.z), speed, 1.5);
            e.grave = Some(id);
            made.push(e.id);
        }
        let mine: Vec<i32> = self.of(nick).map(|g| g.0).collect();
        if mine.len() > PER_PLAYER {
            for e in drops.list.values_mut().filter(|e| e.grave == Some(mine[0])) {
                e.grave = None;
                e.born = now;
            }
            self.list.remove(&mine[0]);
        }
        self.news.push((nick.to_owned(), Some(id)));
        made
    }

    pub fn of<'a>(&'a self, nick: &'a str) -> impl Iterator<Item = (i32, &'a Grave)> {
        self.list.iter().filter(move |(_, g)| g.nick == nick).map(|(&id, g)| (id, g))
    }

    /// Для игрока: номер, место и сколько стопок
    pub fn view(&self, drops: &Drops, nick: &str) -> Vec<(i32, Point, usize)> {
        let near = |p: Point| Point::new(cents(p.x), cents(p.y), cents(p.z));
        self.of(nick).map(|(id, g)| (id, near(g.at), things(drops, id).count())).collect()
    }

    /// Вещи сдвинулись, слились или их забрали: проверить эти места
    pub fn refresh(&mut self, drops: &Drops, ids: impl IntoIterator<Item = i32>) {
        for id in ids {
            let Some(g) = self.list.get_mut(&id) else { continue };
            let n = things(drops, id).count() as f64;
            if n == 0.0 {
                self.news.push((g.nick.clone(), None));
                self.list.remove(&id);
                continue;
            }
            // Упали с высоты, всплыли — метка идёт за вещами
            let mid = |axis: usize| things(drops, id).map(|e| e.at.axis(axis)).fold(0.0, |s, v| s + v) / n;
            let next = Point::new(mid(0), mid(1), mid(2));
            if next.distance(g.at) >= 0.7 {
                g.at = next;
                self.news.push((g.nick.clone(), None));
            }
        }
    }

    pub fn save(&self, drops: &Drops) -> Value {
        let item = |e: &Dropped| json!([e.st.item.name(), e.st.n, e.st.d, cents(e.at.x), cents(e.at.y), cents(e.at.z)]);
        let from = self.list.len().saturating_sub(MAX_SAVED);
        let list = self.list.iter().skip(from).map(|(&id, g)| {
            json!({
                "nick": g.nick, "x": cents(g.at.x), "y": cents(g.at.y), "z": cents(g.at.z),
                "items": things(drops, id).map(item).collect::<Vec<_>>(),
            })
        });
        list.collect()
    }

    pub fn load(&mut self, drops: &mut Drops, now: f64, saved: &Value) {
        let list = saved.as_array().map_or(&[][..], Vec::as_slice);
        for g in &list[list.len().saturating_sub(MAX_SAVED)..] {
            let (Some(nick), Some(at), Some(items)) =
                (g["nick"].as_str(), inside(&g["x"], &g["y"], &g["z"]), g["items"].as_array())
            else {
                continue;
            };
            self.last += 1;
            let mut any = false;
            for raw in items.iter().take(SLOTS + 1).filter(|r| r.is_array()) {
                let Some(st) = clean_stack(raw) else { continue };
                let p = inside(&raw[3], &raw[4], &raw[5]).unwrap_or(Point::new(at.x, at.y + 0.2, at.z));
                drops.spawn(now, st, p, Point::default(), 0.5).grave = Some(self.last);
                any = true;
            }
            if any {
                self.list.insert(self.last, Grave { nick: nick.to_owned(), at });
            }
        }
    }
}
