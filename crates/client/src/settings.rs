//! Настройки, недавние серверы и ключи возвращения — один файл `settings.json` в папке данных. Неизвестное или неверное
//! значение заменяется обычным, поэтому файл любой версии читается.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;

use dreamland_core::js;
use dreamland_core::protocol::{cut, parse_json};
use dreamland_server::safe_file::{Options, SafeFile};
use serde_json::{Map, Value, json};

use crate::binds::clean_binds;
use crate::legacy;

/// 0 — без ограничения
pub const FPS: [u32; 6] = [30, 60, 75, 120, 144, 0];
pub const RADIUS: std::ops::RangeInclusive<i32> = 3..=12;
pub const CLOUDS: [&str; 3] = ["off", "simple", "live"];
pub const MINIMAP: [&str; 3] = ["north", "rotate", "off"];
pub const GRAPHICS: [&str; 4] = ["auto", "low", "medium", "high"];
/// Через что говорить с видеокартой
pub const APIS: [&str; 3] = ["auto", "vulkan", "dx12"];
/// Размер картинки мира, % экрана
pub const SCALE: std::ops::RangeInclusive<i32> = 50..=100;
/// Сила осадков
pub const RAIN: [f64; 3] = [0.0, 0.4, 1.0];
const RECENT: usize = 8;
const KEYS: usize = 32;

#[derive(Clone, PartialEq, Debug)]
pub struct Settings {
    pub nick: String,
    pub radius: i32,
    pub sensitivity: f64,
    pub fps: u32,
    pub port: u16,
    pub ambient: f64,
    pub rain: f64,
    /// Общая громкость и громкость частей: музыка, блоки, игроки. Окружение — `ambient`
    pub volume: f64,
    pub music: f64,
    pub blocks: f64,
    pub players: f64,
    /// Фон меню: какой снимок, размытие в точках и насколько он ходит за мышью, %
    pub backdrop: usize,
    pub blur: f64,
    pub drift: f64,
    pub clouds: &'static str,
    pub graphics: &'static str,
    /// Действуют после перезапуска: интерфейс и видеокарта — номера производителя и устройства
    pub api: &'static str,
    pub card: Option<(u32, u32)>,
    pub scale: i32,
    pub pause_on_focus: bool,
    pub minimap: &'static str,
    pub minimap_zoom: usize,
    /// Расширение обзора на бегу, %
    pub speed_effect: i32,
    /// Только клавиши, отличные от обычных
    pub binds: Value,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            nick: String::new(),
            radius: 7,
            sensitivity: 1.0,
            fps: 60,
            port: 25565,
            ambient: 0.65,
            rain: 1.0,
            volume: 0.7,
            music: 1.0,
            blocks: 1.0,
            players: 1.0,
            backdrop: 0,
            blur: 2.0,
            drift: 2.0,
            clouds: "live",
            graphics: "auto",
            api: "auto",
            card: None,
            scale: 100,
            pause_on_focus: true,
            minimap: "north",
            minimap_zoom: 1,
            speed_effect: 100,
            binds: json!({}),
        }
    }
}

fn whole(v: &Value) -> Option<i64> {
    v.as_f64().filter(|n| n.fract() == 0.0 && n.abs() < 9e15).map(|n| n as i64)
}

impl Settings {
    pub fn load(v: &Value) -> Self {
        let d = Self::default();
        if !v.is_object() {
            return d;
        }
        let within = |key: &str, lo: f64, hi: f64, usual: f64| v[key].as_f64().filter(|n| (lo..=hi).contains(n)).unwrap_or(usual);
        let int = |key: &str, lo: i64, hi: i64, usual: i64| whole(&v[key]).filter(|n| (lo..=hi).contains(n)).unwrap_or(usual);
        let one = |key: &str, list: &[&'static str], usual: &'static str| {
            v[key].as_str().and_then(|s| list.iter().copied().find(|x| *x == s)).unwrap_or(usual)
        };
        let binds = clean_binds(&v["binds"]).into_iter().map(|(id, keys)| (id.to_owned(), json!(keys)));
        Self {
            nick: v["nick"].as_str().map_or(String::new(), |s| cut(s, 16).to_owned()),
            radius: int("radius", 3, 12, d.radius.into()) as i32,
            sensitivity: within("sensitivity", 0.2, 3.0, d.sensitivity),
            fps: whole(&v["fps"]).and_then(|n| FPS.into_iter().find(|&f| i64::from(f) == n)).unwrap_or(d.fps),
            port: int("port", 1024, 65535, d.port.into()) as u16,
            ambient: v["ambient"].as_f64().map_or(d.ambient, |n| n.clamp(0.0, 1.0)),
            rain: v["rain"].as_f64().filter(|n| RAIN.contains(n)).unwrap_or(d.rain),
            volume: within("volume", 0.0, 1.0, d.volume),
            music: within("music", 0.0, 1.0, d.music),
            blocks: within("blocks", 0.0, 1.0, d.blocks),
            players: within("players", 0.0, 1.0, d.players),
            backdrop: int("backdrop", 0, 2, d.backdrop as i64) as usize,
            blur: within("blur", 0.0, 10.0, d.blur),
            drift: within("drift", 0.0, 5.0, d.drift),
            clouds: one("clouds", &CLOUDS, d.clouds),
            graphics: one("graphics", &GRAPHICS, d.graphics),
            api: one("api", &APIS, d.api),
            card: v["card"].as_str().and_then(|s| s.split_once(':')).and_then(|(a, b)| {
                let id = |s| u32::from_str_radix(s, 16).ok();
                Some((id(a)?, id(b)?))
            }),
            scale: int("scale", 50, 100, d.scale.into()) as i32,
            pause_on_focus: v["pauseOnFocus"].as_bool().unwrap_or(d.pause_on_focus),
            minimap: one("minimap", &MINIMAP, d.minimap),
            minimap_zoom: int("minimapZoom", 0, 2, d.minimap_zoom as i64) as usize,
            speed_effect: int("speedEffect", 0, 100, d.speed_effect.into()) as i32,
            binds: Value::Object(binds.collect()),
        }
    }

    pub fn save(&self) -> Value {
        json!({
            "nick": self.nick, "radius": self.radius, "sensitivity": js::num(self.sensitivity), "fps": self.fps,
            "port": self.port, "ambient": js::num(self.ambient), "rain": js::num(self.rain), "volume": js::num(self.volume),
            "music": js::num(self.music), "blocks": js::num(self.blocks), "players": js::num(self.players),
            "backdrop": self.backdrop, "blur": js::num(self.blur), "drift": js::num(self.drift),
            "clouds": self.clouds, "graphics": self.graphics, "api": self.api,
            "card": self.card.map(|(a, b)| format!("{a:04x}:{b:04x}")), "scale": self.scale, "pauseOnFocus": self.pause_on_focus, "minimap": self.minimap,
            "minimapZoom": self.minimap_zoom, "speedEffect": self.speed_effect, "binds": self.binds,
        })
    }
}

/// Файл настроек. Пишет его отдельный поток: сброс на диск занимает десятки миллисекунд, кадр столько не ждёт
struct Disk {
    file: SafeFile,
    writers: Mutex<Vec<JoinHandle<()>>>,
}

/// Всё, что игра помнит между запусками, кроме миров
#[derive(Clone)]
pub struct Memory {
    disk: Arc<Disk>,
    pub settings: Settings,
    /// Недавние серверы, последние сверху: адрес и когда, мс с 1970 года
    pub recent: Vec<(String, f64)>,
    /// «адрес|ник» и ключ, по которому сервер узнаёт вернувшегося
    resume: Vec<(String, String)>,
}

fn good_key(key: &str) -> bool {
    key.len() == 32 && key.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn place(address: &str, nick: &str) -> String {
    format!("{address}|{}", nick.to_lowercase())
}

impl Memory {
    pub fn open(data: &Path) -> Self {
        let file = data.join("settings.json");
        if !file.exists() {
            // Первый запуск: настройки прежней игры, если она здесь была
            match legacy::read(data) {
                Ok(Some(v)) => {
                    log::info!("Настройки прежней игры перенесены");
                    let memory = Self::from(file, &v);
                    memory.save();
                    memory.flush();
                    return memory;
                }
                Ok(None) => {}
                Err(e) => log::warn!("Настройки прежней игры не прочитались: {e}"),
            }
        }
        let v = std::fs::read_to_string(&file).ok().as_deref().and_then(parse_json).unwrap_or_default();
        Self::from(file, &v)
    }

    pub fn from(file: PathBuf, v: &Value) -> Self {
        let recent = v["recent"].as_array().into_iter().flatten().filter_map(|r| {
            let address = r["address"].as_str().filter(|a| a.encode_utf16().count() <= 80)?;
            Some((address.to_owned(), r["at"].as_f64().unwrap_or(0.0)))
        });
        let resume = v["resume"]
            .as_object()
            .into_iter()
            .flatten()
            .filter_map(|(k, v)| Some((k.clone(), v.as_str().filter(|k| good_key(k))?.to_owned())));
        let disk = Arc::new(Disk { file: SafeFile::new(file, Options::default()), writers: Mutex::default() });
        Self { disk, settings: Settings::load(&v["settings"]), recent: recent.take(RECENT).collect(), resume: resume.collect() }
    }

    pub fn to_json(&self) -> Value {
        let recent: Vec<Value> = self.recent.iter().map(|(a, at)| json!({ "address": a, "at": js::num(*at) })).collect();
        let resume: Map<String, Value> = self.resume.iter().map(|(k, v)| (k.clone(), json!(v))).collect();
        json!({ "settings": self.settings.save(), "recent": recent, "resume": resume })
    }

    /// Не записалось — играем дальше, настройки доживут до выхода
    pub fn save(&self) {
        let (disk, text, ticket) = (self.disk.clone(), self.to_json().to_string(), self.disk.file.ticket());
        let write = move || {
            let folder = disk.file.path.parent().map_or(Ok(()), std::fs::create_dir_all);
            if let Err(e) = folder.and_then(|()| disk.file.write(text.as_bytes(), ticket)) {
                log::warn!("Настройки не записались: {e}");
            }
        };
        match std::thread::Builder::new().name("настройки".into()).spawn(write) {
            Ok(writer) => {
                let mut writers = self.disk.writers.lock().unwrap_or_else(PoisonError::into_inner);
                writers.retain(|w| !w.is_finished());
                writers.push(writer);
            }
            Err(e) => log::warn!("Настройки не записались: {e}"),
        }
    }

    /// Дождаться, пока всё записано: перед выходом и перезапуском
    pub fn flush(&self) {
        for writer in std::mem::take(&mut *self.disk.writers.lock().unwrap_or_else(PoisonError::into_inner)) {
            let _ = writer.join();
        }
    }

    pub fn remember(&mut self, address: &str, now: f64) {
        self.forget(address);
        self.recent.insert(0, (address.to_owned(), now));
        self.recent.truncate(RECENT);
    }

    pub fn forget(&mut self, address: &str) {
        self.recent.retain(|r| r.0 != address);
    }

    pub fn key(&self, address: &str, nick: &str) -> Option<String> {
        let id = place(address, nick);
        self.resume.iter().find(|r| r.0 == id).map(|r| r.1.clone())
    }

    pub fn keep_key(&mut self, address: &str, nick: &str, key: &str) {
        let id = place(address, nick);
        self.resume.retain(|r| r.0 != id);
        self.resume.push((id, key.to_owned()));
        let extra = self.resume.len().saturating_sub(KEYS);
        self.resume.drain(..extra);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bad_values_become_usual() {
        let s = Settings::load(&json!({ "radius": 99, "fps": 61, "volume": 0.2, "clouds": "off", "ambient": 7, "nick": 5,
            "binds": { "jump": ["KeyQ"], "use": 3 }, "graphics": "ultra", "sensitivity": 2 }));
        let want = Settings { volume: 0.2, clouds: "off", ambient: 1.0, sensitivity: 2.0, ..Settings::default() };
        assert_eq!(Settings { binds: json!({}), ..s.clone() }, want);
        assert_eq!(s.binds, json!({ "jump": ["KeyQ", null] }));
        assert_eq!(Settings::load(&s.save()), s);
        assert_eq!(Settings::load(&Value::Null), Settings::default());
    }

    #[test]
    fn remembers_servers() {
        let mut m = Memory::from(PathBuf::new(), &Value::Null);
        for i in 0..10 {
            m.remember(&format!("10.0.0.{i}:1"), f64::from(i));
            m.keep_key(&format!("10.0.0.{i}:1"), "Аня", &"a".repeat(32));
        }
        m.remember("10.0.0.5:1", 11.0);
        assert_eq!((m.recent.len(), m.recent[0].0.as_str()), (8, "10.0.0.5:1"));
        let again = Memory::from(PathBuf::new(), &m.to_json());
        assert_eq!(again.key("10.0.0.3:1", "аня"), Some("a".repeat(32)));
        assert_eq!(again.recent, m.recent);
    }
}
