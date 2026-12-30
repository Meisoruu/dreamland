//! Страница для телефона: файлы прежней игры на JavaScript вшиваются в программу как есть.

use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::{env, fs};

fn walk(dir: &Path, prefix: &str, out: &mut Vec<(String, PathBuf)>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        let name = format!("{prefix}{}", path.file_name().unwrap().to_str().unwrap());
        if path.is_dir() {
            walk(&path, &format!("{name}/"), out);
        } else {
            out.push((name, path));
        }
    }
}

fn main() {
    let old = Path::new(&env::var("CARGO_MANIFEST_DIR").unwrap()).join("../../reference");
    let game = old.join("game");
    println!("cargo::rerun-if-changed={}", game.display());
    let mut files = vec![("vendor/three.module.js".into(), old.join("node_modules/three/build/three.module.js"))];
    walk(&game, "", &mut files);
    files.sort();
    let mut code = String::from("pub static FILES: &[(&str, &[u8])] = &[\n");
    for (name, path) in files {
        writeln!(code, "    ({name:?}, include_bytes!({:?})),", fs::canonicalize(path).unwrap()).unwrap();
    }
    code.push_str("];\n");
    fs::write(Path::new(&env::var("OUT_DIR").unwrap()).join("files.rs"), code).unwrap();
}
