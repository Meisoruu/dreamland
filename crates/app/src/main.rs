//! dreamland на Rust: окно, видеокарта, клавиши и мышь. Сама игра — в `dreamland-client`.
//!
//! Без параметров открывает игру. Остальное — для разработчика:
//!   --vulkan, --dx12        каким интерфейсом рисовать; без ключа — как в настройках. В Linux есть только Vulkan
//!   --window 1280x800       размер окна; --full — во весь экран
//!   --check                 сразу начать проверку FPS, отчёт — в вывод, потом закрыться
//!   --play записка.txt      игра без окна, снимки — рядом с запиской (см. play.rs)
//!   --cow [папка]           просмотрщик коровы: клипы, лица, скелет; в папке — Cow.blend и GIF автора для сравнения
//!   --cards                 видеокарты через оба интерфейса
//!   --software              рисовать процессором, без видеокарты; то же — переменная KUBOMIR_SOFTWARE
//!   --lose, --quit <с>      нарочно терять видеокарту, закрыться через столько секунд
//!   --fall <с>              нарочно упасть, как падают драйверы
//!   --licenses <файл>       записать тексты лицензий
#![windows_subsystem = "windows"]

mod drawer;
mod ears;
mod heavens;
mod journal;
mod marker;
mod play;
mod rescue;
mod system;
mod window;

use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use dreamland_client::shell::Shell;
use dreamland_client::studio::Studio;
use dreamland_core::{base64, skin};
use dreamland_render::gpu::{self, Api, Kind};
use dreamland_server::lock;
use marker::Marker;

const VERSION: &str = env!("CARGO_PKG_VERSION");
/// Лицензии всего, что вшито в программу: их текст должен ехать вместе с ней
const LICENSES: &str = include_str!("../data/licenses.txt");

struct Args {
    rest: Vec<String>,
}

impl Args {
    /// Значение после ключа
    fn take(&mut self, key: &str) -> Option<String> {
        let i = self.rest.iter().position(|a| a == key)?;
        self.rest.remove(i);
        (i < self.rest.len()).then(|| self.rest.remove(i))
    }

    fn flag(&mut self, key: &str) -> bool {
        let i = self.rest.iter().position(|a| a == key);
        i.map(|i| self.rest.remove(i)).is_some()
    }
}

/// Папка данных. Пробная сборка без указания папки живёт рядом с собой: настоящих миров она не трогает
fn data_folder() -> Result<PathBuf, String> {
    if let Some(given) = std::env::var_os("KUBOMIR_DATA_DIR") {
        return std::path::absolute(given).map_err(|e| e.to_string());
    }
    if VERSION.contains('-') {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        return Ok(exe.with_file_name("dreamland-проба"));
    }
    if cfg!(windows) {
        return Ok(PathBuf::from(std::env::var_os("APPDATA").ok_or("Windows не сказала, где хранить данные")?).join("Kubomir"));
    }
    // Та же папка, что у лаунчера для Linux
    let given = |key: &str| std::env::var_os(key).map(PathBuf::from).filter(|p| p.is_absolute());
    let shared = given("XDG_DATA_HOME").or_else(|| given("HOME").map(|h| h.join(".local/share")));
    Ok(shared.ok_or("система не сказала, где хранить данные: нет переменной HOME")?.join("dreamland"))
}

/// Класс окна: по нему второй запуск находит первое. Разным папкам данных — разные окна
fn window_class(data: &Path) -> String {
    let hash = data
        .to_string_lossy()
        .to_lowercase()
        .bytes()
        .fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3));
    format!("dreamland-{hash:016x}")
}

/// Скин от лаунчера
fn own_skin(data: &Path) -> Option<String> {
    let text = base64::encode(&std::fs::read(data.join("skin.png")).ok()?);
    skin::is_skin(&text).then_some(text)
}

fn run() -> Result<(), String> {
    let mut args = Args { rest: std::env::args().skip(1).collect() };
    if args.flag("--cards") {
        for &api in Api::ALL {
            for c in gpu::cards(api).iter().filter(|c| c.kind != Kind::Software) {
                println!("{}: {c}", api.name());
            }
        }
        return Ok(());
    }
    if let Some(file) = args.take("--licenses") {
        return std::fs::write(&file, LICENSES).map_err(|e| format!("{file}: {e}"));
    }
    let asked = Api::ALL.iter().copied().rev().filter(|a| args.flag(&format!("--{}", a.key()))).last();
    let (note, second) = (args.take("--play"), args.flag(window::SECOND));
    if note.is_some() && std::env::var_os("KUBOMIR_DATA_DIR").is_none() {
        return Err("игре по записке нужна своя папка данных: KUBOMIR_DATA_DIR".into());
    }
    let cow = args.rest.iter().position(|a| a == "--cow").map(|i| {
        args.rest.remove(i);
        let given = (i < args.rest.len() && !args.rest[i].starts_with("--")).then(|| PathBuf::from(args.rest.remove(i)));
        given.or_else(|| std::env::var_os("COW_SOURCE").map(PathBuf::from))
    });
    let data = data_folder()?;
    std::fs::create_dir_all(&data).map_err(|e| format!("папка данных {} недоступна: {e}", data.display()))?;
    let class = window_class(&data);
    let taken = || lock::take(&data).map_err(|e| format!("папка данных {} недоступна: {e}", data.display()));
    let mut hold = taken()?;
    // Вторая половина проверки FPS: первая игра ещё закрывается
    for _ in 0..if second { 100 } else { 0 } {
        if hold.is_none() {
            std::thread::sleep(std::time::Duration::from_millis(100));
            hold = taken()?;
        }
    }
    let Some(_lock) = hold else {
        // Второй запуск показывает уже открытое окно
        return if system::show(&class) { Ok(()) } else { Err("Игра уже запущена.".into()) };
    };
    let crashed = journal::crashed(&data);
    journal::start(Some(&data));
    log::info!("Запуск dreamland {VERSION}, данные: {}", data.display());
    log::info!("Компьютер: {}", system::computer().map(|(k, v)| format!("{k} {v}")).join(" · "));

    let bind = std::env::var("KUBOMIR_BIND").ok().and_then(|v| v.parse().ok()).unwrap_or(Ipv4Addr::UNSPECIFIED);
    let mut shell = Shell::new(&data, std::env::var("KUBOMIR_NICK").ok(), system::work_in_background, bind);
    shell.skin = own_skin(&data);
    if let Some(folder) = cow {
        shell.studio = Some(Studio::new(folder));
    }
    if crashed {
        shell.mourn();
    }
    let wanted = asked.or_else(|| Api::parse(shell.memory.settings.api)).unwrap_or(Api::Vulkan);
    let software = args.flag("--software") || std::env::var_os("KUBOMIR_SOFTWARE").is_some();
    if let Some(path) = note {
        let text = std::fs::read_to_string(&path).map_err(|e| format!("{path}: {e}"))?;
        let folder = Path::new(&path).parent().unwrap_or(Path::new(".")).to_owned();
        print!("{}", play::run(&text, &folder, shell, &data, wanted, software)?);
        return Ok(());
    }
    let (api, marker) = Marker::choose(&data, wanted);
    if api != wanted {
        log::warn!("В прошлый раз {} не запустился, сейчас {}", wanted.name(), api.name());
    }
    let number = |v: Option<String>| v.and_then(|v| v.parse().ok());
    let options = window::Options {
        class,
        api,
        // Авто: упавший интерфейс больше не пробуем
        keep: api != wanted && asked.is_none(),
        data,
        check: args.flag("--check"),
        second,
        full: args.flag("--full"),
        size: args.take("--window").and_then(|v| v.split_once('x').and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)))),
        lose: number(args.take("--lose")),
        quit: number(args.take("--quit")),
        fall: number(args.take("--fall")),
        free: asked.is_none(),
        software,
    };
    window::run(options, marker, shell)
}

fn main() -> ExitCode {
    let quiet = std::env::args().len() > 1;
    rescue::start(quiet);
    let done = std::panic::catch_unwind(run).unwrap_or_else(|_| Err(rescue::epitaph()));
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            log::error!("Закрылась с ошибкой: {why}");
            println!("ошибка: {why}");
            if !quiet {
                system::complain(&why);
            }
            ExitCode::FAILURE
        }
    }
}
