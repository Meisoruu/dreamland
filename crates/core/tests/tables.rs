//! Таблицы Rust против выгрузки из игры на JavaScript (golden/tables.json)

use dreamland_core::blocks::{self, Kind, TILE_NAMES, tables};
use serde_json::Value;

fn golden() -> Value {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../golden/tables.json");
    serde_json::from_slice(&std::fs::read(path).expect("нет golden/tables.json")).unwrap()
}
fn nums(v: &Value) -> Vec<f64> {
    v.as_array().unwrap().iter().map(|n| n.as_f64().unwrap()).collect()
}
/// Кристаллы из игры убраны, их номера пусты
fn freed(id: usize) -> bool {
    blocks::is_free(id as u16)
}
fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64() != Some(0.0),
        Value::String(s) => !s.is_empty(),
        _ => true,
    }
}

#[test]
fn tiles_and_blocks_have_the_same_numbers() {
    let g = golden();
    let names: Vec<&str> = g["tileNames"].as_array().unwrap().iter().map(|n| n.as_str().unwrap()).collect();
    // Прежние номера те же; новое, чего в прежней игре нет, — только в конце
    for (js, rs) in names.iter().zip(TILE_NAMES) {
        assert!(*js == rs || (matches!(*js, "crystal" | "amethyst") && rs.starts_with("free_")), "{rs}, а была {js}");
    }
    assert_eq!(
        TILE_NAMES[names.len()..],
        [
            "diamond_ore",
            "bloom_oak_sapling",
            "bloom_birch_sapling",
            "bloom_spruce_sapling",
            "bloom_acacia_sapling",
            "bloom_willow_sapling",
            "bear_rug_head",
            "bear_rug_head_1",
            "bear_rug_head_2",
            "bear_rug_head_3",
            "bear_rug_tail",
            "bear_rug_tail_1",
            "bear_rug_tail_2",
            "bear_rug_tail_3",
            "bear_rug_fur",
            "bear_rug_dark",
        ]
    );
    let t = tables();
    let list = g["blocks"].as_array().unwrap();
    let ours: Vec<_> = t.blocks[list.len()..].iter().map(|b| b.name.as_str()).collect();
    let logs = ["log", "birch_log", "spruce_log", "acacia_log"].map(|l| [format!("{l}_x"), format!("{l}_z")]);
    assert_eq!(ours[0], "diamond_ore");
    assert_eq!(ours[1..9], *logs.as_flattened());
    assert_eq!(ours[9..14], ["oak_sapling", "birch_sapling", "spruce_sapling", "acacia_sapling", "willow_sapling"]);
    let rug = (0..4).flat_map(|d| (0..4).map(move |s| if s + d == 0 { "bear_rug".into() } else { format!("bear_rug_{s}_{d}") }));
    assert_eq!(ours[14..30], rug.collect::<Vec<String>>());
    assert_eq!(ours[30..], ["snow_layer_1", "snow_layer_2", "snow_layer_3", "snow_layer_4"]);
    for (js, rs) in list.iter().zip(&t.blocks) {
        let kind = match rs.kind {
            Kind::Air => "air",
            Kind::Solid => "solid",
            Kind::Cutout => "cutout",
            Kind::Water => "water",
        };
        assert_eq!(js["id"], rs.id);
        if freed(rs.id.into()) {
            assert!(matches!(js["name"].as_str(), Some("crystal" | "amethyst")));
            assert!(rs.kind == Kind::Air && !blocks::placeable(rs.id) && t.models[usize::from(rs.id)].is_empty());
            continue;
        }
        assert_eq!(js["name"], rs.name.as_str(), "блок {}", rs.id);
        assert_eq!(js["title"], rs.title.as_str(), "блок {}", rs.name);
        // Лёд был непрозрачным
        assert_eq!(js["kind"], if rs.id == blocks::ICE { "solid" } else { kind }, "блок {}", rs.name);
        assert_eq!(nums(&js["tiles"]), rs.tiles.map(f64::from), "плитки {}", rs.name);
    }
}

#[test]
fn property_tables_match() {
    let (g, t) = (golden(), tables());
    let same = |key: &str, mut ours: Vec<f64>| {
        let js = nums(&g[key]);
        // Последними стоят алмазная руда и лежачие брёвна: в прежней игре их нет
        let new = usize::from(blocks::DIAMOND_ORE);
        if js.len() == new {
            ours.truncate(new);
        }
        let row = js.len() / 512; // чисел на один блок в таблицах на все номера
        for (i, (a, b)) in js.iter().zip(&ours).enumerate() {
            let clear = row == 1 && i == usize::from(blocks::ICE) && ["opaque", "cullSame"].contains(&key);
            assert!(a == b || clear || (row > 0 && (i / row >= new || freed(i / row))), "{key}[{i}]: {b}, а было {a}");
        }
        assert_eq!(js.len(), ours.len(), "{key}");
    };
    let bytes = |a: &[u8]| a.iter().map(|&v| f64::from(v)).collect::<Vec<_>>();
    same("opaque", bytes(&t.opaque));
    same("solid", bytes(&t.solid));
    same("cullSame", bytes(&t.cull_same));
    same("liquid", bytes(&t.liquid));
    same("emit", bytes(&t.emit));
    same("logKind", bytes(&t.log_kind));
    same("leafKind", bytes(&t.leaf_kind));
    same("sandKind", bytes(&t.sand_kind));
    same("soilKind", bytes(&t.soil_kind));
    same("low", t.low.iter().map(|&v| f64::from(v)).collect());
    same("tuft", t.tuft.iter().map(|&v| f64::from(v)).collect());
    same("tileOf", t.tile_of.iter().flatten().map(|&v| f64::from(v)).collect());
    same("lavaHeight", (0..t.blocks.len()).map(|i| blocks::lava_height(i as u16, 0)).collect());
    for (i, v) in g["liquidHeight"].as_array().unwrap().iter().enumerate() {
        let id = i as u16;
        assert_eq!(nums(v), [blocks::liquid_height(id, 0), blocks::liquid_height(id, blocks::WATER)], "высота воды {id}");
        if !freed(i) {
            assert_eq!(nums(&g["emitColor"][i]), blocks::emit_color(id), "оттенок {id}");
        }
    }
    for (key, ours) in [("lavaIds", blocks::LAVA_IDS.to_vec()), ("roots", blocks::roots::ROOTS.to_vec())] {
        same(key, ours.iter().map(|&v| f64::from(v)).collect());
    }
    let falls: Vec<f64> = (0..t.blocks.len() as u16).filter(|&i| blocks::falls(i)).map(f64::from).collect();
    same("falls", falls);
}

#[test]
fn models_match() {
    let (g, t) = (golden(), tables());
    let list = g["models"].as_array().unwrap();
    // Саженцев в прежней игре нет
    for (i, ours) in t.models.iter().enumerate().take(usize::from(blocks::OAK_SAPLING)).filter(|m| !freed(m.0)) {
        let name = &t.blocks[i].name;
        let js = list.get(i).filter(|v| !v.is_null());
        assert_eq!(js.is_some(), !ours.is_empty(), "модель {name}");
        let Some(js) = js else { continue };
        let js = js.as_array().unwrap();
        assert_eq!(js.len(), ours.len(), "деталей у {name}");
        for (k, (a, b)) in js.iter().zip(ours).enumerate() {
            assert_eq!(nums(&a["box"]), b.bounds, "{name}, деталь {k}: коробка");
            assert_eq!(nums(&a["tiles"]), b.tiles.map(f64::from), "{name}, деталь {k}: плитки");
            assert_eq!(a["motion"].as_f64().unwrap_or(0.0), f64::from(b.motion), "{name}, деталь {k}: движение");
            assert_eq!(truthy(&a["farmUV"]), b.farm_uv, "{name}, деталь {k}: farmUV");
            let uv = a["blockUV"].as_array().map(|_| nums(&a["blockUV"]));
            assert_eq!(uv, b.block_uv.map(|v| v.to_vec()), "{name}, деталь {k}: blockUV");
        }
    }
}

#[test]
fn home_and_farm_states_match() {
    let (g, t) = (golden(), tables());
    for (i, ours) in t.home.iter().enumerate().take(usize::from(blocks::OAK_SAPLING)) {
        let js = g["home"].get(i).unwrap_or(&Value::Null);
        assert_eq!(js.is_null(), ours.is_none(), "дом {i}");
        let Some(h) = ours else { continue };
        assert_eq!(js["item"], h.item);
        assert_eq!((js["d"].as_u64(), js["state"].as_u64()), (Some(h.d.into()), Some(h.state.into())), "{}", h.item);
        for (key, ours) in [
            ("upper", h.upper),
            ("right", h.right),
            ("open", h.open),
            ("head", h.head),
            ("barrier", h.barrier),
            ("up", h.up),
            ("slab", h.slab),
            ("stairs", h.stairs),
            ("torch", h.torch),
            ("wall", h.wall),
        ] {
            assert_eq!(truthy(&js[key]), ours, "{} {}: {key}", h.item, h.state);
        }
        assert_eq!(js["wet"].as_u64().unwrap_or(0), u64::from(h.wet));
        assert_eq!(blocks::home::variant(h.item, h.d, h.state), Some(i as u16));
    }
    for (i, ours) in t.farm.iter().enumerate().take(usize::from(blocks::OAK_SAPLING)) {
        let js = g["farm"].get(i).unwrap_or(&Value::Null);
        assert_eq!(js.is_null(), ours.is_none(), "ферма {i}");
        let Some(f) = ours else { continue };
        assert_eq!(js["item"], f.item);
        assert_eq!(js["state"].as_u64(), Some(f.state.into()), "{}", f.item);
        for (key, ours) in
            [("soil", f.soil), ("wet", f.wet), ("ripe", f.ripe), ("plant", f.plant), ("flower", f.flower), ("top", f.top)]
        {
            assert_eq!(truthy(&js[key]), ours, "{} {}: {key}", f.item, f.state);
        }
        for (key, ours) in [("crop", f.crop), ("seed", f.seed), ("potted", f.potted), ("on", f.on)] {
            assert_eq!(js[key].as_str(), ours, "{} {}: {key}", f.item, f.state);
        }
    }
    for (name, list) in g["ids"].as_object().unwrap() {
        assert_eq!(nums(list), t.ids[name.as_str()].iter().map(|&v| f64::from(v)).collect::<Vec<_>>(), "номера {name}");
    }
    assert_eq!(g["ids"].as_object().unwrap().len(), t.ids.len());
}
