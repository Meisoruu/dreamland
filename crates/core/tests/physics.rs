//! Столкновения и движение игрока сверяются с прежней игрой (эталоны: golden/shapes.mjs, golden/player.mjs).

mod common;

use common::{Cells, Numbers, json};
use dreamland_core::blocks::shapes::{contains_point, for_each_box, in_water, intersects, model_hit, ray_box};
use dreamland_core::blocks::{AIR, CACTUS, CAMPFIRE_LIT, DIAMOND_ORE, ICE, Id, SNOW, WATER, is_free, is_lava, tables};
use dreamland_core::math::{Mulberry32, Point};
use dreamland_core::physics::player::{Input, Player};

#[test]
fn shapes_match() {
    let mut want = Numbers::load("shapes.bin.gz");
    let mut r = Mulberry32::new(77);
    for id in (0..DIAMOND_ORE).filter(|&id| !is_free(id)) {
        let name = &tables().blocks[id as usize].name;
        want.same(f64::from(u8::from(intersects(id, 0, 0, 0, None))), name);
        let mut boxes = Vec::new();
        for_each_box(id, 3, 4, 5, |b| boxes.push(b));
        want.same(boxes.len() as f64, name);
        boxes.iter().flatten().for_each(|&v| want.same(v, name));
        for _ in 0..40 {
            let mut near = || r.next() * 3.0 - 1.0;
            let (x, y, z) = (near(), near(), near());
            let (w, h) = (r.next(), r.next());
            want.same(f64::from(u8::from(intersects(id, 0, 0, 0, Some(&[x, y, z, x + w, y + h, z + w])))), name);
            want.same(f64::from(u8::from(contains_point(id, 0, 0, 0, x, y, z))), name);
            let mut near = || r.next() * 3.0 - 1.0;
            let eye = Point::new(near(), near(), near());
            let dx = r.next() - 0.5;
            let dy = if r.next() < 0.2 { 0.0 } else { r.next() - 0.5 };
            let dir = Point::new(dx, dy, r.next() - 0.5);
            let hit = model_hit(id, 0, 0, 0, eye, dir, 6.0);
            let hit =
                hit.map_or([9.0; 4], |h| [f64::from(h.normal[0]), f64::from(h.normal[1]), f64::from(h.normal[2]), h.distance]);
            hit.iter().for_each(|&v| want.same(v, name));
            let t = ray_box(eye, dir, &[0.1, 0.2, 0.3, 0.7, 0.8, 0.9]);
            want.same(if t.is_infinite() { -1.0 } else { t }, name);
            let above = [0, WATER, id][(r.next() * 3.0) as usize];
            let get = |_: i32, by: i32, _: i32| match by {
                0 => id,
                1 => above,
                _ => 0,
            };
            want.same(f64::from(u8::from(in_water(get, x, y, z))), name);
        }
    }
    want.done();
}

/// Минута игры на каждой площадке: положение и скорость расходятся не больше чем на 1e-9
#[test]
fn player_matches() {
    let list = json("player.json.gz");
    let mut want = Numbers::load("player.bin.gz");
    let (size, y0) = (list["size"].as_i64().unwrap() as i32, list["y"].as_f64().unwrap());
    let mut worst = 0.0_f64;
    for arena in list["arenas"].as_array().unwrap() {
        let name = arena["name"].as_str().unwrap();
        let mut w = Cells { edge: Some(size), ..Cells::default() };
        for b in arena["boxes"].as_array().unwrap() {
            let b: Vec<i32> = b.as_array().unwrap().iter().map(|v| v.as_i64().unwrap() as i32).collect();
            // В прежней игре лёд не скользил, а лава не держала: для сверки вместо них снег и воздух
            let id = match b[6] as Id {
                ICE => SNOW,
                id if is_lava(id) => AIR,
                id => id,
            };
            for x in b[0]..=b[3] {
                for y in b[1].max(y0 as i32 - 45)..=b[4] {
                    for z in b[2]..=b[5] {
                        w.map.insert((x, y, z), id);
                    }
                }
            }
        }
        let mut p = Player::default();
        p.pos = Point::new(0.5, y0 + 6.0, 0.5);
        p.fly_allowed = arena["fly"] == true;
        p.auto_jump = arena["auto"] == true;
        p.old_edge = true; // край теперь держит крепче, чем в прежней игре
        for n in 0..list["frames"].as_i64().unwrap() {
            let [dt, yaw, forward, strafe, keys, act, arg] = want.take();
            let keys = keys as u32;
            p.yaw = yaw;
            match act as i32 {
                1 => assert!(p.toggle_fly()),
                2 => p.pos = Point::new(0.5, y0 + 3.0, 0.5),
                3 => p.pace = arg,
                4 => p.exhausted = arg == 1.0,
                5 => {
                    p.unstuck(&w);
                }
                _ => {}
            }
            p.cancel_sprint = false;
            let input = Input { forward, strafe, jump: keys & 1 != 0, sneak: keys & 2 != 0, sprint: keys & 4 != 0 };
            p.update(&w, dt, &input);
            let numbers =
                [p.pos.x, p.pos.y, p.pos.z, p.vel.x, p.vel.y, p.vel.z, p.fell, p.target_speed, p.step_lift, f64::from(p.mounted)];
            for (i, v) in numbers.into_iter().enumerate() {
                let theirs = want.next();
                worst = worst.max((v - theirs).abs());
                assert!((v - theirs).abs() <= 1e-9, "{name}, кадр {n}, число {i}: {v}, а было {theirs}");
            }
            let flags =
                [p.on_ground, p.in_water, p.hit_wall, p.crouch, p.climb.is_some(), p.jumped, p.grabbed, p.fly, p.cancel_sprint];
            let bits = flags.iter().enumerate().map(|(i, &f)| u32::from(f) << i).sum::<u32>();
            let theirs = want.next() as u32;
            assert_eq!(bits, theirs, "{name}, кадр {n}: признаки {bits:b}, а было {theirs:b}");
            for found in [p.touching(&w, CACTUS), p.touching_model(&w, CAMPFIRE_LIT)] {
                want.same(found.map_or(-1e9, |[x, _, z]| f64::from(x) * 1e4 + f64::from(z)), name);
            }
            want.close(p.climb.map_or(0.0, |c| c.time + c.hands[0].y + c.hands[1].x), 1e-9, name);
            if n % 50 == 0 {
                (p.fell, p.mounted, p.step_lift, p.jumped, p.grabbed) = (0.0, 0, 0.0, false, false);
            }
        }
    }
    want.done();
    println!("наибольшее расхождение: {worst:e}");
}
