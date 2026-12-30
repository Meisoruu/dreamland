//! Общее для проверок сервера: временные папки и миры в них.
#![allow(dead_code)]

#[path = "../../../core/tests/common/mod.rs"]
mod golden;

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::Duration;

use dreamland_core::blocks::Id;
use dreamland_core::blocks::shapes::{Blocks, World};
use dreamland_core::math::Mulberry32;
use dreamland_server::land::{Cell, Ground, Land, News};
use dreamland_server::safe_file::Options;
use dreamland_server::store::{LoadError, MAX_MODS, WorldStore};
use serde_json::Value;

#[allow(unused_imports)] // не каждой проверке нужны эталоны
pub use golden::*;

/// Пустая папка для проверки
pub fn folder(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    if let Err(e) = fs::remove_dir_all(&dir) {
        assert_eq!(e.kind(), ErrorKind::NotFound, "{e}");
    }
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// Без долгих ожиданий
pub fn quick() -> Options {
    let ms = Duration::from_millis;
    Options { delays: vec![ms(5), ms(10)], attempts: 2, delay: ms(5), ..Options::default() }
}

pub fn open(dir: &Path, max: usize) -> Result<WorldStore, LoadError> {
    WorldStore::open_with(dir, None, quick(), max)
}

/// Мир с этим level.json в новой папке
pub fn world(name: &str, level: &Value) -> WorldStore {
    let dir = folder(name);
    fs::write(dir.join("level.json"), level.to_string()).unwrap();
    open(&dir, MAX_MODS).unwrap()
}

/// Мир, за которым присматривает проверка: новости просто копятся
pub struct Field {
    pub land: Land,
    pub random: Mulberry32,
    pub news: Vec<News>,
}
impl Field {
    pub fn new(world: WorldStore, seed: u32) -> Self {
        Self { land: Land::new(world), random: Mulberry32::new(seed), news: Vec::new() }
    }
    fn write(&mut self, at: Cell, id: Id, simulation: bool) -> bool {
        let Some(was) = self.land.replace(at, id, simulation) else { return false };
        if was != id {
            self.land.changed(at, was, id);
        }
        true
    }
}
impl Blocks for Field {
    fn get(&self, x: i32, y: i32, z: i32) -> Id {
        self.land.world.get(x, y, z)
    }
    fn loaded(&self, x: i32, y: i32, z: i32) -> Option<Id> {
        self.land.world.loaded(x, y, z)
    }
}
impl World for Field {
    fn set(&mut self, x: i32, y: i32, z: i32, id: Id) -> bool {
        self.write((x, y, z), id, false)
    }
    fn simulate(&mut self, x: i32, y: i32, z: i32, id: Id) -> bool {
        self.write((x, y, z), id, true)
    }
    fn set_many(&mut self, list: &[(i32, i32, i32, Id)]) -> bool {
        let fits = self.land.world.fits(list);
        if fits {
            for (x, y, z, id) in self.land.world.in_order(list) {
                self.set(x, y, z, id);
            }
        }
        fits
    }
    fn changed(&self, x: i32, y: i32, z: i32) -> bool {
        self.land.world.changed(x, y, z)
    }
}
impl Ground for Field {
    fn land(&self) -> &Land {
        &self.land
    }
    fn land_mut(&mut self) -> &mut Land {
        &mut self.land
    }
    fn random(&mut self) -> &mut Mulberry32 {
        &mut self.random
    }
    fn tell(&mut self, news: News) {
        self.news.push(news);
    }
}

pub fn list(v: &Value) -> &Vec<Value> {
    v.as_array().unwrap()
}
