//! Чего нет в самом Rust и что в каждой системе своё: приоритеты, буфер обмена, сведения о компьютере, окошко с ошибкой.

use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::time::Duration;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(windows)]
mod windows;

#[cfg(target_os = "linux")]
use linux as os;
#[cfg(windows)]
use windows as os;

#[cfg(target_os = "linux")]
pub use os::leave;
pub use os::{complain, copy, die, draw_first, listen, painted, paste, show, work_in_background};

/// Сторож: если его не отпустить за `limit`, он напечатает `why` и закроет игру, даже когда она висит в драйвере
pub fn guard(limit: Duration, why: String) -> Sender<()> {
    let (hold, released) = channel();
    std::thread::spawn(move || {
        if released.recv_timeout(limit) == Err(RecvTimeoutError::Timeout) {
            log::error!("{why}");
            println!("{why}");
            die();
        }
    });
    hold
}

/// Система, процессор и память. Имени компьютера и человека здесь нет
pub fn computer() -> [(&'static str, String); 3] {
    let (system, all, free) = os::machine();
    let threads = std::thread::available_parallelism().map_or(0, |n| n.get());
    let gb = |b: u64| b as f64 / f64::from(1 << 30);
    [
        ("Система", system),
        ("Процессор", format!("{}, потоков {threads}", processor())),
        ("Память", format!("{:.1} ГБ, свободно {:.1} ГБ", gb(all), gb(free))),
    ]
}

/// Название, которое процессор сообщает сам
fn processor() -> String {
    use std::arch::x86_64::__cpuid;
    if __cpuid(0x8000_0000).eax < 0x8000_0004 {
        return "неизвестен".into();
    }
    let parts = (0x8000_0002..=0x8000_0004).map(__cpuid);
    let bytes: Vec<u8> = parts.flat_map(|r| [r.eax, r.ebx, r.ecx, r.edx]).flat_map(u32::to_le_bytes).collect();
    String::from_utf8_lossy(&bytes).trim_matches(['\0', ' ']).to_owned()
}
