//! Спасение мира, когда программа падает не по-русски: драйвер, память, выключение компьютера.
//!
//! Упавшему потоку нельзя ни просить памяти, ни ждать чужих замков, поэтому работает заранее запущенный поток
//! «спасатель»: пишет мир и журнал, говорит человеку, что случилось, и закрывает программу. Как он узнаёт о сбое,
//! в каждой системе своё.

use std::sync::OnceLock;

use dreamland_server::host;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(windows)]
mod windows;

#[cfg(target_os = "linux")]
use linux as os;
#[cfg(windows)]
use windows as os;

pub use os::fall;

/// Что стало с миром, когда упал главный поток
static WORLD: OnceLock<&str> = OnceLock::new();

/// Записать идущие миры. Ответ — готовой фразой, пустой — записывать нечего
pub fn save(reason: &str) -> &'static str {
    let saved = match host::rescue() {
        None => "",
        Some(true) => " Мир сохранён.",
        Some(false) => " Мир сохранить не удалось: осталась прошлая запись.",
    };
    log::warn!("{reason}: срочное сохранение мира.{saved}");
    saved
}

/// Ставится один раз при запуске. `quiet` — без окошка: программу запустил разработчик
pub fn start(quiet: bool) {
    let main = std::thread::current().id();
    // Имени файла и строки хватает: полного пути к исходникам в отданной сборке нет
    std::panic::set_hook(Box::new(move |p| {
        log::error!("Сбой программы: {p}");
        if std::thread::current().id() == main {
            WORLD.get_or_init(|| save("Сбой программы"));
        }
    }));
    os::listen(quiet);
}

/// Чем кончился сбой главного потока
pub fn epitaph() -> String {
    format!("Сбой программы.{}", WORLD.get().copied().unwrap_or_default())
}

/// Сказать человеку, что игра упала в `place` и что стало с миром
fn tell(place: &str, world: &str) {
    crate::system::complain(&format!(
        "Игра остановилась из-за сбоя в {place}.{world}\n\nЗапустите её снова и нажмите в меню «Скопировать лог»: в нём видно, что случилось."
    ));
}
