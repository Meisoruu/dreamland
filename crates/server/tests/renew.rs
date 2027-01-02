//! Прежние миры и новая земля: обжитое не меняется ни на блок, шва нет, копия мира делается до изменений.

mod common;

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

use common::quick;
use dreamland_core::blocks as b;
use dreamland_core::blocks::shapes::Blocks;
use dreamland_core::world::block_index;
use dreamland_server::store::{MAX_MODS, WorldStore};
use serde_json::{Value, json};

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("dreamland-renew-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn open(dir: &Path) -> WorldStore {
    WorldStore::open_with(dir, None, quick(), MAX_MODS).unwrap()
}

/// Прежний мир: зерно и чего в нём ещё нет
fn old_world(name: &str, extra: Value) -> PathBuf {
    let dir = folder(name).join("мир");
    fs::create_dir_all(&dir).unwrap();
    let mut level = json!({
        "format": 2, "seed": 20, "time": 30, "players": { "Тест": { "x": 300.5, "y": 90, "z": -200.5 } },
        "sheep": { "s": [[1, -420.5, 90, 33.5, 0, 8]] }, "home": { "boxes": { "10,30,350": [] } },
    });
    level.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
    fs::write(dir.join("level.json"), level.to_string()).unwrap();
    dir
}

/// Открыть прежний мир с новой землёй и сверить. Возвращает строку для отчёта
fn check(dir: &Path, lived: &[(i32, i32)], far: i32) -> String {
    let was = open(dir);
    let mut now = open(dir);
    let backup = dir.with_file_name("копия");
    let files = |d: &Path| {
        let mut list: Vec<_> = fs::read_dir(d).unwrap().flatten().map(|f| (f.file_name(), fs::read(f.path()).unwrap())).collect();
        list.sort();
        list
    };
    let before = files(dir);
    let start = Instant::now();
    assert!(now.renew(&backup).unwrap(), "{}: земля не обновилась", dir.display());
    let spent = start.elapsed().as_millis();
    assert_eq!(before.len(), files(&backup).len(), "копия неполная");
    assert!(!now.renew(&backup).unwrap(), "второй раз решать нельзя");

    // Обжитое: блок в блок, вместе с алмазами и постройками
    let mut near = HashSet::new();
    for &(cx, cz) in lived {
        near.extend((-far..=far).flat_map(|i| (-far..=far).map(move |j| (cx + i, cz + j))));
    }
    for &(cx, cz) in &near {
        assert!(was.chunk(cx, cz).data == now.chunk(cx, cz).data, "{}: чанк {cx} {cz} изменился", dir.display());
        assert_eq!(was.chunk_mods(cx, cz), now.chunk_mods(cx, cz));
    }

    // После нового открытия — тот же мир, и старая версия увидит в «land» прежнее число
    let level: Value = serde_json::from_slice(&fs::read(dir.join("level.json")).unwrap()).unwrap();
    assert_eq!(level["land"], json!(was.generator.features.land));
    let again = open(dir);
    assert_eq!(again.generator.rules(), now.generator.rules());
    let cells = now.generator.rules().old.unwrap();
    let east = cells.iter().max().unwrap();
    for i in 0..12 {
        let (cx, cz) = ((east.0 + 1) * 4 + i, east.1 * 4 + 1);
        assert!(again.chunk(cx, cz).data == now.chunk(cx, cz).data);
    }

    // Шов: на переходе соседние столбцы не расходятся сильнее, чем бывает в самой земле
    let g = &now.generator;
    let (mut steps, mut worst) = (0, 0);
    let line: Vec<i32> = (0..420).map(|i| g.column(east.0 * 64 + 40 + i, east.1 * 64 + 20).h).collect();
    for w in line.windows(2) {
        let step = (w[0] - w[1]).abs();
        steps += i32::from(step > 6);
        worst = worst.max(step);
    }
    assert!(steps < 8, "обрывов на переходе {steps}");
    // Вода перехода никуда не выливается: рядом с источником нет пустоты сбоку и снизу
    let mut leaks = 0;
    for i in 0..14 {
        let (cx, cz) = ((east.0 + 1) * 4 + i, east.1 * 4 + 1);
        let c = now.chunk(cx, cz);
        for k in 256..c.data.len() {
            let (x, y, z) = (k as i32 & 15, k as i32 >> 8, k as i32 >> 4 & 15);
            if c.data[k] == b::WATER {
                let open = |dx: i32, dz: i32| now.get(cx * 16 + x + dx, y, cz * 16 + z + dz) == b::AIR;
                let leak = c.data[block_index(x, y - 1, z)] == b::AIR || open(1, 0) || open(-1, 0) || open(0, 1) || open(0, -1);
                leaks += usize::from(leak);
            }
        }
    }
    let shallow = was.generator.features.version == 1;
    assert!(leaks == 0 || shallow, "{}: вода висит в {leaks} местах", dir.display());
    format!("клеток {}, решено за {spent} мс, сверено чанков {}, худший уступ {worst}, протечек {leaks}", cells.len(), near.len())
}

macro_rules! kinds {
    ($($name:ident: $level:tt;)*) => {$(
        #[test]
        fn $name() {
            let dir = old_world(stringify!($name), json!($level));
            // Игрок, овца, сундук и точка появления
            println!("{}", check(&dir, &[(18, -13), (-27, 2), (0, 21), (0, 0)], 6));
            fs::remove_dir_all(dir.parent().unwrap()).unwrap();
        }
    )*};
}
kinds! {
    last: { "land": 2, "caves": 3, "rich": true, "trees": 2, "flora": true };
    without_diamonds: { "land": 2, "caves": 3, "trees": 2, "flora": true };
    first_land: { "caves": 3, "trees": 2, "flora": true };
    shallow: { "caves": 2, "flora": true };
    first: {};
}

#[test]
fn new_world_stays_new() {
    let dir = folder("new");
    let mut w = open(&dir);
    assert_eq!(w.generator.features.land, 4);
    assert!(!w.renew(&dir.join("копия")).unwrap());
    w.save_now();
    let mut w = open(&dir);
    assert_eq!((w.generator.features.land, w.generator.rules().old), (4, None));
    assert!(!w.renew(&dir.join("копия")).unwrap());
    fs::remove_dir_all(dir).unwrap();
}

/// Без копии мир не трогаем
#[test]
fn no_backup_no_change() {
    let dir = old_world("nobackup", json!({ "land": 2, "caves": 3 }));
    let mut w = open(&dir);
    let busy = dir.with_file_name("занято");
    fs::write(&busy, "x").unwrap();
    assert!(w.renew(&busy.join("копия")).is_err());
    assert_eq!((w.generator.features.land, w.generator.rules().old), (2, None));
    fs::remove_dir_all(dir.parent().unwrap()).unwrap();
}

/// Настоящие миры: `DREAMLAND_WORLDS` — папка с их копиями
#[test]
#[ignore = "нужны копии настоящих миров"]
fn real_worlds() {
    let root = PathBuf::from(std::env::var("DREAMLAND_WORLDS").expect("папка с копиями миров"));
    let list: Vec<PathBuf> = fs::read_dir(&root).unwrap().flatten().map(|f| f.path().join("w")).collect();
    let next = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|s| {
        for _ in 0..6 {
            s.spawn(|| {
                while let Some(dir) = list.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                    let w = open(dir);
                    let mut lived: Vec<(i32, i32)> = Vec::new();
                    for cz in -200..200 {
                        for cx in -200..200 {
                            if w.has_mods(cx, cz) {
                                lived.push((cx, cz));
                            }
                        }
                    }
                    for p in w.players.values() {
                        lived.push((p.at.x.floor() as i32 >> 4, p.at.z.floor() as i32 >> 4));
                    }
                    let name = dir.parent().unwrap().file_name().unwrap().to_string_lossy().into_owned();
                    println!("{name}: {:?} — {}", w.generator.features, check(dir, &lived, 12));
                }
            });
        }
    });
}
