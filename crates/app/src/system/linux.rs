//! То же для Linux. Чего рабочий стол не умеет или не даёт — игра обходится без этого.
#![allow(unsafe_code)]

use std::fs;
use std::process::{Command, Stdio};
use std::sync::Mutex;

use arboard::Clipboard;

/// Приоритет себе Linux поднимать не даёт без особых прав; просим, но не настаиваем
pub fn draw_first() {
    nice(-5);
}

/// Генерация и сборка чанков уступают процессор кадру
pub fn work_in_background() {
    nice(5);
}

/// В Linux это число — у каждого потока своё; 0 — этот поток
fn nice(value: i32) {
    // SAFETY: функция только меняет приоритет, памяти не касается
    unsafe { libc::setpriority(libc::PRIO_PROCESS, 0, value) };
}

/// Закрыть себя немедленно: обычный выход ждал бы зависший драйвер
pub fn die() -> ! {
    leave(1)
}

pub fn leave(code: i32) -> ! {
    // SAFETY: закрываем только самих себя
    unsafe { libc::_exit(code) }
}

/// Скопированное живёт, пока жива программа, поэтому буфер держим открытым
static BOARD: Mutex<Option<Clipboard>> = Mutex::new(None);

fn board<T>(act: impl FnOnce(&mut Clipboard) -> Result<T, arboard::Error>) -> Option<T> {
    let mut board = BOARD.lock().ok()?;
    if board.is_none() {
        *board = Clipboard::new().inspect_err(|e| log::warn!("Буфер обмена недоступен: {e}")).ok();
    }
    act(board.as_mut()?).ok()
}

/// Текст из буфера обмена
pub fn paste() -> Option<String> {
    board(Clipboard::get_text)
}

/// Положить текст в буфер обмена. false — не вышло
pub fn copy(text: &str) -> bool {
    board(|b| b.set_text(text)).is_some()
}

/// Чужое окно в Linux вперёд не вынести: рабочий стол этого не разрешает
pub fn show(_: &str) -> bool {
    false
}

/// Название системы и память в байтах: вся и свободная
pub fn machine() -> (String, u64, u64) {
    let read = |f: &str| fs::read_to_string(f).unwrap_or_default();
    let release = read("/etc/os-release");
    let name = release.lines().find_map(|l| l.strip_prefix("PRETTY_NAME=")).map_or("Linux", |n| n.trim_matches('"'));
    let screen = if std::env::var_os("WAYLAND_DISPLAY").is_some() { "Wayland" } else { "X11" };
    let desktop = std::env::var("XDG_CURRENT_DESKTOP").map_or(String::new(), |d| format!(", {d}"));
    let memory = read("/proc/meminfo");
    let kilobytes = |key: &str| {
        let line = memory.lines().find_map(|l| l.strip_prefix(key));
        line.and_then(|l| l.split_whitespace().next()).and_then(|n| n.parse::<u64>().ok()).unwrap_or(0)
    };
    let system = format!("{name} (Linux {}, x64{desktop}, {screen})", read("/proc/sys/kernel/osrelease").trim());
    (system, kilobytes("MemTotal:") << 10, kilobytes("MemAvailable:") << 10)
}

/// Окно до первого кадра закрашивает сам рабочий стол
pub fn painted() {}

/// Конец сеанса приходит сигналом: его ждёт `rescue`
pub fn listen(_: isize) {}

/// Окошко с ошибкой: чем показать, зависит от рабочего стола. Нечем — ошибка остаётся в журнале и в выводе
pub fn complain(text: &str) {
    let shown = [
        ("zenity", vec!["--error", "--no-markup", "--width=480", "--title=dreamland", "--text", text]),
        ("kdialog", vec!["--title", "dreamland", "--error", text]),
        ("xmessage", vec!["-center", text]),
        ("notify-send", vec!["dreamland", text]),
    ]
    .into_iter()
    .any(|(program, args)| {
        // 1 — окошко закрыли крестиком: человек его видел
        let done = Command::new(program).args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status();
        done.is_ok_and(|s| matches!(s.code(), Some(0 | 1)))
    });
    if !shown {
        eprintln!("{text}");
    }
}
