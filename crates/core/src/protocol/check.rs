//! Кирпичики проверки: из присланного берётся только годное.

use std::f64::consts::TAU;

use serde_json::Value;

use super::{Cell, clean_nick, clean_text};
use crate::blocks::{BEDROCK, Id, tables};
use crate::config::{HEIGHT, WORLD_LIMIT};
use crate::items::Item;
use crate::js;
use crate::math::Point;

/// Целые по меркам прежней игры; больше 2⁵³ номеров не бывает
pub fn int(v: &Value) -> Option<i64> {
    js::integer(v).filter(|n| n.abs() <= 9_007_199_254_740_992.0).map(|n| n as i64)
}
pub fn whole(v: &Value) -> Option<i64> {
    int(v).filter(|&n| n >= 0)
}
pub fn small(v: &Value, from: i32, to: i32) -> Option<i32> {
    js::int32(v).filter(|n| (from..=to).contains(n))
}
pub fn coord(v: &Value) -> Option<f64> {
    v.as_f64().filter(|n| n.abs() <= f64::from(WORLD_LIMIT + 64))
}
pub fn height(v: &Value) -> Option<f64> {
    v.as_f64().filter(|n| (-64.0..=HEIGHT as f64 + 128.0).contains(n))
}
pub fn point(x: &Value, y: &Value, z: &Value) -> Option<Point> {
    Some(Point::new(coord(x)?, height(y)?, coord(z)?))
}
pub fn place(m: &Value) -> Option<Point> {
    point(&m["x"], &m["y"], &m["z"])
}
pub fn cell(x: &Value, y: &Value, z: &Value) -> Option<Cell> {
    let far = |v| small(v, -WORLD_LIMIT, WORLD_LIMIT);
    Some([far(x)?, small(y, 0, HEIGHT as i32 - 1)?, far(z)?])
}
pub fn cell_of(v: &Value) -> Option<Cell> {
    v.as_array().filter(|a| a.len() == 3).and_then(|a| cell(&a[0], &a[1], &a[2]))
}
pub fn angle(v: &Value) -> f64 {
    v.as_f64().map_or(0.0, |n| n % TAU)
}
pub fn flag(v: &Value) -> bool {
    v == &Value::Bool(true)
}
pub fn item(v: &Value) -> Option<Item> {
    Item::find(v.as_str()?)
}
pub fn block(v: &Value) -> Option<Id> {
    tables().id(v.as_str()?)
}
/// Номер блока, который может прислать сервер
pub fn block_id(v: &Value) -> Option<Id> {
    small(v, 0, tables().blocks.len() as i32 - 1).map(|n| n as Id).filter(|&id| id != BEDROCK)
}
pub fn word<const N: usize>(v: &Value, list: [&'static str; N]) -> Option<&'static str> {
    list.into_iter().find(|w| v == w)
}
pub fn text(v: &Value, max: usize) -> String {
    clean_text(v.as_str().unwrap_or(""), max)
}
pub fn nick(v: &Value) -> String {
    clean_nick(v.as_str().unwrap_or(""))
}
pub fn known_nick(v: &Value) -> String {
    let n = nick(v);
    if n.is_empty() { "?".into() } else { n }
}
/// Не больше max первых записей
pub fn first(v: &Value, max: usize) -> Option<impl Iterator<Item = &Value>> {
    Some(v.as_array()?.iter().take(max))
}
