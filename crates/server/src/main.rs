//! Отдельный сервер без окна — для проверок: мир из папки, порт, ничего лишнего.
//!
//! `dreamland-server --world <папка мира> [--port 25565] [--bind 127.0.0.1] [--name <название в списке игр>]
//!  [--token <пропуск хозяина>] [--creative] [--no-animals] [--legacy <мир старого формата>] [--max-mods <сколько>]
//!  [--idle <мс>] [--ping <мс>] [--takeover <мс>]`
//!
//! Строка `save` — записать мир, `ticks` — сколько миллисекунд занял каждый шаг, `stop` или конец ввода — закрыть мир и выйти.

use std::io::BufRead;
use std::net::Ipv4Addr;
use std::path::PathBuf;
use std::process::ExitCode;

use dreamland_server::game::Options;
use dreamland_server::host::{Notice, Open, Server, Setup};
use dreamland_server::store::MAX_MODS;

struct Log;

impl log::Log for Log {
    fn enabled(&self, m: &log::Metadata<'_>) -> bool {
        m.level() <= log::Level::Info
    }

    fn log(&self, r: &log::Record<'_>) {
        if self.enabled(r.metadata()) {
            println!("{}", r.args());
        }
    }

    fn flush(&self) {}
}

fn run() -> Result<bool, String> {
    let (mut world, mut legacy, mut max) = (None, None, MAX_MODS);
    let mut options = Options::default();
    let mut open = Open { host: Ipv4Addr::LOCALHOST, port: 25565, name: None };
    let mut args = std::env::args().skip(1);
    while let Some(key) = args.next() {
        let mut value = || args.next().ok_or(format!("после {key} нужно значение"));
        match key.as_str() {
            "--world" => world = Some(PathBuf::from(value()?)),
            "--port" => open.port = value()?.parse().map_err(|_| "порт — число от 0 до 65535")?,
            "--bind" => open.host = value()?.parse().map_err(|_| "адрес — четыре числа через точку")?,
            "--name" => open.name = Some(value()?),
            "--token" => options.token = Some(value()?),
            "--legacy" => legacy = Some(PathBuf::from(value()?)),
            "--max-mods" => max = value()?.parse().map_err(|_| "изменений — целое число")?,
            "--idle" | "--ping" | "--takeover" => {
                let ms = value()?.parse().map_err(|_| "время — в миллисекундах")?;
                let t = &mut options.timing;
                *match key.as_str() {
                    "--idle" => &mut t.idle,
                    "--ping" => &mut t.ping,
                    _ => &mut t.takeover,
                } = ms;
            }
            "--creative" => options.creative = true,
            "--no-animals" => options.natural = false,
            _ => return Err(format!("непонятно: {key}")),
        }
    }
    let world = world.ok_or("нужна папка мира: --world <папка>")?;
    let mut server = Server::start(Setup { legacy, max_mods: max, ..Setup::new(world, options) })?;
    for w in &server.warnings {
        println!("Внимание: {w}");
    }
    let port = server.listen(open)?;
    println!("Готово: порт {port}");
    for line in std::io::stdin().lock().lines() {
        match line.as_deref().map(str::trim) {
            Ok("save") => println!("{}", if server.save_now() { "Записано" } else { "Не записано" }),
            Ok("ticks") => {
                let steps: Vec<_> = server.steps().iter().map(|t| format!("{t:.3}")).collect();
                println!("Шаги: {}", steps.join(" "));
            }
            Ok("") => {}
            _ => break,
        }
        for n in server.notices.try_iter().filter(|n| !matches!(n, Notice::Saved(_))) {
            println!("{n:?}");
        }
    }
    Ok(server.stop())
}

fn main() -> ExitCode {
    let _ = log::set_logger(&Log).map(|()| log::set_max_level(log::LevelFilter::Info));
    match run() {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(e) => {
            eprintln!("Ошибка: {e}");
            ExitCode::FAILURE
        }
    }
}
