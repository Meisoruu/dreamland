//! Коровы и куры: собраны из одноцветных коробок, позы считаются по часам. Размеры — в 1/16 блока.

use dreamland_core::mobs::sheep::STATE_NAMES;
use glam::{DAffine3, DQuat, DVec3, EulerRot};

use crate::creatures::Beast;
use crate::figure::at;
use crate::light::Rgb;
use crate::props::hex;

const COW: [u32; 4] = [0x52_3127, 0x30_2831, 0xad_5c32, 0x70_402f];
const HEN: [u32; 4] = [0xff_f5dc, 0xc7_803a, 0x77_544a, 0xde_d8bc];
const IVORY: u32 = 0xff_f4db;
const PINK: u32 = 0xe1_9285;
const BLACK: u32 = 0x24_1a21;
const GOLD: u32 = 0xed_9b32;
/// За столько секунд погибшая падает набок
const FALL: f64 = 0.45;
/// Дальше мелочи не рисуются
const FAR: f64 = 31.0;

fn bone([x, y, z]: [f64; 3], [rx, ry, rz]: [f64; 3], scale: f64) -> DAffine3 {
    let turn = DQuat::from_euler(EulerRot::YXZ, ry, rx, rz);
    DAffine3::from_scale_rotation_translation(DVec3::splat(scale), turn, DVec3::new(x, y, z))
}

/// Коробка: сустав, середина, размер, цвет, наклон вокруг X и Z
type Put<'a> = &'a mut dyn FnMut(DAffine3, Rgb);

struct Painter<'a> {
    put: Put<'a>,
}

impl Painter<'_> {
    fn turned(&mut self, m: &DAffine3, mid: [f64; 3], size: [f64; 3], c: u32, [rx, rz]: [f64; 2]) {
        let place = *m * bone(mid, [rx, 0.0, rz], 1.0) * DAffine3::from_scale(DVec3::from_array(size));
        (self.put)(place, hex(c));
    }

    fn cube(&mut self, m: &DAffine3, mid: [f64; 3], size: [f64; 3], c: u32) {
        self.turned(m, mid, size, c, [0.0; 2]);
    }
}

/// `t` — общее время, `far` — до глаз, `dt` — с прошлого кадра
pub fn draw(s: &mut Beast, id: i32, t: f64, far: f64, dt: f64, put: Put) {
    let bird = s.kind == 2;
    let baby = f64::from(s.young) / 15.0;
    let scale = (1.0 - 0.47 * baby) / 16.0;
    let coat = s.coat as usize;
    let base = match (bird, baby > 0.4) {
        (true, true) => 0xff_df66,
        (true, false) => HEN[coat % 4],
        _ => COW[coat % 4],
    };
    // Погибшая заваливается набок, а дышать, идти и моргать перестаёт
    let fall = s.died.map_or(0.0, |died| 1.4 * ((t - died) / FALL).clamp(0.0, 1.0).powi(2));
    let t = s.died.unwrap_or(t);
    let now = t + f64::from(id) * 9.7;
    let run = s.running() && s.died.is_none();
    let walk = if run { (now * (10.0 + baby * 6.0)).sin() } else { 0.0 };
    s.nap += (f64::from(u8::from(s.asleep)) - s.nap) * (1.0 - (-dt * 4.0).exp());
    let nap = s.nap;
    let (state, clip) = (STATE_NAMES.get(s.state).copied().unwrap_or(""), s.clip.name());
    let lay = if bird && clip == "crouch" { ((t - s.clip_start) * 3.0).sin().max(0.0) } else { 0.0 };
    let preen = if bird && state == "yawn" { (now * 3.0).sin() * 1.35 } else { 0.0 };
    let stretch = if state == "stretch" { (now * 2.0).sin() * 0.16 } else { 0.0 };
    let eat = state == "eat";
    let peck = if eat { 0.58 + 0.2 * (now * 9.0).sin() } else { 0.0 };
    let bob = 0.16 * (now * 3.0).sin() + walk.abs() * 0.6;
    let hurt = f64::from(u8::from(s.flash > 0.0));
    let prance = if clip == "joy_hop" { (now * 6.0).sin().abs() * 2.0 } else { 0.0 };
    // Лежит на боку, а не наполовину в земле: заваливается вокруг ног, и бок опускается ниже них
    let side = fall.sin() * if bird { 3.8 } else { 5.9 };
    let foot = at(s.at) + DVec3::Y * (prance + side) * scale;
    let world = bone(foot.to_array(), [0.0, s.yaw, hurt * 0.12 + fall], scale);
    let [high, low] = if bird { [7.0, 3.0] } else { [13.0, 6.0] };
    let body = world * bone([0.0, high + bob - nap * low - lay * 2.0, 0.0], [-peck * 0.45 + stretch, 0.0, walk * 0.028], 1.0);
    let cran = if bird { 3.0 } else { 5.0 } + (now * 2.0).sin() * 0.22 - nap * 3.0;
    let tilt = if state == "alert" { 0.21 } else { 0.045 * (now * 1.9).sin() };
    let head = body
        * bone(
            [0.0, cran - peck * if bird { 4.0 } else { 7.0 }, if bird { -4.0 - walk * 0.75 } else { -10.0 }],
            [s.head_pitch * 0.65 - peck + nap * 0.13 - stretch, s.head_yaw * 0.68 + preen + now.sin() * 0.1, tilt],
            1.0 + baby * 0.25,
        );
    let far = far > FAR;
    let blink = nap > 0.55 || now % 4.31 < 0.17 || s.died.is_some();
    let mut p = Painter { put };
    if bird {
        p.cube(&body, [0.0; 3], [8.0, 7.0, 10.0], base);
        p.cube(&body, [0.0, -2.0, -2.0], [7.0, 4.0, 7.0], if baby > 0.4 { 0xff_e896 } else { IVORY });
        p.cube(&head, [0.0; 3], [6.0, 6.0, 6.0], base);
        p.cube(&head, [0.0, -0.5, -3.8], [3.0, 1.6, 2.0], GOLD);
        p.cube(&head, [0.0, 3.6, 0.2], [1.5, 2.0, 4.0], if s.young > 0 { 0xf5_8837 } else { 0xcb_3627 });
        p.cube(&head, [0.0, -2.0, -3.3], [1.6, 2.0, 1.0], 0xd5_3d24);
        p.turned(&body, [0.0, 2.0, 5.0], [4.0, 5.0, 2.0], HEN[(coat + 2) % 4], [0.55, 0.0]);
        if !far {
            p.turned(&body, [0.0, 3.4, 6.0], [2.0, 4.0, 1.0], base, [0.64, 0.0]);
        }
    } else {
        p.cube(&body, [0.0; 3], [14.0, 12.0, 21.0], base);
        p.cube(&body, [0.0, -2.0, 5.0], [14.3, 8.0, 6.0], IVORY);
        p.cube(&body, [0.0, 3.0, -4.0], [14.2, 6.3, 5.0 + (coat % 4) as f64], IVORY);
        p.cube(&body, [0.0, 6.0, 6.0], [9.0, 1.0, 6.0], IVORY);
        p.cube(&head, [0.0; 3], [11.0, 10.0, 9.0], base);
        p.cube(&head, [0.0, 0.7, -4.6], [3.0, 8.0, 0.5], IVORY);
        let chew = if eat { 0.38 * (now * 11.0).sin() } else { 0.0 };
        p.cube(&head, [0.0, -3.0 - chew, -5.4], [9.0, 4.0, 4.0], PINK);
        let swing = (now * 3.0).sin() * 0.55;
        p.turned(&body, [swing.sin() * 4.0, 0.0, 11.0], [1.0, 10.0, 1.0], base, [0.0, swing]);
        p.turned(&body, [swing.sin() * 9.0, -4.0, 11.0], [2.0, 3.0, 2.0], BLACK, [0.0, swing]);
        if s.young == 0 {
            p.cube(&body, [0.0, -6.0, 5.0], [6.0, 3.0, 6.0], PINK);
        }
    }
    for i in [-1.0, 1.0] {
        let leg = walk * i * (1.0 - nap);
        if bird {
            p.turned(&body, [i * 2.0, -4.7, leg], [1.0, 4.0, 1.0], GOLD, [-leg * 0.55, 0.0]);
            p.cube(&body, [i * 2.0, -6.6, leg * 2.0 - 0.65], [2.0, 1.0, 3.0], GOLD);
            let flap = if s.falling {
                1.24 + 0.26 * (now * 17.0).sin()
            } else if run {
                0.82 * (now * 18.0).sin()
            } else {
                0.08 * (now * 4.0).sin() + stretch
            };
            let wing = if s.young > 0 { 0xed_b743 } else { HEN[(coat + 3) % 4] };
            p.turned(&body, [i * 4.3, 0.3, 0.0], [2.0, 5.0, 7.0], wing, [0.14, i * flap]);
        } else {
            for j in [-1.0, 1.0] {
                let tilt = [-j * leg * 0.45, 0.0];
                let color = if j > 0.0 { IVORY } else { base };
                p.turned(&body, [i * 4.7, -8.0, j * (7.0 + leg * 1.7)], [3.7, 8.0, 4.0], color, tilt);
                if !far {
                    p.turned(&body, [i * 4.7, -12.0, j * (7.0 + leg * 3.4)], [3.8, 2.0, 4.3], BLACK, tilt);
                }
            }
            if !far {
                p.cube(&body, [i * 7.1, 1.0, i * (coat % 5) as f64 + 1.0], [1.0, 3.0, 4.0], IVORY);
                p.turned(&head, [i * 6.0, 3.0, 0.0], [4.0, 2.0, 3.0], base, [0.0, i * 0.28 * (now * 4.0).sin()]);
                p.turned(&head, [i * 4.0, 5.6, 0.0], [2.0, 3.0, 2.0], 0xe5_c492, [0.0, -i * 0.3]);
                p.cube(&head, [i * 2.0, -3.0, -7.45], [1.4, 1.0, 0.25], 0x75_4039);
                if s.young == 0 {
                    p.cube(&body, [i * 1.7, -8.0, 6.0], [1.0, 1.6, 1.0], PINK);
                }
            }
        }
        if far {
            continue;
        }
        let (x, z) = (i * if bird { 1.9 } else { 3.3 }, if bird { -3.05 } else { -4.65 });
        let (white, dark) = if bird { ([1.45, 1.85, 0.35], [1.0, 1.4]) } else { ([2.5, 2.9, 0.35], [1.5, 2.0]) };
        if !blink {
            p.cube(&head, [x, 1.0, z], white, IVORY);
        }
        p.cube(&head, [x, 1.0, z - 0.24], [dark[0], if blink { 0.32 } else { dark[1] }, 0.35], BLACK);
        if !blink {
            p.cube(&head, [x - 0.28, 1.45, z - 0.44], [0.47, 0.47, 0.16], 0xff_ffff);
        }
    }
}
