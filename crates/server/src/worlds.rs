//! Список миров: каждый — папка `worlds/<id>` с `level.json`, регионами и `world.json` (название, даты).
//! Миры прежних версий single и server попадают в список сами. Удалённый мир уходит в `.trash`, откуда его можно вернуть.

use std::fs;
use std::hash::{BuildHasher, RandomState};
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use dreamland_core::js;
use dreamland_core::mobs::enemies::Difficulty;
use dreamland_core::protocol::{cut, parse_json, squeeze};
use serde_json::{Value, json};

use crate::safe_file::moment;
use crate::store::FORMAT;

const META: &str = "world.json";
/// Знаков в названии
pub const NAME_MAX: usize = 32;
const LEGACY: [(&str, &str); 2] = [("single", "Мой мир"), ("server", "Мир сервера")];
const TRASH: &str = ".trash";
/// Скрытый мир для проверки FPS: всегда один и тот же
const BENCH: &str = ".bench";
const BENCH_SEED: &str = "20";

fn legacy(id: &str) -> Option<&'static str> {
    LEGACY.iter().find(|l| l.0 == id).map(|l| l.1)
}

pub fn valid_id(id: &str) -> bool {
    (1..=40).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// Название без управляющих знаков и лишних пробелов
pub fn clean_name(name: &str) -> String {
    let kept: String = name.chars().filter(|&c| c > '\u{1f}' && c != '\u{7f}').collect();
    cut(&squeeze(&kept), NAME_MAX).to_owned()
}

/// Случайные 64 бита: зерно хеша у каждого словаря своё, его даёт система
fn entropy() -> u64 {
    RandomState::new().hash_one(0)
}

pub fn random_seed() -> i32 {
    (entropy() >> 33) as i32
}

/// Зерно из текста: число — как есть, слово — по хешу, пусто — случайное
pub fn seed_from(text: &str) -> i32 {
    let t = text.trim_matches(js::is_space);
    if t.is_empty() {
        return random_seed();
    }
    let digits = t.strip_prefix('-').unwrap_or(t);
    if (1..=15).contains(&digits.len()) && digits.bytes().all(|b| b.is_ascii_digit()) {
        return (digits.parse::<u64>().unwrap_or(0) % (1 << 31)) as i32;
    }
    let hash = t.chars().fold(2_166_136_261_u32, |h, c| (h ^ u32::from(c)).wrapping_mul(16_777_619));
    (hash % (1 << 31)) as i32
}

fn now_ms() -> f64 {
    ms(SystemTime::now())
}
fn ms(t: SystemTime) -> f64 {
    t.duration_since(UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64() * 1000.0).floor()
}
fn changed_at(path: &Path) -> Option<f64> {
    fs::metadata(path).and_then(|m| m.modified()).ok().map(ms)
}
fn read(path: &Path) -> Option<Value> {
    parse_json(&String::from_utf8_lossy(&fs::read(path).ok()?)).filter(js::truthy)
}
fn old_file(root: &Path, id: &str) -> PathBuf {
    root.join(format!("{id}.json"))
}
fn no_world() -> io::Error {
    io::Error::new(io::ErrorKind::NotFound, "Такого мира нет.")
}

#[derive(Clone, PartialEq, Debug)]
pub struct WorldInfo {
    pub id: String,
    pub name: String,
    /// None — в сохранении режима нет
    pub creative: Option<bool>,
    pub seed: Option<i64>,
    pub day: i64,
    /// Мс с 1970 года
    pub created: f64,
    pub last_played: f64,
    /// Без картинки для списка: она не часть прогресса
    pub size: u64,
    /// Когда записана картинка, мс с 1970 года; 0 — её нет
    pub preview: f64,
}

/// Картинка мира для списка: снимок при последнем выходе
pub const PREVIEW: &str = "preview.png";

/// Сведения о мире; None — это не мир
pub fn info(root: &Path, id: &str) -> Option<WorldInfo> {
    if !valid_id(id) {
        return None;
    }
    let dir = root.join(id);
    let level_file = dir.join("level.json");
    let level = read(&level_file);
    let old = legacy(id).is_some() && old_file(root, id).exists();
    if level.is_none() && !old && !dir.join(META).exists() {
        return None;
    }
    let (level, meta) = (level.unwrap_or_default(), read(&dir.join(META)).unwrap_or_default());
    let touched = changed_at(&level_file).or_else(|| changed_at(&old_file(root, id))).unwrap_or(0.0);
    let name = if meta["name"].is_null() { String::new() } else { clean_name(&js::string(&meta["name"])) };
    let mode = |v: &Value| match v.as_str() {
        Some("creative") => Some(true),
        Some("survival") => Some(false),
        _ => None,
    };
    let files = fs::read_dir(&dir).into_iter().flatten().flatten();
    Some(WorldInfo {
        id: id.to_owned(),
        name: if name.is_empty() { legacy(id).unwrap_or(id).to_owned() } else { name },
        creative: mode(&level["mode"]).or_else(|| mode(&meta["mode"])),
        seed: js::integer(&level["seed"]).map(|s| s as i64),
        day: js::integer(&level["day"]).unwrap_or(0.0) as i64,
        created: meta["created"].as_f64().unwrap_or(touched),
        last_played: meta["lastPlayed"].as_f64().unwrap_or(touched),
        size: files
            .filter(|f| f.file_name() != PREVIEW)
            .filter_map(|f| f.metadata().ok())
            .filter(|m| m.is_file())
            .map(|m| m.len())
            .sum(),
        preview: changed_at(&dir.join(PREVIEW)).unwrap_or(0.0),
    })
}

/// Все миры, сначала недавние
pub fn list(root: &Path) -> Vec<WorldInfo> {
    let mut ids: Vec<String> = Vec::new();
    for f in fs::read_dir(root).into_iter().flatten().flatten() {
        let name = f.file_name().to_string_lossy().into_owned();
        let id = match name.strip_suffix(".json") {
            Some(id) if legacy(id).is_some() => id.to_owned(),
            _ if valid_id(&name) && f.path().is_dir() => name,
            _ => continue,
        };
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    let mut out: Vec<WorldInfo> = ids.iter().filter_map(|id| info(root, id)).collect();
    out.sort_by(|a, b| b.last_played.total_cmp(&a.last_played));
    out
}

fn base36(mut n: u64) -> String {
    let mut out = Vec::new();
    loop {
        out.push(char::from_digit((n % 36) as u32, 36).unwrap_or('0'));
        n /= 36;
        if n == 0 {
            return out.iter().rev().collect();
        }
    }
}

/// Новый мир; зерно — текст или пусто
pub fn create(root: &Path, name: &str, creative: bool, difficulty: Difficulty, seed: &str) -> io::Result<WorldInfo> {
    let title = Some(clean_name(name)).filter(|n| !n.is_empty()).unwrap_or_else(|| "Новый мир".into());
    let now = now_ms();
    let id = loop {
        let id = format!("w{}{}", base36(now as u64), base36(entropy() % 1296));
        if !root.join(&id).exists() {
            break id;
        }
    };
    let dir = root.join(&id);
    fs::create_dir_all(&dir)?;
    let mode = if creative { "creative" } else { "survival" };
    let level = json!({
        "format": FORMAT, "seed": seed_from(seed), "time": 30, "difficulty": difficulty.key(), "mode": mode,
        "caves": 3, "rich": true, "trees": 2, "flora": true, "land": 2, "terrain": { "v": 2 }, "players": {},
    });
    fs::write(dir.join("level.json"), level.to_string())?;
    let meta = json!({ "name": title, "mode": mode, "created": js::num(now), "lastPlayed": js::num(now) });
    fs::write(dir.join(META), meta.to_string())?;
    info(root, &id).ok_or_else(no_world)
}

fn write_meta(root: &Path, id: &str, key: &str, value: Value) -> io::Result<WorldInfo> {
    let world = info(root, id).ok_or_else(no_world)?;
    let dir = root.join(id);
    fs::create_dir_all(&dir)?;
    let mut meta = read(&dir.join(META)).filter(Value::is_object).unwrap_or_else(|| json!({}));
    meta["name"] = json!(world.name);
    meta["created"] = js::num(world.created);
    meta["lastPlayed"] = js::num(world.last_played);
    meta[key] = value;
    fs::write(dir.join(META), meta.to_string())?;
    info(root, id).ok_or_else(no_world)
}

pub fn rename(root: &Path, id: &str, name: &str) -> io::Result<WorldInfo> {
    let title = clean_name(name);
    if title.is_empty() {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "Название не может быть пустым."));
    }
    write_meta(root, id, "name", json!(title))
}

/// В мир зашли: для порядка в списке
pub fn touch(root: &Path, id: &str) -> io::Result<WorldInfo> {
    write_meta(root, id, "lastPlayed", js::num(now_ms()))
}

/// Мир уходит в `.trash/<id>-<время>`; совсем не стирается
pub fn delete(root: &Path, id: &str) -> io::Result<()> {
    info(root, id).ok_or_else(no_world)?;
    let (stamp, trash) = (moment(), root.join(TRASH));
    for from in [root.join(id), old_file(root, id)] {
        if from.exists() {
            fs::create_dir_all(&trash)?;
            let name = from.file_name().map_or(String::new(), |n| n.to_string_lossy().into_owned());
            fs::rename(&from, trash.join(format!("{name}-{stamp}")))?;
        }
    }
    Ok(())
}

/// Временный мир для проверки FPS. Возвращает его папку миров и номер
pub fn create_bench(root: &Path) -> io::Result<(PathBuf, String)> {
    clear_bench(root)?;
    let bench = root.join(BENCH);
    let world = create(&bench, "Проверка FPS", true, Difficulty::Peaceful, BENCH_SEED)?;
    Ok((bench, world.id))
}

pub fn clear_bench(root: &Path) -> io::Result<()> {
    match fs::remove_dir_all(root.join(BENCH)) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// Папка мира и файл старого формата, если у этого мира он может быть
pub fn paths(root: &Path, id: &str) -> Option<(PathBuf, Option<PathBuf>)> {
    valid_id(id).then(|| (root.join(id), legacy(id).map(|_| old_file(root, id))))
}
