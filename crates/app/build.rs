//! Значок, версия и манифест внутри exe.

fn main() -> std::io::Result<()> {
    println!("cargo::rerun-if-changed=icon.ico");
    println!("cargo::rerun-if-changed=app.manifest");
    println!("cargo::rerun-if-changed=build.rs");
    if std::env::var_os("CARGO_CFG_WINDOWS").is_none() {
        return Ok(());
    }
    let version = std::env::var("CARGO_PKG_VERSION").unwrap_or_default();
    let mut r = winresource::WindowsResource::new();
    r.set_icon("icon.ico").set_manifest_file("app.manifest").set_language(0x0419);
    r.set("ProductName", "dreamland").set("FileDescription", "dreamland").set("InternalName", "dreamland");
    r.set("OriginalFilename", &format!("dreamland-{version}-portable.exe")).set("LegalCopyright", "MIT");
    r.set("FileVersion", &version).set("ProductVersion", &version);
    r.compile()
}
