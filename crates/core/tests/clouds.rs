//! Облака сверяются с прежней игрой (эталон: golden/clouds.mjs).

mod common;

use common::Numbers;
use dreamland_core::math::{Mulberry32, hypot2};
use dreamland_core::sky::cloud_grid::{CloudGrid, View};
use dreamland_core::sky::clouds::{CloudField, Pusher, Sky, wind_name};

const EPS: f64 = 1e-6;
type NoWalls = fn(f64, f64) -> f64;

#[test]
fn clouds_match() {
    let mut want = Numbers::load("clouds.bin.gz");
    let mut r = Mulberry32::new(77);
    for seed in [1, 777, i32::MAX] {
        let field = CloudField::new(seed);
        let weather = &field.weather;
        let (mut sky, mut t) = (Sky::default(), 0.0);
        for k in 0..40 {
            let what = format!("зерно {seed}, шаг {k}");
            t += r.next() * 300.0;
            let kind = r.below(5);
            let (a, b) = ((r.next() - 0.5) * 50.0, (r.next() - 0.5) * 50.0);
            sky = match kind {
                0 => weather.set_wind(&sky, t, Some([a, b])),
                1 => weather.set_wind(&sky, t, None),
                2 => weather.set_cover(&sky, t, Some(a / 20.0)),
                3 => weather.set_cover(&sky, t, None),
                _ => sky,
            };
            assert_eq!(Sky::load(&sky.save()), sky);
            let f = field.frame(&sky, t + r.next() * 25.0);
            let (w, c) = (sky.wind, sky.cover);
            let bit = |v: bool| f64::from(u8::from(v));
            for v in [bit(w.fixed), w.t0, w.ox, w.oz, w.vx, w.vz, bit(c.fixed), c.t0, c.from.unwrap_or(-1.0), c.value] {
                want.close(v, EPS, &what);
            }
            for v in [f.ox, f.oz, f.dx, f.dz, bit(f.windy), f.cover, f.threshold] {
                want.close(v, EPS, &what);
            }
            let wall = |x: f64, z: f64| (1.0 - hypot2(x - 10.0, z + 5.0) / 6.0).max(0.0);
            let push = [Pusher { x: 3.0, z: 4.0, r: 5.0, s: 0.9 }, Pusher { x: -20.0, z: 8.0, r: 3.0, s: 0.4 }];
            for _ in 0..60 {
                let [x, z] = want.take();
                r.next();
                r.next();
                want.close(field.density(x, z, &f, None::<NoWalls>, &[]), EPS, &what);
                want.close(field.density(x, z, &f, Some(wall), &push), EPS, &what);
            }
        }
        let mut grid = CloudGrid::new(if seed == 777 { 8 } else { 4 }, 24);
        for k in 0..160 {
            r.next();
            if k != 90 {
                r.next();
            }
            let what = format!("сетка, зерно {seed}, кадр {k}");
            if k % 20 == 3 {
                let list: Vec<[i32; 3]> = (0..6).map(|_| want.take::<3>().map(|v| v as i32)).collect();
                (0..18).for_each(|_| _ = r.next());
                grid.update(&list);
            }
            if k % 40 == 7 {
                grid.set_chunk(0, 0, &[[0, 1, 9], [2, 3, 4]]);
            }
            r.next();
            let [t, cam, budget] = want.take();
            let push = [Pusher { x: cam, z: 0.0, r: 6.0, s: 0.8 }];
            let view = View {
                sky: &sky,
                cam_x: cam,
                cam_z: -cam / 2.0,
                pushers: if k % 3 == 0 { &[] } else { &push },
                obstacles: k < 130,
            };
            let mut clock = 0.0; // часы эталона идут на единицу за вызов
            let done = grid.step(&field, t, &view, &mut |late| {
                clock += 1.0;
                clock <= if late { budget * 3.0 } else { budget }
            });
            want.same(f64::from(u8::from(done)), &what);
            want.close(grid.alpha(t), EPS, &what);
            want.close(grid.origin[0], 0.0, &what);
            want.close(grid.origin[1], 0.0, &what);
            if done {
                let (a, b) = grid.layers();
                a.iter().chain(b).for_each(|&v| want.close(f64::from(v), EPS, &what));
                grid.rg.iter().for_each(|&v| want.close(f64::from(v), 1.0, &what));
            }
        }
    }
    want.done();
}

#[test]
fn wind_has_a_name() {
    assert_eq!(wind_name(0.0, 0.0), "штиль");
    assert_eq!(wind_name(0.0, 5.0), "северный");
    assert_eq!(wind_name(-5.0, 0.0), "восточный");
    assert_eq!(wind_name(3.0, 3.0), "северо-западный");
}
