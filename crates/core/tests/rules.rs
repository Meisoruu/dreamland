//! Правила предметов, инвентаря, снаряжения и выживания. Числа те же, что в проверках прежней игры.

mod common;

use std::collections::{BTreeMap, BTreeSet};

use common::{alike, json};
use dreamland_core::blocks::shapes::{in_water, intersects};
use dreamland_core::blocks::{
    AIR, CAMPFIRE, CAMPFIRE_LIT, COAL_ORE, Id, LEAVES, MOSSY_STONE, SPRING_WATER, STONE, WATER, WATER_FLOW_1, WATER_FLOW_7,
    WORKBENCH, tables,
};
use dreamland_core::items::gear::{GEAR, POCKETS, abilities, clean_worn, fire_rules, softened};
use dreamland_core::items::inventory::*;
use dreamland_core::items::stations::{self, Station};
use dreamland_core::items::using::{Choice, Target, choose};
use dreamland_core::items::{COOK, Item, RECIPES as HAND_RECIPES, Stack, break_time, craft_result, drops, right_tool};
use dreamland_core::math::Mulberry32;
use dreamland_core::mobs::enemies::Kind;
use dreamland_core::survival::air::Breath;
use dreamland_core::survival::burning::Burning;
use dreamland_core::survival::*;
use serde_json::{Value, json};

fn st(name: &str, n: u32) -> Option<Stack> {
    Some(Stack::of(name, n))
}
fn id(name: &str) -> Id {
    tables().id(name).unwrap()
}
fn item(name: &str) -> Option<Item> {
    Some(Item::of(name))
}
fn total(list: impl IntoIterator<Item = Option<Stack>>) -> BTreeMap<&'static str, u32> {
    let mut sum = BTreeMap::new();
    for s in list.into_iter().flatten() {
        *sum.entry(s.item.name()).or_default() += s.n;
    }
    sum
}
fn everything(inv: &Inventory) -> BTreeMap<&'static str, u32> {
    total(inv.slots.iter().enumerate().filter(|(i, _)| *i != RESULT).map(|(_, s)| *s).chain([inv.cursor]))
}
fn dressed(names: &[&str]) -> Inventory {
    let mut inv = Inventory::default();
    for g in GEAR.iter().filter(|g| names.contains(&g.id)) {
        inv.slots[ARMOR_START + g.at as usize] = st(g.id, 1);
    }
    inv
}
const HEAD: usize = ARMOR_START;
const BODY: usize = HEAD + 1;
const LEGS: usize = HEAD + 2;
const FEET: usize = HEAD + 3;

#[test]
fn digging_time_and_drops() {
    let (dirt, stone, log) = (id("dirt"), id("stone"), id("log"));
    assert!(break_time(dirt, item("wood_shovel")) < break_time(dirt, None));
    assert_eq!(break_time(dirt, item("wood_pickaxe")), break_time(dirt, None), "чужой инструмент не помогает");
    assert!(break_time(log, item("stone_axe")) < break_time(log, item("wood_axe")));
    assert!(break_time(stone, None) > 3.0 * break_time(stone, item("wood_pickaxe")));
    assert!(break_time(LEAVES, None) < 0.5);
    for n in ["bedrock", "water", "air", "spring_water"] {
        assert_eq!(break_time(id(n), item("stone_pickaxe")), f64::INFINITY, "{n}");
    }
    assert!(right_tool(stone, item("stone_pickaxe")) && !right_tool(stone, item("stone_axe")));
    let mut r = Mulberry32::new(3);
    let mut got = |name: &str, tool: Option<&str>| {
        let list = drops(id(name), tool.map(Item::of), &mut r);
        list.iter().map(|s| (s.item.name(), s.n)).collect::<Vec<_>>()
    };
    assert_eq!(got("grass", None), [("dirt", 1)]);
    assert_eq!(got("stone", None), []);
    assert_eq!(got("stone", Some("wood_pickaxe")), [("cobblestone", 1)]);
    assert_eq!(got("glass", None), []);
    assert_eq!(got("bedrock", Some("stone_pickaxe")), []);
    for n in ["dirt", "sand", "gravel", "log", "planks", "cactus", "campfire"] {
        assert_eq!(got(n, None), [(n, 1)]);
    }
    assert_eq!(got("campfire_lit", None), [("campfire", 1)]);
    assert_eq!(got("coal_ore", Some("wood_pickaxe")), [("coal", 1)]);
    assert_eq!((got("coal_ore", None), got("coal_ore", Some("wood_axe"))), (vec![], vec![]));
    assert_eq!((got("mossy_stone", None), got("mossy_stone", Some("wood_pickaxe"))), (vec![], vec![("mossy_stone", 1)]));
    let mut found = BTreeMap::new();
    for _ in 0..5000 {
        *found.entry(got("leaves", None)).or_insert(0) += 1;
    }
    let share = |n: &[(&str, u32)]| f64::from(found.get(n).copied().unwrap_or(0)) / 5000.0;
    assert!((share(&[("stick", 1)]) - 0.12).abs() < 0.02 && (share(&[("apple", 1)]) - 0.06).abs() < 0.02, "{found:?}");
}

#[test]
fn a_lying_log_is_the_same_log() {
    use dreamland_core::blocks::{logs, tables};
    let axe = item("stone_axe");
    for name in ["log", "birch_log", "spruce_log", "acacia_log"] {
        let up = id(name);
        assert_eq!(logs::on_face(up, [0, 1, 0]), Some(up));
        assert_eq!(logs::on_face(up, [0, -1, 0]), Some(up));
        for (axis, normals) in [("x", [[1, 0, 0], [-1, 0, 0]]), ("z", [[0, 0, 1], [0, 0, -1]])] {
            let lying = id(&format!("{name}_{axis}"));
            assert_eq!(normals.map(|n| logs::on_face(up, n)), [Some(lying); 2], "{name}");
            assert_eq!((logs::upright(lying), Item::of_block(lying)), (Some(up), item(name)));
            assert_eq!(break_time(lying, axe), break_time(up, axe));
            assert!(right_tool(lying, axe));
            assert_eq!(drops(lying, None, &mut Mulberry32::new(1)), [Stack::of(name, 1)]);
            // Держит листву, горит от лавы
            let t = tables();
            assert_eq!((t.log_kind[lying as usize], t.opaque[lying as usize]), (1, 1));
        }
    }
    assert_eq!(logs::on_face(id("planks"), [1, 0, 0]), None);
}

#[test]
fn hand_recipes() {
    let craft = |g: [&str; 4]| {
        let grid = g.map(|n| if n.is_empty() { None } else { st(n, 1) });
        craft_result(&grid).map(|s| (s.item.name(), s.n))
    };
    assert_eq!(craft(["log", "", "", ""]), Some(("planks", 4)));
    assert_eq!(craft(["", "", "", "log"]), Some(("planks", 4)), "сдвиг");
    assert_eq!(craft(["", "planks", "", "planks"]), Some(("stick", 4)));
    assert_eq!(craft(["planks", "planks", "stick", "stick"]), Some(("wood_pickaxe", 1)));
    assert_eq!(craft(["stone", "stone", "stone", "stick"]), Some(("stone_axe", 1)));
    assert_eq!(craft(["stone", "stone", "stick", "stone"]), Some(("stone_axe", 1)), "зеркально");
    assert_eq!(craft(["cobblestone", "stone", "cobblestone", "stick"]), Some(("stone_axe", 1)), "вперемешку");
    assert_eq!(craft(["planks", "log", "stone", "planks"]), Some(("workbench", 1)));
    assert_eq!(craft(["sand"; 4]), Some(("glass", 1)));
    assert_eq!(craft(["glass", "", "glass", ""]), Some(("bottle", 2)));
    assert_eq!(craft(["stick", "stick", "log", "log"]), Some(("campfire", 1)));
    for wrong in [["planks", "log", "", ""], [""; 4], ["glass", "glass", "", ""], ["log", "log", "stick", "stick"]] {
        assert_eq!(craft(wrong), None, "{wrong:?}");
    }
}

#[test]
fn inventory_clicks() {
    let mut inv = Inventory::default();
    assert_eq!(inv.add(Stack::of("dirt", 70)), 0);
    assert_eq!((inv.slots[0], inv.slots[1]), (st("dirt", 64), st("dirt", 6)));
    inv.add(Stack::of("dirt", 10));
    assert_eq!(inv.slots[1], st("dirt", 16));
    inv.slots[..MAIN_END].fill(st("stone", 64));
    assert_eq!((inv.add(Stack::of("dirt", 5)), inv.room(Item::of("dirt"))), (5, 0));

    let mut inv = Inventory::default();
    inv.slots[0] = st("dirt", 10);
    inv.slots[1] = st("dirt", 60);
    inv.slots[2] = st("sand", 3);
    inv.click(0, Button::Right); // половина
    assert_eq!((inv.cursor, inv.slots[0]), (st("dirt", 5), st("dirt", 5)));
    inv.click(9, Button::Right); // по одной
    assert_eq!((inv.cursor, inv.slots[9]), (st("dirt", 4), st("dirt", 1)));
    inv.click(1, Button::Left);
    assert_eq!((inv.cursor, inv.slots[1]), (None, st("dirt", 64)));
    inv.click(2, Button::Left);
    inv.click(0, Button::Left); // поменять
    assert_eq!((inv.slots[0], inv.cursor), (st("sand", 3), st("dirt", 5)));
    inv.click(2, Button::Left);
    assert!(!inv.click(HEAD, Button::Left));

    let mut inv = Inventory::default();
    inv.slots[CRAFT_START] = st("log", 3);
    assert!(inv.quick_move(CRAFT_START));
    inv.click(0, Button::Left);
    inv.click(CRAFT_START, Button::Left);
    assert_eq!(inv.slots[RESULT], st("planks", 4));
    inv.click(RESULT, Button::Left);
    inv.click(RESULT, Button::Left);
    assert_eq!((inv.cursor, inv.slots[CRAFT_START]), (st("planks", 8), st("log", 1)));
    inv.quick_move(RESULT);
    assert_eq!((inv.slots[CRAFT_START], inv.slots[RESULT], inv.slots[0]), (None, None, st("planks", 4)));
    inv.slots[CRAFT_START + 2] = st("planks", 1);
    assert!(inv.close_window().is_empty());
    assert_eq!((inv.cursor, inv.slots[0]), (None, st("planks", 13)));
    inv.quick_move(0);
    assert_eq!((inv.slots[0], inv.slots[HOTBAR]), (None, st("planks", 13)));
}

#[test]
fn wear_drop_and_creative() {
    let mut inv = Inventory::default();
    let uses = Item::of("wood_pickaxe").tool().unwrap().uses;
    inv.slots[0] = Some(Stack { d: uses - 2, ..Stack::of("wood_pickaxe", 1) });
    assert!(!inv.wear(0) && inv.wear(0) && inv.slots[0].is_none(), "сломалась со второго удара");
    inv.slots[1] = st("dirt", 5);
    assert_eq!(inv.take(From::Slot(1), 2), st("dirt", 2));
    let dropped = inv.apply(Action::Drop(From::Slot(1), true), false);
    assert_eq!((dropped.changed, dropped.out, inv.slots[1]), (true, vec![Stack::of("dirt", 3)], None));
    inv.slots[2] = st("sand", 2);
    assert!(!inv.apply(Action::Use(2), true).changed, "в творчестве блоки не тратятся");
    assert!(inv.apply(Action::Use(2), false).changed && inv.slots[2] == st("sand", 1));
    assert!(!inv.apply(Action::Creative(Item::of("glass")), false).changed, "в выживании каталога нет");
    assert!(inv.apply(Action::Creative(Item::of("glass")), true).changed && inv.cursor == st("glass", 64));
}

#[test]
fn saved_inventory_is_checked() {
    let bad = Inventory::unpack(&json!({"s": [["алмаз", 5], ["dirt", 999], ["dirt", -1], "x", ["wood_axe", 3, 9999]], "c": 7}));
    let uses = Item::of("wood_axe").tool().unwrap().uses;
    let axe = Some(Stack { d: uses - 1, ..Stack::of("wood_axe", 1) });
    assert_eq!(bad.slots[..5], [None, st("dirt", 64), None, None, axe]);
    assert!(bad.cursor.is_none() && total(Inventory::unpack(&Value::Null).slots).is_empty());
    // Прежние сохранения — 45 ячеек; чужое в ячейках снаряжения отбрасывается
    let mut s = vec![json!(0); SLOTS];
    s[0] = json!(["stone", 5]);
    assert_eq!(Inventory::unpack(&json!({ "s": s[..45] })).slots[0], st("stone", 5));
    s[HEAD] = json!(["stone", 5]);
    s[BODY] = json!(["feather_boots", 1]);
    s[FEET] = json!(["feather_boots", 9]);
    let inv = Inventory::unpack(&json!({ "s": s }));
    assert_eq!(inv.slots[HEAD..=FEET], [None, None, None, st("feather_boots", 1)]);
}

#[test]
fn gear_is_crafted_from_its_own_materials() {
    for g in &GEAR {
        assert_eq!((Item::of(g.id).info().wear, Item::of(g.id).max()), (Some(g.at), 1));
        let mut inv = Inventory::default();
        assert!(!stations::can_craft(&inv, Station::Workbench, g.id, false), "{}: без материалов нельзя", g.id);
        for &(need, n) in g.needs {
            inv.add(Stack::of(need, n));
        }
        assert!(stations::craft(&mut inv, Station::Workbench, g.id, false));
        assert_eq!(everything(&inv), BTreeMap::from([(g.id, 1)]), "материалы потрачены ровно");
    }
}

/// Всё снаряжение можно сделать в выживании: начиная с того, что есть в мире
#[test]
fn gear_can_be_made_in_survival() {
    let mut have: BTreeSet<&str> = ["log", "cobblestone", "sand", "coal", "leather", "feather", "obsidian"].into();
    have.extend(["iron_ore", "copper_ore", "gold_ore"]);
    for kind in [Kind::Dusk, Kind::Rustle, Kind::Crag, Kind::Skeleton] {
        have.extend(kind.species(true).loot.iter().map(|l| l.0));
    }
    let mut size = 0;
    while size != have.len() {
        size = have.len();
        for (from, to) in COOK {
            if have.contains(from) {
                have.insert(to);
            }
        }
        for r in &HAND_RECIPES {
            if r.pattern.iter().flat_map(|row| row.iter()).flatten().all(|n| have.contains(n)) {
                have.insert(r.out.0);
            }
        }
        for r in stations::RECIPES.iter() {
            if r.needs.iter().all(|n| have.contains(n.0)) {
                have.insert(r.out.0);
            }
        }
    }
    for name in ["crystal", "amethyst"] {
        assert!(Item::find(name).is_none(), "{name}: из игры убран");
    }
    for g in &GEAR {
        assert!(have.contains(g.id), "{}: не из чего сделать", g.id);
    }
}

#[test]
fn gear_is_put_on_and_taken_off() {
    let mut inv = Inventory::default();
    inv.slots[0] = st("pelt_cloak", 1);
    inv.click(0, Button::Left);
    assert!(!inv.click(HEAD, Button::Left), "плащ не на голову");
    assert!(inv.click(BODY, Button::Left) && inv.worn() == [None, item("pelt_cloak"), None, None]);
    inv.slots[4] = st("obsidian_plate", 1);
    assert!(inv.equip(4) && inv.worn()[1] == item("obsidian_plate") && inv.slots[4] == st("pelt_cloak", 1));
    assert!(inv.quick_move(BODY) && inv.worn()[1].is_none());
    assert!(inv.quick_move(4) && inv.worn()[1] == item("pelt_cloak"));
    inv.slots[5] = st("stone", 5);
    assert!(!inv.equip(5));
    inv.cursor = st("stone", 5);
    assert!(!inv.click(FEET, Button::Left));
    for slot in [RESULT, HEAD, SLOTS, usize::MAX] {
        assert!(!inv.equip(slot), "{slot}");
    }
}

#[test]
fn pockets_come_with_pants() {
    let mut inv = Inventory::default();
    assert!(!inv.click(POCKET_START, Button::Left));
    inv.slots[..MAIN_END].fill(st("stone", 64));
    let leather = Item::of("leather");
    assert_eq!(inv.room(leather), 0);
    inv.slots[LEGS] = st("pocket_pants", 1);
    assert_eq!(inv.room(leather), POCKETS as u32 * 64);
    assert_eq!((inv.add(Stack::of("leather", 6)), inv.slots[POCKET_START], inv.count(leather)), (0, st("leather", 6), 6));
    assert!(stations::craft(&mut inv, Station::Workbench, "pocket_pants", false), "материалы из кармана");
    inv.slots[POCKET_END - 1] = st("coal", 3);
    assert_eq!(Inventory::unpack(&inv.pack()).slots, inv.slots);
    // Снять: вещи из карманов — в рюкзак, а если им нет места — штаны не снимаются
    for how in [Action::Click(LEGS, Button::Left), Action::Shift(LEGS), Action::Drop(From::Slot(LEGS), false)] {
        let mut inv = dressed(&["pocket_pants"]);
        inv.slots[POCKET_START] = st("coal", 10);
        inv.slots[POCKET_START + 5] = st("egg", 3);
        inv.slots[2] = st("coal", 60);
        let before = everything(&inv);
        let done = inv.apply(how, false);
        assert!(done.changed && inv.worn()[2].is_none() && inv.slots[POCKET_START..].iter().all(Option::is_none));
        assert_eq!(total(inv.slots.into_iter().chain([inv.cursor]).chain(done.out.into_iter().map(Some))), before, "{how:?}");
        let mut full = dressed(&["pocket_pants"]);
        full.slots[..MAIN_END].fill(st("stone", 64));
        full.slots[POCKET_START] = st("coal", 1);
        let was = full.pack();
        assert!(!full.apply(how, false).changed && full.pack() == was, "{how:?}");
    }
}

/// Окно сундука, бочки и печи — как у прежней игры (эталон: golden/chest.mjs)
#[test]
fn chest_moves_match() {
    let pack =
        |c: &[Option<Stack>]| -> Value { c.iter().map(|s| s.map_or(json!(0), |s| json!([s.item.name(), s.n, s.d]))).collect() };
    for (n, run) in json("chest.json.gz").as_array().unwrap().iter().enumerate() {
        let mut inv = Inventory::unpack(&run[0]);
        let mut chest: Vec<Option<Stack>> = run[1].as_array().unwrap().iter().map(clean_stack).collect();
        for (k, s) in run[2].as_array().unwrap().iter().enumerate() {
            let button = if s[2] == "right" { Button::Right } else { Button::Left };
            let ok = inv.chest_move(&mut chest, s[0].as_u64().unwrap() as usize, (s[1] == "click").then_some(button));
            assert_eq!(ok, s[3], "сундук {n}, шаг {k}: {s}");
            if s[4].is_array() {
                assert!(alike(&inv.pack(), &s[4][0]) && alike(&pack(&chest), &s[4][1]), "сундук {n}, шаг {k}");
            }
        }
    }
    let mut inv = dressed(&["pocket_pants"]);
    let mut chest = [None; 27];
    inv.slots[POCKET_START + 2] = st("coal", 5);
    assert!(inv.chest_move(&mut chest, CHEST_POCKETS + 2, None) && chest[0] == st("coal", 5));
    inv.slots[LEGS] = None;
    assert!(!inv.chest_move(&mut chest, CHEST_POCKETS + 8, Some(Button::Left)), "без штанов карман закрыт");
}

#[test]
fn random_actions_keep_every_item() {
    let mut r = Mulberry32::new(77);
    for round in 0..60 {
        let mut inv = Inventory::default();
        for g in &GEAR {
            inv.add(Stack::of(g.id, 1));
        }
        for _ in 0..6 + round % 40 {
            inv.add(Stack::of(["stone", "coal", "egg", "leather", "pocket_pants"][r.below(5) as usize], 1));
        }
        if round % 2 == 1 {
            inv.slots[..MAIN_END].iter_mut().filter(|s| s.is_none()).for_each(|s| *s = st("dirt", 64));
        }
        let mut chest = [None; 27];
        let before = everything(&inv);
        for _ in 0..400 {
            let slot = if r.next() < 0.3 { HEAD + r.below(4) as usize } else { r.below(SLOTS as i32) as usize };
            if slot == RESULT || is_craft(slot) {
                continue;
            }
            let button = if r.below(2) == 0 { Button::Left } else { Button::Right };
            let window = [slot, slot + 19][r.below(2) as usize];
            match r.below(6) {
                0 | 1 => drop(inv.apply(Action::Click(slot, button), false)),
                2 => drop(inv.apply(Action::Shift(slot), false)),
                3 => drop(inv.apply(Action::Equip(slot), false)),
                4 => drop(inv.chest_move(&mut chest, window, Some(button))),
                _ => drop(inv.chest_move(&mut chest, window, None)),
            }
            let mut now = everything(&inv);
            for (k, n) in total(chest) {
                *now.entry(k).or_default() += n;
            }
            assert_eq!(now, before, "ячейка {slot}");
            assert!(inv.gear().pockets || inv.slots[POCKET_START..].iter().all(Option::is_none));
            assert!(inv.worn().iter().enumerate().all(|(i, w)| w.is_none_or(|w| w.info().wear == Some(i as u8))));
        }
    }
}

#[test]
fn gear_abilities() {
    let worn = |n: [&str; 4]| n.map(|n| if n.is_empty() { None } else { item(n) });
    let all = abilities(&worn(["miner_helmet", "obsidian_plate", "pocket_pants", "feather_boots"]));
    assert_eq!((all.light, all.armor, all.noise, all.fireproof, all.pockets), (item("miner_helmet"), 0.5, 0.5, true, true));
    assert_eq!(clean_worn(&json!(["pelt_cloak", "pelt_cloak", "stone", {}, "feather_boots"])), worn(["", "pelt_cloak", "", ""]));
    assert_eq!(clean_worn(&json!("x")), [None; 4]);
    let ground = Target { x: 0, y: 1, z: 0, block: STONE };
    for g in &GEAR {
        assert!(matches!(choose(item(g.id), Some(ground), None), Choice::Equip));
        assert!(matches!(choose(item(g.id), Some(Target { block: WORKBENCH, ..ground }), None), Choice::Station(..)));
    }
    assert!(matches!(choose(item("stone"), Some(ground), None), Choice::Place));
    let (plate, bare) = (abilities(&worn(["", "obsidian_plate", "", ""])), abilities(&[None; 4]));
    assert_eq!([1, 2, 3, 5, 6, 8].map(|n| softened(n, &plate)), [1, 1, 2, 3, 3, 4]);
    assert_eq!(softened(6, &bare), 6);
    let burn = |able| {
        let (cfg, mut state, mut lost, mut flames) = (fire_rules(able, &SURVIVAL.fire), Burning::default(), 0, false);
        for _ in 0..120 {
            let b = state.step(0.05, true, false, &cfg);
            lost += b.hits.iter().sum::<i32>();
            flames |= b.burning;
        }
        (lost, flames)
    };
    let (without, with) = (burn(&bare), burn(&plate));
    assert!(without.1 && !with.1 && with.0 > 0 && with.0 * 3 < without.0, "{with:?} против {without:?}");
}

/// От лавы вспыхивает в первый же миг; вынырнул и нырнул снова — второй раз сразу не обжигает
#[test]
fn lava_sets_on_fire_at_once() {
    let cfg = &SURVIVAL.fire;
    let mut b = Burning::default();
    b.ignite(cfg);
    let first = b.step(0.01, true, false, cfg);
    assert_eq!((first.hits, first.burning), (vec![cfg.contact_damage], true));
    b.step(0.01, false, false, cfg);
    b.ignite(cfg);
    let again = b.step(0.01, true, false, cfg);
    assert!(again.hits.is_empty() && again.burning);
    // Костёр, как и прежде, сначала греет
    let slow = Burning::default().step(0.01, true, false, cfg);
    assert!(slow.hits.is_empty() && !slow.burning);
}

#[test]
fn breath() {
    let cfg = &SURVIVAL.air;
    let mut b = Breath::new(cfg);
    assert_eq!((b.air, b.bubbles(cfg)), (15.0, 10));
    assert!(b.step(4.0, true, cfg).is_empty() && b.air == 11.0 && b.bubbles(cfg) == 8);
    let mut b = Breath { air: 0.0, damage_t: 0.0 };
    assert!(b.step(0.9, true, cfg).is_empty());
    assert_eq!((b.step(0.1, true, cfg), b.step(2.0, true, cfg), b.bubbles(cfg)), (vec![2], vec![2, 2], 0));
    let mut b = Breath { air: 3.0, damage_t: 0.8 };
    assert!(b.step(1.0, false, cfg).is_empty() && b == Breath::new(cfg), "вынырнул — за секунду полный запас");
    let mut b = Breath { air: 2.0, damage_t: 0.5 };
    assert!(b.step(0.0, true, cfg).is_empty() && b == Breath { air: 2.0, damage_t: 0.5 }, "пауза");
    // Голова над мелкой водой не тонет
    let pool = |x: i32, y: i32, z: i32| match (x, y, z) {
        (0, 0, 0) => WATER_FLOW_7,
        (1, 0, 0) => WATER_FLOW_1,
        (2, 0, 0) => WATER,
        _ => AIR,
    };
    assert!(!in_water(pool, 0.5, 0.5, 0.5) && in_water(pool, 0.5, 0.05, 0.5));
    assert!(in_water(pool, 1.5, 0.5, 0.5) && in_water(pool, 2.5, 0.5, 0.5));
}

#[test]
fn burning() {
    let cfg = &SURVIVAL.fire;
    let mut b = Burning::default();
    assert_eq!(b.step(0.5, true, false, cfg).hits, [1]);
    assert!(b.remaining > 4.4 && b.remaining <= 4.5);
    assert_eq!(b.step(0.5, false, false, cfg).hits, [1]);
    for _ in 0..8 {
        b.step(0.5, false, false, cfg);
    }
    assert!(b.remaining == 0.0 && !b.step(0.5, false, false, cfg).burning);
    let mut b = Burning::default();
    b.step(0.5, true, false, cfg);
    let wet = b.step(0.1, false, true, cfg);
    assert!(wet.hits.is_empty() && !wet.burning && wet.extinguished);
    let dry = b.step(0.5, false, false, cfg);
    assert!(dry.hits.is_empty() && !dry.burning && !dry.extinguished);
    let body = [0.2, 0.1, 0.2, 0.8, 0.8, 0.8];
    assert!(intersects(CAMPFIRE_LIT, 0, 0, 0, Some(&body)) && !intersects(CAMPFIRE_LIT, 1, 0, 0, Some(&body)));
}

#[test]
fn thirst_and_poison() {
    let cfg = &SURVIVAL;
    let rate = |sprint, desert, poisoned| thirst_rate(Effort { sprint, desert }, poisoned, cfg) * 60.0;
    for (got, want) in [
        (rate(false, false, false), 1.0),
        (rate(true, false, false), 2.5),
        (rate(false, true, false), 1.5),
        (rate(false, false, true), 2.0),
        (rate(true, true, true), 7.5),
    ] {
        assert!((got - want).abs() < 1e-9, "{got}, а нужно {want}");
    }
    // На нуле: каждые 4 с — половинка сердца, но одно сердце остаётся
    let mut n = Needs { thirst: 0.0, ..Needs::new(cfg) };
    let (mut hp, mut hits) = (20, 0);
    for _ in 0..8000 {
        for h in n.step(0.05, Effort::default(), cfg) {
            assert_eq!(h.cause, Cause::Thirst);
            hp = apply_harm(hp, h.amount, h.floor);
            hits += 1;
        }
    }
    assert!((99..=100).contains(&hits) && hp == cfg.thirst.damage_floor, "ударов {hits}, осталось {hp}");
    assert_eq!((apply_harm(2, 1, 2), apply_harm(1, 1, 2), apply_harm(5, 3, 2)), (2, 1, 2));
    // Отравление: 15 с, семь ударов, половинка остаётся, жажда вдвое быстрее; продлевается, а не складывается
    let mut n = Needs::new(cfg);
    n.poison(cfg);
    let (mut hp, mut hits) = (3, 0);
    for _ in 0..400 {
        for h in n.step(0.05, Effort::default(), cfg) {
            hp = apply_harm(hp, h.amount, h.floor);
            hits += 1;
        }
    }
    assert!(hits == 7 && hp == 1 && n.poison == 0.0 && (n.thirst - (20.0 - 35.0 / 60.0)).abs() < 0.01, "{hits} {hp} {n:?}");
    n.poison(cfg);
    n.step(10.0, Effort::default(), cfg);
    n.poison(cfg);
    assert_eq!(n.poison, 15.0);
    for (thirst, active, want) in
        [(20.0, true, 1.0), (14.5, true, 1.0), (14.0, true, 0.5), (0.4, true, 0.5), (0.0, true, 0.0), (0.0, false, 1.0)]
    {
        assert_eq!(regen_factor(thirst, active, cfg), want);
    }
}

#[test]
fn water_is_clean_dirty_or_salt() {
    let cfg = &SURVIVAL;
    let mut r = Mulberry32::new(7);
    let fresh = |thirst| Needs { thirst, ..Needs::new(cfg) };
    let share = |bad: usize| (bad as f64 / 20000.0 - 0.7).abs() < 0.02;
    assert!(share((0..20000).filter(|_| fresh(10.0).drink(true, &mut r, cfg)).count()), "грязная травит в 70 % случаев");
    assert!(share((0..20000).filter(|_| fresh(10.0).sip(Water::Fresh, &mut r, cfg)).count()));
    for _ in 0..2000 {
        let mut n = fresh(16.0);
        assert!(!n.drink(false, &mut r, cfg) && n.thirst == 20.0 && n.poison == 0.0);
        let mut n = fresh(5.0);
        assert!(!n.sip(Water::Spring, &mut r, cfg) && n.thirst == 6.0);
        assert!(!n.sip(Water::Salt, &mut r, cfg) && n.thirst == 5.0, "морская сушит");
    }
    assert_eq!(water_kind(SPRING_WATER, true), Some(Water::Spring));
    assert_eq!((water_kind(WATER, true), water_kind(WATER, false)), (Some(Water::Salt), Some(Water::Fresh)));
    assert_eq!((water_kind(WATER_FLOW_1, true), water_kind(STONE, false)), (Some(Water::Fresh), None));
    assert_eq!((bottle_from(SPRING_WATER), bottle_from(WATER)), (Some("bottle_clean"), Some("bottle_dirty")));
    assert_eq!((bottle_from(WATER_FLOW_1), bottle_from(AIR)), (Some("bottle_dirty"), None));
}

#[test]
fn needs_are_saved_and_shown() {
    let cfg = &SURVIVAL;
    let n = Needs { thirst: 7.456, poison: 3.21, ..Needs::new(cfg) };
    assert!(alike(&n.pack(), &json!({"th": 7.5, "ps": 3.2})));
    assert_eq!(Needs::unpack(&Value::Null, cfg), Needs::new(cfg));
    assert_eq!(Needs::unpack(&json!({"th": "x", "ps": null}), cfg), Needs::new(cfg));
    let odd = Needs::unpack(&json!({"th": 999, "ps": 999}), cfg);
    assert_eq!((odd.thirst, odd.poison), (20.0, 15.0));
    let icons = |v| thirst_icons(v, cfg);
    assert_eq!((icons(20.0), icons(0.0)), (vec![2; 10], vec![0; 10]));
    assert_eq!((icons(19.5)[9], icons(19.0)[9]), (2, 1), "половинка пропадает, когда ушла целая единица");
}

#[test]
fn campfire_fuel_and_boiling() {
    let cfg = &SURVIVAL;
    let fuel = |n: &str| Item::of(n).fuel();
    assert_eq!(["stick", "planks", "log", "coal", "dirt"].map(fuel), [15.0, 45.0, 90.0, 180.0, 0.0]);
    let mut until = add_fuel(0.0, 1000.0, fuel("stick"), cfg);
    assert_eq!(until, 16000.0);
    until = add_fuel(until, 2000.0, fuel("coal"), cfg);
    assert_eq!(until, 196_000.0);
    for _ in 0..10 {
        until = add_fuel(until, 2000.0, fuel("log"), cfg);
    }
    assert_eq!(until, 602_000.0, "не больше десяти минут");
    let boil = |now, lit, dist| boil_state(0.0, now, lit, dist, cfg);
    assert_eq!((boil(7000.0, true, 1.0), boil(8000.0, true, 1.0)), (Boil::Wait, Boil::Done));
    assert_eq!((boil(3000.0, false, 1.0), boil(3000.0, true, 4.5)), (Boil::Fire, Boil::Far));
    assert!(held_long_enough(0.0, 1200.0, 1.2, cfg) && !held_long_enough(0.0, 700.0, 1.2, cfg));
}

#[test]
fn things_and_blocks() {
    for n in ["bottle", "bottle_dirty", "bottle_clean"] {
        assert_eq!(Item::of(n).max(), 16, "{n}");
    }
    assert_eq!((Item::of("coal").max(), Item::of("dirt").max(), Item::of("wood_pickaxe").max()), (64, 64, 1));
    assert_eq!((Item::of("bottle").block(), Item::of("campfire").block()), (None, Some(CAMPFIRE)));
    for n in ["campfire_lit", "spring_water", "coal_ore"] {
        assert!(Item::find(n).is_none(), "{n} — не предмет");
    }
    let t = tables();
    assert!(t.liquid[WATER as usize] != 0 && t.liquid[SPRING_WATER as usize] != 0 && t.solid[SPRING_WATER as usize] == 0);
    assert!(t.solid[CAMPFIRE as usize] != 0 && t.opaque[CAMPFIRE as usize] == 0);
    assert!(t.opaque[COAL_ORE as usize] != 0 && t.opaque[MOSSY_STONE as usize] != 0);
}
