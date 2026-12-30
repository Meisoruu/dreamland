//! Движение, анимации, модель и лица животных сверяются с прежней игрой (эталоны: golden/mobs.mjs).

mod common;

use common::{Numbers, json};
use dreamland_core::math::{Mulberry32, Point};
use dreamland_core::mobs::anim::{Ease, Event, Joint, hash01};
use dreamland_core::mobs::motion::{Playback, Track};
use dreamland_core::mobs::sheep::clips::{CLIPS, Clip, animator};
use dreamland_core::mobs::sheep::faces::{self, Face, Show};
use dreamland_core::mobs::sheep::rig::{HITBOX, PARTS, Pose, Shape, bounds, box_faces, palette, solve, to_local, wool_tint};
use serde_json::{Value, json};

const POSE: f64 = 1e-6;

fn list(v: &Value) -> &[Value] {
    v.as_array().unwrap()
}
fn num(v: &Value) -> f64 {
    v.as_f64().unwrap()
}

fn motion(want: &mut Numbers) {
    for run in 0..6 {
        let (mut play, mut track) = (Playback::default(), Track::default());
        for k in 0..1500 {
            let [dt, got, stamp, server, x, y, z] = want.take();
            if got == 1.0 {
                play.receive(stamp);
                track.push(server, Point::new(x, y, z), play.at.unwrap());
            }
            play.step(dt);
            let seen = play.at.map_or(Point::default(), |at| track.read(at, dt));
            let what = format!("существо {run}, кадр {k}");
            for v in [play.at.unwrap_or(-1.0), play.delay(), seen.x, seen.y, seen.z] {
                want.close(v, 1e-9, &what);
            }
        }
    }
}

fn pose_matches(want: &mut Numbers, pose: &Pose, look: f64, upper: f64, what: &str) {
    for j in pose {
        j.pos.iter().chain(&j.rot).chain(&j.scl).for_each(|&v| want.close(v, POSE, what));
    }
    want.close(look, POSE, what);
    want.close(upper, POSE, what);
}

#[test]
fn motion_and_poses_match() {
    let info = json("mobs.json.gz");
    let mut want = Numbers::load("mobs.bin.gz");
    motion(&mut want);
    let mut an = animator();
    let mut pose: Pose = [Joint::default(); PARTS.len()];
    let mut events = list(&info["events"]).iter();
    let mut fired = 0;
    // Номер события — его место в клипе до сортировки: по нему проверяется, что сработали те же
    let mut check = |got: &[Event], what: &str| {
        let mine: Vec<Value> = got.iter().map(|e| json!(e.index())).collect();
        assert_eq!(json!(mine), *events.next().unwrap(), "{what}");
        fired += got.len();
    };
    for (i, c) in list(&info["clips"]).iter().enumerate() {
        let clip = &CLIPS.list[i];
        assert_eq!(json!(clip.name), c[0]);
        assert_eq!(Clip::ALL[i].name(), clip.name);
        assert_eq!((clip.duration, json!(clip.looped), clip.speed_ref), (num(&c[1]), c[2].clone(), num(&c[3])));
        let mut st = an.state(i as i32);
        an.play(&mut st, i, 0.0, 1.0, 0.0, 0.0);
        let mut t = 0.0;
        while t <= clip.duration * 1.6 + 0.01 {
            let mut got = Vec::new();
            an.evaluate(&mut st, t, &mut pose, Some(&mut got));
            let what = format!("клип {} в {t:.2} с", c[0]);
            check(&got, &what);
            pose_matches(&mut want, &pose, an.look, an.upper_weight, &what);
            t += 0.05;
        }
    }
    let mut st = an.state(17);
    let mut clock = 5000.0;
    let mut plays = list(&info["plays"]).iter().peekable();
    for k in 0..4000 {
        clock += 0.05;
        while let Some(p) = plays.next_if(|p| p[0] == k) {
            let start = num(&p[2]);
            an.play(&mut st, p[1].as_u64().unwrap() as usize, start, num(&p[3]), clock, start + 0.05);
        }
        let what = format!("переходы, кадр {k}");
        let mut got = Vec::new();
        an.evaluate(&mut st, clock, &mut pose, Some(&mut got));
        check(&got, &what);
        let acc: Vec<[f32; 4]> = an.sources.iter().map(|_| want.take::<4>().map(|v| v as f32)).collect();
        an.spring_step(&mut st, 0.05, &acc);
        an.spring_apply(&st, &mut pose);
        pose_matches(&mut want, &pose, an.look, an.upper_weight, &what);
        if k % 50 == 0 {
            for p in solve(&pose) {
                p.turn.iter().chain(&p.at).chain(&p.scl).for_each(|&v| want.close(v, POSE, &what));
            }
        }
    }
    let (lo, hi) = bounds(&pose, &[]);
    lo.iter().chain(&hi).for_each(|&v| want.close(v, POSE, "границы"));
    want.done();
    assert!(fired > 100, "событий сработало мало: {fired}");
}

#[test]
fn model_and_faces_match() {
    let info = json("mobs.json.gz");
    let h = *HITBOX;
    for (v, key) in [(h.x[0], "x0"), (h.x[1], "x1"), (h.y[0], "y0"), (h.y[1], "y1"), (h.z[0], "z0"), (h.z[1], "z1")] {
        assert_eq!(v, num(&info["hitbox"][key]), "{key}");
    }
    for (i, row) in list(&info["tint"]).iter().enumerate() {
        assert_eq!(json!(wool_tint(i as i32 * 37 - 100)), *row);
    }
    for (i, row) in list(&info["local"]).iter().enumerate() {
        let i = i as f64;
        let p = to_local(Point::new(i, 2.0, -i), Point::new(1.0, 1.0, 1.0), i * 0.7);
        for k in 0..3 {
            assert!((p.axis(k) - num(&row[k])).abs() < 1e-9);
        }
    }
    let eases = [Ease::Linear, Ease::Step, Ease::In, Ease::Out, Ease::InOut, Ease::Sine, Ease::OutBack, Ease::InBack];
    for (e, row) in eases.iter().zip(list(&info["ease"])) {
        for (i, v) in list(row).iter().enumerate() {
            assert!((e.at(i as f64 / 20.0) - num(v)).abs() < 1e-12, "{e:?} {i}");
        }
    }
    for (i, v) in list(&info["hash"]).iter().enumerate() {
        let i = i as i32;
        assert_eq!(hash01(i, i * 7919, -i, i % 5), num(v));
    }
    let mut boxes = list(&info["boxes"]).iter();
    for (p, row) in PARTS.iter().zip(list(&info["parts"])) {
        assert_eq!(json!(p.name), row[0]);
        assert_eq!(json!(p.parent.map(|n| PARTS[n].name)), row[1]);
        let nums = |v: &Value| list(v).iter().map(num).collect::<Vec<_>>();
        assert_eq!((p.pivot.to_vec(), p.rest.to_vec()), (nums(&row[2]), nums(&row[3])), "{}", p.name);
        match p.shape {
            Shape::Box { from, size, uv } => {
                assert_eq!((from.to_vec(), size.to_vec()), (nums(&row[4]), nums(&row[5])), "{}", p.name);
                assert_eq!(json!(uv), row[6]);
                assert_eq!(json!(box_faces(size, uv)), *boxes.next().unwrap());
            }
            Shape::Plane { size } => assert_eq!(size.to_vec(), nums(&row[5])),
            Shape::None => assert!(row[5].is_null()),
        }
        let paint = format!("{:?}", p.paint);
        let theirs = row[7].as_str().unwrap_or("none");
        assert_eq!(paint.to_lowercase(), theirs.to_lowercase(), "{}", p.name);
    }
    let colors = [
        (palette::WOOL, "wool"),
        (palette::WOOL_SHADE, "woolShade"),
        (palette::SKIN, "skin"),
        (palette::EAR, "ear"),
        (palette::EAR_DARK, "earDark"),
        (palette::LEG, "leg"),
        (palette::HOOF, "hoof"),
        (palette::TONGUE, "tongue"),
        (palette::EYE, "eye"),
        (palette::NOSE, "nose"),
        (palette::GRASS, "grass"),
        (palette::WHITE, "white"),
    ];
    for (mine, key) in colors {
        assert_eq!(json!(mine), info["palette"][key], "{key}");
    }
    assert_eq!(json!(faces::NAMES), info["faceNames"]);
    for (face, rows) in Face::ALL.iter().zip(list(&info["faces"])) {
        let mine: Vec<String> = faces::grid(*face).iter().map(|r| r.iter().collect()).collect();
        assert_eq!(json!(mine), *rows, "{face:?}");
    }
    for (c, rgb) in info["colors"].as_object().unwrap() {
        assert_eq!(json!(faces::color(c.chars().next().unwrap())), *rgb, "{c}");
    }
    let (mut show, mut r) = (Show::default(), Mulberry32::new(43));
    for (k, row) in list(&info["show"]).iter().enumerate() {
        let p = r.next();
        r.next();
        let set = &row[0];
        let face = |v: &Value| Face::ALL[v.as_u64().unwrap() as usize];
        match set[0].as_str() {
            Some("sent") => {
                if p < 0.004 {
                    r.next();
                }
                show.sent = face(&set[1]);
            }
            Some("sleep") => show.asleep = set[1] == 1,
            Some(kind) => {
                r.next();
                r.next();
                let timed = Some((face(&set[1]), num(&set[2])));
                if kind == "forced" { show.forced = timed } else { show.event = timed }
            }
            None => {}
        }
        assert_eq!(show.step(num(&row[1]), &mut r) as u64, row[2].as_u64().unwrap(), "лицо {k}");
    }
}
