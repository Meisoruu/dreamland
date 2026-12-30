//! Журнал `logs\kubomir.log` в папке данных и текст для кнопки «Скопировать лог».

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

/// Больше — файл уходит в `.1`
const LIMIT: u64 = 1024 * 1024;
/// Одна и та же строка подряд пишется не чаще
const SAME: Duration = Duration::from_secs(5);
/// Последних строк в отчёте
const TAIL: usize = 300;
const START: &str = "] Запуск dreamland";
const COMPUTER: &str = "] Компьютер: ";
/// Между чем в строках журнала стоит адрес сервера
const PLACES: [(&str, &str); 4] =
    [("] подключение к ", ""), ("подключиться к ", ". "), ("Сервер ", " не отвечает"), ("с сервером ", " потеряна")];
/// С этих слов начинается строка о падении
pub const CRASH: &str = "Сбой программы";

struct Journal {
    file: Option<PathBuf>,
    last: Mutex<Option<(String, Instant)>>,
}

static JOURNAL: OnceLock<Journal> = OnceLock::new();

impl log::Log for Journal {
    fn enabled(&self, m: &log::Metadata) -> bool {
        // Библиотеки — только о неприятностях
        m.level() <= if m.target().starts_with("dreamland") { log::Level::Info } else { log::Level::Warn }
    }

    fn log(&self, r: &log::Record) {
        if !self.enabled(r.metadata()) {
            return;
        }
        let text = r.args().to_string();
        let mut last = self.last.lock().unwrap_or_else(|e| e.into_inner());
        if last.as_ref().is_some_and(|(t, at)| *t == text && at.elapsed() < SAME) {
            return;
        }
        let line = format!("[{}] {text}", chrono::Utc::now().format("%Y-%m-%dT%H:%M:%S%.3fZ"));
        *last = Some((text, Instant::now()));
        eprintln!("{line}");
        let Some(file) = &self.file else { return };
        // Журнал не записался — игре это не мешает
        if fs::metadata(file).is_ok_and(|m| m.len() > LIMIT) {
            let _ = fs::rename(file, file.with_extension("log.1"));
        }
        if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(file) {
            let _ = writeln!(f, "{line}");
        }
    }

    fn flush(&self) {}
}

/// Последний запуск кончился падением? Спрашивать до первой строки нового
pub fn crashed(data: &Path) -> bool {
    let text = fs::read_to_string(data.join("logs").join("kubomir.log")).unwrap_or_default();
    text.rfind(START).is_some_and(|at| text[at..].contains(CRASH))
}

/// `data` — папка данных; без неё журнал идёт только в вывод ошибок
pub fn start(data: Option<&Path>) {
    let file = data.map(|d| {
        let _ = fs::create_dir_all(d.join("logs"));
        d.join("logs").join("kubomir.log")
    });
    let journal = JOURNAL.get_or_init(|| Journal { file, last: Mutex::default() });
    if log::set_logger(journal).is_ok() {
        log::set_max_level(log::LevelFilter::Info);
    }
}

/// Отчёт для других людей: компьютер, что случилось и журнал этого запуска
pub fn report(about: &[(String, String)], extra: &str) -> String {
    let text = JOURNAL.get().and_then(|j| j.file.as_ref()).and_then(|f| fs::read_to_string(f).ok()).unwrap_or_default();
    build(&text, about, extra, &std::env::var(if cfg!(windows) { "USERNAME" } else { "USER" }).unwrap_or_default())
}

fn build(log: &str, about: &[(String, String)], extra: &str, user: &str) -> String {
    let lines: Vec<&str> = log.lines().filter(|l| !l.is_empty()).collect();
    let from = lines.iter().rposition(|l| l.contains(START)).unwrap_or(0);
    let (before, lines) = (&lines[..from], &lines[from.max(lines.len().saturating_sub(TAIL))..]);
    let before = &before[before.iter().rposition(|l| l.contains(START)).unwrap_or(0)..];
    // Прошлый запуск упал — причина в его конце. Дописанный «Выход» значит, что всё было хорошо; прежняя игра
    // (без строки о компьютере) его не писала
    let fell = before.iter().any(|l| l.contains(COMPUTER)) && before.last().is_some_and(|l| !l.ends_with("] Выход"));
    let before = if fell { &before[before.len().saturating_sub(TAIL / 3)..] } else { &[] };
    let mut out = format!("dreamland {}\n\n--- компьютер ---\n", env!("CARGO_PKG_VERSION"));
    for (name, value) in about {
        out += &format!("{name}: {value}\n");
    }
    if !extra.is_empty() {
        out += &format!("\n{extra}\n");
    }
    if !before.is_empty() {
        out += &format!("\n--- прошлый запуск, он оборвался ---\n{}\n", before.join("\n"));
    }
    out += &format!("\n--- лог игры ---\n{}", lines.join("\n"));
    hide(&out, user).lines().map(discreet).collect::<Vec<_>>().join("\n")
}

/// Откуда начинаются пути к личным папкам в Linux
const ROOTS: [&str; 5] = ["/home/", "/root/", "/media/", "/mnt/", "/run/"];

/// Отчёт отправляют другим людям: папки этого компьютера и адреса серверов им ни к чему
fn discreet(line: &str) -> String {
    let b = line.as_bytes();
    let path = (0..b.len()).find(|&i| {
        let disk = b[i].is_ascii_alphabetic() && b.get(i + 1) == Some(&b':') && matches!(b.get(i + 2), Some(b'\\' | b'/'));
        let start = i == 0 || !b[i - 1].is_ascii_alphanumeric();
        (disk && start) || b[i..].starts_with(b"\\\\") || (start && ROOTS.iter().any(|r| b[i..].starts_with(r.as_bytes())))
    });
    let mut line = match path {
        // Где путь кончается, по строке не видно: в именах бывают и пробелы, и точки. Поэтому — до последней черты
        Some(from) => {
            let slash = if b[from] == b'/' { '/' } else { '\\' };
            format!("{}…{slash}{}", &line[..from], &line[line.rfind(['\\', '/']).map_or(from, |i| i + 1)..])
        }
        None => line.to_owned(),
    };
    for (before, after) in PLACES {
        let Some(from) = line.find(before).map(|i| i + before.len()) else { continue };
        let to = if after.is_empty() { Some(line.len()) } else { line[from..].find(after).map(|n| from + n) };
        if let Some(to) = to {
            line.replace_range(from..to, &mask(&line[from..to]));
        }
    }
    line
}

/// От адреса остаются первое число — видно, домашняя это сеть или VPN, — и порт
fn mask(address: &str) -> String {
    let port = address
        .rsplit_once(':')
        .filter(|(host, port)| port.parse::<u16>().is_ok() && (!host.contains(':') || host.ends_with(']')));
    let (host, port) = port.map_or((address, String::new()), |(host, port)| (host, format!(":{port}")));
    host.parse::<Ipv4Addr>().map_or_else(|_| format!("***{port}"), |a| format!("{}.***{port}", a.octets()[0]))
}

/// Имя пользователя в путях — звёздочками: отчёт отправляют другим людям
fn hide(text: &str, user: &str) -> String {
    if user.is_empty() {
        return text.to_owned();
    }
    let (user, chars): (Vec<char>, Vec<char>) = (user.to_lowercase().chars().collect(), text.chars().collect());
    let same = |at: usize, word: &[char]| {
        chars.get(at..at + word.len()).is_some_and(|c| c.iter().flat_map(|c| c.to_lowercase()).eq(word.iter().copied()))
    };
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        let folder = ["users\\\\", "users\\", "users/", "users%5c", "/home/"].into_iter().map(|f| f.chars().collect::<Vec<_>>());
        let found = folder.into_iter().find(|f| {
            let end = i + f.len() + user.len();
            same(i, f) && same(i + f.len(), &user) && chars.get(end).is_none_or(|c| "\\/%\"':) \n\t".contains(*c))
        });
        match found {
            Some(f) => {
                out.extend(&chars[i..i + f.len()]);
                out += "***";
                i += f.len() + user.len();
            }
            None => {
                out.push(chars[i]);
                i += 1;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hides_the_name_and_keeps_this_launch() {
        let log = "[1] старое\n[2] Запуск dreamland 2.0\n[3] данные: C:\\Users\\Anna\\AppData\n[4] C:/users/anna/x и Annabel";
        let text = build(log, &[("Память".into(), "16 ГБ".into())], "ошибка", "Anna");
        let old = |end: &str| {
            build(&format!("[1] Запуск dreamland 1\n[1] Компьютер: X\n{end}\n[4] Запуск dreamland 2\n[5] ok"), &[], "", "")
        };
        assert!(
            old("[2] Сбой").contains("оборвался ---\n[1] Запуск dreamland 1\n[1] Компьютер: X\n[2] Сбой\n")
                && !old("[3] Выход").contains("оборвался")
        );
        assert!(!text.contains("старое") && text.contains("Память: 16 ГБ") && text.contains("ошибка"), "{text}");
        assert!(text.contains("данные: …\\AppData\n") && text.contains("[4] …\\x и Annabel"), "{text}");
        assert_eq!(hide("C:\\Users\\Annabel", "Anna"), "C:\\Users\\Annabel", "чужое имя, которое так начинается");
        for (line, is) in [
            (
                "[1] Мир не загружен (нет (os error 3)): D:\\Мои игры\\Вася\\мир.json",
                "[1] Мир не загружен (нет (os error 3)): …\\мир.json",
            ),
            ("Файл: \\\\server\\home\\x y\\w.json. Мир не тронут", "Файл: …\\w.json. Мир не тронут"),
            ("[1] данные: /home/anna/.local/share/dreamland", "[1] данные: …/dreamland"),
            ("Файл: /media/диск/мир.json. Мир не тронут", "Файл: …/мир.json. Мир не тронут"),
            ("[1] подключение к 26.10.20.30:25565", "[1] подключение к 26.***:25565"),
            ("[1] подключение к play.example.com", "[1] подключение к ***"),
            (
                "Не удалось подключиться к 192.168.1.5. Проверьте подключение к сети.",
                "Не удалось подключиться к 192.***. Проверьте подключение к сети.",
            ),
            ("Сервер [fe80::1]:25565 не отвечает. Проверьте", "Сервер ***:25565 не отвечает. Проверьте"),
            ("Связь с сервером localhost потеряна и", "Связь с сервером *** потеряна и"),
            (
                "Сервер запущен (seed 5), драйвер 32.0.16.2114, http://x",
                "Сервер запущен (seed 5), драйвер 32.0.16.2114, http://x",
            ),
        ] {
            assert_eq!(discreet(line), is);
        }
        let long: Vec<_> = (0..900).map(|n| format!("строка {n}")).collect();
        assert_eq!(build(&long.join("\n"), &[], "", "").lines().filter(|l| l.starts_with("строка")).count(), TAIL);
    }
}
