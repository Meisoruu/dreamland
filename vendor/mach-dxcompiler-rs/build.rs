//! Подключает готовую сборку DXC — компилятора шейдеров для DirectX 12.
//!
//! Отличие от пакета на crates.io: тот для каждой новой папки сборки заново качает 26 МБ с GitHub и не сверяет, что
//! приехало. Здесь архив один на все сборки, лежит в `vendor/dxc`, и его SHA-256 проверяется до распаковки.
//! Другие системы и динамическая библиотека C игре не нужны, поэтому убраны.

use std::path::{Path, PathBuf};
use std::process::{Command, id};
use std::{env, fs};

use sha2::{Digest, Sha256};

const URL: &str = "https://github.com/DouglasDwyer/mach-dxcompiler/releases/download/2024.11.22+284d956.1/x86_64-windows-msvc_ReleaseFast_lib.tar.gz";
const SHA256: &str = "cc3ae4ede81cc0d9c212420c97d6c98a580acf116acbf1d62caed6f3fd1b1b16";

fn run(command: &mut Command) {
    let status = command.status().unwrap_or_else(|e| panic!("{command:?}: {e}"));
    assert!(status.success(), "{command:?}: {status}");
}

fn main() {
    let var = |name: &str| env::var(name).unwrap_or_default();
    assert_eq!(var("TARGET"), "x86_64-pc-windows-msvc", "готовая сборка DXC есть только для Windows x64");
    let linked = var("CARGO_CFG_TARGET_FEATURE").split(',').any(|f| f == "crt-static");
    assert!(linked, "DXC собран со статической библиотекой C: нужен crt-static, как в .cargo/config.toml");

    let store = Path::new(&var("CARGO_MANIFEST_DIR")).join("../dxc");
    let archive = store.join("x86_64-windows-msvc.tar.gz");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed={}", archive.display());
    let sum = |file: &Path| fs::read(file).map(|bytes| format!("{:x}", Sha256::digest(bytes))).unwrap_or_default();
    if !archive.exists() {
        fs::create_dir_all(&store).expect("папка vendor/dxc");
        let part = store.join(format!("{}.part", id())); // чтобы две сборки сразу не писали в один файл
        run(Command::new("curl").args(["--location", "--fail", "-o"]).arg(&part).arg(URL));
        assert_eq!(sum(&part), SHA256, "с GitHub приехал не тот архив DXC: {}", part.display());
        fs::rename(&part, &archive).expect("архив DXC на место");
    }
    assert_eq!(sum(&archive), SHA256, "архив DXC не тот, что сверяли; удалите его: {}", archive.display());

    let out = PathBuf::from(var("OUT_DIR"));
    run(Command::new("tar").arg("-xzf").arg(&archive).current_dir(&out));
    println!("cargo:rustc-link-lib=static=machdxcompiler");
    println!("cargo:rustc-link-search=native={}", out.display());
}
