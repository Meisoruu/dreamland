//! Надёжная работа с файлом сохранения. Файл на диске в любой момент — либо прежняя, либо новая целая версия.
//!
//! Запись: временный файл → сброс на диск → переименование, с повторами, если файл держит другая программа
//! (OneDrive, антивирус). Копии .bak1…3 сдвигаются не чаще раза в 10 минут. Испорченный файл откладывается,
//! а на его место встаёт целая копия.

use std::collections::HashSet;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread::sleep;
use std::time::{Duration, Instant, SystemTime};

use chrono::{DateTime, Local, Utc};

/// Файл занят или нет прав — часто временно
pub fn is_busy(err: &io::Error) -> bool {
    // Отказ в доступе, совместное использование, блокировка части файла
    let busy = cfg!(windows) && matches!(err.raw_os_error(), Some(5 | 32 | 33));
    busy || matches!(err.kind(), io::ErrorKind::PermissionDenied | io::ErrorKind::ResourceBusy)
}

/// Метка времени для имён файлов: 2026-11-24_22-30-15
pub fn stamp() -> String {
    Local::now().format("%Y-%m-%d_%H-%M-%S").to_string()
}

/// 24.11.2026 22:30
pub fn when(time: Option<SystemTime>) -> String {
    time.map_or("время неизвестно".into(), |t| DateTime::<Local>::from(t).format("%d.%m.%Y %H:%M").to_string())
}

/// 2026-11-24T22-30-15-123Z
pub fn moment() -> String {
    Utc::now().format("%Y-%m-%dT%H-%M-%S-%3fZ").to_string()
}

#[derive(Clone, Debug)]
pub struct Options {
    pub backups: u32,
    pub rotate_every: Duration,
    /// Паузы между повторами переименования
    pub delays: Vec<Duration>,
    /// Сколько раз и с какой паузой пробовать прочитать занятый файл
    pub attempts: u32,
    pub delay: Duration,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            backups: 3,
            rotate_every: Duration::from_secs(600),
            delays: [50, 100, 200, 400, 800, 1600].map(Duration::from_millis).to_vec(),
            attempts: 5,
            delay: Duration::from_millis(300),
        }
    }
}

fn beside(path: &Path, tail: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(tail);
    name.into()
}

fn file_name(path: &Path) -> String {
    path.file_name().map_or(String::new(), |n| n.to_string_lossy().into_owned())
}

/// Записать и сбросить на диск
fn write_through(path: &Path, data: &[u8]) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let mut f = fs::File::create(path)?;
    f.write_all(data)?;
    f.sync_all()
}

/// Повторять, пока файл держит другая программа
fn patiently<T>(delays: &[Duration], mut act: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    for &pause in delays {
        match act() {
            Err(e) if is_busy(&e) => sleep(pause),
            done => return done,
        }
    }
    act()
}

/// Временные файлы, оставшиеся от прерванных записей
fn leftovers(path: &Path) -> Vec<PathBuf> {
    let start = format!("{}.", file_name(path));
    let Some(Ok(list)) = path.parent().map(fs::read_dir) else { return Vec::new() };
    list.flatten()
        .filter(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            name.starts_with(&start) && name.ends_with(".tmp")
        })
        .map(|e| e.path())
        .collect()
}

#[derive(Default)]
struct State {
    /// Номер последней записи, которая попала в файл
    committed: u64,
    rotated: Option<Instant>,
    /// Временные файлы, которые сейчас пишутся
    writing: HashSet<PathBuf>,
}

/// Писать можно из разных потоков: побеждают более новые данные
pub struct SafeFile {
    pub path: PathBuf,
    options: Options,
    tickets: AtomicU64,
    state: Mutex<State>,
}

impl SafeFile {
    pub fn new(path: PathBuf, options: Options) -> Self {
        Self { path, options, tickets: AtomicU64::new(0), state: Mutex::default() }
    }

    pub fn backup(&self, n: u32) -> PathBuf {
        beside(&self.path, &format!(".bak{n}"))
    }

    /// Номер очередной записи. Брать тогда, когда собраны данные
    pub fn ticket(&self) -> u64 {
        self.tickets.fetch_add(1, Ordering::Relaxed) + 1
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// false — пропущено: в файле уже более новое
    pub fn write(&self, data: &[u8], ticket: u64) -> io::Result<bool> {
        let tmp = beside(&self.path, &format!(".{}-{ticket}.tmp", std::process::id()));
        self.state().writing.insert(tmp.clone());
        let done = write_through(&tmp, data).and_then(|()| {
            patiently(&self.options.delays, || {
                let mut state = self.state();
                if state.committed > ticket {
                    return Ok(false);
                }
                if state.rotated.is_none_or(|t| t.elapsed() >= self.options.rotate_every) {
                    self.rotate(&mut state);
                }
                fs::rename(&tmp, &self.path)?;
                state.committed = ticket;
                for f in leftovers(&self.path).iter().filter(|f| !state.writing.contains(*f)) {
                    let _ = fs::remove_file(f); // не вышло — попробуем в следующий раз
                }
                Ok(true)
            })
        });
        let _ = fs::remove_file(&tmp); // после удачи его уже нет
        self.state().writing.remove(&tmp);
        done
    }

    /// Сдвинуть копии сейчас, при загрузке мира: так копии — из разных игр
    pub fn rotate_now(&self) {
        self.rotate(&mut self.state());
    }

    fn rotate(&self, state: &mut State) {
        if self.options.backups == 0 || !self.path.exists() {
            return;
        }
        // Сначала копия во временный файл: не удалась — копии не сдвигаем, попробуем позже
        let fresh = beside(&self.path, &format!(".{}-copy.tmp", std::process::id()));
        let done = fs::copy(&self.path, &fresh).and_then(|_| {
            // Сдвиг — один раз за окно, даже если он оборвётся: иначе повтор сдвинул бы копии дважды
            state.rotated = Some(Instant::now());
            let last = self.backup(self.options.backups);
            if last.exists() {
                fs::remove_file(last)?;
            }
            for n in (1..self.options.backups).rev().filter(|&n| self.backup(n).exists()) {
                fs::rename(self.backup(n), self.backup(n + 1))?;
            }
            fs::rename(&fresh, self.backup(1))
        });
        if let Err(e) = done {
            let _ = fs::remove_file(&fresh);
            log::warn!("Не удалось обновить резервные копии: {e}");
        }
    }
}

/// Файл испорчен
#[derive(Clone, Debug)]
pub struct Damage {
    /// Как он теперь называется
    pub aside: String,
    pub error: String,
}

pub enum Loaded<T> {
    Missing,
    Good(T),
    /// Взята копия from
    Recovered {
        data: T,
        from: String,
        time: Option<SystemTime>,
        damage: Damage,
    },
    /// Испорчен и он, и все копии
    Broken(Damage),
}

/// Прочитать файл, а испорченный — восстановить из копии. Ошибка — файл не читается: занят или нет прав.
/// Такой файл нельзя ни перезаписывать, ни откладывать
pub fn load<T>(path: &Path, parse: impl Fn(&[u8]) -> Result<T, String>, options: &Options) -> io::Result<Loaded<T>> {
    let mut left = options.attempts;
    let raw = loop {
        left = left.saturating_sub(1);
        match fs::read(path) {
            Ok(raw) => break raw,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Loaded::Missing),
            Err(e) if left == 0 => return Err(e),
            Err(_) => sleep(options.delay),
        }
    };
    let error = match parse(&raw) {
        Ok(data) => return Ok(Loaded::Good(data)),
        Err(e) => e,
    };
    let time_of = |p: &Path| fs::metadata(p).and_then(|m| m.modified()).ok();
    let aside = beside(path, &format!(".broken-{}", stamp()));
    let damage = Damage { aside: file_name(&aside), error };
    let mut unfinished = leftovers(path);
    unfinished.sort_by_key(|p| std::cmp::Reverse(time_of(p)));
    let copies = (1..=options.backups).map(|n| beside(path, &format!(".bak{n}")));
    for copy in copies.chain(unfinished) {
        let Ok(raw) = fs::read(&copy) else { continue };
        let Ok(data) = parse(&raw) else { continue };
        // Испорченный файл сохраняем рядом, а на его место — целую копию
        fs::copy(path, &aside)?;
        let time = time_of(&copy);
        let tmp = beside(path, &format!(".restore-{}.tmp", std::process::id()));
        write_through(&tmp, &raw).and_then(|()| patiently(&options.delays, || fs::rename(&tmp, path)))?;
        return Ok(Loaded::Recovered { data, from: file_name(&copy), time, damage });
    }
    fs::rename(path, &aside)?;
    Ok(Loaded::Broken(damage))
}
