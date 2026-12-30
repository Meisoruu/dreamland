//! `cargo run --bin cow_validate -- [папка art/Cow]` — корова игры против Blender. Выходит с ошибкой при любом расхождении.
//! Папка исходников: аргумент, переменная `COW_SOURCE` или строка в `golden/cow/source.local` (в git не попадает).

use std::path::{Path, PathBuf};
use std::process::ExitCode;

fn main() -> ExitCode {
    let note = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../golden/cow/source.local");
    let source = std::env::args_os()
        .nth(1)
        .or_else(|| std::env::var_os("COW_SOURCE"))
        .map(PathBuf::from)
        .or_else(|| std::fs::read_to_string(note).ok().map(|s| PathBuf::from(s.trim())));
    let r = dreamland_check::cow::validate(source.as_deref());
    println!("{}", r.text());
    if r.fails.is_empty() {
        println!("Корова в игре совпадает с Blender");
        ExitCode::SUCCESS
    } else {
        println!("Расхождений: {}", r.fails.len());
        ExitCode::FAILURE
    }
}
