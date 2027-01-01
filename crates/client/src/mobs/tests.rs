//! Позы сверяются с выгрузкой прежней игры: `golden/rigs.mjs`, новые модели — `golden/foes.mjs`. Числа там — десятитысячные.

use std::io::Read;

use dreamland_core::blocks::shapes::Blocks;
use dreamland_core::blocks::{AIR, Id, STONE};
use dreamland_core::math::{Mulberry32, Point};
use dreamland_core::mobs::cow::{COW, CowAnimation, Expression, skinned};
use dreamland_core::mobs::enemies::{Blow, Difficulty, Kind, State};
use dreamland_core::mobs::sheep::STATE_NAMES;
use dreamland_core::mobs::sheep::clips::Clip;
use dreamland_core::mobs::sheep::rig::PARTS;
use dreamland_core::protocol::from_server::{Enemies, Enemy};
use glam::{DAffine3, DVec3};
use serde_json::Value;
use sha2::{Digest, Sha256};

use super::foe::Moment;
use super::{bear, bones, cow, crag, flock, foe, stock};
use crate::camera::Camera;
use crate::creatures::{BeastNews, Foes, Herd};
use crate::sight::Sight;

pub fn golden() -> Value {
    unpack("rigs.json.gz")
}

fn unpack(file: &str) -> Value {
    let raw = std::fs::read(format!("{}/../../golden/{file}", env!("CARGO_MANIFEST_DIR"))).unwrap();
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
    let (old, g) = (golden(), unpack("foes.json.gz"));
    for blow in Blow::ALL.into_iter().filter(|b| b.kind() == Kind::Crag) {
        let (r, v) = (blow.rules(), &g["blows"][blow.key()]);
        let mine = [r.wind, r.contact, r.attack, r.recover, r.range, r.damage, r.push, r.arc];
        let names = ["wind", "contact", "attack", "recover", "range", "damage", "push", "arc"];
        assert_eq!(mine.map(Some), names.map(|n| v[n].as_f64()), "{blow:?}");
    }
    let rush = ["speed", "min", "max", "cooldown"].map(|n| g["blows"]["rush"][n].as_f64());
    assert_eq!([Blow::RUSH_SPEED, Blow::RUSH_FROM, Blow::RUSH_TO, Blow::RUSH_EVERY].map(Some), rush);
    near(&bones::SNAPS, &numbers(&g["snaps"]).iter().map(|v| v * 1e4).collect::<Vec<_>>(), 0.01, "стук костей");
    // Шорох прежний, у остальных новые модели
    let rustle = old["foes"].as_array().unwrap().iter().filter(|f| f["kind"] == "rustle").map(|f| (f, 13));
    let fresh = g["foes"].as_array().unwrap().iter().map(|f| (f, 14));
    let mut blows = Vec::new();
    for (f, tail) in rustle.chain(fresh) {
        let (kind, id) = (Kind::find(f["kind"].as_str().unwrap()).unwrap(), f["id"].as_i64().unwrap());
        let armed = f["armed"].as_bool().unwrap();
        let c = kind.species(armed);
        let (bony, rocky) = (kind == Kind::Skeleton, kind == Kind::Crag);
        let (mut rig, mut skeleton) =
            (foe::Rig::new(if rocky || bony { Kind::Dusk } else { kind }, id), bones::Rig::new(id, armed));
        let mut stone = crag::Rig::new(id);
        let bricks = if rocky { stone.parts.clone() } else { skeleton.parts.clone() };
        let parts = f["parts"].as_array().unwrap();
        assert_eq!(parts.len(), if bony || rocky { bricks.len() } else { rig.parts.len() }, "{kind:?}: сколько коробок");
        for (n, p) in parts.iter().enumerate() {
            let want = numbers(p);
            let (color, glow, tile) = if bony || rocky {
                let p = bricks[n];
                ([p.light; 3], p.glow, f64::from(p.tile))
            } else {
                (rig.parts[n].color, rig.parts[n].glow, rig.parts[n].tile.map_or(-1.0, f64::from))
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
                blow: s[13].as_str().and_then(Blow::find),
                age: v(9),
                flash: v(7),
                fade: v(10),
                hunts: v(11) != 0.0,
                dt: v(0),
                t: v(1),
                speed: v(12),
                phase: v(6),
            };
            let (places, blade) = match kind {
                Kind::Skeleton => skeleton.pose(&m, c),
                Kind::Crag => (stone.pose(&m, c), None),
                _ => (rig.pose(&m, c), None),
            };
            if m.state == State::Death && !bony && !rocky {
                continue; // прежний и после смерти дышал и вертел головой — dead_foes_lie_still
            }
            let Some(want) = s.get(tail) else { continue };
            let what = format!("{kind:?} №{id}, шаг {n}, {:?} {:?}", m.state, m.blow);
            blows.extend(m.blow.filter(|_| m.state == State::Attack));
            for (k, (p, w)) in places.iter().zip(numbers(want).as_chunks::<12>().0).enumerate() {
                matrix(p, w, 3.0, &format!("{what}, коробка {k}"));
            }
            if bony || rocky {
                let glow = if rocky { stone.glow } else { skeleton.glow };
                assert!((glow - v(tail + 1)).abs() < 1e-6, "{what}: свет");
            }
            if let Some(blade) = blade {
                matrix(&blade, &numbers(&s[tail + 2]), 3.0, &format!("{what}, меч"));
            }
        }
    }
    for blow in Blow::ALL.into_iter().filter(|b| b.kind() == Kind::Crag) {
        assert!(blows.contains(&blow), "не снят приём {blow:?}");
    }
}

/// Медведь прежней игры: те же времена ударов и те же места всех коробок, с переходами между движениями
#[test]
fn bears_move_the_same_way() {
    let g = unpack("foes-bear.json.gz");
    for blow in [Blow::Swipe, Blow::Bite] {
        let (r, v) = (blow.rules(), &g["blows"][blow.key()]);
        let mine = [r.wind, r.contact, r.attack, r.recover, r.range, r.damage];
        assert_eq!(
            mine.map(Some),
            ["wind", "contact", "attack", "recover", "range", "damage"].map(|n| v[n].as_f64()),
            "{blow:?}"
        );
    }
    let c = Kind::Bear.species(false);
    let (mut seen, mut compared) = (Vec::new(), 0);
    for f in g["foes"].as_array().unwrap() {
        let id = f["id"].as_i64().unwrap();
        let mut rig = bear::Rig::new(id);
        let parts = f["parts"].as_array().unwrap();
        assert_eq!(parts.len(), rig.parts.len(), "сколько коробок");
        for (p, want) in rig.parts.iter().zip(parts) {
            let want = numbers(want);
            near(&[p.light; 3], &want, 1.0, "цвет коробки");
            assert_eq!((f64::from(u8::from(p.glow)), f64::from(p.tile)), (want[3], want[4]));
        }
        for (n, s) in f["steps"].as_array().unwrap().iter().enumerate() {
            let v = |k: usize| s[k].as_f64().unwrap();
            let m = Moment {
                id,
                at: DVec3::new(v(2), v(3), v(4)),
                yaw: v(5),
                state: State::find(s[8].as_str().unwrap()).unwrap(),
                blow: s[13].as_str().and_then(Blow::find),
                age: v(9),
                flash: v(7),
                fade: v(10),
                hunts: v(11) != 0.0,
                dt: v(0),
                t: v(1),
                speed: v(12),
                phase: v(6),
            };
            let places = rig.pose(&m, c);
            let Some(want) = s.get(14) else { continue };
            seen.push((m.state, m.blow));
            compared += 1;
            for (k, (p, w)) in places.iter().zip(numbers(want).as_chunks::<12>().0).enumerate() {
                matrix(p, w, 3.0, &format!("медведь №{id}, шаг {n}, {:?} {:?}, коробка {k}", m.state, m.blow));
            }
        }
    }
    assert!(compared > 60);
    for blow in [Blow::Swipe, Blow::Bite] {
        assert!(seen.contains(&(State::Attack, Some(blow))), "не снят удар {blow:?}");
    }
}

/// Корова в выгрузке — прежняя, из коробок. Теперь она из Blender, и сверяет её `dreamland-check`; здесь — куры
#[test]
fn hens_move_the_same_way() {
    let g = golden();
    let mut herd = Herd::default();
    let mut random = Mulberry32::new(1);
    let hens = |s: &&Value| s[4].as_f64() == Some(2.0);
    assert!(g["stock"].as_array().unwrap().iter().filter(hens).count() > 100);
    for (n, s) in g["stock"].as_array().unwrap().iter().enumerate().filter(|(_, s)| hens(s)) {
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
                let bones = b.cow.as_ref().map(|c| c.bones);
                shapes.push((b.at, b.yaw, b.head_yaw, b.head_pitch, b.boxes.clone(), bones));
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
        // Коробки падают за полсекунды, а клип коровы «Death» длится дольше — после него и она неподвижна
        let fell = if kind == 1 { (CowAnimation::Death.duration() / dt).ceil() as usize + 1 } else { 40 };
        assert!(shapes[fell..].iter().all(|s| *s == shapes[fell]), "вид {kind}: погибшая шевелится");
        if kind == 1 {
            let cow = herd.list[&7].cow.as_ref().unwrap();
            assert_eq!(cow.anim(), CowAnimation::Death);
            let place = cow::place(DVec3::ZERO, 0.0, 1.0).as_affine3a();
            let vertices = COW.parts.iter().flat_map(|p| &p.vertices);
            let low = vertices.map(|v| place.transform_point3(skinned(v, &cow.skin).0).y).fold(f32::MAX, f32::min);
            assert!((-0.02..0.03).contains(&low), "корова лежит не на земле, а на высоте {low}");
        }
        if kind == 2 {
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
    for kind in Kind::ALL {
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
                    blow: None,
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
            // Упал за 0,66 с; ноги и руки к этому времени успокоились. Медведь валится на бок дольше — 1,42 с
            let (a, b) = (&poses[if kind == Kind::Bear { 86 } else { 75 }], &poses[89]);
            let most = a.iter().zip(b).map(|(a, b)| a.translation.distance(b.translation)).fold(0.0, f64::max);
            assert!(most < 2e-3, "{kind:?}: погибший шевелится, {most}");
        }
    }
}

/// Корова, какой её прислал сервер: клип и его начало — в признаках
fn cow_news(id: i32, anim: CowAnimation, start: f64) -> [f64; 15] {
    let flags = 1 << 2 | (anim as i32 + 1) << 16;
    [f64::from(id), 0.0, 0.0, start, 0.0, 0.0, 2.0, 0.0, 0.0, 2.0, start, 0.0, 0.0, f64::from(flags), 0.0]
}

/// У всех игроков одна и та же корова в одной и той же позе, сколько бы кадров в секунду ни было и когда бы ни вошли
#[test]
fn every_player_sees_the_same_cow() {
    let sight = looking();
    let play = |fps: f64, from: f64| {
        let (mut herd, mut random) = (Herd::default(), Mulberry32::new(fps as u32));
        let story = [(CowAnimation::Idle, 10.0), (CowAnimation::EatStart, 12.0), (CowAnimation::EatLoop, 12.8)];
        let (mut told, mut clock) = (0, from);
        while clock < 15.0 {
            herd.clock = clock;
            while told < story.len() && story[told].1 <= clock {
                herd.upsert(&[cow_news(1, story[told].0, story[told].1), cow_news(2, CowAnimation::Sleep, 9.0)], &mut random);
                told += 1;
            }
            herd.update(1.0 / fps, clock, &Ground, &sight, |_| None, &mut random);
            clock += 1.0 / fps;
        }
        herd.update(1.0 / fps, 15.0, &Ground, &sight, |_| None, &mut random);
        [1, 2].map(|id| herd.list[&id].cow.as_ref().map(|c| (c.anim(), c.bones)).unwrap())
    };
    let first = play(60.0, 10.0);
    assert_eq!((first[0].0, first[1].0), (CowAnimation::EatLoop, CowAnimation::Sleep));
    for (fps, from) in [(30.0, 10.0), (144.0, 10.0), (240.0, 10.0), (60.0, 14.0)] {
        for (mine, theirs) in play(fps, from).iter().zip(&first) {
            let far = mine.1.iter().zip(&theirs.1).map(|(a, b)| (a.translation - b.translation).length()).fold(0.0, f32::max);
            assert!(mine.0 == theirs.0 && far < 1e-5, "{fps} кадров с {from} с: {:?} сдвинулась на {far}", mine.0);
        }
    }
}

/// Погибшая не оживает от запоздавших сообщений; мычит один раз за клип и когда рот уже открыт
#[test]
fn cow_dies_once_and_moos_in_time() {
    let (sight, mut herd, mut random) = (looking(), Herd::default(), Mulberry32::new(3));
    let (mut heard, mut clock) = (Vec::new(), 20.0);
    herd.clock = clock;
    herd.upsert(&[cow_news(1, CowAnimation::Moo, 20.0)], &mut random);
    while clock < 26.0 {
        for n in herd.update(1.0 / 60.0, clock, &Ground, &sight, |_| None, &mut random) {
            if let BeastNews::Sound { .. } = n {
                heard.push(clock - 20.0);
                let face = herd.list[&1].cow.as_ref().unwrap().expression();
                assert_eq!(face, Some(Expression::Yawn), "голос при закрытом рте");
            }
        }
        clock += 1.0 / 60.0;
    }
    assert_eq!(heard.len(), 1, "{heard:?}");
    herd.remove(1, Some(clock));
    herd.upsert(&[cow_news(1, CowAnimation::Walk, clock + 0.1)], &mut random);
    for _ in 0..60 {
        clock += 1.0 / 60.0;
        herd.update(1.0 / 60.0, clock, &Ground, &sight, |_| None, &mut random);
        assert_eq!(herd.list[&1].cow.as_ref().unwrap().anim(), CowAnimation::Death);
    }
}

/// Отладка меняет корову только на этом экране и только ту, которую выбрали
#[test]
fn studio_touches_one_cow() {
    let (sight, mut herd, mut random) = (looking(), Herd::default(), Mulberry32::new(3));
    herd.clock = 5.0;
    herd.upsert(&[cow_news(1, CowAnimation::Idle, 5.0), cow_news(2, CowAnimation::Idle, 5.0)], &mut random);
    let one = herd.list.get_mut(&1).unwrap().cow.as_mut().unwrap();
    one.try_on(Some(CowAnimation::Walk), 5.0);
    one.studio.speed = 0.0;
    one.studio.face = Some(Expression::Angry);
    one.frame_step(11, 5.0);
    herd.update(0.016, 6.0, &Ground, &sight, |_| None, &mut random);
    let [one, two] = [1, 2].map(|id| herd.list[&id].cow.as_ref().unwrap());
    assert_eq!((one.anim(), one.frame(6.0), one.expression()), (CowAnimation::Walk, 12, Some(Expression::Angry)));
    assert_eq!((one.sent(), two.anim(), two.frame(6.0)), (CowAnimation::Idle, CowAnimation::Idle, 31));
    assert_eq!(two.expression(), Some(Expression::Neutral));
}

/// Приёмы Камнеспина: при ударе по земле обе руки её касаются, а плиты погибшего под неё не проваливаются
#[test]
fn crag_blows_touch_the_ground() {
    let c = Kind::Crag.species(false);
    let mut rig = crag::Rig::new(2);
    let mut m = Moment {
        id: 2,
        at: DVec3::ZERO,
        yaw: 0.0,
        state: State::Idle,
        blow: None,
        age: 0.0,
        flash: 0.0,
        fade: 0.0,
        hunts: true,
        dt: 1.0 / 60.0,
        t: 0.0,
        speed: 0.0,
        phase: 0.0,
    };
    let low = |place: &DAffine3| {
        let corner = |k: i32| DVec3::from_array([0, 1, 2].map(|a| f64::from(k >> a & 1) - 0.5));
        (0..8).map(|k| place.transform_point3(corner(k)).y).fold(f64::MAX, f64::min)
    };
    for blow in Blow::ALL.into_iter().filter(|b| b.kind() == Kind::Crag) {
        let a = blow.rules();
        for (state, time) in [(State::PrepareAttack, a.wind), (State::Attack, a.attack), (State::Recovery, a.recover)] {
            (m.state, m.blow) = (state, Some(blow));
            for i in 0..=(time * 60.0).round() as i32 {
                m.age = f64::from(i) / 60.0;
                m.t += m.dt;
                let places = rig.pose(&m, c);
                assert!(places.iter().all(|p| p.is_finite()));
                if blow == Blow::Slam && state == State::Attack && i == 18 {
                    for side in 0..2 {
                        let fist = rig.fist(side);
                        let y = places.iter().zip(&rig.parts).filter(|(_, p)| p.bone == fist).map(|(p, _)| low(p));
                        let y = y.fold(f64::MAX, f64::min);
                        assert!(y.abs() < 0.06, "рука {side} на высоте {y}");
                    }
                }
            }
        }
    }
    (m.state, m.age) = (State::Death, 0.65);
    let places = rig.pose(&m, c);
    assert_eq!(rig.glow, 0.0, "ядро погасло");
    assert!(places.iter().all(|p| low(p) >= -0.001), "плита ушла под землю");
}
