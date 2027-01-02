//! Файлы мира: те же байты, что у прежней игры, восстановление из копий, случайный мусор, список миров.

mod common;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use common::{alike, folder, json, list, open, quick, world};
use dreamland_core::blocks::shapes::{Blocks, World};
use dreamland_core::blocks::{AIR, DIAMOND_ORE, Id, PLANKS, STONE, tables};
use dreamland_core::math::{Mulberry32, Point};
use dreamland_core::mobs::enemies::Difficulty;
use dreamland_core::world::Features;
use dreamland_server::region::{self, Entry};
use dreamland_server::store::{MAX_MODS, SaveNews, SavedPlayer, WorldStore};
use dreamland_server::worlds;
use serde_json::{Value, json};

fn names(dir: &Path) -> Vec<String> {
    let mut list: Vec<String> = fs::read_dir(dir).unwrap().map(|f| f.unwrap().file_name().into_string().unwrap()).collect();
    list.sort();
    list
}

fn bytes(v: &Value) -> Vec<u8> {
    let digit = |c: u8| match c {
        b'A'..=b'Z' => c - b'A',
        b'a'..=b'z' => c - b'a' + 26,
        b'0'..=b'9' => c - b'0' + 52,
        b'+' => 62,
        _ => 63,
    };
    let text = v.as_str().unwrap().trim_end_matches('=').as_bytes();
    let mut out = Vec::new();
    for four in text.chunks(4) {
        let n = four.iter().fold(0_u32, |n, &c| (n << 6) | u32::from(digit(c))) << (6 * (4 - four.len()));
        out.extend(&n.to_be_bytes()[1..four.len()]);
    }
    out
}

fn entries(v: &Value) -> Vec<Entry> {
    let n = |v: &Value| v.as_u64().unwrap() as u16;
    v.as_array().unwrap().iter().map(|e| (n(&e[0]), n(&e[1]), n(&e[2]) as Id)).collect()
}

#[test]
fn regions_match() {
    let gold = json("world.json.gz");
    for c in list(&gold["codec"]) {
        let (want, file) = (entries(&c["entries"]), bytes(&c["file"]));
        assert!(region::encode(&want) == file, "байты региона из {} записей", want.len());
        assert_eq!(region::decode(&file).unwrap(), want);
    }
    for (n, c) in list(&gold["broken"]).iter().enumerate() {
        let want = Some(&c["entries"]).filter(|e| !e.is_null()).map(entries);
        assert_eq!(region::decode(&bytes(&c["file"])).ok(), want, "порченый файл {n}");
    }
}

#[test]
fn region_garbage_does_not_crash() {
    let mut r = Mulberry32::new(7);
    let good = region::encode(&(0..300).map(|i| (i, 256 + i * 9, (i % 40) as Id)).collect::<Vec<_>>());
    for _ in 0..60_000 {
        let mut b = good.clone();
        for _ in 0..=r.below(6) {
            let near = if r.next() < 0.5 { 60 } else { b.len() };
            let i = r.below(near as i32) as usize;
            b[i] = r.below(256) as u8;
        }
        b.truncate(if r.next() < 0.3 { r.below(b.len() as i32) as usize } else { b.len() });
        if b.len() >= 4 {
            let end = b.len() - 4;
            let sum = region::crc32(&b[..end]);
            b[end..].copy_from_slice(&sum.to_le_bytes());
        }
        if let Ok(list) = region::decode(&b) {
            region::encode(&list);
        }
    }
    for name in ["r.0.0.bin", "r.-12.999.bin"] {
        assert!(region::parse_name(name).is_some(), "{name}");
    }
    for name in ["r.0.bin", "r.0.0.bin.bak1", "r.12345.0.bin", "r.-.0.bin", "r.1.2.3.bin", "level.json", "r.+1.0.bin"] {
        assert!(region::parse_name(name).is_none(), "{name}");
    }
}

fn change(v: &Value) -> (i32, i32, i32, Id) {
    let n = |i: usize| v[i].as_i64().unwrap() as i32;
    (n(0), n(1), n(2), n(3) as Id)
}

/// Повторить запись прежней игры: те же изменения в том же порядке — и те же файлы.
/// Миры остаются в target/tmp/worlds: их потом читает прежняя игра (golden/check-world.mjs)
#[test]
fn worlds_are_written_the_same() {
    let gold = json("world.json.gz");
    let root = folder("worlds");
    // Каждый мир — в своём потоке
    std::thread::scope(|s| {
        for (n, world) in list(&gold["worlds"]).iter().enumerate() {
            let root = &root;
            s.spawn(move || replay(root, n, world));
        }
    });
    assert!(root.join("old3.old-format.json").exists() && !root.join("old3.json").exists());
}

fn replay(root: &Path, n: usize, world: &Value) {
    let (dir, old) = (root.join(format!("w{n}")), root.join(format!("old{n}.json")));
    if world["level"].is_null() {
        fs::write(&old, world["legacy"].to_string()).unwrap();
    } else {
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("level.json"), world["level"].to_string()).unwrap();
    }
    let max = world["max"].as_u64().unwrap() as usize;
    for (k, round) in list(&world["rounds"]).iter().enumerate() {
        let mut w = WorldStore::open_with(&dir, Some(old.clone()), quick(), max).unwrap();
        assert!(w.warnings.is_empty());
        assert_eq!([w.spawn.x, w.spawn.y, w.spawn.z], [0, 1, 2].map(|i| round["spawn"][i].as_f64().unwrap()));
        for (i, op) in list(&round["ops"]).iter().enumerate() {
            let (op, result, events) = (&op[0], &op[1], &op[2]);
            let mut seen = Vec::new();
            let mut set = |w: &mut WorldStore, (x, y, z, id): (i32, i32, i32, Id), simulation: bool| {
                let was = w.replace(x, y, z, id, simulation);
                if let Some(was) = was.filter(|&was| was != id) {
                    seen.push(json!([x, y, z, was, id]));
                }
                was.is_some()
            };
            match op[0].as_str().unwrap() {
                "set" => {
                    let c = change(&Value::from(&list(op)[1..5]));
                    assert_eq!(set(&mut w, c, op[5].as_bool().unwrap()), result.as_bool().unwrap(), "{n}.{k}.{i}");
                }
                "many" => {
                    let cells: Vec<_> = list(&op[1]).iter().map(change).collect();
                    let fits = w.fits(&cells);
                    assert_eq!(fits, result.as_bool().unwrap(), "{n}.{k}.{i}: {op}");
                    for c in if fits { w.in_order(&cells) } else { Vec::new() } {
                        set(&mut w, c, false);
                    }
                }
                "time" => w.advance_time(op[1].as_f64().unwrap()),
                _ => {
                    let f = |v: &Value| v.as_f64().unwrap();
                    let some = |v: &Value| Some(v.clone()).filter(|v| !v.is_null());
                    let p = SavedPlayer {
                        at: Point::new(f(&op[2]["x"]), f(&op[2]["y"]), f(&op[2]["z"])),
                        inv: some(&op[3]),
                        food: some(&op[2]["food"]),
                        bed: op[2]["bed"].as_array().map(|b| [0, 1, 2].map(|i| b[i].as_i64().unwrap() as i32)),
                        needs: some(&op[4]["needs"]),
                        hp: op[4]["hp"].as_i64().map(|h| h as i32),
                        ..SavedPlayer::default()
                    };
                    w.remember(op[1].as_str().unwrap(), p);
                }
            }
            assert_eq!(&Value::from(seen), events, "изменения {n}.{k}.{i}: {op}");
        }
        assert_eq!(w.mod_count() as u64, round["count"].as_u64().unwrap());
        assert_eq!(w.save_now(), SaveNews::Saved);
        assert!(!w.dirty());
        let mut level: Value = serde_json::from_slice(&fs::read(dir.join("level.json")).unwrap()).unwrap();
        // Единственное отличие от прежней игры: где под землёй уже бывали и алмазов не будет
        assert!(level.as_object_mut().unwrap().remove("opened").is_some_and(|v| v.is_array()));
        assert!(alike(&level, &round["level"]), "level.json {n}.{k}\nсейчас {level}\nбыло   {}", round["level"]);
        let regions: BTreeMap<String, Vec<u8>> = names(&dir)
            .into_iter()
            .filter(|f| region::parse_name(f).is_some())
            .map(|f| (f.clone(), fs::read(dir.join(f)).unwrap()))
            .collect();
        let want: BTreeMap<String, Vec<u8>> =
            round["regions"].as_object().unwrap().iter().map(|(f, b)| (f.clone(), bytes(b))).collect();
        assert!(regions == want, "файлы регионов {n}.{k}");
    }
}

#[test]
fn seeds_and_names_match() {
    let gold = json("world.json.gz");
    for s in list(&gold["seeds"]) {
        assert_eq!(i64::from(worlds::seed_from(s[0].as_str().unwrap())), s[1].as_i64().unwrap(), "{s}");
    }
    for s in list(&gold["names"]) {
        assert_eq!(worlds::clean_name(s[0].as_str().unwrap()), s[1].as_str().unwrap(), "{s}");
    }
}

/// Мир с этими блоками и игроком
fn write_world(dir: &Path, cells: &[(i32, i32, i32, Id)]) {
    fs::create_dir_all(dir).unwrap();
    fs::write(dir.join("level.json"), r#"{"seed":1}"#).unwrap();
    let mut w = open(dir, MAX_MODS).unwrap();
    for &(x, y, z, id) in cells {
        assert!(w.set(x, y, z, id));
    }
    w.remember("Алиса", SavedPlayer { at: Point::new(1.0, 40.0, 2.0), ..SavedPlayer::default() });
    assert_eq!(w.save_now(), SaveNews::Saved);
}

fn count(dir: &Path, start: &str) -> usize {
    names(dir).iter().filter(|f| f.starts_with(start)).count()
}

#[test]
fn unknown_fields_survive() {
    let dir = folder("unknown");
    let level = json!({ "seed": 5, "будущее": { "a": [1, 2.5] }, "sheep": [[1, 2]],
        "players": { "Аня": { "x": 1, "y": 2, "z": 3, "крылья": true } } });
    fs::write(dir.join("level.json"), level.to_string()).unwrap();
    let mut w = open(&dir, MAX_MODS).unwrap();
    w.remember("Аня", SavedPlayer { at: Point::new(4.0, 5.0, 6.0), ..SavedPlayer::default() });
    w.save_now();
    let again: Value = serde_json::from_slice(&fs::read(dir.join("level.json")).unwrap()).unwrap();
    assert_eq!((&again["будущее"], &again["sheep"]), (&level["будущее"], &level["sheep"]));
    assert!(alike(&again["players"]["Аня"], &json!({ "x": 4, "y": 5, "z": 6, "крылья": true })));
}

#[test]
fn unreadable_world_is_not_touched() {
    let dir = folder("unreadable");
    write_world(&dir, &[(3, 40, 3, STONE)]);
    let level = dir.join("level.json");
    fs::remove_file(&level).unwrap();
    let before = names(&dir);
    let why = open(&dir, MAX_MODS).err().unwrap().0;
    assert!(why.contains("нет файла level.json"), "{why}");
    // Папка вместо файла: прочитать нельзя
    fs::create_dir(&level).unwrap();
    let why = open(&dir, MAX_MODS).err().unwrap().0;
    assert!(why.contains("Мир не тронут"), "{why}");
    fs::remove_dir(&level).unwrap();
    assert_eq!(names(&dir), before);
}

#[test]
fn damaged_files_come_back_from_copies() {
    let dir = folder("damaged");
    write_world(&dir, &[(1, 40, 1, STONE), (-600, 40, 5, PLANKS)]);
    let (level, part) = (dir.join("level.json"), dir.join("r.0.0.bin"));
    let seed = open(&dir, MAX_MODS).unwrap().seed();
    let sum = |f: &Path| fs::read(f).unwrap();
    assert_eq!((sum(&level), sum(&part)), (sum(&dir.join("level.json.bak1")), sum(&dir.join("r.0.0.bin.bak1"))));
    let mut bad = sum(&part);
    let at = bad.len() - 6;
    bad[at] ^= 0xff;
    fs::write(&part, &bad).unwrap();
    fs::write(&level, "{\"seed\": 1, обрыв").unwrap();
    let w = open(&dir, MAX_MODS).unwrap();
    assert!(w.loaded && w.seed() == seed);
    assert_eq!((w.get(1, 40, 1), w.get(-600, 40, 5)), (STONE, PLANKS));
    assert_eq!(w.players["Алиса"].at, Point::new(1.0, 40.0, 2.0));
    assert_eq!(w.warnings.len(), 2);
    assert!(w.warnings[0].contains("восстановлен из резервной копии level.json.bak1"), "{}", w.warnings[0]);
    assert!(w.warnings[1].contains("восстановлена из резервной копии r.0.0.bin.bak1"), "{}", w.warnings[1]);
    assert_eq!((count(&dir, "level.json.broken-"), count(&dir, "r.0.0.bin.broken-")), (1, 1));
    assert!(region::decode(&sum(&part)).is_ok());

    // Регион без копий: эта часть пропала, остальное работает
    for n in 1..=3 {
        let _ = fs::remove_file(dir.join(format!("r.0.0.bin.bak{n}")));
    }
    fs::write(&part, "KBRG мусор").unwrap();
    let w = open(&dir, MAX_MODS).unwrap();
    assert_ne!(w.get(1, 40, 1), STONE);
    assert_eq!(w.get(-600, 40, 5), PLANKS);
    assert!(w.warnings[0].contains("целых резервных копий нет"), "{}", w.warnings[0]);
}

#[test]
fn hopeless_world_is_put_aside() {
    let root = folder("hopeless");
    let dir = root.join("world");
    // Доски: у нового мира зерно случайное, и камень в этой точке мог оказаться сам
    write_world(&dir, &[(1, 40, 1, PLANKS)]);
    fs::write(dir.join("level.json"), "мусор").unwrap();
    for n in 1..=3 {
        fs::write(dir.join(format!("level.json.bak{n}")), "{\"нет seed\": 1}").unwrap();
    }
    let mut w = open(&dir, MAX_MODS).unwrap();
    assert!(!w.loaded && w.get(1, 40, 1) != PLANKS && w.dirty());
    assert!(w.warnings[0].contains("Начат новый мир"), "{}", w.warnings[0]);
    let aside = root.join(names(&root).into_iter().find(|f| f.starts_with("world.broken-")).unwrap());
    assert!(count(&aside, "level.json.broken-") == 1 && count(&aside, "r.0.0.bin") == 1);
    assert_eq!(w.save_now(), SaveNews::Saved);
}

#[test]
fn only_changed_regions_are_written() {
    let dir = folder("changed");
    write_world(&dir, &[(2, 40, 2, PLANKS), (-600, 40, 2, PLANKS)]);
    let mut w = open(&dir, MAX_MODS).unwrap();
    let other = dir.join("r.-2.0.bin");
    let time = |f: &Path| fs::metadata(f).unwrap().modified().unwrap();
    let was = time(&other);
    let first = fs::read(dir.join("r.0.0.bin")).unwrap();
    for x in 5..8 {
        w.set(x, 50, 5, STONE);
        assert_eq!(w.save_now(), SaveNews::Saved);
    }
    assert_eq!(time(&other), was);
    // Копия — та, что была при загрузке; на каждой записи копии не сдвигаются
    assert_eq!(fs::read(dir.join("r.0.0.bin.bak1")).unwrap(), first);
    assert_eq!((count(&dir, "level.json.bak"), count(&dir, "r.0.0.bin.bak")), (2, 1));
    assert_eq!(region::decode(&fs::read(dir.join("r.0.0.bin")).unwrap()).unwrap().len(), 4);
}

/// Запись в другом потоке и срочная запись поверх неё: на диске всегда целые и самые новые данные
#[test]
fn background_and_urgent_saves() {
    let dir = folder("saves");
    write_world(&dir, &[(-1, 50, 7, STONE)]);
    let mut w = open(&dir, MAX_MODS).unwrap();
    let file = dir.join("r.0.0.bin");
    for i in 0..24 {
        w.set(i, 50, 7, STONE);
        let save = w.begin_save().unwrap();
        w.set(i, 51, 7, PLANKS);
        let job = std::thread::spawn(move || save.run());
        if i % 3 == 0 {
            assert_eq!(w.save_now(), SaveNews::Saved);
        }
        if file.exists() {
            region::decode(&fs::read(&file).unwrap()).unwrap();
        }
        serde_json::from_slice::<Value>(&fs::read(dir.join("level.json")).unwrap()).unwrap();
        assert_eq!(w.saved(job.join().unwrap()), SaveNews::Saved);
        if i % 3 == 0 {
            assert_eq!(region::decode(&fs::read(&file).unwrap()).unwrap().len(), 2 * (i as usize + 1));
        }
    }
    w.save_now();
    assert!(names(&dir).iter().all(|f| !f.ends_with(".tmp")));
    let w = open(&dir, MAX_MODS).unwrap();
    assert!((0..24).all(|i| w.get(i, 50, 7) == STONE && w.get(i, 51, 7) == PLANKS));
}

#[test]
fn save_error_is_told_once() {
    let dir = folder("error");
    write_world(&dir, &[]);
    let mut w = open(&dir, MAX_MODS).unwrap();
    let level = dir.join("level.json");
    fs::remove_file(&level).unwrap();
    fs::create_dir(&level).unwrap();
    w.set(8, 50, 8, STONE);
    assert!(matches!(w.save_now(), SaveNews::Failed(..)));
    w.set(9, 50, 9, STONE);
    assert_eq!(w.save_now(), SaveNews::StillFailing);
    assert!(w.dirty());
    fs::remove_dir(&level).unwrap();
    assert_eq!(w.save_now(), SaveNews::Again);
    let w = open(&dir, MAX_MODS).unwrap();
    assert_eq!((w.get(8, 50, 8), w.get(9, 50, 9)), (STONE, STONE));
}

fn seeded(name: &str) -> PathBuf {
    world(name, &json!({ "seed": 1 })).dir
}

#[test]
fn limit_of_changes() {
    let mut w = WorldStore::open_with(&seeded("limit"), None, quick(), 1).unwrap();
    assert!(!w.set_many(&[(1, 90, 1, STONE), (2, 90, 2, STONE)]));
    assert_eq!((w.get(1, 90, 1), w.mod_count()), (AIR, 0));
    assert!(w.set_many(&[(1, 90, 1, STONE), (1, 90, 1, STONE)]));
    assert!(!w.set(2, 90, 2, STONE));
    assert!(w.set_many(&[(1, 90, 1, AIR), (2, 90, 2, STONE)]));
    assert_eq!((w.get(2, 90, 2), w.mod_count()), (STONE, 1));
    assert!(w.simulate(3, 90, 3, STONE) && w.mod_count() == 2);
}

/// Испорченный наугад level.json не роняет игру: мир открывается, восстанавливается или честно отвергается
#[test]
fn level_garbage_does_not_crash() {
    let root = folder("garbage");
    let dir = root.join("world");
    write_world(&dir, &[]);
    let level: Value = serde_json::from_slice(&fs::read(dir.join("level.json")).unwrap()).unwrap();
    let junk = [json!(null), json!(-1), json!(1e300), json!("x"), json!([]), json!({}), json!([[[]]]), json!(true), json!(0.5)];
    let mut r = Mulberry32::new(11);
    let keys: Vec<&String> = level.as_object().unwrap().keys().collect();
    let player = json!({ "x": 1, "y": 2, "z": 3, "inv": {}, "food": [1, 2], "bed": [1, 2, 3], "needs": { "th": 1 }, "hp": 5 });
    for _ in 0..80 {
        let mut bad = level.clone();
        let mut p = player.clone();
        let fields: Vec<String> = p.as_object().unwrap().keys().cloned().collect();
        p[&fields[r.below(fields.len() as i32) as usize]] = junk[r.below(9) as usize].clone();
        bad["players"]["Боб"] = p;
        let key = keys[r.below(keys.len() as i32) as usize];
        bad[key] = junk[r.below(9) as usize].clone();
        if key == "seed" {
            continue;
        }
        fs::write(dir.join("level.json"), bad.to_string()).unwrap();
        let mut w = open(&dir, MAX_MODS).unwrap();
        assert_eq!(w.save_now(), SaveNews::Saved);
    }
}

#[test]
fn list_of_worlds() {
    let root = folder("list");
    assert!(worlds::list(&root).is_empty());
    let nap = || std::thread::sleep(Duration::from_millis(5));
    let make = |name: &str, creative: bool, seed: &str| {
        let w = worlds::create(&root, name, creative, Difficulty::Normal, seed).unwrap();
        nap();
        w
    };
    let (a, b, c) = (make("  Первый  ", false, "12345"), make("Стройка", true, "горы"), make("", false, ""));
    assert_eq!((a.name.as_str(), a.seed), ("Первый", Some(12345)));
    assert_eq!((b.creative, b.seed), (Some(true), Some(i64::from(worlds::seed_from("горы")))));
    assert_eq!(c.name, "Новый мир");
    let order = || worlds::list(&root).into_iter().map(|w| w.id).collect::<Vec<_>>();
    assert_eq!(order(), [&c.id, &b.id, &a.id].map(String::clone));
    worlds::touch(&root, &a.id).unwrap();
    assert_eq!(order()[0], a.id);
    let w = open(&root.join(&b.id), MAX_MODS).unwrap();
    assert_eq!((i64::from(w.seed()), w.creative, w.loaded), (b.seed.unwrap(), Some(true), true));
    assert_eq!(worlds::rename(&root, &a.id, "Новое имя").unwrap().name, "Новое имя");
    assert!(worlds::rename(&root, &a.id, "   ").is_err());
    worlds::delete(&root, &a.id).unwrap();
    assert_eq!(order().len(), 2);
    assert_eq!(count(&root.join(".trash"), &a.id), 1);
    assert!(worlds::delete(&root, &a.id).is_err());
    // Картинка мира: старый мир живёт без неё, а в размер сохранения она не входит
    let bare = worlds::info(&root, &b.id).unwrap();
    fs::write(root.join(&b.id).join(worlds::PREVIEW), [0; 5000]).unwrap();
    let shot = worlds::info(&root, &b.id).unwrap();
    assert!(bare.preview == 0.0 && shot.preview > 0.0 && shot.size == bare.size);

    // Миры прежних версий
    fs::create_dir(root.join("single")).unwrap();
    fs::write(root.join("single/level.json"), r#"{"format":2,"seed":7,"day":3,"players":{}}"#).unwrap();
    fs::write(root.join("server.json"), "{}").unwrap();
    fs::create_dir(root.join("junk")).unwrap();
    fs::create_dir(root.join("пустая папка")).unwrap();
    let list = worlds::list(&root);
    let find = |id: &str| list.iter().find(|w| w.id == id).unwrap();
    assert_eq!((list.len(), find("server").name.as_str()), (4, "Мир сервера"));
    assert_eq!((find("single").name.as_str(), find("single").day), ("Мой мир", 3));
    assert_eq!(worlds::paths(&root, "server").unwrap().1, Some(root.join("server.json")));
    assert_eq!(worlds::paths(&root, "w123").unwrap().1, None);
    for bad in ["../x", "..", ".trash", "a/b", "", "a b", "ё"] {
        assert!(worlds::paths(&root, bad).is_none(), "{bad}");
    }
    let (bench, id) = worlds::create_bench(&root).unwrap();
    assert_eq!(worlds::info(&bench, &id).unwrap().seed, Some(20));
    assert_eq!(worlds::list(&root).len(), 4);
    worlds::clear_bench(&root).unwrap();
    assert!(!bench.exists() && worlds::clear_bench(&root).is_ok());
    assert_eq!(tables().blocks[STONE as usize].name, "stone");
}

/// Прежние миры получают алмазы, но не там, где под землёй уже бывали
#[test]
fn old_worlds_get_diamonds_in_untouched_places() {
    for (caves, deep) in [(3, true), (2, false), (1, false)] {
        let name = format!("diamonds{caves}");
        let level =
            json!({ "seed": 20, "land": if deep { 2 } else { 1 }, "trees": 2, "caves": caves, "time": 400, "players": {} });
        let mut w = world(&name, &level);
        let dir = w.dir.clone();
        // Мир, в котором уже копали: до первого открытия новой версией поля «opened» в нём нет
        let ores = |w: &WorldStore, r: i32| {
            let mut out = Vec::new();
            for cz in -r..r {
                for cx in -r..r {
                    let now = w.chunk_now(cx, cz);
                    // Клиент создаёт землю сам, без алмазов, и накладывает присланное
                    let mut client = w.generator.generate_chunk(cx, cz).data;
                    assert!(!client.contains(&DIAMOND_ORE));
                    for (i, id) in w.chunk_mods(cx, cz) {
                        client[usize::from(i)] = id;
                    }
                    assert!(client[..] == now[..], "у клиента другой чанк {cx} {cz}");
                    out.extend((0..now.len()).filter(|&i| now[i] == DIAMOND_ORE).map(|i| (cx, cz, i)));
                }
            }
            out
        };
        let all = ores(&w, 8);
        assert!((250..700).contains(&all.len()), "алмазов в 256 чанках: {}", all.len());
        let top = if deep { 17 } else { 9 };
        assert!(all.iter().all(|&(.., i)| (2..=top).contains(&(i >> 8))));

        // Раскопано под землёй рядом с алмазом, дом — на поверхности другого чанка
        let (cx, cz, i) = all[0];
        let at = (cx * 16 + (i & 15) as i32, (i >> 8) as i32, cz * 16 + (i >> 4 & 15) as i32);
        let far = *all.iter().find(|a| (a.0 - cx).abs() > 2 && (a.1 - cz).abs() > 2).unwrap();
        w.replace(at.0, at.1, at.2, AIR, false).unwrap();
        w.replace(far.0 * 16 + 8, 90, far.1 * 16 + 8, STONE, false).unwrap();
        assert!(matches!(w.save_now(), SaveNews::Saved));
        let path = dir.join("level.json");
        let mut saved: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert_eq!((&saved["caves"], &saved["rich"]), (&json!(caves), &Value::Null));
        saved.as_object_mut().unwrap().remove("opened").unwrap();
        fs::write(&path, saved.to_string()).unwrap();
        drop(w);

        let mut w = WorldStore::open(&dir, None).unwrap();
        let left = ores(&w, 8);
        assert!(!left.iter().any(|a| (a.0, a.1) == (cx, cz)), "алмазы там, где уже копали");
        assert!(left.contains(&far) && left.len() > all.len() * 9 / 10);
        // Дальше копаем уже при алмазах: остальные остаются, вынутый не возвращается
        let p = (far.0 * 16 + (far.2 & 15) as i32, (far.2 >> 8) as i32, far.1 * 16 + (far.2 >> 4 & 15) as i32);
        assert_eq!(w.replace(p.0, p.1, p.2, AIR, false), Some(DIAMOND_ORE));
        assert!(matches!(w.save_now(), SaveNews::Saved));
        drop(w);
        let w = WorldStore::open(&dir, None).unwrap();
        let end: Vec<_> = left.into_iter().filter(|&a| a != far).collect();
        assert_eq!(ores(&w, 8), end);
    }
}

/// Новый мир открывается и версией 2.0.0: она знает только третьи пещеры
#[test]
fn new_world_is_safe_for_the_previous_version() {
    let w = world(
        "rich",
        &json!({ "seed": 20, "land": 2, "terrain": { "v": 2 }, "trees": 2, "caves": 3, "rich": true, "flora": true }),
    );
    assert_eq!(w.generator.features, Features::NEW);
    let level = w.level_json();
    assert_eq!((&level["land"], &level["terrain"]), (&json!(2), &json!({ "v": 2 })));
    assert_eq!((&level["caves"], &level["rich"], &level["opened"]), (&json!(3), &json!(true), &Value::Null));
}

/// Миры 2.3.0–2.7.1 остаются на своей земле: снежный покров при создании — только у новых
#[test]
fn released_worlds_keep_their_land() {
    let w = world(
        "released",
        &json!({ "seed": 20, "land": 2, "terrain": { "v": 1 }, "trees": 2, "caves": 3, "rich": true, "flora": true }),
    );
    assert_eq!(w.generator.features, Features { land: 3, ..Features::NEW });
    assert_eq!(w.level_json()["terrain"], json!({ "v": 1 }));
}
