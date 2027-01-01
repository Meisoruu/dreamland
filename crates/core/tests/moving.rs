//! Правила движения: подъём на два блока, падение, плавание, присед. Числа те же, что в проверках прежней игры.

use std::cell::RefCell;
use std::collections::HashMap;
use std::f64::consts::{FRAC_PI_2, PI};

use dreamland_core::blocks::shapes::Blocks;
use dreamland_core::blocks::{AIR, CACTUS, CAMPFIRE, ICE, Id, LAVA, STONE, WATER, tables};
use dreamland_core::math::{Mulberry32, Point};
use dreamland_core::mobs::motion::Corpse;
use dreamland_core::physics::box_free;
use dreamland_core::physics::climb::{FALL, is_pose};
use dreamland_core::physics::player::{Input, Player};
use dreamland_core::survival::fall_damage;

const FPS: [u32; 4] = [20, 30, 60, 144];
const FORWARD: Input = Input { forward: 1.0, strafe: 0.0, jump: true, sneak: false, sprint: false };
const STILL: Input = Input { forward: 0.0, strafe: 0.0, jump: false, sneak: false, sprint: false };

/// Мир — функция от клетки
struct Field<F>(F);
impl<F: Fn(i32, i32, i32) -> Id> Blocks for Field<F> {
    fn get(&self, x: i32, y: i32, z: i32) -> Id {
        (self.0)(x, y, z)
    }
}
/// Пол до высоты 10 и что-то на нём
fn floor(block: impl Fn(i32, i32, i32) -> Id) -> Field<impl Fn(i32, i32, i32) -> Id> {
    Field(move |x, y, z| if y <= 10 { STONE } else { block(x, y, z) })
}
fn stone(yes: bool) -> Id {
    if yes { STONE } else { AIR }
}
fn wall(height: i32) -> Field<impl Fn(i32, i32, i32) -> Id> {
    floor(move |x, y, _| stone(x >= 2 && y <= 10 + height))
}

fn run(p: &mut Player, w: &impl Blocks, input: &Input, seconds: f64, fps: u32, mut each: impl FnMut(&mut Player, f64)) {
    let (mut t, dt) = (0.0, 1.0 / f64::from(fps));
    while t < seconds {
        p.update(w, dt, input);
        each(p, t);
        t += dt;
    }
}
fn go(p: &mut Player, w: &impl Blocks, input: &Input, seconds: f64) {
    run(p, w, input, seconds, 60, |_, _| {});
}
fn at(w: &impl Blocks, x: f64, y: f64, z: f64, yaw: f64) -> Player {
    let mut p = put(x, y, z);
    p.yaw = yaw;
    p.update(w, 1.0 / 60.0, &STILL);
    p
}
fn put(x: f64, y: f64, z: f64) -> Player {
    let mut p = Player::default();
    p.pos = Point::new(x, y, z);
    p
}
/// Смотрит вдоль +X
fn east(w: &impl Blocks, x: f64) -> Player {
    at(w, x, 11.0, 0.5, -FRAC_PI_2)
}
fn never_climbs(p: &mut Player, w: &impl Blocks, input: &Input, seconds: f64, fps: u32) {
    run(p, w, input, seconds, fps, |p, _| assert!(p.climb.is_none()));
}

#[test]
fn two_blocks_are_climbed_in_half_a_second() {
    for fps in FPS {
        let w = wall(2);
        let (mut p, mut when, mut up) = (east(&w, 1.7), None, 0.0_f64);
        run(&mut p, &w, &FORWARD, 1.0, fps, |p, t| {
            up = up.max(p.vel.y);
            if when.is_none() && p.pos.x > 2.0 && p.pos.y >= 13.0 {
                when = Some(t);
            }
        });
        let t = when.unwrap();
        assert!(t > 0.35 && t < 0.75, "{fps} FPS: влез за {t} с");
        assert!(up < 11.0, "вверх {up}");
        assert_eq!(fall_damage(p.fell), 0);
    }
}

#[test]
fn climbs_from_all_sides_and_at_an_angle() {
    for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
        for turn in [-0.7, 0.0, 0.7] {
            let w = floor(move |x, y, z| {
                let far = if dx != 0 { (f64::from(x) - 0.5) * f64::from(dx) } else { (f64::from(z) - 0.5) * f64::from(dz) };
                stone(far >= 1.0 && y <= 12)
            });
            let mut p = at(&w, 0.5, 11.0, 0.5, f64::from(-dx).atan2(f64::from(-dz)) + turn);
            go(&mut p, &w, &FORWARD, 1.1);
            let far = if dx != 0 { (p.pos.x - 0.5) * f64::from(dx) } else { (p.pos.z - 0.5) * f64::from(dz) };
            assert!(far > 0.6 && p.pos.y >= 13.0, "{dx},{dz}, поворот {turn}: дошёл {far}, ноги {}", p.pos.y);
        }
    }
    let w = floor(|x, y, z| stone((x >= 2 || z >= 2) && y <= 12));
    let mut corner = at(&w, 1.6, 11.0, 1.6, -PI * 0.75);
    go(&mut corner, &w, &FORWARD, 1.0);
    assert!(corner.pos.y >= 13.0);
}

#[test]
fn three_blocks_need_a_step() {
    for fps in FPS {
        let w = wall(3);
        let mut p = east(&w, 1.5);
        never_climbs(&mut p, &w, &Input { sprint: true, ..FORWARD }, 3.0, fps);
        assert!(p.pos.y < 12.4 && p.pos.x < 2.0);
        let w = floor(|x, y, _| stone((x >= 2 && y <= 13) || (x == 1 && y == 11)));
        let mut p = east(&w, 0.5);
        run(&mut p, &w, &FORWARD, 2.0, fps, |_, _| {});
        assert!(p.pos.y >= 14.0 && p.pos.x > 2.0, "{fps} FPS: ноги {}", p.pos.y);
    }
}

#[test]
fn climbing_needs_jump_and_forward() {
    let w = wall(2);
    let ways = [
        Input { jump: false, ..FORWARD },
        Input { forward: 0.0, ..FORWARD },
        Input { sneak: true, ..FORWARD },
        Input { forward: -1.0, ..FORWARD },
    ];
    for input in ways {
        let mut p = at(&w, 1.7, 11.0, 0.5, if input.forward < 0.0 { FRAC_PI_2 } else { -FRAC_PI_2 });
        never_climbs(&mut p, &w, &input, 1.5, 60);
        assert!(p.pos.x < 2.0);
    }
    // Бежит прыжками вдоль стены
    let w = floor(|_, y, z| stone(z >= 2 && y <= 12));
    let mut p = at(&w, 0.5, 11.0, 1.7, -FRAC_PI_2 - 0.25);
    never_climbs(&mut p, &w, &Input { sprint: true, ..FORWARD }, 1.0, 60);
}

#[test]
fn a_step_is_jumped_and_a_fence_is_climbed() {
    let w = wall(1);
    let mut p = east(&w, 1.7);
    never_climbs(&mut p, &w, &FORWARD, 0.6, 60);
    assert!(p.pos.y >= 12.0 && p.pos.x > 2.0);
    let fence = tables().home.iter().position(|h| h.as_ref().is_some_and(|h| h.item == "fence")).unwrap() as Id;
    let w = floor(move |x, y, _| if x == 2 && y == 11 { fence } else { AIR });
    let (mut p, mut climbed) = (east(&w, 1.5), false);
    run(&mut p, &w, &FORWARD, 1.6, 60, |p, _| climbed |= p.climb.is_some());
    assert!(climbed && p.pos.x > 2.8, "за забором: {}", p.pos.x);
}

#[test]
fn no_room_no_climb() {
    let w = floor(|x, y, _| stone(x >= 2 && y != 13)); // над краем свободен один блок
    let mut p = east(&w, 1.7);
    never_climbs(&mut p, &w, &FORWARD, 1.5, 60);
    assert!(p.pos.x < 2.0);
    let w = floor(|x, y, _| stone((x >= 2 && y <= 12) || (x < 2 && y == 14)));
    let mut p = east(&w, 1.7);
    never_climbs(&mut p, &w, &FORWARD, 1.5, 60);
    assert!(p.pos.x < 2.0);
}

#[test]
fn an_edge_is_caught_in_a_long_jump() {
    let w = Field(|x: i32, y: i32, _: i32| stone(y <= 14 && (x <= 1 || x >= 6)));
    for fps in FPS {
        for hold in [true, false] {
            let mut p = at(&w, -1.5, 15.0, 0.5, -FRAC_PI_2);
            let (mut jumped, mut caught, mut t) = (false, false, 0.0);
            while t < 2.5 && p.pos.x < 7.0 {
                jumped |= p.pos.x + p.vel.x / f64::from(fps) > 2.2; // отталкивается от самого края
                let input = Input { sprint: true, jump: jumped && (hold || p.on_ground), ..FORWARD };
                p.update(&w, 1.0 / f64::from(fps), &input);
                caught |= p.climb.is_some();
                t += 1.0 / f64::from(fps);
            }
            assert_eq!(caught, hold, "{fps} FPS");
            assert_eq!(p.pos.y > 14.9, hold, "{fps} FPS, пробел {hold}: ноги {}", p.pos.y);
        }
    }
}

#[test]
fn an_edge_is_not_caught_at_speed() {
    let w = floor(|x, y, _| stone(x >= 2 && y <= 24));
    let mut low = at(&w, 1.7, 26.2, 0.5, -FRAC_PI_2);
    go(&mut low, &w, &FORWARD, 3.0);
    assert!(low.pos.y >= 25.0 && fall_damage(low.fell) == 0);
    let mut fast = at(&w, 1.7, 24.5, 0.5, -FRAC_PI_2);
    fast.vel.y = -FALL - 1.0;
    fast.on_ground = false;
    fast.update(&w, 1.0 / 60.0, &FORWARD);
    assert!(fast.climb.is_none());
}

#[test]
fn a_cactus_and_a_shore_are_not_climbed() {
    let w = floor(|x, y, _| if x >= 2 && y <= 12 { CACTUS } else { AIR });
    never_climbs(&mut east(&w, 1.7), &w, &FORWARD, 1.0, 60);
    let w = floor(|x, y, _| match (x, y) {
        (2.., ..=15) => STONE,
        (_, ..=12) => WATER,
        _ => AIR,
    });
    never_climbs(&mut at(&w, 1.5, 11.5, 0.5, -FRAC_PI_2), &w, &FORWARD, 2.0, 60);
}

#[test]
fn a_climb_can_be_dropped() {
    let w = wall(2);
    let start = || {
        let mut p = east(&w, 1.7);
        go(&mut p, &w, &FORWARD, 0.15);
        assert!(p.climb.is_some());
        p
    };
    for input in [Input { sneak: true, ..FORWARD }, Input { forward: -1.0, ..FORWARD }] {
        let mut p = start();
        p.update(&w, 1.0 / 60.0, &input);
        assert!(p.climb.is_none());
    }
    let mut moved = start();
    moved.pos = Point::new(-3.5, 11.0, 0.5);
    moved.update(&w, 1.0 / 60.0, &STILL);
    assert!(moved.climb.is_none());
    // Два кадра с одной отметкой времени — ноги не теряются; без пробела подъём доводится
    let mut free = start();
    free.update(&w, 0.0, &STILL);
    assert!(free.pos.y.is_finite() && free.climb.is_some());
    go(&mut free, &w, &STILL, 0.8);
    assert!(free.pos.y >= 13.0 && free.pos.x >= 2.0 && free.pos.x < 2.6, "{:?}", free.pos);
}

#[test]
fn speed_is_kept_after_a_climb() {
    let w = wall(2);
    let (mut p, mut after) = (east(&w, 1.2), None);
    run(&mut p, &w, &Input { sprint: true, ..FORWARD }, 1.2, 60, |p, _| {
        if p.mounted != AIR && after.is_none() {
            after = Some(p.vel.x.hypot(p.vel.z));
        }
        assert!(!p.cancel_sprint);
    });
    assert!(p.pos.y >= 13.0 && after.unwrap() > 4.3, "скорость {after:?}");
}

#[test]
fn held_jump_does_not_bounce_on_top() {
    let w = wall(2);
    let (mut p, mut top) = (east(&w, 1.7), 0.0_f64);
    run(&mut p, &w, &FORWARD, 1.5, 60, |p, _| top = top.max(p.pos.y));
    assert!(top < 13.1 && p.on_ground, "подскочил до {top}");
    p.update(&w, 1.0 / 60.0, &Input { jump: false, ..FORWARD });
    p.update(&w, 1.0 / 60.0, &FORWARD);
    assert!(p.vel.y > 5.0, "нажал пробел заново — прыжок");
    // Два уступа по два блока и ступенька — на одном нажатии
    let w = Field(|x: i32, y: i32, _: i32| {
        stone(
            y <= 10
                + match x {
                    8.. => 5,
                    5.. => 4,
                    2.. => 2,
                    _ => 0,
                },
        )
    });
    let mut p = east(&w, 0.5);
    go(&mut p, &w, &FORWARD, 4.0);
    assert!(p.pos.x > 9.0 && p.pos.y >= 16.0, "{:?}", p.pos);
    assert!([0.0, 1.0, 2.0, 3.5, 4.0].into_iter().all(is_pose));
    assert!(![4.1, 1.5, -1.0, f64::NAN].into_iter().any(is_pose));
}

fn drop_from(w: &impl Blocks, height: f64, fps: u32) -> f64 {
    let mut p = put(0.5, 11.0 + height, 0.5);
    run(&mut p, w, &STILL, 4.0, fps, |_, _| {});
    p.fell
}

#[test]
fn a_fall_is_measured_exactly() {
    let hurt: Vec<i32> = [0.0, 1.3, 3.0, 3.9, 4.0, 4.9, 5.0, 10.0, 23.0].into_iter().map(fall_damage).collect();
    assert_eq!(hurt, [0, 0, 0, 0, 1, 1, 2, 7, 20]);
    let w = floor(|_, _, _| AIR);
    let pool = floor(|_, y, _| if y == 11 { WATER } else { AIR });
    for fps in [20, 60, 144] {
        for h in [3, 4, 9, 30] {
            let fell = drop_from(&w, f64::from(h), fps);
            assert!((fell - f64::from(h)).abs() < 0.01, "{h} блоков при {fps} FPS: {fell}");
            assert_eq!(fall_damage(fell), (h - 3).max(0));
        }
        assert_eq!(fall_damage(drop_from(&pool, 30.0, fps)), 0, "вода в один блок спасает");
    }
    let mut p = at(&w, 0.5, 11.0, 0.5, 0.0);
    go(&mut p, &w, &STILL, 0.2);
    go(&mut p, &w, &Input { jump: true, ..STILL }, 3.0);
    assert!(p.fell > 1.0 && p.fell < 1.5, "прыжок на месте: {}", p.fell);
    // Полёт и перенос сервером — не падение
    let mut p = put(0.5, 31.0, 0.5);
    (p.fly_allowed, p.fly) = (true, true);
    go(&mut p, &w, &Input { sneak: true, ..STILL }, 4.0);
    go(&mut p, &w, &STILL, 4.0);
    assert_eq!(fall_damage(p.fell), 0);
    let mut p = at(&w, 0.5, 60.0, 0.5, 0.0);
    go(&mut p, &w, &STILL, 0.5);
    p.pos = Point::new(0.5, 11.0, 0.5);
    p.vel = Point::default();
    go(&mut p, &w, &STILL, 1.0);
    assert_eq!(fall_damage(p.fell), 0);
}

/// Камень до высоты 10 при x <= 0, дальше обрыв
fn ledge() -> Field<impl Fn(i32, i32, i32) -> Id> {
    Field(|x: i32, y: i32, _: i32| stone(y < 0 || (y <= 10 && x <= 0)))
}
const RIGHT: Input = Input { strafe: 1.0, ..STILL };
const EDGE: Input = Input { sneak: true, ..RIGHT };

#[test]
fn an_edge_holds_after_crouching() {
    let w = ledge();
    let at_edge = |seconds: f64| {
        let mut p = at(&w, 0.5, 11.0, 0.5, 0.0);
        go(&mut p, &w, &STILL, 0.2);
        go(&mut p, &w, &EDGE, seconds);
        p
    };
    let stands = |p: &Player| (p.pos.y - 11.0).abs() < 0.01;
    for seconds in [0.45, 0.5, 0.55, 0.6, 2.0] {
        let mut p = at_edge(seconds);
        go(&mut p, &w, &STILL, 2.0); // отпустил всё сразу
        assert!(stands(&p), "Shift {seconds} с: {:?}", p.pos);
        let mut p = at_edge(seconds);
        go(&mut p, &w, &Input { sneak: true, ..STILL }, 0.05); // сначала движение, потом Shift
        go(&mut p, &w, &STILL, 2.0);
        assert!(stands(&p));
    }
    let mut p = at_edge(2.0);
    go(&mut p, &w, &RIGHT, 1.0); // Shift отпустил раньше
    assert!(stands(&p) && !p.crouch);
    go(&mut p, &w, &STILL, 0.1);
    go(&mut p, &w, &RIGHT, 0.5); // нажал заново — сам пошёл вниз
    assert!(p.pos.y < 10.5, "{:?}", p.pos);
    let mut p = at_edge(2.0);
    let x = p.pos.x;
    go(&mut p, &w, &Input { strafe: -1.0, ..STILL }, 0.3);
    assert!(p.pos.x < x - 0.4 && stands(&p), "назад идёшь сразу");
    let mut p = at_edge(2.0);
    go(&mut p, &w, &Input { jump: true, ..RIGHT }, 0.8);
    assert!(p.pos.y < 11.0, "прыгнул с края");
    let mut p = at_edge(2.0);
    go(&mut p, &w, &STILL, 0.3);
    p.vel.x += 4.0;
    p.vel.y = 3.5;
    go(&mut p, &w, &STILL, 1.0);
    assert!(p.pos.y < 10.5, "столкнули");
}

#[test]
fn crouching_slides_along_the_edge() {
    let w = ledge();
    let mut p = at(&w, 0.5, 11.0, 0.5, 0.0);
    go(&mut p, &w, &STILL, 0.2);
    p.yaw = PI / 4.0;
    go(&mut p, &w, &Input { forward: 0.2, ..EDGE }, 3.0);
    assert!((p.pos.y - 11.0).abs() < 0.01 && p.pos.x > 1.2 && p.pos.x < 1.3 && p.pos.z < -2.0, "{:?}", p.pos);
    // И со ступеньки в целый блок не сойти, а прыжком — можно
    let w = Field(|x: i32, y: i32, _: i32| stone(y <= 9 || (y == 10 && x <= 0)));
    let mut p = at(&w, 0.5, 11.0, 0.5, 0.0);
    go(&mut p, &w, &STILL, 0.2);
    go(&mut p, &w, &EDGE, 2.0);
    assert!((p.pos.y - 11.0).abs() < 0.01 && p.pos.x < 1.3);
    go(&mut p, &w, &Input { jump: true, ..EDGE }, 0.05);
    go(&mut p, &w, &EDGE, 1.0);
    assert!(p.pos.x > 1.5 && (p.pos.y - 10.0).abs() < 0.01, "{:?}", p.pos);
}

#[test]
fn crouching_changes_height_and_speed() {
    let w = floor(|_, _, _| AIR);
    let mut p = at(&w, 0.5, 11.0, 0.5, 0.0);
    go(&mut p, &w, &STILL, 0.2);
    go(&mut p, &w, &Input { forward: 1.0, sneak: true, ..STILL }, 1.0);
    assert!(p.crouch && p.height() == 1.5 && (p.vel.z.abs() - 1.3).abs() < 0.05, "{:?}", p.vel);
    go(&mut p, &w, &STILL, 0.1);
    assert!(!p.crouch && p.height() == 1.8);
    let solid = |_: i32, y: i32, _: i32, _: Option<&[f64; 6]>| y == 12;
    assert!(box_free(&solid, 0.5, 10.4, 0.5, 1.5) && !box_free(&solid, 0.5, 10.4, 0.5, 1.8));
    // Под потолком на высоте двух блоков присевший прыгает выше
    let roof = floor(|x, y, z| stone(y == 13 && x.abs() <= 3 && z.abs() <= 3));
    for (sneak, height) in [(false, 1.8), (true, 1.5)] {
        let (mut p, mut top) = (at(&roof, 0.5, 11.0, 0.5, 0.0), 0.0_f64);
        go(&mut p, &roof, &Input { sneak, ..STILL }, 0.3);
        run(&mut p, &roof, &Input { sneak, jump: true, ..STILL }, 0.4, 60, |p, _| top = top.max(p.pos.y));
        assert!((top - (13.0 - height)).abs() < 0.01, "ноги до {top}");
    }
    // Встать негде — остаётся присевшим, пока не приземлится
    let mut p = at(&roof, 0.5, 11.0, 0.5, 0.0);
    go(&mut p, &roof, &Input { sneak: true, ..STILL }, 0.3);
    go(&mut p, &roof, &Input { sneak: true, jump: true, ..STILL }, 0.12);
    assert!(p.pos.y + 1.8 > 13.0);
    p.update(&roof, 1.0 / 60.0, &STILL);
    assert!(p.crouch);
    go(&mut p, &roof, &STILL, 1.0);
    assert!(!p.crouch && (p.pos.y - 11.0).abs() < 0.01);
}

#[test]
fn no_crouching_in_flight_and_water() {
    let w = floor(|_, _, _| AIR);
    let mut p = at(&w, 0.5, 11.0, 0.5, 0.0);
    p.fly_allowed = true;
    p.toggle_fly();
    go(&mut p, &w, &Input { jump: true, ..STILL }, 0.5);
    go(&mut p, &w, &Input { sneak: true, ..STILL }, 0.1);
    assert!(p.fly && !p.crouch);
    let w = floor(|_, y, _| if y <= 13 { WATER } else { AIR });
    let mut p = at(&w, 0.5, 11.5, 0.5, 0.0);
    go(&mut p, &w, &Input { sneak: true, ..STILL }, 0.5);
    assert!(p.in_water && !p.crouch);
    // Низкая модель в той же клетке не выталкивает вверх
    let w = floor(|x, y, z| if (x, y, z) == (0, 11, 0) { CAMPFIRE } else { AIR });
    let mut p = put(0.5, 11.44, 0.5);
    assert!(!p.unstuck(&w) && p.pos.y == 11.44);
}

const SWIM: Input = Input { jump: true, ..STILL };
/// Дно — 10, вода — 11…16; block — что стоит в воде
fn pool(block: impl Fn(i32, i32) -> bool) -> Field<impl Fn(i32, i32, i32) -> Id> {
    floor(move |x, y, _| {
        if block(x, y) {
            STONE
        } else if y <= 16 {
            WATER
        } else {
            AIR
        }
    })
}
fn swimmer(w: &impl Blocks, fps: u32) -> Player {
    let mut p = put(0.5, 13.0, 0.5);
    run(&mut p, w, &SWIM, 2.0, fps, |_, _| {});
    p
}

#[test]
fn swimming_keeps_the_head_up_and_passes_obstacles() {
    for fps in [30, 60, 144] {
        let w = pool(|_, _| false);
        let mut p = swimmer(&w, fps);
        run(&mut p, &w, &SWIM, 4.0, fps, |p, _| assert!(p.pos.y > 16.0 && p.pos.y < 16.3 && p.in_water, "ноги {}", p.pos.y));
        for top in 11..=16 {
            for pillar in [true, false] {
                let w = pool(move |x, y| x == 4 && if pillar { y <= top } else { y == top });
                let mut p = swimmer(&w, fps);
                run(&mut p, &w, &Input { strafe: 1.0, ..SWIM }, 5.0, fps, |_, _| {});
                assert!(p.pos.x > 5.3, "столб {pillar}, верх {top}, {fps} FPS: {}", p.pos.x);
            }
        }
    }
}

#[test]
fn a_shore_is_reached_but_a_wall_is_not() {
    for fps in [30, 60, 144] {
        for forward in [0.0, 1.0, -0.4] {
            let w = pool(|x, y| x >= 4 && y <= 16);
            let mut p = swimmer(&w, fps);
            run(&mut p, &w, &Input { strafe: 1.0, forward, ..SWIM }, 5.0, fps, |_, _| {});
            assert!(p.pos.x > 4.5 && p.pos.y >= 17.0, "наклон {forward}: {:?}", p.pos);
        }
        let w = pool(|x, y| x >= 4 && y <= 18);
        let mut p = swimmer(&w, fps);
        run(&mut p, &w, &Input { strafe: 1.0, ..SWIM }, 4.0, fps, |_, _| {});
        assert!(p.pos.x < 4.0 && p.pos.y < 16.5);
    }
    // Над берегом одна свободная клетка: на блок не выталкивает
    let w = pool(|x, y| (x >= 4 && y <= 16) || (x >= 3 && y == 18));
    let mut p = swimmer(&w, 60);
    run(&mut p, &w, &Input { strafe: 1.0, ..SWIM }, 4.0, 60, |p, _| assert!(p.pos.y < 16.5));
}

/// По льду разгоняется медленнее и едет дальше, чем по камню; пока едет, ногами не перебирает
#[test]
fn ice_is_slippery() {
    const WALK: Input = Input { forward: 1.0, ..STILL };
    for fps in FPS {
        let glide = |under: Id| {
            let w = Field(move |_, y, _| if y <= 10 { under } else { AIR });
            let mut p = east(&w, 0.5);
            run(&mut p, &w, &WALK, 0.25, fps, |p, _| assert!(!p.sliding));
            let early = p.vel.x;
            run(&mut p, &w, &WALK, 4.0, fps, |_, _| {});
            let (from, full) = (p.pos.x, p.vel.x);
            run(&mut p, &w, &STILL, 4.0, fps, |p, _| assert!(p.sliding == (under == ICE) && p.on_ground));
            (early, full, p.pos.x - from, p.vel.x)
        };
        let (ice, rock) = (glide(ICE), glide(STONE));
        assert!((ice.1 - rock.1).abs() < 0.01, "полная скорость та же: {ice:?} {rock:?}");
        assert!(ice.0 < rock.0 * 0.5, "{ice:?} {rock:?}");
        assert!((1.8..3.0).contains(&ice.2) && rock.2 < 0.4 && ice.3 < 0.02, "{fps} FPS: {ice:?} {rock:?}");
    }
}

/// Дно — 10, лава — 11…16, с x = 4 берег до высоты bank
fn lava_pool(bank: i32) -> Field<impl Fn(i32, i32, i32) -> Id> {
    floor(move |x, y, _| match y {
        _ if x >= 4 && y <= bank => STONE,
        ..=16 => LAVA,
        _ => AIR,
    })
}

/// Лава вязкая: держит, как вода, но в ней всё медленнее, и падение она гасит
#[test]
fn lava_can_be_swum() {
    for fps in [30, 60, 144] {
        // Тонет медленно, с зажатым прыжком всплывает, и голова остаётся снаружи
        let w = lava_pool(16);
        let mut p = put(0.5, 16.0, 0.5);
        run(&mut p, &w, &STILL, 2.0, fps, |p, _| assert!(p.in_lava && !p.in_water && p.vel.y > -1.0));
        assert!((13.9..14.8).contains(&p.pos.y), "{fps} FPS: за две секунды до {}", p.pos.y);
        run(&mut p, &w, &SWIM, 4.0, fps, |p, _| assert!(p.vel.y < 1.3));
        run(&mut p, &w, &SWIM, 2.0, fps, |p, _| assert!((15.9..16.4).contains(&p.pos.y), "{}", p.pos.y));
        // Плывёт меньше чем вполовину так быстро, как в воде, а на берег вылезает; на стену — нет
        let east = Input { strafe: 1.0, ..SWIM };
        let (mut a, mut b) = (p.clone(), swimmer(&pool(|_, _| false), fps));
        (a.pos.x, b.pos.x) = (-9.5, -9.5);
        run(&mut a, &w, &east, 2.0, fps, |_, _| {});
        run(&mut b, &pool(|_, _| false), &east, 2.0, fps, |_, _| {});
        let (lava, water) = (a.pos.x + 9.5, b.pos.x + 9.5);
        assert!(lava > 1.2 && lava < water * 0.5, "лава {lava}, вода {water}");
        run(&mut p, &w, &east, 7.0, fps, |_, _| {});
        assert!(p.pos.x > 4.5 && p.pos.y >= 17.0 && !p.in_lava, "{fps} FPS: {:?}", p.pos);
        let wall = lava_pool(18);
        let mut p = put(0.5, 16.0, 0.5);
        run(&mut p, &wall, &east, 7.0, fps, |p, _| assert!(p.pos.y < 17.0));
        // Упал с высоты — вязнет, о дно не бьётся
        let mut p = put(0.5, 40.0, 0.5);
        run(&mut p, &w, &STILL, 12.0, fps, |p, _| assert!(!p.in_lava || p.vel.y >= -3.7));
        assert!(p.on_ground && p.fell < 1.0, "{}", p.fell);
    }
}

/// Касание лавы — край тела, а не середина; лава ниже ног не жжёт
#[test]
fn lava_is_touched_by_any_edge() {
    let w = floor(|x, y, _| if x >= 4 && y == 11 { LAVA } else { AIR });
    assert!(!put(3.6, 11.0, 0.5).touching_lava(&w) && put(3.72, 11.0, 0.5).touching_lava(&w));
    assert!(put(4.5, 11.8, 0.5).touching_lava(&w) && !put(4.5, 11.95, 0.5).touching_lava(&w));
    let w = Field(|x, y, _| if y <= 10 { if x >= 4 { LAVA } else { STONE } } else { AIR });
    assert!(!put(3.9, 11.0, 0.5).touching_lava(&w), "стоит на краю, лава вровень с полом ниже ног");
}

/// Физика не читает дальше соседних клеток: иначе она создавала бы чужие чанки
#[test]
fn only_near_blocks_are_read() {
    let seen = RefCell::new(HashMap::new());
    let w = Field(|x: i32, y: i32, z: i32| {
        seen.borrow_mut().insert((x, y, z), ());
        stone(y <= 10)
    });
    let mut p = at(&w, 0.5, 11.0, 0.5, 0.0);
    go(&mut p, &w, &Input { jump: true, ..STILL }, 1.0);
    let far = seen.borrow().keys().map(|k| k.0.abs().max(k.2.abs())).max().unwrap();
    assert!(far <= 2, "читает на {far} клеток вбок");
}

/// Где окажется тело через `t` секунд при шаге `fps` раз в секунду
fn fallen(w: &impl Blocks, from: Point, t: f64, fps: u32) -> Point {
    let (mut p, mut body) = (from, Corpse::default());
    for _ in 0..(t * f64::from(fps)) as u32 {
        body.settle(w, &mut p, 0.3, 1.0 / f64::from(fps));
    }
    p
}

/// Просьба автора: погибший не двигается. По земле — ни на волос, а убитый в воздухе падает прямо вниз
#[test]
fn a_body_stays_where_it_fell() {
    for fps in FPS {
        let flat = floor(|_, _, _| AIR);
        let on = Point::new(0.4, 11.0, 0.6);
        assert_eq!(fallen(&flat, on, 2.0, fps), on, "{fps}: лежит на полу");
        let up = Point::new(0.4, 14.3, 0.6);
        assert_eq!(fallen(&flat, up, 2.0, fps), on, "{fps}: упал с высоты");
        let soon = fallen(&flat, up, 0.2, fps);
        assert!(soon.y < 14.3 && soon.y > 13.0, "{fps}: падает, а не прыгает вниз: {}", soon.y);

        // Лежит на самом краю и не проваливается сквозь блок, на котором стоял
        let ledge = floor(|x, y, _| stone(y <= 13 && x < 0));
        let edge = Point::new(0.2, 14.0, 0.5);
        assert_eq!(fallen(&ledge, edge, 2.0, fps), edge, "{fps}: на краю");
        assert_eq!(fallen(&ledge, Point::new(0.31, 14.0, 0.5), 2.0, fps).y, 11.0, "{fps}: за краем");

        // Убит на подъёме: поднимается на ступеньку, а не лежит внутри неё
        let step = floor(|x, y, _| stone(y == 11 && x >= 0));
        assert_eq!(fallen(&step, Point::new(0.1, 11.4, 0.5), 1.0, fps), Point::new(0.1, 12.0, 0.5), "{fps}: на ступеньке");
        // Стена рядом его не поднимает
        let wall = floor(|x, y, _| stone(y <= 14 && x >= 1));
        assert_eq!(fallen(&wall, Point::new(0.8, 11.0, 0.5), 1.0, fps).y, 11.0, "{fps}: у стены");

        let pool = floor(|_, y, _| if y <= 14 { WATER } else { AIR });
        let float = Point::new(0.5, 14.2, 0.5);
        assert_eq!(fallen(&pool, float, 2.0, fps), float, "{fps}: в воде");
    }
}

/// Shift зажат, прыжок не нажат: с края не упасть, как ни иди — по полным и низким блокам, при любой частоте кадров
#[test]
fn held_shift_never_falls() {
    let slab = (1..tables().home.len()).find(|&id| tables().home[id].as_ref().is_some_and(|h| h.slab && !h.up)).unwrap() as Id;
    let mut fell = [0, 0];
    for (old, fell) in fell.iter_mut().enumerate() {
        for seed in 0..600 {
            let mut random = Mulberry32::new(seed);
            let mut map = HashMap::new();
            for x in -4..=4 {
                for z in -4..=4 {
                    let kind = if (x, z) == (0, 0) { 0.0 } else { random.next() };
                    if kind < 0.35 {
                        map.insert((x, 10, z), STONE);
                    } else if kind < 0.6 {
                        map.insert((x, 10, z), slab);
                    } else if kind < 0.7 {
                        map.insert((x, 9, z), STONE);
                    }
                }
            }
            let w = Field(|x, y, z| map.get(&(x, y, z)).copied().unwrap_or(AIR));
            let dt = 1.0 / f64::from(FPS[seed as usize % 4]);
            let mut p = put(0.5, 11.0, 0.5);
            p.old_edge = old == 1;
            // Половина приземляется с разбега
            let jump = seed % 2 == 1;
            if jump {
                p.pos.y = 11.3;
                p.vel = Point::new(random.next() * 6.0 - 3.0, 0.0, random.next() * 6.0 - 3.0);
            }
            let (mut input, mut wait, mut ground) = (Input { sneak: true, ..STILL }, 0.0, None);
            for _ in 0..(12.0 / dt) as usize {
                wait -= dt;
                if wait <= 0.0 {
                    wait = 0.1 + random.next() * 0.8;
                    p.yaw = random.next() * 2.0 * PI;
                    input.forward = (random.next() * 3.0).floor() - 1.0;
                    input.strafe = (random.next() * 3.0).floor() - 1.0;
                }
                p.update(&w, dt, &input);
                if p.on_ground {
                    ground = Some(p.pos.y);
                }
                if ground.is_some_and(|y| p.pos.y < y - 0.61) {
                    *fell += 1;
                    assert!(old == 1, "мир {seed}: {:?}", p.pos);
                    break;
                }
            }
        }
    }
    println!("упал: теперь {}, раньше {}", fell[0], fell[1]);
    assert!(fell[1] > 0, "проверка ничего не ловит");
}

/// Прыгнул к краю с зажатым Shift: приземлился — и стоит
#[test]
fn landing_on_an_edge_holds() {
    let w = ledge();
    for fps in FPS {
        for start in 0..40 {
            let mut p = at(&w, 0.9 + f64::from(start) * 0.008, 11.0, 0.5, 0.0);
            run(&mut p, &w, &STILL, 0.2, fps, |_, _| {});
            p.pos.y = 11.2;
            p.vel.x = 1.3;
            p.update(&w, 1.0 / f64::from(fps), &EDGE);
            let mut landed = false;
            run(&mut p, &w, &EDGE, 1.5, fps, |p, _| {
                landed |= p.on_ground;
                assert!(!landed || p.pos.y > 10.99, "{fps} к/с, с {start}: {:?}", p.pos);
            });
        }
    }
}

/// Идёт с зажатым Shift на угол одиночного блока под любым углом — угол держит
#[test]
fn a_corner_holds() {
    let w = Field(|x: i32, y: i32, z: i32| stone(y == 10 && x == 0 && z == 0));
    for old in [false, true] {
        for fps in [20, 60, 144, 400, 600, 1000, 2000] {
            let mut fell = 0;
            for turn in 0..360 {
                let mut p = put(0.5, 11.0, 0.5);
                p.old_edge = old;
                p.yaw = f64::from(turn).to_radians();
                run(&mut p, &w, &Input { sneak: true, ..STILL }, 0.1, fps, |_, _| {});
                // Упёрся в угол, повернулся вдоль края и снова в угол
                for (forward, strafe) in [(1.0, 0.0), (1.0, 1.0), (0.0, 1.0), (1.0, -1.0), (1.0, 0.0)] {
                    run(&mut p, &w, &Input { forward, strafe, sneak: true, ..STILL }, 0.8, fps, |_, _| {});
                }
                fell += i32::from(p.pos.y < 10.9);
            }
            println!("{fps} к/с, правило {}: упал с угла {fell} из 360", if old { "прежнее" } else { "новое" });
            assert!(old || fell == 0);
            assert!(!old || fps < 600 || fell > 0, "проверка ничего не ловит");
        }
    }
}

/// При любой частоте кадров стоящий на земле стоит на ней каждый кадр, и присевший крадётся с той же скоростью
#[test]
fn the_ground_stays_at_high_fps() {
    let w = floor(|_, _, _| AIR);
    for fps in [60, 600, 1000, 3000] {
        let mut p = at(&w, 0.5, 11.0, 0.5, 0.0);
        go(&mut p, &w, &STILL, 0.2);
        let input = Input { forward: 1.0, sneak: true, ..STILL };
        run(&mut p, &w, &input, 1.0, fps, |p, _| assert!(p.on_ground, "{fps} к/с"));
        assert!((p.vel.z.abs() - 1.3).abs() < 0.05, "{fps} к/с: {:?}", p.vel);
    }
}
