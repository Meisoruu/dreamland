//! Позы сверяются с выгрузкой прежней игры: `golden/rigs.mjs`. Числа там — десятитысячные.

use std::io::Read;

use dreamland_core::blocks::shapes::Blocks;
use dreamland_core::blocks::{AIR, Id, STONE};
use dreamland_core::math::{Mulberry32, Point};
use dreamland_core::mobs::enemies::{Difficulty, Kind, State};
use dreamland_core::mobs::sheep::STATE_NAMES;
use dreamland_core::mobs::sheep::clips::Clip;
use dreamland_core::mobs::sheep::rig::PARTS;
use dreamland_core::protocol::from_server::{Enemies, Enemy};
use glam::{DAffine3, DVec3};
use serde_json::Value;
use sha2::{Digest, Sha256};

use super::foe::Moment;
use super::{bones, flock, foe, stock};
use crate::camera::Camera;
use crate::creatures::{BeastNews, Foes, Herd};
use crate::sight::Sight;

pub fn golden() -> Value {
    let raw = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../../golden/rigs.json.gz")).unwrap();
    let mut out = String::new();
    flate2::read::GzDecoder::new(&raw[..]).read_to_string(&mut out).unwrap();
    serde_json::from_str(&out).unwrap()
}

pub fn near(got: &[f64], want: &[f64], eps: f64, what: &str) {
    for (k, (g, w)) in got.iter().zip(want).enumerate() {
        assert!((g * 1e4 - w).abs() <= eps, "{what}, число {k}: {}, а было {w}", g * 1e4);
    }
}

/// Матрица построчно
pub fn matrix(m: &DAffine3, want: &[f64], eps: f64, what: &str) {
    let (a, t) = (m.matrix3, m.translation);
    let row = |k: usize| [a.x_axis[k], a.y_axis[k], a.z_axis[k], t[k]];
    near([row(0), row(1), row(2)].as_flattened(), want, eps, what);
}

/// Камень до высоты ноль, выше — воздух
struct Ground;
impl Blocks for Ground {
    fn get(&self, _: i32, y: i32, _: i32) -> Id {
        if y < 0 { STONE } else { AIR }
    }
}

fn numbers(v: &Value) -> Vec<f64> {
    v.as_array().unwrap().iter().map(|v| v.as_f64().unwrap_or_else(|| f64::from(u8::from(v.as_bool() == Some(true))))).collect()
}

fn hash(p: &dreamland_art::shelf::Picture) -> String {
    Sha256::digest(&p.pixels).iter().map(|b| format!("{b:02x}")).collect()
}

/// Перевод sRGB → линейный округляет байт, поэтому рисунки сверяются отпечатком, а модели — числами
#[test]
fn pictures_and_meshes_match() {
    let g = golden();
    assert_eq!(hash(&dreamland_art::mobs::fleece()), g["sheepSheets"][0].as_str().unwrap(), "шерсть");
    assert_eq!(hash(&dreamland_art::mobs::faces()), g["sheepSheets"][1].as_str().unwrap(), "лица");
    assert_eq!(hash(&dreamland_art::mobs::sprites()), g["sprites"].as_str().unwrap(), "частицы");
    let meshes = dreamland_art::mobs::sheep();
    let key = |name: &str| match name {
        "legFL" => "leg".to_owned(),
        "earL" => "ear".to_owned(),
        n => n.to_owned(),
    };
    for m in g["meshes"].as_array().unwrap() {
        let name = m["key"].as_str().unwrap();
        let i = PARTS.iter().position(|p| key(p.name) == name || p.name == name).unwrap_or_else(|| panic!("{name}"));
        let mine = meshes[i].as_ref().unwrap();
        let flat = |v: &Value| numbers(v).iter().map(|v| v * 1e4).collect::<Vec<_>>();
        let at: Vec<f64> = mine.vertices.iter().flat_map(|v| v.at).map(f64::from).collect();
        near(&at, &flat(&m["at"]), 1.0, name);
        let uv: Vec<f64> = mine.vertices.iter().flat_map(|v| [f64::from(v.uv[0]), 1.0 - f64::from(v.uv[1])]).collect();
        near(&uv, &flat(&m["uv"]), 1.0, name);
        let color: Vec<f64> = mine.vertices.iter().flat_map(|v| v.color).map(f64::from).collect();
        near(&color, &flat(&m["color"]), 1.0, name);
        assert_eq!(at.len(), m["at"].as_array().unwrap().len(), "{name}");
    }
}

#[test]
fn foes_move_the_same_way() {
    let g = golden();
    near(&bones::SNAPS, &numbers(&g["snaps"]).iter().map(|v| v * 1e4).collect::<Vec<_>>(), 0.01, "стук костей");
    for f in g["foes"].as_array().unwrap() {
        let (kind, id) = (Kind::find(f["kind"].as_str().unwrap()).unwrap(), f["id"].as_i64().unwrap());
        let armed = f["armed"].as_bool().unwrap();
        let c = kind.species(armed);
        let bony = kind == Kind::Skeleton;
        let (mut rig, mut skeleton) = (foe::Rig::new(if bony { Kind::Dusk } else { kind }, id), bones::Rig::new(id, armed));
        let parts = f["parts"].as_array().unwrap();
        assert_eq!(parts.len(), if bony { skeleton.parts.len() } else { rig.parts.len() }, "{kind:?}: сколько коробок");
        for (n, p) in parts.iter().enumerate() {
            let want = numbers(p);
            let (color, glow, tile) = if bony {
                let p = skeleton.parts[n];
                ([p.light; 3], p.glow, f64::from(p.tile))
            } else {
                (rig.parts[n].color, rig.parts[n].glow, -1.0)
            };
            near(&color, &want, 1.0, &format!("{kind:?}, цвет коробки {n}"));
            assert_eq!((f64::from(u8::from(glow)), tile), (want[3], want[4]), "{kind:?}, коробка {n}");
        }
        for (n, s) in f["steps"].as_array().unwrap().iter().enumerate() {
            let v = |k: usize| s[k].as_f64().unwrap();
            let m = Moment {
                id,
                at: DVec3::new(v(2), v(3), v(4)),
                yaw: v(5),
                state: State::find(s[8].as_str().unwrap()).unwrap(),
                age: v(9),
                flash: v(7),
                fade: v(10),
                hunts: v(11) != 0.0,
                dt: v(0),
                t: v(1),
                speed: v(12),
                phase: v(6),
            };
            let (places, blade) = if bony { skeleton.pose(&m, c) } else { (rig.pose(&m, c), None) };
            if m.state == State::Death && !bony {
                continue; // прежний и после смерти дышал и вертел головой — dead_foes_lie_still
            }
            let Some(want) = s.get(13) else { continue };
            let what = format!("{kind:?} №{id}, шаг {n}, {:?}", m.state);
            for (k, (p, w)) in places.iter().zip(numbers(want).as_chunks::<12>().0).enumerate() {
                matrix(p, w, 3.0, &format!("{what}, коробка {k}"));
            }
            if bony {
                assert!((skeleton.glow - v(14)).abs() < 1e-6, "{what}: глаза");
            }
            if let Some(blade) = blade {
                matrix(&blade, &numbers(&s[15]), 3.0, &format!("{what}, меч"));
            }
        }
    }
}

#[test]
fn cows_and_hens_move_the_same_way() {
    let g = golden();
    let mut herd = Herd::default();
    let mut random = Mulberry32::new(1);
    for (n, s) in g["stock"].as_array().unwrap().iter().enumerate() {
        let f = |k: usize| s[k].as_f64().unwrap_or_else(|| f64::from(u8::from(s[k].as_bool() == Some(true))));
        let (id, t) = (f(0) as i32, f(1));
        if !herd.list.contains_key(&id) {
            herd.upsert(&[[f64::from(id), 0.0, 0.0, 90.0, 0.0, 5.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]], &mut random);
        }
        let b = herd.list.get_mut(&id).unwrap();
        (b.kind, b.young, b.coat) = (f(4) as u8, f(5) as i32, f(6) as i32);
        (b.head_pitch, b.head_yaw, b.flash) = (f(7), f(8), f(9));
        (b.died, b.falling, b.asleep) = ((f(10) != 0.0).then_some(0.0), f(11) != 0.0, f(12) != 0.0);
        b.state = STATE_NAMES.iter().position(|v| *v == s[13].as_str().unwrap()).unwrap();
        b.clip = Clip::ALL.iter().copied().find(|c| c.name() == s[14].as_str().unwrap()).unwrap();
        (b.clip_start, b.yaw, b.at) = (f(15), f(16), Point::new(f(17), f(18), f(19)));
        b.set_running(f(20) != 0.0);
        let mut got = Vec::new();
        stock::draw(b, id, t, f(3), f(2), &mut |place, color| got.push((place, color)));
        if b.died.is_some() {
            continue; // прежние и после смерти перебирали ногами — dead_beasts_lie_still
        }
        assert_eq!(got.len(), f(21) as usize, "шаг {n}: сколько коробок");
        let Some(list) = s[22].as_array() else { continue };
        for (k, ((place, color), w)) in got.iter().zip(numbers(&list.clone().into()).as_chunks::<15>().0).enumerate() {
            matrix(place, w, 3.0, &format!("шаг {n}, коробка {k}"));
            let light = [0.9, 0.8, 0.7];
            near(&std::array::from_fn::<f64, 3, _>(|i| color[i] * light[i]), &w[12..], 1.5, &format!("шаг {n}, цвет {k}"));
        }
    }
}

/// От сообщений сервера до места каждой части: клипы, переходы, взгляд, пружины ушей и хвоста
#[test]
fn sheep_move_the_same_way() {
    let g = golden();
    let mut herd = Herd::default();
    let mut random = Mulberry32::new(1);
    let mut camera = Camera::default();
    (camera.at, camera.pitch) = (Point::new(0.0, 4.0, 9.0), -(3.0f64 / 9.0).atan());
    let sight = Sight::new(&camera, 75.0, 16.0 / 9.0);
    let keys: Vec<&str> = g["meshes"].as_array().unwrap().iter().map(|m| m["key"].as_str().unwrap()).collect();
    let slot = |part: usize| {
        let name = PARTS[part].name;
        let key = if name.starts_with("leg") {
            "leg"
        } else if name.starts_with("ear") {
            "ear"
        } else {
            name
        };
        keys.iter().position(|k| *k == key).unwrap()
    };
    for (n, s) in g["sheep"].as_array().unwrap().iter().enumerate() {
        let f = |k: usize| s[k].as_f64().unwrap();
        if let Some(list) = s[2].as_array() {
            let list: Vec<[f64; 15]> = list.iter().map(|p| numbers(p).try_into().unwrap()).collect();
            herd.upsert(&list, &mut random);
        }
        if let Some(b) = herd.list.get_mut(&(f(3) as i32)) {
            b.flash = 0.35;
        }
        if f(4) > 0.0 {
            herd.remove(f(4) as i32, Some(herd.clock));
        }
        let look = |id: i32| (id == 1).then_some(Point::new(1.0, 0.5, 5.0));
        herd.update(f(0), f(1), &Ground, &sight, look, &mut random);
        let Some(want) = s.get(5).and_then(Value::as_array) else { continue };
        // Прежняя погибшая скользила дальше — её не сверяем (dead_beasts_lie_still)
        let mut got: Vec<Vec<Option<(DAffine3, [f64; 3])>>> = vec![Vec::new(); keys.len()];
        for (&id, b) in herd.list.iter().filter(|(_, b)| b.seen) {
            let light = if b.flash > 0.0 { [1.0, 0.45, 0.45] } else { [1.0; 3] };
            let tint = dreamland_core::mobs::sheep::rig::wool_tint(if b.coat != 0 { b.coat } else { id });
            flock::draw(b, light, tint, |part, place, color| got[slot(part)].push(b.died.is_none().then_some((place, color))));
        }
        for (k, (mine, want)) in got.iter().zip(want).enumerate() {
            let want = want.as_array().unwrap();
            assert_eq!(mine.len(), want.len(), "кадр {n}, {}", keys[k]);
            for (mine, w) in mine.iter().zip(want) {
                let Some((place, color)) = mine else { continue };
                let w = numbers(w);
                matrix(place, &w, 12.0, &format!("кадр {n}, {}", keys[k]));
                near(color, &w[12..], 2.0, &format!("кадр {n}, цвет {}", keys[k]));
            }
        }
    }
}

fn looking() -> Sight {
    let mut camera = Camera::default();
    (camera.at, camera.pitch) = (Point::new(0.0, 4.0, 9.0), -(3.0f64 / 9.0).atan());
    Sight::new(&camera, 75.0, 16.0 / 9.0)
}

/// Просьба автора: погибшее животное не скользит, не идёт и не блеет, а поза после падения больше не меняется
#[test]
fn dead_beasts_lie_still() {
    let sight = looking();
    for kind in 0..3 {
        let (mut herd, mut random) = (Herd::default(), Mulberry32::new(1));
        let (dt, walk) = (1.0 / 60.0, Clip::PanicRun as usize as f64);
        // Бежит вправо 4 блока в секунду
        herd.upsert(
            &[[7.0, 0.0, walk, 0.0, -3.0, 0.0, 2.0, 0.0, 40.0, 2.0, 0.0, 4.0, 0.0, f64::from(kind << 2), 1.0]],
            &mut random,
        );
        let look = |_| Some(Point::new(0.0, 0.0, 9.0));
        let mut clock = 0.0;
        let mut run = |herd: &mut Herd, seconds: f64| {
            let (mut far, mut sounds, from) = (0.0_f64, 0, herd.list[&7].at);
            let mut shapes = Vec::new();
            for _ in 0..(seconds / dt) as u32 {
                clock += dt;
                let news = herd.update(dt, clock, &Ground, &sight, look, &mut random);
                sounds += news.iter().filter(|n| matches!(n, BeastNews::Sound { name, .. } if name == "bleat")).count();
                let b = &herd.list[&7];
                far = far.max(b.at.distance(from));
                shapes.push((b.at, b.yaw, b.head_yaw, b.head_pitch, b.boxes.clone()));
            }
            (far, sounds, shapes)
        };
        let (ran, ..) = run(&mut herd, 1.0);
        assert!(ran > 3.0, "вид {kind}: не бежала, {ran}");
        herd.list.get_mut(&7).unwrap().voice = 0.5;
        herd.remove(7, Some(herd.clock));
        let (moved, voice, shapes) = run(&mut herd, 3.0);
        assert!(moved < 1e-9, "вид {kind}: после смерти сдвинулась на {moved}");
        assert_eq!(voice, 0, "вид {kind}: погибшая подала голос");
        assert!(shapes[40..].iter().all(|s| *s == shapes[40]), "вид {kind}: погибшая шевелится");
        if kind > 0 {
            let corner = |k: i32| DVec3::from_array([0, 1, 2].map(|a| f64::from(k >> a & 1) - 0.5));
            let heights = shapes[40].4.iter().flat_map(|(place, _)| (0..8).map(|k| place.transform_point3(corner(k)).y));
            let low = heights.fold(f64::MAX, f64::min);
            assert!((-0.12..0.03).contains(&low), "вид {kind}: лежит не на земле, а на высоте {low}");
        }
    }
}

/// То же у врагов: показ отстаёт от сервера, а последние снимки приходят уже после смерти
#[test]
fn dead_foes_lie_still() {
    let sight = looking();
    for kind in [Kind::Dusk, Kind::Rustle, Kind::Crag, Kind::Skeleton] {
        let (mut foes, mut random) = (Foes::default(), Mulberry32::new(1));
        let (dt, mut fell, mut poses) = (1.0 / 60.0, None, Vec::new());
        let mut at = Point::new(-4.0, 0.0, 2.0);
        for k in 0..210 {
            let dead = k >= 120;
            if k % 3 == 0 {
                if !dead {
                    at.x += 4.4 * 0.05;
                } else if k < 150 {
                    at.x -= 0.2; // прежний сервер ещё двигает тело: удар его отбросил
                }
                let e = Enemy {
                    id: 1,
                    kind,
                    armed: false,
                    at,
                    yaw: if dead { 0.0 } else { 1.57 },
                    state: if dead { State::Death } else { State::Chase },
                    age: f64::from(if dead { k - 120 } else { k }) * dt,
                    hp: i64::from(!dead) * 9,
                    target: i64::from(!dead),
                    fire: false,
                    serial: i64::from(dead),
                    fade: 0.0,
                    route: None,
                };
                let m = Enemies {
                    list: vec![e],
                    t: Some(f64::from(k) * dt),
                    ms: 0.0,
                    count: 1,
                    aggressive: true,
                    difficulty: Difficulty::Normal,
                };
                foes.receive(&m, &mut random);
            }
            let before = foes.list[&1].at;
            foes.update(dt, &Ground, &sight, &mut random);
            let f = &foes.list[&1];
            if k == 119 {
                assert!(f.at.x > 3.0, "{kind:?}: не добежал, {}", f.at.x);
            }
            if dead {
                let (from, yaw) = *fell.get_or_insert((before, f.yaw));
                assert!(f.at.distance(from) < 1e-9 && f.yaw == yaw, "{kind:?}: кадр {k}, после смерти сдвинулся");
                poses.push(f.body.places.clone());
            }
        }
        if kind != Kind::Skeleton {
            // Упал за 0,66 с; ноги и руки к этому времени успокоились
            let (a, b) = (&poses[75], &poses[89]);
            let most = a.iter().zip(b).map(|(a, b)| a.translation.distance(b.translation)).fold(0.0, f64::max);
            assert!(most < 2e-3, "{kind:?}: погибший шевелится, {most}");
        }
    }
}
