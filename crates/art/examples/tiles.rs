//! Все плитки подряд, 32×32 RGBA: cargo run --example tiles -- выход.bin
fn main() {
    let path = std::env::args().nth(1).expect("куда писать");
    std::fs::write(path, dreamland_art::all_tiles()).unwrap();
}
