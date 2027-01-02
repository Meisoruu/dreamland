//! Мир на диске и в памяти. Блок — изменение, если есть, иначе созданный по зерну.
//!
//! Папка мира: `level.json` — зерно, время, настройки, игроки, животные и прочее; `r.<x>.<z>.bin` — изменения блоков
//! по регионам 32×32 чанка. Записываются только изменённые регионы. Файл, который не читается, не перезаписывается никогда.

use std::cell::RefCell;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use dreamland_core::blocks::shapes::{Blocks, World};
use dreamland_core::blocks::{AIR, BEDROCK, CAMPFIRE, CAMPFIRE_LIT, DIAMOND_ORE, Id, tables};
use dreamland_core::config::{CHUNK, DAY_LENGTH, HEIGHT, WORLD_LIMIT};
use dreamland_core::hash::{FastBuild, FastMap, FastSet};
use dreamland_core::js;
use dreamland_core::math::{Point, cents, round};
use dreamland_core::mobs::enemies::Difficulty;
use dreamland_core::protocol::{clean_nick, parse_json};
use dreamland_core::sky::clouds::Sky;
use dreamland_core::world::caves::{diamond_top, late_diamonds};
use dreamland_core::world::generator::{Chunk, Features, Generator, Spawn};
use dreamland_core::world::terrain::blend::settle;
use dreamland_core::world::{Blocks as Cells, Rules, block_index};
use indexmap::{IndexMap, IndexSet};
use serde_json::{Map, Value, json};

use crate::region::{self, Entry, REGION};
use crate::safe_file::{self, Damage, Loaded, Options, SafeFile, is_busy, stamp, when};
use crate::worlds::random_seed;

/// 1 — старый формат одним файлом
pub const FORMAT: u32 = 2;
/// Созданных чанков в памяти
const CACHE: usize = 1024;
/// Предел изменённых блоков в мире
pub const MAX_MODS: usize = 2_000_000;
const MAX_PLAYERS: usize = 1000;
/// Поле level.json: чанки прежнего мира, где алмазов не будет
const OPENED: &str = "opened";
/// Поле level.json: новая земля. В «land» у таких миров по-прежнему 1 или 2: версии до 2.3.0 третью не знают,
/// а незнакомые поля оставляют как есть
const TERRAIN: &str = "terrain";
/// Насколько выше алмазов и в стороны от раскопанного мог видеть игрок
const SEEN_UP: i32 = 4;
const SEEN_AROUND: i32 = 6;
const MAX_HP: i32 = 20;

type Region = (i32, i32);
/// Индекс блока → блок, по порядку изменений: в этом порядке они идут в файл
type Mods = IndexMap<u16, Id, FastBuild>;

/// Мир не открыт, файлы не тронуты
#[derive(Clone, PartialEq, Debug)]
pub struct LoadError(pub String);

impl std::fmt::Display for LoadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for LoadError {}

/// Кто чаще всего держит чужие файлы
const HOLDERS: &str = if cfg!(windows) { " (OneDrive, антивирус)" } else { "" };

/// Почему мир не сохраняется и что делать
pub fn describe(err: &io::Error) -> (String, String) {
    use io::ErrorKind::{ReadOnlyFilesystem, StorageFull};
    match err.kind() {
        StorageFull => {
            ("на диске нет места".into(), "освободите место на диске — игра повторит сохранение через 30 секунд.".into())
        }
        ReadOnlyFilesystem => ("диск только для чтения".into(), "перенесите игру на обычный диск.".into()),
        _ if is_busy(err) => (
            format!("файл занят другой программой или нет прав на запись ({err})"),
            format!(
                "закройте программы, которые могут держать файл{HOLDERS}, или подождите — игра повторяет сохранение \
                 каждые 30 секунд."
            ),
        ),
        _ => (
            err.to_string(),
            "не закрывайте игру, если можно, и проверьте папку с мирами — игра повторит сохранение через 30 секунд.".into(),
        ),
    }
}

fn unreadable(err: &io::Error, path: &Path) -> LoadError {
    log::error!("Мир не загружен ({err}): {}", path.display());
    LoadError(if is_busy(err) {
        format!(
            "Файл мира занят другой программой{HOLDERS}. Закройте её или подождите и попробуйте снова. \
             Мир не тронут. Файл: {}",
            path.display()
        )
    } else {
        format!(
            "Не удалось прочитать файл мира ({err}). Мир не тронут — проверьте файл и попробуйте снова. Файл: {}",
            path.display()
        )
    })
}

/// Игрок в сохранении. Разбирают поля те, кому они нужны
#[derive(Clone, PartialEq, Debug, Default)]
pub struct SavedPlayer {
    pub at: Point,
    pub inv: Option<Value>,
    pub food: Option<Value>,
    pub bed: Option<[i32; 3]>,
    pub needs: Option<Value>,
    pub hp: Option<i32>,
    /// Поля, которых эта версия не знает
    pub other: Map<String, Value>,
}

impl SavedPlayer {
    fn load(p: &Value) -> Option<Self> {
        let at = Point::new(p["x"].as_f64()?, p["y"].as_f64()?, p["z"].as_f64()?);
        let some = |v: &Value| Some(v.clone()).filter(js::truthy);
        let bed = p["bed"].as_array().filter(|b| b.len() == 3);
        let mut needs = Map::new();
        for key in ["th", "ps"] {
            if let Some(v) = p["needs"][key].as_f64() {
                needs.insert(key.into(), js::num(v));
            }
        }
        let mut other = p.as_object()?.clone();
        other.retain(|k, _| !["x", "y", "z", "inv", "food", "bed", "needs", "hp"].contains(&k.as_str()));
        Some(Self {
            at,
            other,
            inv: Some(p["inv"].clone()).filter(|v| v.is_object() || v.is_array()),
            food: some(&p["food"]),
            bed: bed.and_then(|b| Some([js::int32(&b[0])?, js::int32(&b[1])?, js::int32(&b[2])?])),
            needs: (!needs.is_empty()).then_some(Value::Object(needs)),
            hp: js::int32(&p["hp"]).filter(|hp| (0..=MAX_HP).contains(hp)),
        })
    }

    fn save(&self) -> Value {
        let mut out = Value::Object(self.other.clone());
        for (key, v) in [("x", self.at.x), ("y", self.at.y), ("z", self.at.z)] {
            out[key] = js::num(v);
        }
        let mut put = |key: &str, v: Option<Value>| {
            if let Some(v) = v {
                out[key] = v;
            }
        };
        put("inv", self.inv.clone());
        put("food", self.food.clone());
        put("bed", self.bed.map(|b| json!(b)));
        put("needs", self.needs.clone());
        put("hp", self.hp.map(|hp| json!(hp)));
        out
    }
}

/// Созданные чанки: лишний — тот, к которому дольше всех не обращались
#[derive(Default)]
struct Cache {
    map: FastMap<(i32, i32), (Rc<Chunk>, u64)>,
    now: u64,
}

/// Чанк с изменениями; без них — сам созданный чанк, не копия
pub enum Now {
    Same(Rc<Chunk>),
    Changed(Box<Cells>),
}

impl std::ops::Deref for Now {
    type Target = Cells;

    fn deref(&self) -> &Cells {
        match self {
            Self::Same(chunk) => &chunk.data,
            Self::Changed(data) => data,
        }
    }
}

pub struct WorldStore {
    pub dir: PathBuf,
    /// Старый файл мира одним JSON — его нужно перевести в папку
    legacy: Option<PathBuf>,
    options: Options,
    max_mods: usize,
    pub generator: Generator,
    pub spawn: Spawn,
    /// Прежний мир: алмазы кладёт сервер, а клиент узнаёт о них как об изменениях. Здесь чанки, где под землёй уже
    /// бывали: в них всё остаётся как было
    late: Option<FastSet<(i32, i32)>>,
    cache: RefCell<Cache>,
    mods: FastMap<(i32, i32), Mods>,
    mod_count: usize,
    pub time: f64,
    /// Номер суток
    pub day: i64,
    pub sky: Sky,
    pub difficulty: Difficulty,
    /// В сохранении может не быть — решит сервер
    pub creative: Option<bool>,
    pub pvp: Option<bool>,
    pub thirst: Option<bool>,
    /// Первое дерево уже срубили: музыка начала игры звучала
    pub first_wood: bool,
    pub players: IndexMap<String, SavedPlayer>,
    /// level.json, каким его прочитали: животные, дома, ферма, места смерти — и поля, которых эта версия не знает
    pub level: Map<String, Value>,
    /// Мир прочитан, а не начат заново
    pub loaded: bool,
    /// Что сказать хозяину мира: восстановлен из копии и тому подобное
    pub warnings: Vec<String>,
    dirty: IndexSet<Region>,
    pub level_dirty: bool,
    files: FastMap<Region, Arc<SafeFile>>,
    level_file: Arc<SafeFile>,
    /// Из-за чего мир не сохраняется
    failing: Option<String>,
}

/// Собранное сохранение: записать его можно в другом потоке
pub struct Save {
    regions: Vec<(Region, Arc<SafeFile>, Vec<u8>, u64)>,
    level: (Arc<SafeFile>, Vec<u8>, u64),
}

pub struct Saved {
    regions: Vec<Region>,
    level: bool,
    error: Option<io::Error>,
}

impl Save {
    pub fn run(self) -> Saved {
        let mut out = Saved { regions: Vec::new(), level: false, error: None };
        for (region, file, data, ticket) in self.regions {
            if let Err(e) = file.write(&data, ticket) {
                out.regions.push(region);
                out.error.get_or_insert(e);
            }
        }
        let (file, data, ticket) = self.level;
        if let Err(e) = file.write(&data, ticket) {
            out.level = true;
            out.error.get_or_insert(e);
        }
        out
    }
}

/// Что сказать хозяину мира после записи
#[derive(Clone, PartialEq, Debug)]
pub enum SaveNews {
    Saved,
    /// Снова сохраняется после ошибки
    Again,
    /// Причина и что делать
    Failed(String, String),
    /// Ошибка та же — второй раз не говорим
    StillFailing,
}

fn chunk_of(x: i32, z: i32) -> (i32, i32) {
    (x >> 4, z >> 4)
}
fn region_of((cx, cz): (i32, i32)) -> Region {
    (cx.div_euclid(REGION), cz.div_euclid(REGION))
}
fn index_of(x: i32, y: i32, z: i32) -> u16 {
    block_index(x & 15, y, z & 15) as u16
}
/// Горение костров в сохранение не пишется: горящий костёр загружается погасшим
fn unlit(id: Id) -> Id {
    if id == CAMPFIRE_LIT { CAMPFIRE } else { id }
}
fn plain_name(path: &Path) -> String {
    path.file_name().map_or(String::new(), |n| n.to_string_lossy().into_owned())
}

fn parse_level(raw: &[u8]) -> Result<Map<String, Value>, String> {
    let Some(Value::Object(level)) = parse_json(&String::from_utf8_lossy(raw)) else {
        return Err("это не JSON мира".into());
    };
    let seed = level.get("seed").and_then(js::integer);
    if seed.is_some() { Ok(level) } else { Err("нет seed".into()) }
}

/// Ключ блока старого формата: `x,y,z`
fn legacy_cell(key: &str) -> Option<[i32; 3]> {
    let parts: Vec<&str> = key.split(',').collect();
    let [x, y, z] = parts[..] else { return None };
    let number = |s: &str, minus: bool, max: usize| -> Option<i32> {
        let digits = if minus { s.strip_prefix('-').unwrap_or(s) } else { s };
        let good = (1..=max).contains(&digits.len()) && digits.bytes().all(|b| b.is_ascii_digit());
        if good { s.parse().ok() } else { None }
    };
    let cell = [number(x, true, 5)?, number(y, false, 2)?, number(z, true, 5)?];
    let inside = cell[0].abs() <= WORLD_LIMIT && cell[2].abs() <= WORLD_LIMIT && (1..HEIGHT as i32).contains(&cell[1]);
    inside.then_some(cell)
}

fn pair(c: &Value) -> Option<(i32, i32)> {
    Some((js::int32(&c[0])?, js::int32(&c[1])?))
}

/// Все места, о которых помнит мир: животные, могилы, сундуки, грядки. Ищем по виду записи, а не по названиям полей,
/// чтобы не пропустить ни одного: `"x,y,z"`, `{ x, z }`, `[x, y, z]` или `[номер, x, y, z, …]`
fn places(v: &Value, out: &mut FastSet<(i32, i32)>) {
    let mut add = |x: f64, z: f64| {
        if x.abs().max(z.abs()) <= f64::from(WORLD_LIMIT) {
            out.insert(chunk_of(x.floor() as i32, z.floor() as i32));
        }
    };
    let mut cell = |s: &str| {
        let mut n = s.split(',').map(|n| n.parse::<i32>().ok());
        if let (Some(Some(x)), Some(Some(_)), Some(Some(z))) = (n.next(), n.next(), n.next()) {
            add(x.into(), z.into());
        }
    };
    match v {
        Value::String(s) => cell(s),
        Value::Object(m) => {
            m.keys().for_each(|k| cell(k));
            if let (Some(x), Some(z)) = (v["x"].as_f64(), v["z"].as_f64()) {
                add(x, z);
            }
            m.values().for_each(|v| places(v, out));
        }
        Value::Array(list) => {
            let n: Vec<_> = list.iter().take(4).map(Value::as_f64).collect();
            match n[..] {
                [Some(x), Some(_), Some(z)] | [Some(_), Some(x), Some(_), Some(z)] => add(x, z),
                _ => {}
            }
            list.iter().for_each(|v| places(v, out));
        }
        _ => {}
    }
}

/// Файлы папки без вложенных папок. Недописанной копии под этим именем не бывает
fn copy_folder(from: &Path, to: &Path) -> io::Result<()> {
    let mut part = to.as_os_str().to_owned();
    part.push(".part");
    let part = PathBuf::from(part);
    fs::create_dir_all(&part)?;
    for f in fs::read_dir(from)? {
        let f = f?;
        if f.file_type()?.is_file() {
            fs::copy(f.path(), part.join(f.file_name()))?;
        }
    }
    fs::rename(part, to)
}

impl WorldStore {
    pub fn open(dir: &Path, legacy: Option<PathBuf>) -> Result<Self, LoadError> {
        Self::open_with(dir, legacy, Options::default(), MAX_MODS)
    }

    pub fn open_with(dir: &Path, legacy: Option<PathBuf>, options: Options, max_mods: usize) -> Result<Self, LoadError> {
        let mut w = Self {
            dir: dir.to_owned(),
            legacy,
            max_mods,
            generator: Generator::new(0, Features::NEW),
            spawn: Spawn::default(),
            late: None,
            cache: RefCell::default(),
            mods: FastMap::default(),
            mod_count: 0,
            time: DAY_LENGTH * 0.05, // новый мир начинается утром
            day: 0,
            sky: Sky::default(),
            difficulty: Difficulty::Normal,
            creative: None,
            pvp: None,
            thirst: None,
            first_wood: false,
            players: IndexMap::new(),
            level: Map::new(),
            loaded: false,
            warnings: Vec::new(),
            dirty: IndexSet::new(),
            level_dirty: false,
            files: FastMap::default(),
            level_file: Arc::new(SafeFile::new(dir.join("level.json"), options.clone())),
            failing: None,
            options,
        };
        let migrated = w.load()?;
        w.loaded = w.level.contains_key("seed");
        w.apply_level();
        if migrated {
            w.finish_migration()?;
        }
        Ok(w)
    }

    fn warn(&mut self, text: String, damage: &Damage) {
        log::warn!("{text} Причина: {}", damage.error);
        self.warnings.push(text);
    }

    /// true — мир прочитан из старого файла, и его надо записать по-новому
    fn load(&mut self) -> Result<bool, LoadError> {
        let path = self.level_file.path.clone();
        let raw = safe_file::load(&path, parse_level, &self.options).map_err(|e| unreadable(&e, &path))?;
        match raw {
            Loaded::Missing => {
                let mut left: Vec<String> = fs::read_dir(&self.dir)
                    .map(|list| list.flatten().map(|f| f.file_name().to_string_lossy().into_owned()).collect())
                    .unwrap_or_default();
                left.retain(|f| !f.ends_with(".tmp") && (region::parse_name(f).is_some() || f.starts_with("level.json.")));
                left.sort();
                if !left.is_empty() {
                    // Без level.json неизвестно зерно: регионы смешались бы с чужим миром
                    left.truncate(3);
                    return Err(LoadError(format!(
                        "В папке мира нет файла level.json, но есть другие файлы мира ({}). Мир не тронут — верните \
                         level.json (например, из level.json.bak1) или перенесите папку. Папка: {}",
                        left.join(", "),
                        self.dir.display()
                    )));
                }
                match self.legacy.clone().filter(|f| f.exists()) {
                    Some(file) => return self.migrate(&file),
                    None => self.level_dirty = true, // новый мир сразу запишем, чтобы запомнить зерно
                }
            }
            Loaded::Broken(damage) => {
                // Зерно потеряно: весь прежний мир откладываем целиком и начинаем новый
                let mut aside = self.dir.as_os_str().to_owned();
                aside.push(format!(".broken-{}", stamp()));
                let aside = PathBuf::from(aside);
                fs::rename(&self.dir, &aside).map_err(|e| unreadable(&e, &self.dir))?;
                let text = format!(
                    "Файл мира испорчен, целых резервных копий нет. Начат новый мир; старый отложен в папку {}.",
                    plain_name(&aside)
                );
                self.warn(text, &damage);
                self.level_dirty = true;
            }
            Loaded::Good(level) => {
                self.level_file.rotate_now(); // копия при каждой загрузке: копии — из разных игр
                self.level = level;
                self.load_regions()?;
            }
            Loaded::Recovered { data, from, time, damage } => {
                let text = format!(
                    "Файл мира был испорчен. Он восстановлен из резервной копии {from} (сохранена {}). Испорченный файл \
                     отложен как {}.",
                    when(time),
                    damage.aside
                );
                self.warn(text, &damage);
                self.level = data;
                self.load_regions()?;
            }
        }
        Ok(false)
    }

    fn load_regions(&mut self) -> Result<(), LoadError> {
        // Порядок важен, когда изменений больше, чем можно. Windows отдаёт файлы по именам, Linux — как попало
        let mut list: Vec<_> = fs::read_dir(&self.dir).map_err(|e| unreadable(&e, &self.dir))?.flatten().collect();
        list.sort_by_key(fs::DirEntry::file_name);
        let mut skipped = 0;
        for file in list {
            let name = file.file_name().to_string_lossy().into_owned();
            let Some((rx, rz)) = region::parse_name(&name) else { continue };
            let path = file.path();
            let raw = safe_file::load(&path, region::decode, &self.options).map_err(|e| unreadable(&e, &path))?;
            let entries = match raw {
                Loaded::Missing => continue,
                Loaded::Broken(damage) => {
                    let text = format!(
                        "Часть мира (файл {name}) испорчена, целых резервных копий нет. Постройки в этой части пропали; \
                         испорченный файл отложен как {}.",
                        damage.aside
                    );
                    self.warn(text, &damage);
                    continue;
                }
                Loaded::Recovered { data, from, time, damage } => {
                    let text = format!(
                        "Часть мира (файл {name}) была испорчена и восстановлена из резервной копии {from} (сохранена {}).",
                        when(time)
                    );
                    self.warn(text, &damage);
                    data
                }
                Loaded::Good(data) => {
                    self.file((rx, rz)).rotate_now();
                    data
                }
            };
            for (chunk, index, id) in entries {
                let chunk = i32::from(chunk);
                let at = (rx * REGION + chunk % REGION, rz * REGION + chunk / REGION);
                let far = |c: i32| (c * CHUNK as i32).abs() > WORLD_LIMIT + CHUNK as i32;
                if far(at.0) || far(at.1) || self.mod_count >= self.max_mods {
                    skipped += 1;
                    continue;
                }
                if id == CAMPFIRE_LIT {
                    self.dirty.insert((rx, rz)); // погасшие костры — и на диск
                }
                self.put(at, index, unlit(id));
            }
        }
        if skipped > 0 {
            log::warn!("При загрузке мира пропущено изменений: {skipped}");
        }
        Ok(())
    }

    /// Старый формат: один JSON `{ seed, time, mods: { "x,y,z": "имя" }, players }`
    fn migrate(&mut self, path: &Path) -> Result<bool, LoadError> {
        let raw = safe_file::load(path, parse_level, &self.options).map_err(|e| unreadable(&e, path))?;
        let mut level = match raw {
            Loaded::Missing => return Ok(false),
            Loaded::Broken(damage) => {
                let text = format!(
                    "Файл мира испорчен, целых резервных копий нет. Начат новый мир; старый файл отложен как {}.",
                    damage.aside
                );
                self.warn(text, &damage);
                self.level_dirty = true;
                return Ok(false);
            }
            Loaded::Recovered { data, from, time, damage } => {
                let text = format!(
                    "Файл мира был испорчен. Он восстановлен из резервной копии {from} (сохранена {}). Испорченный файл \
                     отложен как {}.",
                    when(time),
                    damage.aside
                );
                self.warn(text, &damage);
                data
            }
            Loaded::Good(data) => data,
        };
        let mut skipped = 0;
        if let Some(Value::Object(mods)) = level.remove("mods") {
            for (key, name) in &mods {
                let id = name.as_str().and_then(|n| tables().id(n)).filter(|&id| id != BEDROCK);
                match (legacy_cell(key), id) {
                    (Some([x, y, z]), Some(id)) if self.mod_count < self.max_mods => {
                        self.put(chunk_of(x, z), index_of(x, y, z), unlit(id));
                    }
                    _ => skipped += 1,
                }
            }
        }
        if skipped > 0 {
            log::warn!("При переводе мира в новый формат пропущено записей: {skipped}");
        }
        self.level = level;
        Ok(true)
    }

    /// Старый файл переименовываем, только когда мир уже записан в папку
    fn finish_migration(&mut self) -> Result<(), LoadError> {
        let Some(old) = self.legacy.clone() else { return Ok(()) };
        self.dirty = self.mods.keys().map(|&c| region_of(c)).collect();
        self.level_dirty = true;
        if let SaveNews::Failed(why, _) = self.save_now() {
            return Err(LoadError(format!(
                "Не удалось записать мир в новом формате ({why}). Старый файл не тронут: {}",
                old.display()
            )));
        }
        let stem = old.file_stem().map_or(String::new(), |s| s.to_string_lossy().into_owned());
        let mut target = old.with_file_name(format!("{stem}.old-format.json"));
        if target.exists() {
            target = old.with_file_name(format!("{stem}.old-format-{}.json", stamp()));
        }
        match fs::rename(&old, &target) {
            Ok(()) => log::info!(
                "Мир переведён в новый формат ({} изменений); старый файл сохранён как {}",
                self.mod_count,
                plain_name(&target)
            ),
            Err(e) => log::warn!("Мир переведён в новый формат, но старый файл не удалось переименовать ({e})"),
        }
        Ok(())
    }

    fn apply_level(&mut self) {
        let empty = Value::Null;
        let level = std::mem::take(&mut self.level);
        let get = |key: &str| level.get(key).unwrap_or(&empty);
        let seed = js::integer(get("seed")).map_or_else(random_seed, |s| s as i64 as i32);
        // Старые миры остаются какими были: чего в файле нет, того тогда ещё не было
        let terrain = get(TERRAIN);
        let old = terrain["old"].as_array().map(|list| list.iter().filter_map(pair).collect::<Vec<_>>());
        let land = match get("land") {
            _ if !self.loaded || terrain["v"] == 2 && old.is_none() => Features::NEW.land,
            _ if terrain.is_object() && old.is_none() => 3,
            v if v == 2 => 2,
            _ => 1,
        };
        let features = Features {
            land,
            trees: !self.loaded || get("trees") == 2,
            // В файле у новых миров «caves: 3, rich»: 2.0.0 знает только третьи пещеры, а незнакомые сделала бы первыми
            version: match js::int32(get("caves")) {
                _ if !self.loaded => 4,
                Some(3 | 4) if get("rich") == &Value::Bool(true) => 4,
                Some(v @ 2..=4) => v as _,
                _ => 1,
            },
            flora: land >= 2 || get("flora") == &Value::Bool(true),
        };
        self.generator = Generator::new(seed, Rules { features, old: old.map(Into::into) });
        self.spawn = self.generator.spawn_point();
        let known = level.get(OPENED).cloned();
        if self.loaded {
            if let Some(t) = get("time").as_f64() {
                self.time = t % DAY_LENGTH;
            }
            self.day = js::integer(get("day")).filter(|&d| d >= 0.0).unwrap_or(0.0) as i64;
            self.sky = Sky::load(get("sky"));
            self.difficulty = get("difficulty").as_str().and_then(Difficulty::find).unwrap_or_default();
            self.creative = match get("mode").as_str() {
                Some("creative") => Some(true),
                Some("survival") => Some(false),
                _ => None,
            };
            self.pvp = get("pvp").as_bool();
            self.thirst = get("thirst").as_bool();
            // Мир, в котором уже играли до появления музыки начала, — начатый
            let played = get("players").as_object().is_some_and(|p| !p.is_empty());
            self.first_wood = get("firstWood").as_bool().unwrap_or(played);
            for (nick, p) in get("players").as_object().into_iter().flatten() {
                if let Some(p) = SavedPlayer::load(p).filter(|_| clean_nick(nick) == *nick && !nick.is_empty()) {
                    self.players.insert(nick.clone(), p);
                }
            }
        }
        self.level = level;
        if land >= 3 {
            self.level.entry(TERRAIN).or_insert_with(|| json!({ "v": 2 }));
        }
        if features.version < 4 {
            self.add_diamonds(known.as_ref());
        }
    }

    /// Алмазы прежнего мира. Где бывали под землёй, решаем один раз, при первом открытии: потом игрок копает дальше,
    /// и руда не должна исчезать у него на глазах
    fn add_diamonds(&mut self, known: Option<&Value>) {
        let saved = known.and_then(Value::as_array).map(|list| list.iter().filter_map(pair).collect());
        self.late = Some(saved.unwrap_or_else(|| {
            let opened = self.opened();
            let mut list: Vec<_> = opened.iter().copied().collect();
            list.sort_unstable();
            log::info!("В прежнем мире появятся алмазы; чанков, где под землёй уже бывали: {}", list.len());
            self.level.insert(OPENED.into(), json!(list));
            self.level_dirty = true;
            opened
        }));
    }

    /// Мир начат до новой земли: там, где уже жили, оставить прежнюю, дальше — новую. Решается один раз, при первом
    /// открытии, и сразу пишется на диск. Перед этим мир целиком копируется в `backup`; не вышло — всё остаётся как было
    pub fn renew(&mut self, backup: &Path) -> io::Result<bool> {
        let rules = self.generator.rules();
        if !self.loaded || rules.features.land >= 3 || rules.old.is_some() {
            return Ok(false);
        }
        if self.dirty()
            && let SaveNews::Failed(why, _) = self.save_now()
        {
            return Err(io::Error::other(why));
        }
        copy_folder(&self.dir, backup)?;
        let mut lived: FastSet<(i32, i32)> = self.mods.keys().copied().collect();
        for p in self.players.values() {
            lived.insert(chunk_of(p.at.x.floor() as i32, p.at.z.floor() as i32));
            lived.extend(p.bed.map(|[x, _, z]| chunk_of(x, z)));
        }
        self.late.iter().for_each(|opened| lived.extend(opened));
        self.level.iter().filter(|(key, _)| *key != OPENED).for_each(|(_, v)| places(v, &mut lived));
        let cells = settle(&self.generator, lived);
        log::info!("Прежняя земля осталась в {} клетках вокруг обжитых мест, дальше — новая", cells.len());
        self.level.insert(TERRAIN.into(), json!({ "v": 1, "old": cells }));
        self.level_dirty = true;
        if let SaveNews::Failed(why, _) = self.save_now() {
            self.level.remove(TERRAIN);
            return Err(io::Error::other(why));
        }
        self.generator = Generator::new(self.seed(), Rules { features: rules.features, old: Some(cells.into()) });
        self.cache.take();
        Ok(true)
    }

    /// Мир без добавленных алмазов — для сверки с прежней игрой
    pub fn without_diamonds(&mut self) {
        self.late = None;
        self.level.remove(OPENED);
        self.cache.take();
    }

    /// Чанки, где под землёй копали, строили или сейчас стоит игрок. Стены видно и сквозь край чанка
    fn opened(&self) -> FastSet<(i32, i32)> {
        let deep = diamond_top(&self.generator) + SEEN_UP;
        let mut out = FastSet::default();
        let mut close = |x: i32, z: i32, far: i32| {
            for cz in (z - far) >> 4..=(z + far) >> 4 {
                for cx in (x - far) >> 4..=(x + far) >> 4 {
                    out.insert((cx, cz));
                }
            }
        };
        for (&(cx, cz), mods) in &self.mods {
            for &i in mods.keys().filter(|&&i| i32::from(i >> 8) <= deep) {
                close(cx * 16 + i32::from(i & 15), cz * 16 + i32::from(i >> 4 & 15), SEEN_AROUND);
            }
        }
        for at in self.players.values().map(|p| p.at).filter(|at| at.y <= f64::from(deep)) {
            close(at.x.floor() as i32, at.z.floor() as i32, 16);
        }
        out
    }

    pub fn seed(&self) -> i32 {
        self.generator.seed
    }

    /// Созданный чанк, без изменений
    pub fn chunk(&self, cx: i32, cz: i32) -> Rc<Chunk> {
        let mut cache = self.cache.borrow_mut();
        cache.now += 1;
        let now = cache.now;
        if let Some((chunk, used)) = cache.map.get_mut(&(cx, cz)) {
            *used = now;
            return chunk.clone();
        }
        let mut chunk = self.generator.generate_chunk(cx, cz);
        if self.late.as_ref().is_some_and(|opened| !opened.contains(&(cx, cz))) {
            late_diamonds(&self.generator, &mut chunk.data, cx, cz);
        }
        let chunk = Rc::new(chunk);
        cache.map.insert((cx, cz), (chunk.clone(), now));
        if cache.map.len() > CACHE
            && let Some(old) = cache.map.iter().min_by_key(|(_, v)| v.1).map(|(&k, _)| k)
        {
            cache.map.remove(&old);
        }
        chunk
    }

    /// Чанк вместе с изменениями
    pub fn chunk_now(&self, cx: i32, cz: i32) -> Now {
        let chunk = self.chunk(cx, cz);
        let Some(mods) = self.mods.get(&(cx, cz)).filter(|m| !m.is_empty()) else { return Now::Same(chunk) };
        let mut data = chunk.data.clone();
        for (&i, &id) in mods {
            data[i as usize] = id;
        }
        Now::Changed(data)
    }

    /// То же, если чанк уже в памяти
    pub fn chunk_here(&self, cx: i32, cz: i32) -> Option<Now> {
        self.is_chunk_loaded(cx, cz).then(|| self.chunk_now(cx, cz))
    }

    /// Изменения чанка для игрока: чем он отличается от созданного клиентом
    pub fn chunk_mods(&self, cx: i32, cz: i32) -> Vec<(u16, Id)> {
        let mods = self.mods.get(&(cx, cz));
        let mut out = Vec::new();
        if self.late.is_some() {
            let end = block_index(0, diamond_top(&self.generator) + 1, 0);
            let ore = self.chunk(cx, cz).data[..end]
                .iter()
                .enumerate()
                .filter(|&(_, &id)| id == DIAMOND_ORE)
                .map(|(i, _)| i as u16)
                .collect::<Vec<_>>();
            out.extend(ore.into_iter().filter(|i| mods.is_none_or(|m| !m.contains_key(i))).map(|i| (i, DIAMOND_ORE)));
        }
        out.extend(mods.into_iter().flatten().map(|(&i, &id)| (i, id)));
        out
    }

    /// Меняли ли в чанке хоть один блок
    pub fn has_mods(&self, cx: i32, cz: i32) -> bool {
        self.mods.contains_key(&(cx, cz))
    }

    /// Номера изменённых клеток чанка
    pub fn changed_cells(&self, cx: i32, cz: i32) -> impl Iterator<Item = u16> + '_ {
        self.mods.get(&(cx, cz)).into_iter().flat_map(|m| m.keys().copied())
    }

    pub fn mod_count(&self) -> usize {
        self.mod_count
    }

    fn modified(&self, x: i32, y: i32, z: i32) -> Option<Id> {
        self.mods.get(&chunk_of(x, z))?.get(&index_of(x, y, z)).copied()
    }

    fn generated(&self, x: i32, y: i32, z: i32) -> Id {
        self.chunk(x >> 4, z >> 4).data[index_of(x, y, z) as usize]
    }

    fn put(&mut self, chunk: (i32, i32), index: u16, id: Id) {
        if self.mods.entry(chunk).or_default().insert(index, id).is_none() {
            self.mod_count += 1;
        }
    }

    /// Записать блок. Возвращает, что было в клетке; None — не записан: край мира или предел изменений.
    /// simulation — вода и лава, их предел не держит. Блок, совпавший с созданным, хранить не нужно
    pub fn replace(&mut self, x: i32, y: i32, z: i32, id: Id, simulation: bool) -> Option<Id> {
        if !(0..HEIGHT as i32).contains(&y) {
            return None;
        }
        let (chunk, index) = (chunk_of(x, z), index_of(x, y, z));
        let generated = self.generated(x, y, z);
        let was = self.modified(x, y, z);
        if id == generated {
            if was.is_some() {
                let mods = self.mods.get_mut(&chunk)?;
                mods.shift_remove(&index);
                self.mod_count -= 1;
                if mods.is_empty() {
                    self.mods.remove(&chunk);
                }
                self.dirty.insert(region_of(chunk));
            }
        } else if was != Some(id) {
            if !simulation && was.is_none() && self.mod_count >= self.max_mods {
                return None;
            }
            self.put(chunk, index, id);
            self.dirty.insert(region_of(chunk));
        }
        Some(was.unwrap_or(generated))
    }

    /// Поместятся ли эти изменения все сразу. Освобождённые записи учитываются: упавший песок места не прибавляет
    pub fn fits(&self, list: &[(i32, i32, i32, Id)]) -> bool {
        let (mut fresh, mut freed) = (FastSet::default(), FastSet::default());
        for &(x, y, z, id) in list {
            let has = self.changed(x, y, z);
            if id == self.generated(x, y, z) {
                if has {
                    freed.insert((x, y, z));
                }
            } else if !has {
                fresh.insert((x, y, z));
            }
        }
        self.mod_count + fresh.len() <= self.max_mods + freed.len()
    }

    /// В каком порядке писать: сначала то, что освобождает место
    pub fn in_order(&self, list: &[(i32, i32, i32, Id)]) -> Vec<(i32, i32, i32, Id)> {
        let (free, rest): (Vec<_>, Vec<_>) = list.iter().partition(|&&(x, y, z, id)| id == self.generated(x, y, z));
        [free, rest].concat()
    }

    /// Ход времени мира; полночь — следующие сутки
    pub fn advance_time(&mut self, dt: f64) {
        self.time += dt;
        while self.time >= DAY_LENGTH {
            self.time -= DAY_LENGTH;
            self.day += 1;
        }
    }

    pub fn remember(&mut self, nick: &str, mut p: SavedPlayer) {
        p.at = Point::new(cents(p.at.x), cents(p.at.y), cents(p.at.z));
        if let Some(old) = self.players.shift_remove(nick) {
            p.other = old.other;
        }
        self.players.insert(nick.to_owned(), p);
        if self.players.len() > MAX_PLAYERS {
            self.players.shift_remove_index(0);
        }
        self.level_dirty = true;
    }

    fn file(&mut self, region: Region) -> Arc<SafeFile> {
        let make = || {
            let path = self.dir.join(region::file_name(region.0, region.1));
            Arc::new(SafeFile::new(path, self.options.clone()))
        };
        self.files.entry(region).or_insert_with(make).clone()
    }

    fn encode_region(&self, (rx, rz): Region) -> Vec<u8> {
        let mut entries: Vec<Entry> = Vec::new();
        for i in 0..REGION * REGION {
            if let Some(mods) = self.mods.get(&(rx * REGION + i % REGION, rz * REGION + i / REGION)) {
                entries.extend(mods.iter().map(|(&index, &id)| (i as u16, index, id)));
            }
        }
        region::encode(&entries)
    }

    /// level.json. Поля, которых эта версия не знает, остаются как были
    pub fn level_json(&self) -> Value {
        let mut out = self.level.clone();
        let f = self.generator.rules().features;
        let mut put = |key: &str, v: Value| {
            out.insert(key.into(), v);
        };
        put("format", json!(FORMAT));
        put("seed", self.level.get("seed").cloned().unwrap_or(json!(self.seed())));
        put("land", json!(f.land.min(2)));
        put("trees", json!(if f.trees { 2 } else { 1 }));
        put("caves", json!(f.version.min(3)));
        if f.version > 3 {
            put("rich", json!(true));
        }
        put("flora", json!(f.flora));
        put("time", js::num(round(self.time * 10.0) / 10.0));
        put("day", json!(self.day));
        put("sky", self.sky.save());
        put("difficulty", json!(self.difficulty.key()));
        if let Some(creative) = self.creative {
            put("mode", json!(if creative { "creative" } else { "survival" }));
        }
        if let Some(v) = self.pvp {
            put("pvp", json!(v));
        }
        if let Some(v) = self.thirst {
            put("thirst", json!(v));
        }
        put("firstWood", json!(self.first_wood));
        let players: Map<String, Value> = self.players.iter().map(|(nick, p)| (nick.clone(), p.save())).collect();
        put("players", Value::Object(players));
        Value::Object(out)
    }

    pub fn dirty(&self) -> bool {
        self.level_dirty || !self.dirty.is_empty()
    }

    /// Собрать то, что пора записать. Писать можно в другом потоке, а потом отдать ответ в [`Self::saved`]
    pub fn begin_save(&mut self) -> Option<Save> {
        if !self.dirty() {
            return None;
        }
        let regions = std::mem::take(&mut self.dirty)
            .into_iter()
            .map(|r| {
                let file = self.file(r);
                let ticket = file.ticket();
                (r, file, self.encode_region(r), ticket)
            })
            .collect();
        self.level_dirty = false;
        let level = self.level_json().to_string().into_bytes();
        let ticket = self.level_file.ticket();
        Some(Save { regions, level: (self.level_file.clone(), level, ticket) })
    }

    pub fn saved(&mut self, done: Saved) -> SaveNews {
        self.dirty.extend(done.regions);
        self.level_dirty |= done.level;
        let (reason, advice) = done.error.as_ref().map(describe).unzip();
        let was = std::mem::replace(&mut self.failing, reason.clone());
        match reason {
            None if was.is_some() => {
                log::info!("Мир снова сохраняется");
                SaveNews::Again
            }
            None => SaveNews::Saved,
            Some(why) => {
                log::error!("Не удалось сохранить мир: {why}");
                let known = was.as_ref() == Some(&why);
                if known { SaveNews::StillFailing } else { SaveNews::Failed(why, advice.unwrap_or_default()) }
            }
        }
    }

    /// Записать здесь и сейчас: при выходе, сбое и выключении компьютера
    pub fn save_now(&mut self) -> SaveNews {
        match self.begin_save() {
            Some(save) => self.saved(save.run()),
            None => SaveNews::Saved,
        }
    }
}

impl Blocks for WorldStore {
    fn get(&self, x: i32, y: i32, z: i32) -> Id {
        if y < 0 {
            return BEDROCK;
        }
        if y >= HEIGHT as i32 {
            return AIR;
        }
        self.modified(x, y, z).unwrap_or_else(|| self.generated(x, y, z))
    }

    fn loaded(&self, x: i32, y: i32, z: i32) -> Option<Id> {
        if y < 0 {
            return Some(BEDROCK);
        }
        if y >= HEIGHT as i32 {
            return Some(AIR);
        }
        self.modified(x, y, z).or_else(|| {
            let cache = self.cache.borrow();
            cache.map.get(&chunk_of(x, z)).map(|c| c.0.data[index_of(x, y, z) as usize])
        })
    }

    fn is_chunk_loaded(&self, cx: i32, cz: i32) -> bool {
        self.cache.borrow().map.contains_key(&(cx, cz))
    }
}

impl World for WorldStore {
    fn set(&mut self, x: i32, y: i32, z: i32, id: Id) -> bool {
        self.replace(x, y, z, id, false).is_some()
    }

    fn simulate(&mut self, x: i32, y: i32, z: i32, id: Id) -> bool {
        self.replace(x, y, z, id, true).is_some()
    }

    fn set_many(&mut self, list: &[(i32, i32, i32, Id)]) -> bool {
        if !self.fits(list) {
            return false;
        }
        for (x, y, z, id) in self.in_order(list) {
            self.set(x, y, z, id);
        }
        true
    }

    fn changed(&self, x: i32, y: i32, z: i32) -> bool {
        self.modified(x, y, z).is_some()
    }
}
