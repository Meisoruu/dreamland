//! Предметы, добыча, инвентарь, верстак, снаряжение, выживание сверяются с прежней игрой (эталоны: golden/items.mjs,
//! golden/tables.mjs).

mod common;

use common::{SWAPPED, json};
use dreamland_core::blocks::{Id, is_free, tables};
use dreamland_core::items::gear::{self, GEAR, WORN_NAMES, abilities, clean_worn, fire_rules, softened};
use dreamland_core::items::inventory::{Action, Inventory, clean_stack, pack_stack};
use dreamland_core::items::stations::{self, RECIPES as STATION_RECIPES, Station};
use dreamland_core::items::using::{Aim, Effect, HpSync, Target, UseControl, regen};
use dreamland_core::items::{
    self, COOK, FUELS, HOW_TO, Item, RECIPES, Stack, attack_damage, break_time, craft_result, drops, right_tool,
};
use dreamland_core::math::Mulberry32;
use dreamland_core::survival::air::Breath;
use dreamland_core::survival::burning::Burning;
use dreamland_core::survival::{self as life, Effort, Needs, SURVIVAL, Water};
use dreamland_core::view::{smooth_fov, sprint_fov};
use serde_json::{Value, json};

fn list(v: &Value) -> &[Value] {
    v.as_array().unwrap()
}
fn num(v: &Value) -> f64 {
    v.as_f64().unwrap()
}
fn item(v: &Value) -> Option<Item> {
    v.as_str().map(Item::of)
}

/// Контрольная сумма zlib: состояние инвентаря после каждого щелчка сверяется по ней
fn crc32(data: &[u8]) -> u32 {
    let mut crc = flate2::Crc::new();
    crc.update(data);
    crc.sum()
}

/// Чего в прежней игре нет: алмазы, саженцы, шкура медведя и ковёр, какашка
fn known(id: &str) -> bool {
    !id.starts_with("diamond")
        && !id.ends_with("_sapling")
        && !id.starts_with("bear_")
        && !matches!(id, "poop" | "snowball" | "snow_block")
}

#[test]
fn list_matches() {
    let want = json("tables.json");
    let theirs = want["items"]["ITEMS"].as_object().unwrap();
    let ours = |i: &&items::Info| known(&i.id);
    let theirs: Vec<_> = theirs.iter().filter(|i| known(i.0)).collect();
    assert_eq!(
        items::all().iter().filter(ours).map(|i| &i.id).collect::<Vec<_>>(),
        theirs.iter().map(|i| i.0).collect::<Vec<_>>()
    );
    for (mine, (_, theirs)) in items::all().iter().filter(ours).zip(theirs) {
        let mut o = json!({ "id": mine.id, "title": mine.title, "max": mine.max });
        if let Some(b) = mine.block {
            o["block"] = json!(b);
        }
        if let Some(t) = mine.tool {
            o["tool"] = json!({ "kind": t.kind.name(), "tier": t.tier.name(), "speed": t.speed, "uses": t.uses });
            if let Some(d) = t.damage {
                o["tool"]["damage"] = json!(d);
            }
        }
        if let Some(dirty) = mine.dirty {
            o["drink"] = json!(if dirty { "dirty" } else { "clean" });
        }
        if let Some(g) = mine.good {
            o["food"] = json!(g.food);
            o["sat"] = json!(g.saturation);
            o["color"] = json!(g.color);
        }
        if let Some(w) = mine.wear {
            o["wear"] = json!(w);
        }
        assert!(same(&o, theirs), "{}: {o}, а было {theirs}", mine.id);
    }
}

/// Равенство по значению: 2 и 2.0 — одно и то же число, порядок полей не важен
fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(_), Value::Number(_)) => a.as_f64() == b.as_f64(),
        (Value::Array(a), Value::Array(b)) => a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same(a, b)),
        (Value::Object(a), Value::Object(b)) => a.len() == b.len() && a.iter().all(|(k, v)| b.get(k).is_some_and(|w| same(v, w))),
        _ => a == b,
    }
}

#[test]
fn recipes_match() {
    let want = json("tables.json");
    let theirs = list(&want["items"]["RECIPES"]);
    assert_eq!(RECIPES.len(), theirs.len());
    for (r, t) in RECIPES.iter().zip(theirs) {
        let mut o = json!({ "pattern": r.pattern, "out": { "id": r.out.0, "n": r.out.1 } });
        if let Some(h) = r.hint {
            o["hint"] = json!(h);
        }
        assert!(same(&o, t), "{o}, а было {t}");
    }
    let how: Vec<Value> = HOW_TO.iter().map(|h| json!({ "icon": h.0, "text": h.1 })).collect();
    assert!(same(&json!(how), &want["items"]["HOW_TO"]), "{} {}", json!(how), want["items"]["HOW_TO"]);
    let theirs = list(&want["stations"]["STATION_RECIPES"]);
    let known: Vec<_> = STATION_RECIPES.iter().filter(|r| known(r.id.as_ref())).collect();
    assert_eq!(known.len(), theirs.len());
    for (r, t) in known.into_iter().zip(theirs) {
        let o = json!({ "id": r.id, "station": r.station.name(), "title": r.title,
            "out": { "id": r.out.0, "n": r.out.1 }, "needs": r.needs });
        assert!(same(&o, t), "{o}, а было {t}");
    }
    let map = |v: &[(&str, Value)]| Value::Object(v.iter().map(|(k, v)| ((*k).into(), v.clone())).collect());
    assert!(same(&map(&COOK.map(|c| (c.0, json!(c.1)))), &want["cook"]), "печь: {}", want["cook"]);
    assert!(same(&map(&FUELS.map(|c| (c.0, json!(c.1)))), &want["fuels"]), "топливо: {}", want["fuels"]);
}

#[test]
fn gear_matches() {
    let want = json("tables.json");
    assert_eq!(json!(WORN_NAMES), want["gear"]["WORN_NAMES"]);
    let theirs = want["gear"]["GEAR"].as_object().unwrap();
    assert_eq!(GEAR.iter().map(|g| g.id).collect::<Vec<_>>(), theirs.keys().collect::<Vec<_>>());
    for (g, t) in GEAR.iter().zip(theirs.values()) {
        assert_eq!((json!(g.title), json!(g.at), json!(g.hint)), (t["title"].clone(), t["at"].clone(), t["hint"].clone()));
        assert_eq!(json!(g.sound), t["sound"], "{}: {t}", g.id);
        assert_eq!(g.light.is_some(), t.get("light").is_some());
        if let Some((level, tint)) = g.light {
            assert!(same(&json!(level), &t["light"]) || t["light"].to_string().contains(&level.to_string()), "{t}");
            assert!(t.to_string().contains(&format!("{},{}", tint[0], tint[1])), "{t}");
        }
    }
    for row in list(&json("items.json.gz")["gear"]) {
        let worn = clean_worn(&row[0]);
        assert_eq!(json!(worn.map(|i| i.map(Item::name))), row[1]);
        let a = abilities(&worn);
        for (mine, key) in [(a.sight, "sight"), (a.noise, "noise"), (a.speed, "speed"), (a.armor, "armor"), (a.push, "push")] {
            assert_eq!(mine, num(&row[2][key]), "{key}: {row}");
        }
        assert_eq!(json!(a.light.map(Item::name)), row[2]["light"], "{row}");
        assert_eq!((json!(a.fireproof), json!(a.pockets)), (row[2]["fireproof"].clone(), row[2]["pockets"].clone()));
        assert_eq!(json!((1..=20).map(|n| softened(n, &a)).collect::<Vec<_>>()), row[3]);
        let fire = fire_rules(&a, &SURVIVAL.fire);
        assert_eq!((fire.burn_seconds, fire.contact_every), (num(&row[4]), num(&row[5])));
    }
    assert!(gear::of(Item::of("dirt")).is_none());
}

/// Все блоки × все инструменты
#[test]
fn digging_matches() {
    let want = json("items.json.gz");
    let mut r = Mulberry32::new(31);
    let tools: Vec<Option<Item>> = list(&want["tools"]).iter().map(item).collect();
    for (id, row) in list(&want["drops"]).iter().enumerate() {
        let id = id as Id;
        if is_free(id) {
            continue; // здесь были кристаллы
        }
        for (&tool, cell) in tools.iter().zip(list(row)) {
            // Прежняя игра давала любую руду любой кирке; теперь слабая кирка не лучше руки
            let weak = matches!(
                (items::name_of(id), tool.map_or("", Item::name)),
                ("iron_ore" | "gold_ore" | "abyss_ore", "wood_pickaxe") | ("gold_ore" | "abyss_ore", "stone_pickaxe")
            );
            let cell = if weak { &row[0] } else { cell };
            let what = format!("{} · {}", items::name_of(id), tool.map_or("рука", Item::name));
            let time = break_time(id, tool);
            assert_eq!(if time.is_infinite() { json!("inf") } else { json!(time) }.as_f64(), cell[0].as_f64(), "{what}");
            assert_eq!(time.is_infinite(), cell[0] == "inf", "{what}");
            assert_eq!(json!(u8::from(right_tool(id, tool))), cell[1], "{what}");
            let out: Vec<_> = drops(id, tool, &mut r)
                .iter()
                .map(|s| (s.item.name(), s.n))
                .filter(|s| !s.0.ends_with("_sapling")) // саженцев прежняя игра не знала
                .collect();
            if id == dreamland_core::blocks::SNOW && right_tool(id, tool) {
                assert_eq!(out, [("snowball", 8)]);
            } else {
                assert_eq!(json!(out), cell[2], "{what}");
            }
        }
        assert_eq!(json!(Item::of_block(id).map(Item::name)), want["ofBlock"][id as usize], "{}", items::name_of(id));
    }
    for (i, row) in
        Item::list().filter(|i| known(i.name())).zip(list(&want["byItem"]).iter().filter(|r| known(r[0].as_str().unwrap())))
    {
        let drink = i.info().dirty.map(|d| if d { "dirty" } else { "clean" });
        let block = i.block().map_or(-1, i32::from);
        let mine = json!([i.name(), i.max(), attack_damage(Some(i)), i.fuel(), block, drink]);
        assert!(same(&mine, row), "{mine}, а было {row}");
    }
}

#[test]
fn crafting_matches() {
    let want = json("items.json.gz");
    let mut made = 0;
    for row in list(&want["craft"]) {
        let grid: Vec<Option<Stack>> = list(&row[0]).iter().map(|v| item(v).map(|i| Stack::new(i, 1))).collect();
        let got = craft_result(&grid).map(|s| (s.item.name(), s.n));
        made += i32::from(got.is_some());
        assert_eq!(json!(got), row[1], "{}", row[0]);
    }
    assert!(made > 200, "рецептов сложилось мало: {made}");
    for row in list(&want["stations"]) {
        let mut inv = Inventory::unpack(&row[0]);
        let station = Station::parse(row[1].as_str().unwrap()).unwrap();
        let (id, creative) = (row[2].as_str().unwrap(), row[3] == true);
        assert_eq!(json!(stations::can_craft(&inv, station, id, creative)), row[4], "{row}");
        assert_eq!(json!(stations::craft(&mut inv, station, id, creative)), row[5], "{row}");
        assert_eq!(inv.pack(), row[6], "{id}");
    }
}

/// 25 000 случайных щелчков: после каждого инвентарь такой же
#[test]
fn clicks_match() {
    let want = json("items.json.gz");
    for (c, chain) in list(&want["chains"]).iter().enumerate() {
        let creative = chain["creative"] == true;
        let mut inv = Inventory::unpack(&chain["start"]);
        assert_eq!(inv.pack(), chain["start"]);
        for (k, step) in list(&chain["steps"]).iter().enumerate() {
            let a = &step[0];
            let what = format!("цепочка {c}, щелчок {k}: {a}");
            if a["op"] == "give" {
                let left = inv.add(Stack::of(a["id"].as_str().unwrap(), a["n"].as_u64().unwrap() as u32));
                assert_eq!(json!(left), step[1], "{what}");
            } else {
                let got = Action::parse(a).map(|a| inv.apply(a, creative)).unwrap_or_default();
                assert_eq!(u64::from(got.changed), step[1].as_u64().unwrap(), "{what}");
                let out: Vec<_> = got.out.iter().map(|s| json!([s.item.name(), s.n, s.d])).collect();
                let theirs: Vec<_> = step[2].as_array().into_iter().flatten().filter(|v| !v.is_number()).cloned().collect();
                assert_eq!(out, theirs, "{what}");
            }
            // Сумма снята с прежних имён
            let text = SWAPPED.iter().fold(inv.pack().to_string(), |t, (was, now)| t.replace(now, was));
            assert_eq!(u64::from(crc32(text.as_bytes())), step[3].as_u64().unwrap(), "{what}\n{text}");
            let id = Item::of(step[4].as_str().unwrap());
            assert_eq!(json!([inv.room(id), inv.count(id)]), json!([step[5], step[6]]), "{what}");
        }
        assert_eq!(inv.pack(), chain["end"]);
    }
    for row in list(&want["junk"]) {
        assert_eq!(pack_stack(clean_stack(&row[0])), row[1], "{}", row[0]);
    }
    for row in list(&want["unpack"]) {
        assert_eq!(Inventory::unpack(&row[0]).pack(), row[1], "{}", row[0]);
    }
}

#[test]
fn needs_match() {
    let want = json("items.json.gz");
    let mut r = Mulberry32::new(36);
    let (mut n, mut air, mut burn, mut fov) = (Needs::new(&SURVIVAL), Breath::new(&SURVIVAL.air), Burning::default(), 75.0);
    for (k, row) in list(&want["needs"]).iter().enumerate() {
        // Случай тот же: столько же чисел взято на выбор отрезка и действия
        let first = r.next();
        let dt = if first < 0.02 { [0.0, -1.0, 9.0][r.below(3) as usize] } else { r.next() * 0.4 };
        assert_eq!(dt, num(&row[0]), "отрезок {k}");
        let effort = Effort { sprint: r.next() < 0.5, desert: r.next() < 0.5 };
        r.next();
        let what = format!("отрезок {k}: {row}");
        let harm: Vec<_> =
            n.step(dt * 12.0, effort, &SURVIVAL).iter().map(|h| json!([h.cause.name(), h.amount, h.floor])).collect();
        assert_eq!(json!(harm), row[4], "{what}");
        let sick = match row[2].as_i64().unwrap() {
            0 => n.drink(true, &mut r, &SURVIVAL),
            1 => n.drink(false, &mut r, &SURVIVAL),
            2 => n.sip(Water::Fresh, &mut r, &SURVIVAL),
            3 => n.sip(Water::Salt, &mut r, &SURVIVAL),
            4 => n.sip(Water::Spring, &mut r, &SURVIVAL),
            _ => false,
        };
        assert_eq!(json!(u8::from(sick)), row[3], "{what}");
        for (mine, i) in [(n.thirst, 5), (n.poison, 6), (n.thirst_t, 7), (n.poison_t, 8)] {
            assert_eq!(mine, num(&row[i]), "{what}");
        }
        let icons: String =
            life::thirst_icons(n.thirst, &SURVIVAL).iter().map(|&n| ["empty", "half", "full"][n as usize]).collect();
        assert_eq!(json!(icons), row[9], "{what}");
        assert_eq!(life::regen_factor(n.thirst, k % 9 > 0, &SURVIVAL), num(&row[10]), "{what}");
        assert_eq!(json!(n.pack().to_string()), row[11], "{what}");
        for _ in 0..2 {
            r.next();
        }
        // Второе условие касания проверяется после первого, поэтому число берётся всегда
        r.next();
        r.next();
        r.next();
        let on = |i: usize| row[i] == 1;
        let hits = air.step(dt, on(12), &SURVIVAL.air);
        assert_eq!((air.air, air.damage_t), (num(&row[16]), num(&row[17])), "{what}");
        assert_eq!(json!([air.bubbles(&SURVIVAL.air), hits]), json!([row[18], row[19]]), "{what}");
        let mut fire = SURVIVAL.fire.clone();
        if on(15) {
            fire.burn_seconds = 0.0;
        }
        let b = burn.step(dt, on(13), on(14), &fire);
        assert_eq!((burn.remaining, burn.contact_time, burn.damage_time), (num(&row[20]), num(&row[21]), num(&row[22])));
        assert_eq!(json!([b.hits, u8::from(b.burning), u8::from(b.extinguished)]), json!([row[23], row[24], row[25]]));
        fov = smooth_fov(fov, sprint_fov(80.0, num(&row[26]), num(&row[27])), dt);
        assert!((fov - num(&row[28])).abs() < 1e-9, "{what}: {fov}");
    }
    for (i, v) in list(&want["damage"]).iter().enumerate() {
        assert_eq!(json!(life::fall_damage(i as f64 * 0.173)), *v, "падение {i}");
    }
    for (i, v) in list(&want["harm"]).iter().enumerate() {
        let i = i as i32;
        assert_eq!(json!(life::apply_harm(i % 7, i % 5, i % 3)), *v);
    }
    for (id, row) in list(&want["water"]).iter().enumerate() {
        let kind = |sea| {
            life::water_kind(id as Id, sea).map(|k| match k {
                Water::Spring => "spring",
                Water::Fresh => "fresh",
                Water::Salt => "salt",
            })
        };
        assert_eq!(json!([kind(true), kind(false), life::bottle_from(id as Id)]), *row, "блок {id}");
    }
    for row in list(&want["unpackNeeds"]) {
        let n = Needs::unpack(&row[0], &SURVIVAL);
        assert_eq!((n.thirst, n.poison), (num(&row[1]), num(&row[2])), "{row}");
    }
}

#[test]
fn use_button_matches() {
    let want = json("items.json.gz");
    let target = |v: &Value| {
        (!v.is_null()).then(|| {
            let i = |k: &str| v[k].as_i64().unwrap() as i32;
            Target { x: i("x"), y: i("y"), z: i("z"), block: i("block") as Id }
        })
    };
    // В прежней игре бутылка открыта сразу
    let mut rules = SURVIVAL.clone();
    rules.drink.open_time = 0.0;
    let (mut u, mut seq) = (UseControl::default(), 0);
    for (k, row) in list(&want["use"]).iter().enumerate() {
        let c = &row[2];
        let aim = Aim {
            held: item(&c["held"]),
            slot: c["slot"].as_u64().unwrap() as usize,
            target: target(&c["target"]),
            water: target(&c["water"]),
        };
        let mut on = Vec::new();
        match row[0].as_str().unwrap() {
            "press" => {
                u.press(&aim, false, &mut seq, &mut on);
            }
            "repeat" => {
                u.press(&aim, true, &mut seq, &mut on);
            }
            "hold" => u.hold(num(&row[1]), Some(&aim), &rules, &mut seq, &mut on),
            "release" => u.hold(num(&row[1]), None, &rules, &mut seq, &mut on),
            "ack" => u.ack(row[3].as_u64().unwrap() as u32),
            _ => u.reset(&mut on),
        }
        let mine: Vec<Value> = on
            .iter()
            .map(|e| match e {
                Effect::Send(v) => json!(["send", v]),
                Effect::Place => json!(["place"]),
                Effect::Hint(t) => json!(["hint", t]),
                Effect::Used(a) => json!(["used", a.name()]),
                Effect::Station(..) => json!(["station", "station"]),
                Effect::Equip => json!(["equip"]),
                Effect::Start(bottle) => json!(["start", if *bottle { "drink" } else { "sip" }]),
                Effect::Stop => json!(["stop"]),
                Effect::Gulp => json!(["gulp"]),
                Effect::Drank => json!(["drank"]),
                Effect::Sipped(t) => json!(["sip", t.x, t.y, t.z]),
            })
            .collect();
        assert_eq!(json!(mine), row[4], "шаг {k}: {row}");
        assert_eq!(json!(u8::from(u.drinking())), row[5], "шаг {k}");
    }
    let (mut hp, mut since, mut t, mut sync) = (20, 0.0, 0.0, HpSync::new(20));
    for (k, row) in list(&want["heal"]).iter().enumerate() {
        let (dt, hurt) = (num(&row[0]), row[1].as_i64().unwrap() as i32);
        since = if hurt != 0 { 0.0 } else { since + dt };
        hp = regen(&mut t, dt, (hp - hurt).max(0), 20, since, num(&row[2]), row[3] == 1, &SURVIVAL);
        assert_eq!(json!(hp), row[4], "лечение {k}");
        sync.set(hp, row[5] == 1);
        assert_eq!(json!(sync.tick(dt)), row[6], "лечение {k}");
    }
}

/// Алмазные инструменты: втрое прочнее каменных, быстрее железных. Руду, как и любую другую, берёт всякая кирка
#[test]
fn diamond_tools_are_the_best() {
    let tool = |name: &str| Item::of(name).info().tool.unwrap();
    for kind in ["pickaxe", "axe", "shovel", "hoe", "sword"] {
        let [stone, iron, gem] = ["stone", "iron", "diamond"].map(|m| format!("{m}_{kind}"));
        assert_eq!(tool(&gem).uses, tool(&stone).uses * 3, "{kind}");
        assert!(attack_damage(Some(Item::of(&gem))) > attack_damage(Some(Item::of(&iron))) || kind == "hoe", "{kind}");
        assert!(kind == "sword" || tool(&gem).speed > tool(&iron).speed, "{kind}");
    }
}

/// Железо берёт кирка от каменной, золото, алмазы и ночную руду — от железной; уголь, медь и камень — любая
#[test]
fn deep_ores_need_a_strong_pickaxe() {
    use dreamland_core::blocks::tables;
    let mut r = Mulberry32::new(1);
    let kinds = ["wood_pickaxe", "stone_pickaxe", "iron_pickaxe", "diamond_pickaxe"];
    for (ore, out, first) in [
        ("stone", "cobblestone", 0),
        ("coal_ore", "coal", 0),
        ("copper_ore", "copper_ore", 0),
        ("iron_ore", "iron_ore", 1),
        ("gold_ore", "gold_ore", 2),
        ("diamond_ore", "diamond", 2),
        ("abyss_ore", "abyss_ore", 2),
    ] {
        let id = tables().id(ore).unwrap();
        for (i, name) in kinds.iter().enumerate() {
            let (pick, good) = (Some(Item::of(name)), i >= first);
            assert_eq!(right_tool(id, pick), good, "{ore} · {name}");
            assert_eq!(break_time(id, pick) < break_time(id, None), good, "{ore} · {name}");
            let want = if good { vec![Stack::of(out, 1)] } else { vec![] };
            assert_eq!(drops(id, pick, &mut r), want, "{ore} · {name}");
        }
        assert!(drops(id, Some(Item::of("diamond_axe")), &mut r).is_empty(), "{ore}: не кирка");
    }
}

/// Саженец выпадает из листвы своей породы, редко, но палки и яблоки от этого реже не стали
/// Шкура медведя и шерсть — ковёр; снимается он рукой и целиком, сколько бы клеток ни занимал
#[test]
fn a_bear_hide_makes_a_rug() {
    let mut inv = Inventory::default();
    for (name, n) in [("bear_hide", 2), ("wool", 1)] {
        inv.add(Stack::of(name, n));
    }
    assert!(stations::craft(&mut inv, Station::Workbench, "bear_rug", false));
    assert!(!stations::can_craft(&inv, Station::Workbench, "bear_rug", false), "шерсть кончилась");
    let has = |name: &str| inv.slots.iter().flatten().filter(|s| s.item.name() == name).map(|s| s.n).sum::<u32>();
    assert_eq!((has("bear_rug"), has("bear_hide"), has("wool")), (1, 1, 0));
    let mut r = Mulberry32::new(1);
    for (id, _) in tables().home.iter().enumerate().filter(|(_, h)| h.as_ref().is_some_and(|h| h.rug)) {
        assert_eq!(drops(id as Id, None, &mut r), [Stack::of("bear_rug", 1)]);
        assert!(break_time(id as Id, None) < 0.5 && tables().solid[id] == 0);
    }
}

#[test]
fn leaves_drop_their_sapling() {
    use dreamland_core::blocks::tables;
    let mut r = Mulberry32::new(5);
    for (leaf, want) in [
        ("leaves", "oak_sapling"),
        ("birch_leaves", "birch_sapling"),
        ("spruce_leaves", "spruce_sapling"),
        ("snowy_leaves", "spruce_sapling"),
        ("acacia_leaves", "acacia_sapling"),
        ("willow_leaves", "willow_sapling"),
    ] {
        let id = tables().id(leaf).unwrap();
        let (mut mine, mut sticks) = (0, 0);
        for s in (0..10_000).flat_map(|_| drops(id, None, &mut r)) {
            mine += i32::from(s.item.name() == want);
            sticks += i32::from(s.item.name() == "stick");
            assert!(s.item.name() == want || !s.item.name().ends_with("_sapling"), "{leaf}");
        }
        assert!((400..600).contains(&mine) && (1080..1320).contains(&sticks), "{leaf}: {mine}, {sticks}");
        let own = tables().id(want).unwrap();
        assert_eq!(drops(own, None, &mut r)[0].item.name(), want);
    }
}

/// Бутылку открывают полсекунды, потом пьют столько же, сколько в прежней игре
#[test]
fn bottle_opens_before_drinking() {
    let aim = Aim { held: Some(Item::of("bottle_clean")), slot: 0, target: None, water: None };
    let (mut u, mut seq, mut t, mut gulps) = (UseControl::default(), 0, 0.0f64, Vec::new());
    loop {
        let mut on = Vec::new();
        u.hold(0.01, Some(&aim), &SURVIVAL, &mut seq, &mut on);
        if on.iter().any(|e| matches!(e, Effect::Drank)) {
            break;
        }
        t += 0.01;
        gulps.extend(on.iter().filter(|e| matches!(e, Effect::Gulp)).map(|_| t));
    }
    assert!((t - 1.7).abs() < 0.03, "{t}");
    assert!(gulps.len() == 3 && gulps[0] > 0.69, "{gulps:?}");
}

/// Блок снега: лопатой — восемь снежков, на верстаке из них — снова блок
#[test]
fn snow_block_goes_there_and_back() {
    let mut inv = Inventory::default();
    for s in drops(dreamland_core::blocks::SNOW, Some(Item::of("wood_shovel")), &mut Mulberry32::new(1)) {
        inv.add(s);
    }
    assert!(stations::craft(&mut inv, Station::Workbench, "snow_block", false));
    assert!(!stations::can_craft(&inv, Station::Workbench, "snow_block", false), "снежки потрачены");
    let left: Vec<_> = inv.slots.iter().flatten().copied().collect();
    assert_eq!(left, [Stack::of("snow", 1)]);
}

#[test]
fn snow_layers_need_a_shovel_for_snowballs() {
    use dreamland_core::blocks::{
        land::{FIRST_LAYER, LAYERS},
        tables,
    };
    let mut rng = Mulberry32::new(1);
    for n in 1..=LAYERS {
        let id = FIRST_LAYER + n - 1;
        assert_eq!(tables().models[id as usize][0].bounds[4], f64::from(n * 2));
        assert!(drops(id, None, &mut rng).is_empty());
        assert!(drops(id, Some(Item::of("stone_pickaxe")), &mut rng).is_empty());
        assert_eq!(drops(id, Some(Item::of("wood_shovel")), &mut rng), [Stack::of("snowball", 1)]);
    }
}
