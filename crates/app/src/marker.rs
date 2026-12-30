//! Отметка о запуске. Ставится перед тем, как тронуть видеокарту, и снимается после первого кадра. Осталась
//! с прошлого раза — тот интерфейс уронил игру, в этот раз берём другой.

use std::path::{Path, PathBuf};

use dreamland_render::gpu::Api;

pub struct Marker(PathBuf);

impl Marker {
    /// Каким интерфейсом пользоваться: `wanted`, а после сбоя с ним — другим
    pub fn choose(data: &Path, wanted: Api) -> (Api, Self) {
        let path = data.join("starting.txt");
        let failed = std::fs::read_to_string(&path).ok().and_then(|s| Api::parse(s.trim()));
        (wanted.other().filter(|_| failed == Some(wanted)).unwrap_or(wanted), Self(path))
    }

    /// Папка может быть недоступна — тогда игра просто идёт без отметки
    pub fn set(&self, api: Api) {
        let _ = std::fs::write(&self.0, api.key());
    }

    pub fn clear(&self) {
        let _ = std::fs::remove_file(&self.0);
    }
}
